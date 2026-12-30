// Usage: evaluate MODEL_DIRECTORY INPUT.srt NEW_OUTPUT_DIRECTORY [auto|milmmt|cuda] [threads]
use anyhow::{Context, Result, ensure};
use papa_sub::{
    subtitles,
    translation::{self, Milmmt, MilmmtMode, TranslationEngine},
};
use std::{env, fs, path::PathBuf, time::Instant};
fn main() -> Result<()> {
    let mut args = env::args_os().skip(1).map(PathBuf::from);
    let models = args.next().context("Expected model directory")?;
    let input = args.next().context("Expected English SRT")?;
    let output = args.next().context("Expected new report directory")?;
    let cues = subtitles::parse(&fs::read_to_string(&input)?).context("Invalid SRT")?;
    ensure!(
        cues.last().unwrap().end - cues[0].start <= 300_000,
        "Select at most five minutes"
    );
    fs::create_dir(&output)?;
    let mode = match args.next().as_deref().and_then(|s| s.to_str()) {
        None | Some("auto") => MilmmtMode::Auto,
        Some("cuda") => MilmmtMode::Cuda,
        Some("milmmt") => MilmmtMode::Configured,
        _ => anyhow::bail!("Unknown mode"),
    };
    let threads = match args.next() {
        Some(arg) => arg.to_string_lossy().parse::<usize>()?,
        None => 2,
    };
    let start = Instant::now();
    let mut engine = Milmmt::open(
        &models,
        &env::current_exe()?
            .parent()
            .context("Missing examples dir")?
            .join("../runtime"),
        threads,
        mode,
    )?;
    let load = start.elapsed().as_secs_f64();
    let clock = Instant::now();
    let (translated, sentences) = translation::translate(&cues, &mut engine, 42, |_| Ok(()))?;
    let seconds = clock.elapsed().as_secs_f64();
    let aligned = cues.len() == translated.len()
        && cues
            .iter()
            .zip(&translated)
            .all(|(a, b)| (a.start, a.end) == (b.start, b.end));
    let metrics = serde_json::json!({"device":engine.device(),"mode":mode,"model":"milmmt","threads":mode.threads(threads),"load":load,"seconds":seconds,"source_cues":cues.len(),"output_cues":translated.len(),"aligned":aligned,"sentences":sentences});
    fs::write(
        output.join("comparison.json"),
        serde_json::to_vec_pretty(&metrics)?,
    )?;
    fs::write(
        output.join("translated.fa.srt"),
        subtitles::render(&translated, "srt"),
    )?;
    println!("{} sentences in {seconds:.2}s", sentences.len());
    Ok(())
}
