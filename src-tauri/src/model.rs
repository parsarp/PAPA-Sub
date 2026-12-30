use anyhow::{Context, Result, ensure};
use flate2::read::GzDecoder;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};
use tinyasr::{Files, Models};

const BASE: &str = "https://huggingface.co/TelegramMessenger/TinyASR/resolve/0b8ad96c026b90e3d47e20fa2b3d7b0c87a68239/models";
struct Asset {
    name: &'static str,
    sha: &'static str,
    size: u64,
    compressed: u64,
}
const ASSETS: [Asset; 2] = [
    Asset {
        name: "en-ru-uk.tzf",
        sha: "78ab8bfdf294829dcc804ec9403283bb9ce4e69483ea59812c49ea5934b7ee69",
        size: 38257705,
        compressed: 33400935,
    },
    Asset {
        name: "silero_vad.onnx",
        sha: "f6f4407b41e05e277e7f5cfd9b9ae957b1dfe763c6076a934734c0b448e09b31",
        size: 2204103,
        compressed: 1936861,
    },
];

impl Asset {
    fn read(&self, dir: &Path) -> Result<Vec<u8>> {
        let file = dir.join(self.name);
        ensure!(
            file.metadata()?.len() == self.size,
            "Incorrect file size for {}",
            self.name
        );
        let bytes = fs::read(file)?;
        ensure!(
            format!("{:x}", Sha256::digest(&bytes)) == self.sha,
            "Integrity check failed for {}",
            self.name
        );
        Ok(bytes)
    }
    fn download(&self, dir: &Path, mut progress: impl FnMut(u64)) -> Result<()> {
        let part = dir.join(format!("{}.gz.part", self.name));
        let mut offset = part.metadata().map_or(0, |m| m.len());
        if offset > self.compressed {
            offset = 0
        }
        if offset < self.compressed {
            let mut request = ureq::get(format!("{BASE}/{}.gz", self.name));
            if offset > 0 {
                request = request.header("Range", format!("bytes={offset}-"))
            }
            let mut response = request.call()?;
            if response.status() == 200 {
                offset = 0
            } else {
                ensure!(
                    response.status() == 206
                        && response
                            .headers()
                            .get("Content-Range")
                            .and_then(|x| x.to_str().ok())
                            .is_some_and(|s| s.starts_with(&format!("bytes {offset}-"))),
                    "Unexpected download offset"
                )
            }
            let mut file = OpenOptions::new()
                .create(true)
                .write(true)
                .truncate(offset == 0)
                .append(offset > 0)
                .open(&part)?;
            let mut body = response.body_mut().as_reader();
            let mut buf = [0; 65536];
            loop {
                let n = body.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                offset += n as u64;
                ensure!(offset <= self.compressed, "Unexpected download size");
                file.write_all(&buf[..n])?;
                progress(offset)
            }
        }
        ensure!(
            offset == self.compressed,
            "Download interrupted. Resume setup."
        );
        let result = self.unpack(dir, &part);
        fs::remove_file(part)?;
        result
    }
    fn unpack(&self, dir: &Path, part: &Path) -> Result<()> {
        let mut file = tempfile::NamedTempFile::new_in(dir)?;
        let mut stream = GzDecoder::new(File::open(part)?).take(self.size + 1);
        ensure!(
            io::copy(&mut stream, &mut file)? == self.size,
            "Invalid model size"
        );
        ensure!(
            format!("{:x}", Sha256::digest(fs::read(file.path())?)) == self.sha,
            "Invalid model checksum"
        );
        file.persist(dir.join(self.name))?;
        Ok(())
    }
}
pub fn load(dir: &Path, threads: usize) -> Result<Models> {
    let mut model = Models::load(Files {
        asr: &ASSETS[0].read(dir)?,
        vad: &ASSETS[1].read(dir)?,
    })
    .map_err(anyhow::Error::msg)?;
    model.set_threads(threads);
    tinyasr::Transcription::new(&model, "en", tinyasr::DEFAULT_BEAM).map_err(anyhow::Error::msg)?;
    Ok(model)
}
pub fn install(dir: PathBuf, mut progress: impl FnMut(u64)) -> Result<()> {
    fs::create_dir_all(&dir)?;
    let mut done = 0;
    let total: u64 = ASSETS.iter().map(|a| a.compressed).sum();
    for asset in ASSETS {
        if asset.read(&dir).is_err() {
            asset
                .download(&dir, |n| progress((done + n) * 100 / total))
                .with_context(|| format!("Downloading {}", asset.name))?;
        }
        done += asset.compressed;
    }
    load(&dir, 1)?;
    Ok(())
}
