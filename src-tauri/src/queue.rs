use crate::{Settings, media, model};
use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex},
    time::{Duration, Instant},
};

#[derive(Serialize)]
pub struct Job {
    id: i64,
    path: String,
    status: String,
    error: Option<String>,
    elapsed: f64,
    updated: i64,
}

#[derive(Serialize)]
pub struct Snapshot {
    jobs: Vec<Job>,
    running: bool,
    paused: bool,
    progress: f64,
    elapsed: f64,
    ready: bool,
    download: Option<u64>,
    error: Option<String>,
}

struct State {
    db: Connection,
    running: bool,
    paused: bool,
    cancel: bool,
    progress: f64,
    elapsed: Duration,
    ready: bool,
    download: Option<u64>,
    error: Option<String>,
}
pub struct Queue {
    state: Mutex<State>,
    resume: Condvar,
    pub dir: PathBuf,
}
impl Queue {
    pub fn open(dir: PathBuf) -> Result<Arc<Self>> {
        std::fs::create_dir_all(&dir)?;
        let db = Connection::open(dir.join("jobs.sqlite"))?;
        db.execute_batch("CREATE TABLE IF NOT EXISTS jobs (
            id INTEGER PRIMARY KEY, path TEXT NOT NULL, status TEXT NOT NULL DEFAULT 'pending',
            error TEXT, elapsed REAL NOT NULL DEFAULT 0, updated INTEGER NOT NULL DEFAULT (unixepoch()),
            archived INTEGER NOT NULL DEFAULT 0);
            CREATE UNIQUE INDEX IF NOT EXISTS active ON jobs(path) WHERE archived=0;
            UPDATE jobs SET status='pending' WHERE status='processing';")?;
        let ready = model::load(&dir, 1).is_ok();
        Ok(Arc::new(Self {
            dir,
            resume: Condvar::new(),
            state: Mutex::new(State {
                db,
                running: false,
                paused: false,
                cancel: false,
                progress: 0.,
                elapsed: Duration::ZERO,
                ready,
                download: None,
                error: None,
            }),
        }))
    }

    pub fn snapshot(&self, history: bool) -> Result<Snapshot> {
        let s = self.state.lock().unwrap();
        let mut stmt=s.db.prepare(if history{
            "SELECT id,path,status,error,elapsed,updated FROM jobs WHERE status NOT IN ('pending','processing') ORDER BY updated DESC,id DESC LIMIT 300"
        }else{
            "SELECT id,path,status,error,elapsed,updated FROM jobs WHERE archived=0 ORDER BY id"
        })?;
        let jobs = stmt
            .query_map([], |r| {
                Ok(Job {
                    id: r.get(0)?,
                    path: r.get(1)?,
                    status: r.get(2)?,
                    error: r.get(3)?,
                    elapsed: r.get(4)?,
                    updated: r.get(5)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(Snapshot {
            jobs,
            running: s.running,
            paused: s.paused,
            progress: s.progress,
            elapsed: s.elapsed.as_secs_f64(),
            ready: s.ready,
            download: s.download,
            error: s.error.clone(),
        })
    }

    pub fn add(&self, paths: Vec<PathBuf>) -> Result<usize> {
        let files = media::scan(paths)?;
        ensure!(!files.is_empty(), "No supported videos found");
        let mut s = self.state.lock().unwrap();
        let tx = s.db.transaction()?;
        let mut count = 0;
        for p in files {
            let path = p.to_str().context("Unsupported filename encoding")?;
            count += tx.execute("INSERT OR IGNORE INTO jobs(path) VALUES(?)", [path])?;
        }
        tx.commit()?;
        Ok(count)
    }
    pub fn path(&self, id: i64) -> Result<PathBuf> {
        let s = self.state.lock().unwrap();
        Ok(s.db
            .query_row("SELECT path FROM jobs WHERE id=?", [id], |r| {
                r.get::<_, String>(0)
            })?
            .into())
    }
    pub fn control(&self, action: &str, id: Option<i64>) -> Result<()> {
        let mut s = self.state.lock().unwrap();
        match action {
            "pause" if s.running => s.paused = true,
            "resume" if s.running => s.paused = false,
            "cancel" => {
                s.db.execute(
                    "UPDATE jobs SET status='cancelled',updated=unixepoch() WHERE status='pending'",
                    [],
                )?;
                s.cancel = s.running;
                s.paused = false;
            }
            "retry" => {
                s.db.execute("UPDATE jobs SET status='pending',error=NULL,elapsed=0 WHERE id=? AND archived=0 AND status IN ('failed','cancelled')",[id])?;
            }
            "remove" => {
                s.db.execute(
                    "UPDATE jobs SET archived=1 WHERE id=? AND status!='processing'",
                    [id],
                )?;
            }
            "clear" => {
                s.db.execute(
                    "UPDATE jobs SET archived=1 WHERE status NOT IN ('processing','pending')",
                    [],
                )?;
            }
            _ => anyhow::bail!("Queue state changed"),
        }
        self.resume.notify_all();
        Ok(())
    }
    pub fn download(self: &Arc<Self>) -> Result<()> {
        let mut s = self.state.lock().unwrap();
        ensure!(s.download.is_none() && !s.running, "Busy");
        s.download = Some(0);
        s.error = None;
        let queue = self.clone();
        std::thread::spawn(move || {
            let result = model::install(queue.dir.clone(), |p| {
                queue.state.lock().unwrap().download = Some(p)
            });
            let mut s = queue.state.lock().unwrap();
            s.ready = result.is_ok();
            s.download = None;
            s.error = result.err().map(|e| format!("{e:#}"));
        });
        Ok(())
    }
    pub fn start(self: &Arc<Self>, settings: Settings) -> Result<()> {
        settings.validate()?;
        let mut s = self.state.lock().unwrap();
        ensure!(
            !s.running && s.ready && s.download.is_none(),
            "Finish model setup first"
        );
        s.running = true;
        s.cancel = false;
        s.error = None;
        let queue = self.clone();
        std::thread::spawn(move || {
            let result = queue.run(settings);
            let mut s = queue.state.lock().unwrap();
            s.running = false;
            s.paused = false;
            s.error = result.err().map(|e| format!("{e:#}"));
        });
        Ok(())
    }
    fn run(&self, settings: Settings) -> Result<()> {
        let models = model::load(&self.dir, settings.threads).inspect_err(|_| {
            self.state.lock().unwrap().ready = false;
        })?;
        loop {
            let (id, path) = {
                let mut s = self.state.lock().unwrap();
                if s.cancel {
                    break;
                }
                let job=s.db.query_row("UPDATE jobs SET status='processing' WHERE id=(SELECT id FROM jobs WHERE status='pending' AND archived=0 ORDER BY id LIMIT 1) RETURNING id,path",[],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,String>(1)?))).optional()?;
                s.progress = 0.;
                s.elapsed = Duration::ZERO;
                let Some(job) = job else { break };
                job
            };
            let mut clock = Instant::now();
            let mut tick = |progress| {
                let mut s = self.state.lock().unwrap();
                s.elapsed += clock.elapsed();
                s.progress = progress;
                while s.paused {
                    s = self.resume.wait(s).unwrap()
                }
                clock = Instant::now();
                ensure!(!s.cancel, "Cancelled");
                Ok(())
            };
            let result = tick(0.)
                .and_then(|_| media::process(Path::new(&path), &settings, &models, &mut tick));
            let mut s = self.state.lock().unwrap();
            s.elapsed += clock.elapsed();
            let (status, error) = match result {
                Ok(true) => ("skipped", None),
                Ok(false) => ("completed", None),
                Err(_) if s.cancel => ("cancelled", None),
                Err(e) => ("failed", Some(format!("{e:#}"))),
            };
            s.db.execute(
                "UPDATE jobs SET status=?,error=?,elapsed=?,updated=unixepoch() WHERE id=?",
                params![status, error, s.elapsed.as_secs_f64(), id],
            )?;
        }
        Ok(())
    }
}
