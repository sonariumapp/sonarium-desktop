
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use lofty::prelude::{Accessor, ItemKey, TaggedFileExt};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LyricLine {
    // ms timestamp if synced
    pub time_ms: Option<u64>,
    pub text: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LyricsKind {
    Synced,
    Plain,
    Instrumental,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LyricsDocument {
    pub key: String,
    pub title: String,
    pub artist: String,
    pub source: String,
    pub kind: LyricsKind,
    pub lines: Vec<LyricLine>,
}

pub fn track_key(artist: &str, title: &str) -> String {
    let clean = |s: &str| -> String {
        s.trim()
            .to_ascii_lowercase()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };
    format!("{}::{}", clean(artist), clean(title))
}

fn cache_filename(key: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for b in key.as_bytes() {
        hash ^= *b as u64;
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}.json")
}

fn strip_inline_word_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '<' {
            let mut buf = String::new();
            let mut closed = false;
            for next in chars.by_ref() {
                if next == '>' {
                    closed = true;
                    break;
                }
                buf.push(next);
            }
            if closed && parse_timestamp_inner(&buf).is_some() {
                continue;
            }
            out.push('<');
            out.push_str(&buf);
            if closed {
                out.push('>');
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn parse_timestamp_inner(inner: &str) -> Option<u64> {
    let inner = inner.trim();
    let (min_str, rest) = inner.split_once(':')?;
    if min_str.is_empty() || !min_str.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let minutes: u64 = min_str.parse().ok()?;
    let (sec_str, frac_str) = if let Some((s, f)) = rest.split_once('.') {
        (s, Some(f))
    } else if let Some((s, f)) = rest.split_once(':') {
        (s, Some(f))
    } else {
        (rest, None)
    };
    if sec_str.is_empty() || !sec_str.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let seconds: u64 = sec_str.parse().ok()?;
    let millis: u64 = match frac_str {
        None => 0,
        Some(f) if f.is_empty() || !f.chars().all(|c| c.is_ascii_digit()) => return None,
        Some(f) => match f.len() {
            1 => f.parse::<u64>().ok()? * 100,
            2 => f.parse::<u64>().ok()? * 10,
            3 => f.parse::<u64>().ok()?,
            _ => f[..3].parse::<u64>().ok()?,
        },
    };
    Some(minutes * 60_000 + seconds * 1_000 + millis)
}

pub fn parse_lrc(raw: &str) -> (LyricsKind, Vec<LyricLine>) {
    let mut header_offset_ms: i64 = 0;
    let mut synced: Vec<(u64, String)> = Vec::new();
    let mut plain: Vec<LyricLine> = Vec::new();

    for raw_line in raw.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        let mut rest = line;
        let mut timestamps: Vec<u64> = Vec::new();

        while rest.starts_with('[') {
            let Some(close) = rest.find(']') else {
                break;
            };
            let tag = &rest[1..close];
            if let Some(ts) = parse_timestamp_inner(tag) {
                timestamps.push(ts);
                rest = &rest[close + 1..];
            } else if let Some(val) = tag.strip_prefix("offset:").or_else(|| tag.strip_prefix("OFFSET:")) {
                if let Ok(ms) = val.trim().parse::<i64>() {
                    header_offset_ms = ms;
                }
                rest = &rest[close + 1..];
            } else {
                // skip lrc meta tags like ar/ti/al
                let is_meta = tag
                    .split_once(':')
                    .is_some_and(|(k, _)| !k.is_empty() && k.chars().all(|c| c.is_ascii_alphabetic()));
                if is_meta {
                    rest = &rest[close + 1..];
                } else {
                    break;
                }
            }
        }

        let cleaned = strip_inline_word_tags(rest).trim().to_string();
        if !timestamps.is_empty() {
            for ts in timestamps {
                let adjusted = (ts as i64 - header_offset_ms).max(0) as u64;
                synced.push((adjusted, cleaned.clone()));
            }
        } else if !cleaned.is_empty() {
            plain.push(LyricLine {
                time_ms: None,
                text: cleaned,
            });
        }
    }

    if !synced.is_empty() {
        synced.sort_by_key(|(ts, _)| *ts);
        let lines = synced
            .into_iter()
            .map(|(ts, text)| LyricLine {
                time_ms: Some(ts),
                text,
            })
            .collect();
        (LyricsKind::Synced, lines)
    } else {
        (LyricsKind::Plain, plain)
    }
}

pub fn active_line_index(lines: &[LyricLine], position_ms: u64, offset_ms: i64) -> Option<usize> {
    let effective = (position_ms as i64 + offset_ms).max(0) as u64;
    let mut active: Option<usize> = None;
    for (idx, line) in lines.iter().enumerate() {
        if let Some(ts) = line.time_ms {
            if ts <= effective {
                active = Some(idx);
            } else {
                break;
            }
        }
    }
    active
}

pub fn load_local_lyrics(track_path: &Path, artist: &str, title: &str) -> Option<LyricsDocument> {
    let key = track_key(artist, title);

    // try sidecar lrc firs
    let lrc_path = track_path.with_extension("lrc");
    if lrc_path.is_file() {
        if let Ok(raw) = fs::read_to_string(&lrc_path) {
            let (kind, lines) = parse_lrc(&raw);
            if !lines.is_empty() {
                return Some(LyricsDocument {
                    key,
                    title: title.to_string(),
                    artist: artist.to_string(),
                    source: format!("Local sidecar ({})", lrc_path.file_name().unwrap_or_default().to_string_lossy()),
                    kind,
                    lines,
                });
            }
        }
    }

    // fallback to embeded tag
    if let Ok(tagged) = lofty::read_from_path(track_path) {
        let tag = tagged.primary_tag().or_else(|| tagged.first_tag());
        if let Some(tag) = tag {
            if let Some(raw) = tag.get_string(ItemKey::Lyrics) {
                let (kind, lines) = parse_lrc(raw);
                if !lines.is_empty() {
                    let resolved_title = tag
                        .title()
                        .map(|t| t.into_owned())
                        .unwrap_or_else(|| title.to_string());
                    let resolved_artist = tag
                        .artist()
                        .map(|a| a.into_owned())
                        .unwrap_or_else(|| artist.to_string());
                    return Some(LyricsDocument {
                        key,
                        title: resolved_title,
                        artist: resolved_artist,
                        source: "Embedded audio tag".to_string(),
                        kind,
                        lines,
                    });
                }
            }
        }
    }

    None
}

fn cache_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("lyrics-cache")
}

pub fn load_cached_lyrics(data_dir: &Path, key: &str) -> Option<LyricsDocument> {
    let path = cache_dir(data_dir).join(cache_filename(key));
    let raw = fs::read_to_string(path).ok()?;
    serde_json::from_str(&raw).ok()
}

pub fn save_cached_lyrics(data_dir: &Path, doc: &LyricsDocument) {
    let dir = cache_dir(data_dir);
    if fs::create_dir_all(&dir).is_err() {
        return;
    }
    let path = dir.join(cache_filename(&doc.key));
    if let Ok(json) = serde_json::to_string_pretty(doc) {
        let _ = fs::write(path, json);
    }
}

pub fn load_offsets(data_dir: &Path) -> BTreeMap<String, i64> {
    let path = data_dir.join("lyrics-offsets.json");
    fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

pub fn save_offsets(data_dir: &Path, offsets: &BTreeMap<String, i64>) {
    if fs::create_dir_all(data_dir).is_err() {
        return;
    }
    let path = data_dir.join("lyrics-offsets.json");
    if let Ok(json) = serde_json::to_string_pretty(offsets) {
        let _ = fs::write(path, json);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_lrc_handles_multi_timestamps_and_word_tags() {
        let raw = "\
[ar:Daft Punk]
[ti:Around The World]
[00:10.50][00:20.00]Around the <00:10.80>world
[00:15.250]Around the world
";
        let (kind, lines) = parse_lrc(raw);
        assert_eq!(kind, LyricsKind::Synced);
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0].time_ms, Some(10_500));
        assert_eq!(lines[0].text, "Around the world");
        assert_eq!(lines[1].time_ms, Some(15_250));
        assert_eq!(lines[2].time_ms, Some(20_000));
    }

    #[test]
    fn parse_lrc_falls_back_to_plain() {
        let raw = "Line one\n\nLine two\n";
        let (kind, lines) = parse_lrc(raw);
        assert_eq!(kind, LyricsKind::Plain);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].time_ms, None);
        assert_eq!(lines[0].text, "Line one");
    }

    #[test]
    fn active_line_index_respects_offset() {
        let lines = vec![
            LyricLine { time_ms: Some(1_000), text: "A".into() },
            LyricLine { time_ms: Some(5_000), text: "B".into() },
            LyricLine { time_ms: Some(9_000), text: "C".into() },
        ];
        assert_eq!(active_line_index(&lines, 500, 0), None);
        assert_eq!(active_line_index(&lines, 1_000, 0), Some(0));
        assert_eq!(active_line_index(&lines, 4_900, 200), Some(1));
        assert_eq!(active_line_index(&lines, 5_100, -200), Some(0));
        assert_eq!(active_line_index(&lines, 12_000, 0), Some(2));
    }
}
