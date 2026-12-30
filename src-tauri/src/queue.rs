use crate::{
    Settings, media, model, subtitles,
    translation::{self, Milmmt, TranslationEngine},
};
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
    milmmt_ready: bool,
    translation_download: Option<u64>,
    translating: bool,
    device: Option<String>,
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
    milmmt_ready: bool,
    translation_download: Option<u64>,
    translating: bool,
    device: Option<String>,
    error: Option<String>,
}
pub struct Queue {
    state: Mutex<State>,
    resume: Condvar,
    pub dir: PathBuf,
    runtime: PathBuf,
}
impl Queue {
    pub fn open(dir: PathBuf) -> Result<Arc<Self>> {
        Self::with_runtime(
            dir,
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("runtime"),
        )
    }
    pub fn with_runtime(dir: PathBuf, runtime: PathBuf) -> Result<Arc<Self>> {
        std::fs::create_dir_all(&dir)?;
        let db = Connection::open(dir.join("jobs.sqlite"))?;
        db.execute_batch("CREATE TABLE IF NOT EXISTS jobs (
            id INTEGER PRIMARY KEY, path TEXT NOT NULL, status TEXT NOT NULL DEFAULT 'pending',
            error TEXT, elapsed REAL NOT NULL DEFAULT 0, updated INTEGER NOT NULL DEFAULT (unixepoch()),
            archived INTEGER NOT NULL DEFAULT 0);
            CREATE UNIQUE INDEX IF NOT EXISTS active ON jobs(path) WHERE archived=0;
            UPDATE jobs SET status='pending' WHERE status='processing';")?;
        let ready = model::load(&dir, 1).is_ok();
        let milmmt_ready = model::has_milmmt(&dir.join("milmmt"));
        Ok(Arc::new(Self {
            runtime,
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
                milmmt_ready,
                translation_download: None,
                translating: false,
                device: None,
                error: None,
            }),
        }))
    }

    pub fn cuda_available(&self) -> bool {
        translation::Milmmt::cuda_available(&self.runtime)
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
            milmmt_ready: s.milmmt_ready,
            translation_download: s.translation_download,
            translating: s.translating,
            device: s.device.clone(),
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
            "cancel_download" if s.translation_download.is_some() => s.cancel = true,
            "cancel" => {
                s.db.execute(
                    "UPDATE jobs SET status='cancelled',updated=unixepoch() WHERE status='pending'",
                    [],
                )?;
                s.cancel = s.running;
                s.paused = false;
            }
            "retry" => {
                s.db.execute("UPDATE jobs SET status='pending',error=NULL,elapsed=0 WHERE id=? AND archived=0 AND status IN ('failed','cancelled','completed','skipped')",[id])?;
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
    pub fn download_translation(self: &Arc<Self>) -> Result<()> {
        let mut s = self.state.lock().unwrap();
        ensure!(
            !s.running && s.download.is_none() && s.translation_download.is_none(),
            "Busy"
        );
        s.cancel = false;
        s.translation_download = Some(0);
        s.error = None;
        let queue = self.clone();
        std::thread::spawn(move || {
            let dir = queue.dir.join("milmmt");
            let progress = |p| {
                let mut s = queue.state.lock().unwrap();
                ensure!(!s.cancel, "Cancelled");
                s.translation_download = Some(p);
                Ok(())
            };
            let result = model::install_milmmt(&dir, progress);
            let mut s = queue.state.lock().unwrap();
            s.milmmt_ready = result.is_ok();
            s.translation_download = None;
            if !s.cancel {
                s.error = result.err().map(|e| format!("{e:#}"))
            }
        });
        Ok(())
    }
    pub fn download(self: &Arc<Self>) -> Result<()> {
        let mut s = self.state.lock().unwrap();
        ensure!(
            s.download.is_none() && s.translation_download.is_none() && !s.running,
            "Busy"
        );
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
            !s.running && s.translation_download.is_none() && s.download.is_none(),
            "Finish model setup first"
        );
        let has_srt:bool=s.db.query_row("SELECT EXISTS(SELECT 1 FROM jobs WHERE status='pending' AND archived=0 AND lower(path) LIKE '%.srt')",[],|row|row.get(0))?;
        ensure!(
            !(settings.persian || has_srt) || s.milmmt_ready,
            "Download the translation model first"
        );
        s.running = true;
        s.device = None;
        s.cancel = false;
        s.error = None;
        let queue = self.clone();
        std::thread::spawn(move || {
            let result = queue.run(settings);
            let mut s = queue.state.lock().unwrap();
            s.running = false;
            s.translating = false;
            s.paused = false;
            s.error = result.err().map(|e| format!("{e:#}"));
        });
        Ok(())
    }
    fn run(&self, settings: Settings) -> Result<()> {
        let mut models = None;
        let mut engine = None;
        loop {
            let (id, path) = {
                let mut s = self.state.lock().unwrap();
                if s.cancel {
                    break;
                }
                let job=s.db.query_row("UPDATE jobs SET status='processing' WHERE id=(SELECT id FROM jobs WHERE status='pending' AND archived=0 ORDER BY id LIMIT 1) RETURNING id,path",[],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,String>(1)?))).optional()?;
                s.progress = 0.;
                s.translating = false;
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
            let result = (|| -> Result<bool> {
                tick(0.)?;
                let src = Path::new(&path);
                let direct = translation::is_srt(src);
                let translate = direct || settings.persian;
                let en = translation::english(src);
                let reuse = translate && en.try_exists()?;
                let split = if !translate {
                    1.
                } else if reuse {
                    0.
                } else {
                    0.6
                };
                if direct {
                    ensure!(src.is_file(), "File not found")
                } else if reuse {
                    ensure!(src.is_file(), "File not found");
                    let cues = subtitles::parse(&std::fs::read_to_string(&en)?)
                        .context("Invalid English SRT")?;
                    media::extras(src, &en, &cues, true, &settings, |_| tick(0.))?;
                } else {
                    if models.is_none() {
                        models = Some(
                            model::load(&self.dir, settings.threads)
                                .inspect_err(|_| self.state.lock().unwrap().ready = false)?,
                        );
                    }
                    let skipped = media::process(src, &settings, models.as_ref().unwrap(), |p| {
                        tick(split * p)
                    })?;
                    if !translate {
                        return Ok(skipped);
                    }
                }
                let fa = settings.milmmt_mode.output(&en);
                if fa.try_exists()? {
                    ensure!(
                        subtitles::parse(&std::fs::read_to_string(fa)?).is_some(),
                        "Invalid existing Persian SRT"
                    );
                    return Ok(true);
                }
                self.state.lock().unwrap().translating = true;
                tick(split)?;
                if engine.is_none() {
                    let dir = self.dir.join("milmmt");
                    let worker =
                        Milmmt::open(&dir, &self.runtime, settings.threads, settings.milmmt_mode)
                            .inspect_err(|_| {
                            if model::verify_milmmt(&dir).is_err() {
                                self.state.lock().unwrap().milmmt_ready = false
                            }
                        })?;
                    self.state.lock().unwrap().device = worker.device();
                    engine = Some(worker);
                }
                translation::file(src, &fa, engine.as_mut().unwrap(), settings.width, |p| {
                    tick(split + p * (1. - split))
                })?;
                Ok(false)
            })();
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
