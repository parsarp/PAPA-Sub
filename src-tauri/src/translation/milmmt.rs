use super::{MilmmtMode, TranslationEngine};
use crate::model;
use anyhow::{Context, Result, bail, ensure};
use std::{
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Child, ChildStdout, Command, Stdio},
};

pub struct Milmmt {
    child: Child,
    device: String,
    replies: BufReader<ChildStdout>,
}

impl Milmmt {
    fn command(runtime: &Path, cuda: bool) -> Result<Command> {
        let name = if cuda {
            "papa-milmmt-cuda"
        } else {
            "papa-milmmt"
        };
        let exe = runtime
            .join(format!("{name}{}", std::env::consts::EXE_SUFFIX))
            .canonicalize()
            .context("Missing MiLMMT executable")?;
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            let mut cmd = Command::new(exe);
            cmd.creation_flags(0x08000000);
            Ok(cmd)
        }
        #[cfg(not(windows))]
        Ok(Command::new(exe))
    }

    pub fn cuda_available(runtime: &Path) -> bool {
        Self::command(runtime, true).is_ok_and(|mut cmd| {
            cmd.arg("--probe")
                .output()
                .is_ok_and(|o| o.status.success() && o.stdout.starts_with(b"CUDA"))
        })
    }

    pub fn open(dir: &Path, runtime: &Path, threads: usize, mode: MilmmtMode) -> Result<Self> {
        if mode == MilmmtMode::Cuda {
            ensure!(Self::cuda_available(runtime), "CUDA unavailable");
        }
        model::verify_milmmt(dir)?;
        // The CUDA worker also checks the device. A successful probe alone
        // doesn't guarantee that the model fits in GPU memory.
        if mode == MilmmtMode::Auto {
            if let Ok(worker) = Self::start(dir, runtime, mode.threads(threads), true) {
                return Ok(worker);
            }
        }
        Self::start(
            dir,
            runtime,
            mode.threads(threads),
            mode == MilmmtMode::Cuda,
        )
    }
    fn start(dir: &Path, runtime: &Path, threads: usize, cuda: bool) -> Result<Self> {
        let mut cmd = Self::command(runtime, cuda)?;
        let mut child = cmd
            .current_dir(dir)
            .arg(model::MILMMT_FILE)
            .arg(threads.clamp(1, 32).to_string())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .context("Starting MiLMMT")?;
        let replies = BufReader::new(child.stdout.take().context("Missing MiLMMT pipe")?);
        let mut worker = Self {
            child,
            replies,
            device: if cuda {
                "CUDA".into()
            } else {
                format!("CPU × {threads}")
            },
        };
        ensure!(worker.reply()? == "ready", "MiLMMT failed to initialize");
        Ok(worker)
    }
    fn reply(&mut self) -> Result<String> {
        let mut line = String::new();
        ensure!(
            self.replies.read_line(&mut line)? > 0,
            "MiLMMT stopped unexpectedly"
        );
        Ok(line.trim_end().to_owned())
    }
}

impl Drop for Milmmt {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl TranslationEngine for Milmmt {
    fn device(&self) -> Option<String> {
        Some(self.device.clone())
    }
    fn translate(&mut self, text: &str, check: &mut dyn FnMut() -> Result<()>) -> Result<String> {
        check()?;
        ensure!(!text.contains(['\r', '\n']), "Expected one source sentence");
        writeln!(
            self.child.stdin.as_mut().context("Missing MiLMMT input")?,
            "{text}"
        )?;
        loop {
            let line = self.reply()?;
            match line.as_str() {
                "." => check()?,
                "split" => return super::split_translation(self, text, check),
                _ => {
                    if let Some(output) = line.strip_prefix('=') {
                        return Ok(output.trim().to_owned());
                    }
                    bail!("Invalid MiLMMT reply")
                }
            }
        }
    }
}
