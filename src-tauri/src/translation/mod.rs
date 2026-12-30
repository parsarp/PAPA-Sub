mod milmmt;
use crate::{
    media,
    subtitles::{self, Cue},
};
use anyhow::{Context, Result, ensure};
pub use milmmt::Milmmt;
use regex::Regex;
use serde::Serialize;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::LazyLock,
    time::Instant,
};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, serde::Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum MilmmtMode {
    #[default]
    Auto,
    Configured,
    Cpu2,
    Cpu6,
    Cpu8,
    Cuda,
}

impl MilmmtMode {
    pub fn auto_threads() -> usize {
        // Leave a logical CPU for the desktop. Six was close to eight in the Q6_K benchmark.
        std::thread::available_parallelism().map_or(1, |n| n.get().saturating_sub(1).clamp(1, 6))
    }
    pub fn threads(self, configured: usize) -> usize {
        match self {
            Self::Auto => Self::auto_threads(),
            Self::Configured | Self::Cuda => configured,
            Self::Cpu2 => 2,
            Self::Cpu6 => 6,
            Self::Cpu8 => 8,
        }
    }
}

fn split_translation(
    engine: &mut dyn TranslationEngine,
    text: &str,
    check: &mut dyn FnMut() -> Result<()>,
) -> Result<String> {
    let split = text
        .match_indices(char::is_whitespace)
        .min_by_key(|(i, _)| {
            let clause = text[..*i].ends_with([',', ';', ':'])
                || ["and ", "but ", "because ", "which ", "when "]
                    .iter()
                    .any(|s| text[*i..].trim_start().starts_with(s));
            (i * 2).abs_diff(text.len()) + if clause { 0 } else { text.len() / 3 }
        })
        .map(|(i, _)| i)
        .context("Cannot fit an indivisible token")?;
    let (left, right) = text.split_at(split);
    Ok(format!(
        "{} {}",
        engine.translate(left.trim(), check)?,
        engine.translate(right.trim(), check)?
    ))
}

pub trait TranslationEngine {
    fn device(&self) -> Option<String> {
        None
    }
    fn translate(&mut self, text: &str, check: &mut dyn FnMut() -> Result<()>) -> Result<String>;
}

pub fn is_srt(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("srt"))
}
pub fn english(path: &Path) -> PathBuf {
    if is_srt(path) {
        return path.to_owned();
    }
    let plain = path.with_extension("srt");
    let en = path.with_extension("en.srt");
    if !plain.exists() && en.exists() {
        en
    } else {
        plain
    }
}
impl MilmmtMode {
    pub fn output(self, path: &Path) -> PathBuf {
        let mut out = path.to_path_buf();
        if is_srt(path)
            && path
                .file_stem()
                .and_then(|s| Path::new(s).extension())
                .is_some_and(|e| e.eq_ignore_ascii_case("en"))
        {
            out.set_extension("");
        }
        out.with_extension(match self {
            Self::Auto => "milmmt.auto.fa.srt",
            Self::Configured => "milmmt.fa.srt",
            Self::Cpu2 => "milmmt.cpu2.fa.srt",
            Self::Cpu6 => "milmmt.cpu6.fa.srt",
            Self::Cpu8 => "milmmt.cpu8.fa.srt",
            Self::Cuda => "milmmt.cuda.fa.srt",
        })
    }
}

#[derive(Serialize)]
pub struct Sentence {
    pub first: usize,
    pub last: usize,
    pub start: u64,
    pub end: u64,
    pub english: String,
    pub persian: String,
    pub millis: u128,
}

fn boundary(word: &str) -> bool {
    let w = word.trim_end_matches(['"', ')', ']', '\'', '”']);
    if matches!(
        w.to_ascii_lowercase().as_str(),
        "mr." | "ms." | "dr." | "mrs." | "i.e." | "e.g." | "vs."
    ) {
        return false;
    }
    w.ends_with(['.', '?', '!']) && !w.ends_with("...")
}

fn sentences(cues: &[Cue]) -> Result<Vec<Sentence>> {
    let mut result = Vec::new();
    let mut text = String::new();
    let mut first = 0;
    for (i, cue) in cues.iter().enumerate() {
        ensure!(
            cue.start < cue.end && (i == 0 || cue.start >= cues[i - 1].end),
            "Invalid or overlapping timing at cue {}",
            i + 1
        );
        let mut words = cue.text.split_whitespace().peekable();
        while let Some(word) = words.next() {
            if text.is_empty() {
                first = i
            } else {
                text.push(' ')
            }
            text.push_str(word);
            let pause = words.peek().is_none()
                && cues.get(i + 1).is_none_or(|n| {
                    let gap = n.start.saturating_sub(cue.end);
                    gap >= 3000 || (gap >= 1200 && n.text.starts_with(char::is_uppercase))
                });
            if boundary(word) || pause {
                result.push(Sentence {
                    first,
                    last: i,
                    start: cues[first].start,
                    end: cue.end,
                    english: std::mem::take(&mut text),
                    persian: String::new(),
                    millis: 0,
                })
            }
        }
    }
    Ok(result)
}

// Protect literal spans without teaching the model new token IDs.
static LITERAL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
    r"`[^`\n]+`|https?://[^\s]+[\w/#]|(?:npm|pip|git|cargo|docker|sudo)\s+[\w./-]+(?:\s+--?[\w=-]+)*|--[\w-]+|\b(?:[A-Z]{2,}s?|[a-zA-Z]+_[\w_]+|[a-z]+[A-Z]\w*|[A-Za-z]+(?:\.\w+)+|Python|JavaScript|TypeScript|Linux|GitHub|Rust|React|Java|Node|Docker|Kubernetes)\b|\d+(?:[.,:/-]\d+)*%?"
).unwrap()
});

fn protected(
    engine: &mut dyn TranslationEngine,
    text: &str,
    check: &mut dyn FnMut() -> Result<()>,
) -> Result<String> {
    let isolate = |value: &str| format!("\u{2066}{}\u{2069}", value.replace(' ', "\u{a0}"));
    let normalize = |s: String| {
        s.replace(['ي', 'ى'], "ی")
            .replace('ك', "ک")
            .replace('?', "؟")
            .replace(',', "،")
            .replace(';', "؛")
    };
    let mut output = normalize(engine.translate(text, check)?);
    for span in LITERAL.find_iter(text) {
        let token = span.as_str();
        if (token.contains(['_', '`', '/'])
            || token.starts_with("--")
            || token.starts_with(|c: char| c.is_ascii_digit()))
            && !output.contains(token)
        {
            output.push(' ');
            output.push_str(&isolate(token));
        }
    }
    if output.starts_with(['!', '؟', '.']) && output.chars().nth(1) == Some(' ') {
        let punctuation = output.remove(0);
        if !output.ends_with(['!', '؟', '.']) {
            output.push(punctuation)
        }
    }
    ensure!(!output.trim().is_empty(), "Empty translation");
    Ok(output
        .split(' ')
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" "))
}

fn layout(cue: &Cue, text: &str, width: usize, out: &mut Vec<Cue>) -> Result<()> {
    let mut chunks = Vec::new();
    let mut line = String::new();
    for word in text.split(' ') {
        let candidate = if line.is_empty() {
            word.to_owned()
        } else {
            format!("{line} {word}")
        };
        if subtitles::wrap(&candidate, width).is_some() {
            line = candidate
        } else {
            chunks.push(subtitles::wrap(&line, width).unwrap());
            line = word.to_owned()
        }
    }
    chunks.push(subtitles::wrap(&line, width).unwrap());
    let duration = cue.end - cue.start;
    let count = chunks.len() as u64;
    ensure!(duration >= count, "Cue too short to display translation");
    for (i, chunk) in chunks.into_iter().enumerate() {
        let start = cue.start + duration * i as u64 / count;
        let end = cue.start + duration * (i as u64 + 1) / count;
        let text = chunk
            .lines()
            .map(|l| format!("\u{200f}{l}"))
            .collect::<Vec<_>>()
            .join("\n");
        out.push(Cue {
            start,
            end,
            text: text.replace('\u{a0}', " "),
        });
    }
    Ok(())
}

pub fn translate(
    cues: &[Cue],
    engine: &mut dyn TranslationEngine,
    width: usize,
    mut tick: impl FnMut(f64) -> Result<()>,
) -> Result<(Vec<Cue>, Vec<Sentence>)> {
    let mut groups = sentences(cues)?;
    let mut blocks = vec![String::new(); cues.len()];
    let total = groups.len() as f64;
    for (i, group) in groups.iter_mut().enumerate() {
        let fraction = i as f64 / total;
        tick(fraction)?;
        let now = Instant::now();
        group.persian = protected(engine, &group.english, &mut || tick(fraction))
            .with_context(|| format!("Translation at cue {}", group.first + 1))?;
        group.millis = now.elapsed().as_millis();
        let words: Vec<_> = group.persian.split(' ').collect();
        let span = &cues[group.first..=group.last];
        let duration: u64 = span.iter().map(|c| c.end - c.start).sum();
        let mut elapsed = 0;
        let mut offset = 0;
        for (j, cue) in span.iter().enumerate() {
            elapsed += cue.end - cue.start;
            let desired = (elapsed * words.len() as u64 + duration / 2) / duration;
            let remaining = span.len() - j - 1;
            let min = (offset + 1).min(words.len());
            let max = words.len().saturating_sub(remaining).max(min);
            let end = (desired as usize).clamp(min, max);
            if end > offset {
                let block = &mut blocks[group.first + j];
                if !block.is_empty() {
                    block.push(' ')
                }
                block.push_str(&words[offset..end].join(" "));
            }
            offset = end;
        }
    }
    let mut out: Vec<Cue> = Vec::new();
    for (cue, text) in cues.iter().zip(blocks) {
        if text.is_empty() {
            out.last_mut().context("Missing translation")?.end = cue.end;
        } else {
            layout(cue, &text, width, &mut out)?
        }
    }
    tick(1.)?;
    Ok((out, groups))
}

pub fn file(
    path: &Path,
    dest: &Path,
    engine: &mut dyn TranslationEngine,
    width: usize,
    tick: impl FnMut(f64) -> Result<()>,
) -> Result<()> {
    let src = english(path);
    ensure!(!dest.try_exists()?, "{} already exists", dest.display());
    let cues = subtitles::parse(&fs::read_to_string(src)?).context("Invalid English SRT")?;
    let (out, _) = translate(&cues, engine, width, tick)?;
    media::export(&out, dest, "srt")
}
