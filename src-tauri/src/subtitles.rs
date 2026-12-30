use crate::Settings;
use std::fmt::Write;
use tinyasr::Word;

#[derive(Debug)]
pub struct Cue {
    pub start: u64,
    pub end: u64,
    pub text: String,
}

fn ms(s: f32) -> u64 {
    (s * 1000.).round() as u64
}

pub(crate) fn wrap(text: &str, width: usize) -> Option<String> {
    let n = text.chars().count();
    if n <= width || !text.contains(' ') {
        return Some(text.into());
    }
    let (i, _) = text
        .match_indices(' ')
        .filter(|(i, _)| {
            text[..*i].chars().count() <= width && text[i + 1..].chars().count() <= width
        })
        .min_by_key(|(i, _)| (text[..*i].chars().count() * 2).abs_diff(n))?;
    Some(format!("{}\n{}", &text[..i], &text[i + 1..]))
}

pub fn segment(words: &[Word], s: &Settings, limit: u64) -> Vec<Cue> {
    let mut out = vec![];
    let mut i = 0;
    while i < words.len() {
        let start = ms(words[i].start);
        if start >= limit {
            break;
        }
        let mut text = String::new();
        let mut lines = String::new();
        let mut end = start;
        while let Some(w) = words.get(i) {
            if w.text.trim().is_empty() {
                i += 1;
                continue;
            }
            let core = w.text.trim_matches(|c: char| c.is_ascii_punctuation());
            let token = match s.dictionary.get(&core.to_lowercase()) {
                Some(fix) if !core.is_empty() => w.text.replacen(core, fix, 1),
                _ => w.text.clone(),
            };
            let candidate = if text.is_empty() || w.join {
                format!("{text}{token}")
            } else {
                format!("{text} {token}")
            };
            let Some(next) =
                wrap(&candidate, s.width).or_else(|| text.is_empty().then(|| candidate.clone()))
            else {
                break;
            };
            if !text.is_empty()
                && (ms(w.start) > end + 700
                    || ms(w.end) > start + s.seconds * 1000
                    || candidate.chars().count() as u64 > s.cps * s.seconds)
            {
                break;
            }
            text = candidate;
            lines = next;
            end = ms(w.end);
            i += 1;
            if text.ends_with(['.', '?', '!']) {
                break;
            }
        }
        if text.is_empty() {
            continue;
        }
        let ceiling = words.get(i).map_or(limit, |w| ms(w.start).min(limit));
        let reading = (text.chars().count() as u64 * 1000).div_ceil(s.cps);
        let ideal = end
            .max(start + reading.max(900))
            .min(start + s.seconds * 1000)
            .min(ceiling);
        if ideal > start {
            out.push(Cue {
                start,
                end: ideal,
                text: lines,
            })
        } else if let Some(last) = out.last_mut() {
            last.text.push(' ');
            last.text.push_str(&text)
        }
    }
    out
}

fn stamp(t: u64, sep: char) -> String {
    format!(
        "{:02}:{:02}:{:02}{sep}{:03}",
        t / 3600000,
        t / 60000 % 60,
        t / 1000 % 60,
        t % 1000
    )
}
pub fn render(cues: &[Cue], ext: &str) -> String {
    let mut out = String::new();
    if ext == "vtt" {
        out.push_str("WEBVTT\n\n")
    }
    let sep = if ext == "vtt" { '.' } else { ',' };
    for (i, c) in cues.iter().enumerate() {
        if ext == "txt" {
            writeln!(out, "{}", c.text.replace('\n', " ")).unwrap();
            continue;
        }
        if ext == "srt" {
            writeln!(out, "{}", i + 1).unwrap()
        }
        writeln!(
            out,
            "{} --> {}\n{}\n",
            stamp(c.start, sep),
            stamp(c.end, sep),
            c.text
        )
        .unwrap();
    }
    out
}

fn parse_stamp(t: &str) -> Option<u64> {
    let mut parts = t.split([':', ',']);
    let [h, m, s, f] = [parts.next()?, parts.next()?, parts.next()?, parts.next()?];
    if parts.next().is_some() || m.len() != 2 || s.len() != 2 || f.len() != 3 {
        return None;
    }
    let [h, m, s, f] = [
        h.parse::<u32>().ok()?,
        m.parse().ok()?,
        s.parse().ok()?,
        f.parse().ok()?,
    ];
    (m < 60 && s < 60 && f < 1000).then_some(h as u64 * 3600000 + (m * 60000 + s * 1000 + f) as u64)
}
pub fn parse(data: &str) -> Option<Vec<Cue>> {
    let mut cues = vec![];
    for block in data
        .trim_start_matches('\u{feff}')
        .replace("\r\n", "\n")
        .trim()
        .split("\n\n")
        .filter(|s| !s.trim().is_empty())
    {
        let mut lines = block.trim().lines();
        lines.next()?.parse::<usize>().ok()?;
        let (a, b) = lines.next()?.split_once("-->")?;
        let (start, end) = (parse_stamp(a.trim())?, parse_stamp(b.trim())?);
        let text = lines.collect::<Vec<_>>().join("\n");
        if start >= end || text.trim().is_empty() {
            return None;
        }
        cues.push(Cue { start, end, text })
    }
    (!cues.is_empty()).then_some(cues)
}
