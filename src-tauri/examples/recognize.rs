// Feed mono 16 kHz signed 16-bit little-endian PCM on stdin.
use std::{
    io::{self, Read},
    path::PathBuf,
};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dir = PathBuf::from(
        std::env::args_os()
            .nth(1)
            .ok_or("Missing model directory")?,
    );
    let mut models = tinyasr::Models::load(tinyasr::Files {
        asr: &std::fs::read(dir.join("en-ru-uk.tzf"))?,
        vad: &std::fs::read(dir.join("silero_vad.onnx"))?,
    })?;
    models.set_threads(4);
    let mut engine = tinyasr::Transcription::new(&models, "en", tinyasr::DEFAULT_BEAM)?;
    let mut input = io::stdin().lock();
    let mut bytes = [0; 32000];
    loop {
        let mut n = input.read(&mut bytes)?;
        if n % 2 == 1 {
            input.read_exact(&mut bytes[n..n + 1])?;
            n += 1;
        }
        if n == 0 {
            engine.finish()
        } else {
            let pcm: Vec<_> = bytes[..n]
                .chunks_exact(2)
                .map(|x| i16::from_le_bytes([x[0], x[1]]) as f32 / 32768.)
                .collect();
            engine.push(&pcm);
        }
        for w in engine.by_ref().flatten() {
            println!("{:.3} {:.3} {}", w.start, w.end, w.text)
        }
        if n == 0 {
            break;
        }
    }
    Ok(())
}
