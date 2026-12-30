use crate::{
    Settings,
    subtitles::{self, Cue},
};
use anyhow::{Context, Result, ensure};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Duration,
};
use tinyasr::{Models, Transcription, Word};

pub fn tool(name: &str) -> Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let mut cmd = Command::new(
            std::env::current_exe()
                .unwrap()
                .with_file_name(format!("{name}.exe")),
        );
        cmd.creation_flags(0x08000000);
        cmd
    }
    #[cfg(not(windows))]
    {
        let mut command = Command::new(name);
        if std::env::var_os("APPIMAGE").is_some() {
            command.env_remove("LD_LIBRARY_PATH");
        }
        command
    }
}

fn duration(path: &Path) -> Result<f64> {
    let probe = tool("ffprobe")
        .args([
            "-v",
            "error",
            "-protocol_whitelist",
            "file,pipe",
            "-show_entries",
            "format=duration:stream=codec_type",
            "-of",
            "json",
        ])
        .arg(path)
        .output()
        .context("FFprobe is required")?;
    ensure!(
        probe.status.success(),
        "{}",
        String::from_utf8_lossy(&probe.stderr)
    );
    let info: serde_json::Value = serde_json::from_slice(&probe.stdout)?;
    let streams = info["streams"].as_array().context("No media streams")?;
    for kind in ["video", "audio"] {
        ensure!(
            streams.iter().any(|s| s["codec_type"] == kind),
            "No {kind} track"
        )
    }
    Ok(info["format"]["duration"]
        .as_str()
        .and_then(|s| s.parse().ok())
        .unwrap_or_default())
}

fn recognize(
    path: &Path,
    models: &Models,
    seconds: f64,
    mut tick: impl FnMut(f64) -> Result<()>,
) -> Result<(Vec<Word>, u64)> {
    let mut decoder =
        Transcription::new(models, "en", tinyasr::DEFAULT_BEAM).map_err(anyhow::Error::msg)?;
    let mut child = tool("ffmpeg")
        .args([
            "-nostdin",
            "-v",
            "error",
            "-xerror",
            "-protocol_whitelist",
            "file,pipe",
            "-i",
        ])
        .arg(path)
        .args([
            "-map",
            "0:a:0",
            "-af",
            "aresample=16000:async=1:first_pts=0",
            "-ac",
            "1",
            "-f",
            "s16le",
            "pipe:1",
        ])
        .stdout(Stdio::piped())
        .spawn()
        .context("FFmpeg is required")?;
    let result: Result<_> = (|| {
        let mut pipe = child.stdout.take().unwrap();
        let mut bytes = [0u8; 32000];
        let mut words = vec![];
        let mut samples = 0u64;
        loop {
            let mut n = 0;
            while n < bytes.len() {
                let count = pipe.read(&mut bytes[n..])?;
                if count == 0 {
                    break;
                }
                n += count;
            }
            if n > 0 {
                let audio: Vec<_> = bytes[..n]
                    .chunks_exact(2)
                    .map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.)
                    .collect();
                samples += audio.len() as u64;
                decoder.push(&audio);
            }
            if n < bytes.len() {
                decoder.finish()
            }
            words.extend(decoder.by_ref().flatten());
            tick(if seconds > 0. {
                (samples as f64 / 16000. / seconds).min(0.98)
            } else {
                0.
            })?;
            if n < bytes.len() {
                break;
            }
        }
        Ok((words, samples / 16))
    })();
    if result.is_err() {
        let _ = child.kill();
    }
    let status = child.wait()?;
    let audio = result?;
    ensure!(status.success(), "FFmpeg could not decode the audio");
    ensure!(!audio.0.is_empty(), "No speech detected");
    Ok(audio)
}

fn embed(src: &Path, srt: &Path, mut check: impl FnMut() -> Result<()>) -> Result<()> {
    let mp4 = ["mp4", "mov", "m4v"].iter().any(|ext| {
        src.extension()
            .unwrap_or_default()
            .eq_ignore_ascii_case(ext)
    });
    let (suffix, codec) = if mp4 {
        ("subtitled.mp4", "mov_text")
    } else {
        ("subtitled.mkv", "srt")
    };
    let dest = src.with_extension(suffix);
    ensure!(!dest.exists(), "{} already exists", dest.display());
    let temp = tempfile::Builder::new()
        .suffix(suffix)
        .tempfile_in(src.parent().unwrap())?
        .into_temp_path();
    let mut child = tool("ffmpeg")
        .args([
            "-nostdin",
            "-v",
            "error",
            "-y",
            "-protocol_whitelist",
            "file,pipe",
            "-i",
        ])
        .arg(src)
        .arg("-i")
        .arg(srt)
        .args([
            "-map",
            "0:v",
            "-map",
            "0:a",
            "-map",
            "1:s:0",
            "-c",
            "copy",
            "-c:s",
            codec,
            "-metadata:s:s:0",
            "language=eng",
        ])
        .arg(&temp)
        .spawn()?;
    while child.try_wait()?.is_none() {
        if let Err(e) = check() {
            let _ = child.kill();
            let _ = child.wait();
            return Err(e);
        }
        std::thread::sleep(Duration::from_millis(150));
    }
    ensure!(
        child.wait()?.success(),
        "Could not copy tracks into {suffix}. External subtitles are available."
    );
    temp.persist_noclobber(dest)?;
    Ok(())
}

pub(crate) fn export(cues: &[Cue], dest: &Path, ext: &str) -> Result<()> {
    let mut temp = tempfile::NamedTempFile::new_in(dest.parent().unwrap())?;
    temp.write_all(subtitles::render(cues, ext).as_bytes())?;
    temp.persist_noclobber(dest)?;
    Ok(())
}

pub fn process(
    src: &Path,
    settings: &Settings,
    models: &Models,
    mut tick: impl FnMut(f64) -> Result<()>,
) -> Result<bool> {
    ensure!(src.is_file(), "File not found");
    let srt = src.with_extension("srt");
    let existing = srt.try_exists()?;
    let cues = if existing {
        subtitles::parse(&fs::read_to_string(&srt)?)
            .context("Invalid existing SRT. Move it aside to regenerate.")?
    } else {
        let seconds = duration(src)?;
        let (words, length) = recognize(src, models, seconds, &mut tick)?;
        let cues = subtitles::segment(&words, settings, length);
        ensure!(!cues.is_empty(), "No usable word timestamps");
        tick(0.98)?;
        export(&cues, &srt, "srt")?;
        cues
    };
    extras(src, &srt, &cues, existing, settings, tick)
}

pub(crate) fn extras(
    src: &Path,
    srt: &Path,
    cues: &[Cue],
    existing: bool,
    settings: &Settings,
    mut tick: impl FnMut(f64) -> Result<()>,
) -> Result<bool> {
    let mut skipped = existing;
    for (enabled, ext) in [(settings.vtt, "vtt"), (settings.txt, "txt")] {
        let dest = src.with_extension(ext);
        if enabled && !dest.try_exists()? {
            export(cues, &dest, ext)?;
            skipped = false
        }
    }
    if settings.embed {
        embed(src, srt, || tick(0.99))?;
        skipped = false
    }
    Ok(skipped)
}

pub fn scan(paths: Vec<PathBuf>) -> Result<Vec<PathBuf>> {
    let mut files = vec![];
    for path in paths {
        if crate::translation::is_srt(&path) && path.is_file() {
            ensure!(
                !path.to_string_lossy().to_lowercase().ends_with(".fa.srt"),
                "Select an English SRT"
            );
            files.push(dunce::canonicalize(path)?);
            continue;
        }
        for item in walkdir::WalkDir::new(path).sort_by_file_name() {
            let item = item?;
            if !item.file_type().is_file() {
                continue;
            }
            let p = item.path();
            let ext = p
                .extension()
                .unwrap_or_default()
                .to_string_lossy()
                .to_ascii_lowercase();
            if matches!(ext.as_str(), "mp4" | "mkv" | "mov" | "avi" | "webm" | "m4v")
                && !p
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .ends_with(".subtitled")
            {
                files.push(dunce::canonicalize(p)?);
            }
        }
    }
    Ok(files)
}
