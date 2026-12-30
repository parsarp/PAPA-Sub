pub mod media;
pub mod model;
pub mod queue;
pub mod subtitles;

use anyhow::{Result, ensure};
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Deserialize, Clone)]
pub struct Settings {
    pub width: usize,
    pub seconds: u64,
    pub cps: u64,
    pub threads: usize,
    pub dictionary: BTreeMap<String, String>,
    pub vtt: bool,
    pub txt: bool,
    pub embed: bool,
    #[serde(default)]
    pub persian: bool,
    #[serde(default)]
    pub milmmt_mode: translation::MilmmtMode,
}

impl Settings {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            (12..=80).contains(&self.width)
                && (1..=12).contains(&self.seconds)
                && (5..=40).contains(&self.cps)
                && (1..=32).contains(&self.threads),
            "Check subtitle and CPU settings"
        );
        ensure!(
            self.dictionary
                .values()
                .all(|v| !v.is_empty() && !v.contains(char::is_whitespace)),
            "Use single words for corrections"
        );
        Ok(())
    }
}
pub mod translation;
