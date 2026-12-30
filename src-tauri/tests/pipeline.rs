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
        persian: false,
        milmmt_mode: Default::default(),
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

#[test]
fn sentences_are_translated_once_and_mapped_to_source_times() -> anyhow::Result<()> {
    use papa_sub::translation::{self, TranslationEngine};
    struct Recording(Vec<String>);
    impl TranslationEngine for Recording {
        fn translate(
            &mut self,
            s: &str,
            _: &mut dyn FnMut() -> anyhow::Result<()>,
        ) -> anyhow::Result<String> {
            self.0.push(s.to_owned());
            Ok("يك نمونه براي تست?".into())
        }
    }
    let mut engine = Recording(vec![]);
    let mut cues=parse("1\n00:00:00,000 --> 00:00:01,000\nThis is\n\n2\n00:00:02,240 --> 00:00:03,000\nan example. Next?\n\n3\n00:00:03,000 --> 00:00:04,000\nAnother thought\n\n4\n00:00:08,000 --> 00:00:09,000\nnew idea").unwrap();
    let (out, _) = translation::translate(&cues, &mut engine, 16, |_| Ok(()))?;
    assert_eq!(
        engine.0,
        [
            "This is an example.",
            "Next?",
            "Another thought",
            "new idea"
        ]
    );
    assert_eq!(out[0].start, 0);
    assert_eq!(out.last().unwrap().end, 9000);
    assert!(
        out.iter()
            .all(|c| c.start < c.end && c.text.lines().count() <= 2)
    );
    assert!(out.windows(2).all(|w| w[0].end <= w[1].start));
    assert!(out[0].text.contains("یک"));
    assert!(out.last().unwrap().text.contains("؟"));
    cues[1].start = 999;
    assert!(translation::translate(&cues, &mut engine, 42, |_| Ok(())).is_err());
    Ok(())
}

#[test]
#[ignore = "Needs PAPA_MODELS with MiLMMT, FFmpeg and npm run runtime"]
fn persian_queue() -> anyhow::Result<()> {
    use std::{thread, time::Duration};
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    let models = root.join("milmmt");
    fs::create_dir(&models)?;
    let source = PathBuf::from(std::env::var_os("PAPA_MODELS").unwrap())
        .join("milmmt")
        .join(model::MILMMT_FILE);
    let target = models.join(model::MILMMT_FILE);
    if fs::hard_link(&source, &target).is_err() {
        fs::copy(source, target)?;
    }
    let input = root.join("درس.en.srt");
    let video = root.join("reuse.mp4");
    let sidecar = video.with_extension("srt");
    let english = "1\n00:00:00,000 --> 00:00:01,200\nHello, how\n\n2\n00:00:01,200 --> 00:00:02,000\nare you?\n";
    fs::write(&input, english)?;
    fs::write(&sidecar, english)?;
    fs::write(&video, b"not decodable")?;
    let options = Settings {
        embed: false,
        vtt: false,
        txt: false,
        persian: true,
        width: 42,
        ..settings()
    };
    let run = |files| {
        let q = Queue::with_runtime(root.into(), std::env::current_dir()?.join("runtime"))?;
        q.add(files)?;
        q.start(options.clone())?;
        for _ in 0..1800 {
            let status = serde_json::to_value(q.snapshot(false)?)?;
            if status["running"] == false {
                for j in status["jobs"].as_array().unwrap() {
                    assert!(
                        j["status"] == "completed" || j["status"] == "skipped",
                        "{j}"
                    )
                }
                return Ok::<_, anyhow::Error>(());
            }
            thread::sleep(Duration::from_millis(50))
        }
        anyhow::bail!("Translation timed out")
    };
    // No TinyASR files in this queue. A direct SRT and a video with an SRT must both work.
    run(vec![input.clone(), video.clone()])?;
    assert_eq!(fs::read(&video)?, b"not decodable");
    assert_eq!(fs::read_to_string(&input)?, english);
    assert_eq!(fs::read_to_string(&sidecar)?, english);
    let fa = fs::read_to_string(root.join("درس.milmmt.auto.fa.srt"))?;
    assert!(fa.contains("سلام"), "{fa}");
    assert_eq!(fa, fs::read_to_string(options.milmmt_mode.output(&video))?);
    let fresh = root.join("fresh.mp4");
    assert!(
        media::tool("ffmpeg")
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "color=s=64x64:r=1",
                "-i",
                "tests/english.wav",
                "-c:v",
                "mpeg4",
                "-c:a",
                "aac",
                "-t",
                "6"
            ])
            .arg(&fresh)
            .status()?
            .success()
    );
    let before = fs::read(&fresh)?;
    for f in ["en-ru-uk.tzf", "silero_vad.onnx"] {
        fs::copy(
            PathBuf::from(std::env::var_os("PAPA_MODELS").unwrap()).join(f),
            root.join(f),
        )?;
    }
    run(vec![fresh.clone()])?;
    assert_eq!(fs::read(&fresh)?, before);
    for ext in ["srt", "milmmt.auto.fa.srt"] {
        assert!(parse(&fs::read_to_string(fresh.with_extension(ext))?).is_some())
    }
    Ok(())
}

#[test]
fn milmmt_presets_keep_benchmark_outputs_separate() {
    use papa_sub::translation::MilmmtMode;
    let path = std::path::Path::new("lecture.1.en.srt");
    assert_eq!(MilmmtMode::default(), MilmmtMode::Auto);
    assert!((1..=6).contains(&MilmmtMode::Auto.threads(32)));
    assert_eq!(
        MilmmtMode::Auto.output(path),
        std::path::Path::new("lecture.1.milmmt.auto.fa.srt")
    );
    for (mode, expected_threads, output) in [
        (MilmmtMode::Configured, 4, "lecture.1.milmmt.fa.srt"),
        (MilmmtMode::Cpu2, 2, "lecture.1.milmmt.cpu2.fa.srt"),
        (MilmmtMode::Cpu6, 6, "lecture.1.milmmt.cpu6.fa.srt"),
        (MilmmtMode::Cpu8, 8, "lecture.1.milmmt.cpu8.fa.srt"),
        (MilmmtMode::Cuda, 4, "lecture.1.milmmt.cuda.fa.srt"),
    ] {
        assert_eq!(mode.threads(4), expected_threads);
        assert_eq!(mode.output(path), std::path::Path::new(output));
    }
}
