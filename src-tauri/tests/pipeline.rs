use papa_sub::{Settings, media, model, queue::Queue, subtitles::*};
use std::{fs, path::PathBuf};
use tinyasr::Word;

fn settings() -> Settings {
    Settings {
        width: 20,
        cps: 16,
        seconds: 5,
        vtt: true,
        txt: true,
        embed: true,
        threads: 2,
        dictionary: [("github".into(), "GitHub".into())].into(),
    }
}

#[test]
fn timing_and_formats() {
    let words: Vec<_> = [
        "Learn", "github,", "one", "step", "at", "a", "time.", "Next.",
    ]
    .into_iter()
    .enumerate()
    .map(|(i, t)| {
        let start = 3600.125 + i as f32 * 0.3 + if i == 7 { 2. } else { 0. };
        Word {
            start,
            end: start + 0.25,
            text: t.into(),
            join: false,
        }
    })
    .collect();
    let cues = segment(&words, &settings(), 3606000);
    assert_eq!(cues.len(), 2);
    assert!(cues[0].end <= cues[1].start);
    assert!(
        cues.iter()
            .all(|c| c.text.lines().count() <= 2 && c.text.lines().all(|l| l.len() <= 20))
    );
    let srt = render(&cues, "srt");
    assert!(srt.starts_with("1\n01:00:00,125 --> "));
    assert_eq!(
        render(&parse(&srt.replace('\n', "\r\n")).unwrap(), "srt"),
        srt
    );
    assert!(render(&cues, "vtt").starts_with("WEBVTT\n\n01:00:00.125"));
    assert_eq!(
        render(&cues, "txt"),
        "Learn GitHub, one step at a time.\nNext.\n"
    );
    assert!(parse("1\n00:00:02,000 --> 00:00:01,000\ntest").is_none())
}

#[test]
fn native_paths_duplicates_and_recovery() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let sub = dir.path().join("a b").join("درس");
    fs::create_dir_all(&sub)?;
    for name in [
        "one.MP4",
        "two.mkv",
        "three.avi",
        "four.webm",
        "five.MOV",
        "six.m4v",
        "ignore.txt",
        "one.subtitled.mp4",
    ] {
        fs::write(sub.join(name), "")?
    }
    let q = Queue::open(dir.path().into())?;
    assert_eq!(q.add(vec![dir.path().into(), sub.clone()])?, 6);
    assert_eq!(q.add(vec![sub])?, 0);
    drop(q);
    let db = rusqlite::Connection::open(dir.path().join("jobs.sqlite"))?;
    db.execute("UPDATE jobs SET status='processing' WHERE id=1", [])?;
    db.execute("UPDATE jobs SET status='completed' WHERE id=2", [])?;
    let q = Queue::open(dir.path().into())?;
    let state = serde_json::to_value(q.snapshot(false)?)?;
    assert_eq!(state["jobs"][0]["status"], "pending");
    assert_eq!(state["jobs"][1]["status"], "completed");
    q.control("cancel", None)?;
    q.control("retry", Some(1))?;
    assert_eq!(
        serde_json::to_value(q.snapshot(true)?)?["jobs"]
            .as_array()
            .unwrap()
            .len(),
        5
    );
    Ok(())
}

#[test]
#[ignore = "Needs models and FFmpeg"]
fn full_context_video() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let models = model::load(&PathBuf::from(std::env::var_os("PAPA_MODELS").unwrap()), 2)?;
    let bad = dir.path().join("missing.mp4");
    assert!(media::process(&bad, &settings(), &models, |_| Ok(())).is_err());
    fs::write(&bad, "corrupt")?;
    assert!(media::process(&bad, &settings(), &models, |_| Ok(())).is_err());
    assert!(!bad.with_extension("srt").exists());
    for (name, codec, delay) in [
        ("درس.mp4", "mov_text", 0),
        ("lesson.mkv", "subrip", 0),
        ("hour.mp4", "mov_text", 3600),
    ] {
        let path = dir.path().join(name);
        let mut cmd = media::tool("ffmpeg");
        cmd.args([
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "color=s=64x64:r=1",
            "-i",
            "tests/english.wav",
            "-af",
            &format!("adelay={}:all=1", delay * 1000),
            "-c:v",
            "mpeg4",
            "-c:a",
            "aac",
            "-t",
            &(delay + 6).to_string(),
        ])
        .arg(&path);
        assert!(cmd.status()?.success());
        let before = fs::read(&path)?;
        let mut previous = 0.;
        assert!(!media::process(&path, &settings(), &models, |fraction| {
            assert!(fraction >= previous);
            previous = fraction;
            Ok(())
        })?);
        assert_eq!(before, fs::read(&path)?);
        let srt = fs::read_to_string(path.with_extension("srt"))?;
        println!("{name}\n{srt}");
        let cues = parse(&srt).unwrap();
        assert!(cues[0].start.abs_diff(delay * 1000) < 500);
        assert!(cues.windows(2).all(|pair| pair[0].end <= pair[1].start));
        assert!(
            fs::read_to_string(path.with_extension("txt"))?
                .to_lowercase()
                .contains("computer")
        );
        assert!(fs::read_to_string(path.with_extension("vtt"))?.starts_with("WEBVTT"));
        let out = path.with_extension(if name.ends_with("mp4") {
            "subtitled.mp4"
        } else {
            "subtitled.mkv"
        });
        let probe = media::tool("ffprobe")
            .args([
                "-v",
                "error",
                "-show_entries",
                "stream=codec_name",
                "-of",
                "csv=p=0",
            ])
            .arg(out)
            .output()?;
        let tracks = String::from_utf8(probe.stdout)?;
        assert!(
            tracks.contains(codec) && tracks.contains("mpeg4") && tracks.contains("aac"),
            "{tracks}"
        );
        assert!(media::process(
            &path,
            &Settings {
                embed: false,
                ..settings()
            },
            &models,
            |_| Ok(())
        )?);
    }
    Ok(())
}
