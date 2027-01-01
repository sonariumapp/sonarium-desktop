
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use lofty::prelude::{Accessor, AudioFile, ItemKey, TaggedFileExt};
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrackIdentity {
    pub provider: String,
    pub id: String,
    pub artist: String,
    pub title: String,
    pub duration_ms: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LyricsTarget {
    pub artist: String,
    pub title: String,
    pub full_title: String,
    pub artist_hint: String,
    pub duration_sec: f64,
}

const DECORATION_BRACKET_EXACT: &[&str] = &[
    "video", "hq", "hd", "audio", "lyric", "lyrics", "lirik", "mv", "m/v",
];

const DECORATION_BRACKET_PREFIX: &[&str] = &[
    "with",
    "official",
    "remastered",
    "remaster",
    "deluxe",
    "live",
    "bonus",
    "radio edit",
    "album version",
    "single version",
    "version",
    "lyric video",
    "music video",
    "visualizer",
    "visualiser",
    "karaoke",
    "remix",
];

const PIPE_DECORATION_KEYWORDS: &[&str] = &[
    "official",
    "lyrics",
    "lyric",
    "audio",
    "video",
    "visualizer",
    "visualiser",
    "mv",
    "m/v",
    "music video",
    "hq",
    "hd",
    "lirik",
    "karaoke",
    "topic",
];

fn ascii_starts_with_keyword(value: &str, keyword: &str) -> bool {
    let Some(prefix) = value.get(..keyword.len()) else {
        return false;
    };
    if !prefix.eq_ignore_ascii_case(keyword) {
        return false;
    }
    match value[keyword.len()..].chars().next() {
        None => true,
        Some(c) => !c.is_alphanumeric() && c != '_',
    }
}

fn strip_year_prefix(value: &str) -> Option<&str> {
    let bytes = value.as_bytes();
    if bytes.len() < 4
        || !bytes[..4].iter().all(u8::is_ascii_digit)
        || !(value.starts_with("19") || value.starts_with("20"))
    {
        return None;
    }
    let rest = &value[4..];
    let mut chars = rest.chars();
    let first = chars.next()?;
    if !first.is_whitespace() {
        return None;
    }
    Some(rest.trim_start())
}

fn is_decoration_bracket(inner: &str) -> bool {
    let mut value = inner.trim();
    if let Some(rest) = strip_year_prefix(value) {
        value = rest;
    }
    let lower = value.to_ascii_lowercase();
    if DECORATION_BRACKET_EXACT.contains(&lower.as_str()) {
        return true;
    }
    let feature = lower.starts_with("feat")
        || lower.starts_with("ft");
    if feature {
        return true;
    }
    DECORATION_BRACKET_PREFIX
        .iter()
        .any(|keyword| ascii_starts_with_keyword(value, keyword))
}

fn strip_decoration_brackets(value: &str) -> String {
    let chars: Vec<char> = value.chars().collect();
    let mut out = String::with_capacity(value.len());
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '(' || c == '[' {
            let close_char = if c == '(' { ')' } else { ']' };
            let mut j = i + 1;
            let mut nested = false;
            while j < chars.len() && chars[j] != close_char {
                if matches!(chars[j], '(' | ')' | '[' | ']') {
                    nested = true;
                    break;
                }
                j += 1;
            }
            if !nested && j < chars.len() && chars[j] == close_char {
                let inner: String = chars[i + 1..j].iter().collect();
                if is_decoration_bracket(&inner) {
                    i = j + 1;
                    continue;
                }
                for &ch in &chars[i..=j] {
                    out.push(ch);
                }
                i = j + 1;
                continue;
            }
        }
        out.push(c);
        i += 1;
    }
    out
}

fn strip_pipe_decoration(value: &str) -> String {
    for (idx, ch) in value.char_indices() {
        if ch != '|' {
            continue;
        }
        let suffix = value[idx + 1..].trim_start();
        if PIPE_DECORATION_KEYWORDS
            .iter()
            .any(|keyword| ascii_starts_with_keyword(suffix, keyword))
        {
            return value[..idx].trim_end().to_string();
        }
    }
    value.to_string()
}

fn strip_feature_suffix(value: &str) -> String {
    let chars: Vec<char> = value.chars().collect();
    let lower: Vec<char> = chars.iter().map(|c| c.to_ascii_lowercase()).collect();
    let mut i = 0;
    while i < chars.len() {
        let boundary = i == 0 || chars[i - 1].is_whitespace();
        if !boundary {
            i += 1;
            continue;
        }
        for token in ["feat", "ft"] {
            let token_chars: Vec<char> = token.chars().collect();
            if i + token_chars.len() <= lower.len()
                && (0..token_chars.len()).all(|k| lower[i + k] == token_chars[k])
            {
                let after = i + token_chars.len();
                let after_dot = if after < lower.len() && lower[after] == '.' {
                    after + 1
                } else {
                    after
                };
                if after_dot < chars.len() && chars[after_dot].is_whitespace() {
                    return value[..chars[..i].iter().map(|c| c.len_utf8()).sum::<usize>()]
                        .trim_end()
                        .to_string();
                }
            }
        }
        i += 1;
    }
    value.to_string()
}

fn word_is(token: &str, word: &str) -> bool {
    token.eq_ignore_ascii_case(word)
}

fn is_edition_suffix(suffix: &str) -> bool {
    let value = suffix.trim();
    if value.is_empty() {
        return false;
    }
    let tokens: Vec<&str> = value.split_whitespace().collect();
    if tokens.is_empty() {
        return false;
    }

    // single / single version
    if word_is(tokens[0], "single") {
        return tokens.len() == 1
            || (tokens.len() == 2 && word_is(tokens[1], "version"));
    }
    // radio edit
    if word_is(tokens[0], "radio") {
        return tokens.len() == 2 && word_is(tokens[1], "edit");
    }
    // live / live at|in|from ...
    if word_is(tokens[0], "live") {
        if tokens.len() == 1 {
            return true;
        }
        let place = tokens[1].to_ascii_lowercase();
        return ["at", "in", "from"].iter().any(|word| {
            place.strip_prefix(word).is_some_and(|rest| {
                rest.is_empty()
                    || rest
                        .chars()
                        .next()
                        .is_some_and(|c| !c.is_alphanumeric() && c != '_')
            })
        });
    }

    // optional year + remaster(ed) + optional year + optional version
    let remaster_value = strip_year_prefix(value).unwrap_or(value);
    let rest: Vec<&str> = remaster_value.split_whitespace().collect();
    if rest.is_empty() {
        return false;
    }
    if word_is(rest[0], "remaster") || word_is(rest[0], "remastered") {
        let tail = &rest[1..];
        if tail.is_empty() {
            return true;
        }
        if tail.len() == 1 && tail[0].len() == 4 && tail[0].chars().all(|c| c.is_ascii_digit()) {
            return true;
        }
        if tail.len() == 1 && word_is(tail[0], "version") {
            return true;
        }
        if tail.len() == 2
            && tail[0].len() == 4
            && tail[0].chars().all(|c| c.is_ascii_digit())
            && word_is(tail[1], "version")
        {
            return true;
        }
    }
    false
}

fn strip_edition_dash_suffix(value: &str) -> String {
    for (idx, ch) in value.char_indices() {
        if matches!(ch, '-' | '–' | '—') {
            let suffix = &value[idx + ch.len_utf8()..];
            if is_edition_suffix(suffix) {
                return value[..idx].trim_end().to_string();
            }
        }
    }
    value.to_string()
}

fn collapse_whitespace(value: &str) -> String {
    value.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn clean_metadata_for_lookup(value: &str) -> String {
    let stripped = strip_pipe_decoration(value.trim());
    let stripped = strip_feature_suffix(&stripped);
    let stripped = strip_edition_dash_suffix(&stripped);
    let stripped = strip_decoration_brackets(&stripped);
    collapse_whitespace(&stripped)
}

pub fn clean_artist_for_lookup(value: &str) -> String {
    let cleaned = clean_metadata_for_lookup(value);
    let mut value = cleaned.as_str();
    let lower = value.to_ascii_lowercase();
    if lower.ends_with("- topic") {
        value = value[..value.len() - "- topic".len()].trim_end();
    } else if lower.ends_with("-topic") {
        value = value[..value.len() - "-topic".len()].trim_end();
    }
    let lower = value.to_ascii_lowercase();
    if lower.ends_with("vevo") {
        value = value[..value.len() - "vevo".len()].trim_end();
    }
    value.trim().to_string()
}

pub fn clean_title_for_ovh(value: &str) -> String {
    clean_metadata_for_lookup(value)
}

fn fold_accent(c: char) -> char {
    match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' | 'ǎ' => 'a',
        'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => 'c',
        'ď' | 'đ' | 'ð' => 'd',
        'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => 'e',
        'ĝ' | 'ğ' | 'ġ' | 'ģ' => 'g',
        'ĥ' | 'ħ' => 'h',
        'ì' | 'í' | 'î' | 'ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' => 'i',
        'ĵ' => 'j',
        'ķ' => 'k',
        'ĺ' | 'ļ' | 'ľ' | 'ŀ' | 'ł' => 'l',
        'ñ' | 'ń' | 'ņ' | 'ň' => 'n',
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ŏ' | 'ő' => 'o',
        'ŕ' | 'ŗ' | 'ř' => 'r',
        'ś' | 'ŝ' | 'ş' | 'š' => 's',
        'ţ' | 'ť' | 'ŧ' => 't',
        'ù' | 'ú' | 'û' | 'ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => 'u',
        'ŵ' => 'w',
        'ý' | 'ÿ' | 'ŷ' => 'y',
        'ź' | 'ż' | 'ž' => 'z',
        other => other,
    }
}

pub fn normalize_for_match(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for c in value.chars().flat_map(char::to_lowercase) {
        if ('\u{0300}'..='\u{036F}').contains(&c) {
            continue;
        }
        let folded = fold_accent(c);
        if folded.is_alphanumeric() {
            out.push(folded);
        } else {
            out.push(' ');
        }
    }
    collapse_whitespace(&out)
}

fn normalize_title_for_match(value: &str) -> String {
    let cleaned = clean_metadata_for_lookup(value);
    if cleaned.is_empty() {
        normalize_for_match(value)
    } else {
        normalize_for_match(&cleaned)
    }
}

pub fn title_matches(found: &str, target_title: &str, target_full_title: &str) -> bool {
    let found_norm = normalize_title_for_match(found);
    if found_norm.is_empty() {
        return false;
    }
    [target_title, target_full_title].iter().any(|wanted| {
        let wanted_norm = normalize_title_for_match(wanted);
        !wanted_norm.is_empty() && found_norm == wanted_norm
    })
}

const ARTIST_FILLER_WORDS: &[&str] = &[
    "a", "an", "the", "and", "of", "in", "on", "to", "for", "at", "by", "with", "from",
    "feat", "ft",
];

fn significant_artist_tokens(value: &str) -> Vec<String> {
    normalize_for_match(&clean_artist_for_lookup(value))
        .split_whitespace()
        .filter(|word| word.chars().count() > 1 && !ARTIST_FILLER_WORDS.contains(word))
        .map(str::to_string)
        .collect()
}

pub fn artist_matches(found: &str, target_artist_hint: &str) -> bool {
    let hint: std::collections::HashSet<String> =
        significant_artist_tokens(target_artist_hint).into_iter().collect();
    if hint.is_empty() {
        return false;
    }
    found
        .split(['&', ',', ';', '/'])
        .any(|piece| {
            let found_tokens = significant_artist_tokens(piece);
            !found_tokens.is_empty() && found_tokens.iter().all(|word| hint.contains(word))
        })
}

pub fn build_lyrics_target(artist: &str, title: &str, duration_ms: u64) -> LyricsTarget {
    let channel = clean_artist_for_lookup(artist);
    let full_title = {
        let cleaned = clean_metadata_for_lookup(title);
        if cleaned.is_empty() {
            title.trim().to_string()
        } else {
            cleaned
        }
    };

    let mut resolved_artist = channel.clone();
    let mut resolved_title = full_title.clone();
    for (idx, ch) in full_title.char_indices() {
        if !matches!(ch, '-' | '–' | '—') {
            continue;
        }
        let left = full_title[..idx].trim();
        let right = full_title[idx + ch.len_utf8()..].trim();
        if !left.is_empty()
            && !right.is_empty()
            && full_title[..idx]
                .chars()
                .last()
                .is_some_and(char::is_whitespace)
            && full_title[idx + ch.len_utf8()..]
                .chars()
                .next()
                .is_some_and(char::is_whitespace)
        {
            let left_norm = normalize_for_match(&clean_artist_for_lookup(left));
            let right_norm = normalize_for_match(&clean_artist_for_lookup(right));
            let channel_norm = normalize_for_match(&channel);
            if !channel_norm.is_empty() && right_norm == channel_norm && left_norm != channel_norm {
                resolved_artist = channel.clone();
                resolved_title = left.to_string();
            } else {
                resolved_artist = left.to_string();
                resolved_title = right.to_string();
            }
            break;
        }
    }

    let artist_hint = format!("{} {}", channel, resolved_artist).trim().to_string();
    LyricsTarget {
        artist: resolved_artist,
        title: resolved_title,
        full_title,
        artist_hint,
        duration_sec: if duration_ms > 0 {
            duration_ms as f64 / 1000.0
        } else {
            0.0
        },
    }
}

pub fn matches_target(target: &LyricsTarget, found_title: &str, found_artist: &str) -> bool {
    title_matches(found_title, &target.title, &target.full_title)
        && artist_matches(found_artist, &target.artist_hint)
}

pub struct MatchCandidate<T> {
    pub title: String,
    pub artist: String,
    pub duration_sec: f64,
    pub has_synced: bool,
    pub value: T,
}

pub fn rank_matches<'a, T>(
    items: &'a [MatchCandidate<T>],
    target: &LyricsTarget,
) -> Vec<(&'a MatchCandidate<T>, bool)> {
    let mut ranked: Vec<(&MatchCandidate<T>, f64, bool)> = items
        .iter()
        .filter_map(|item| {
            if !matches_target(target, &item.title, &item.artist) {
                return None;
            }
            let gap = if target.duration_sec > 0.0 && item.duration_sec > 0.0 {
                Some((item.duration_sec - target.duration_sec).abs())
            } else {
                None
            };
            let sync_fits = item.has_synced && gap.is_none_or(|g| g <= 15.0);
            let rank = if sync_fits { 0.0 } else { 100.0 } + gap.unwrap_or(10.0);
            Some((item, rank, sync_fits))
        })
        .collect();
    ranked.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
    ranked
        .into_iter()
        .map(|(item, _, sync_fits)| (item, sync_fits))
        .collect()
}

pub fn pick_best_match<'a, T>(
    items: &'a [MatchCandidate<T>],
    target: &LyricsTarget,
) -> Option<(&'a MatchCandidate<T>, bool)> {
    rank_matches(items, target).into_iter().next()
}

pub fn track_key(identity: &TrackIdentity) -> String {
    let provider = identity.provider.trim().to_ascii_lowercase();
    let raw_id = identity.id.trim();
    let id_key = if raw_id.is_empty() {
        format!("{provider}:duration:{}", identity.duration_ms)
    } else {
        format!("{provider}:{raw_id}")
    };
    let target = build_lyrics_target(&identity.artist, &identity.title, identity.duration_ms);
    format!(
        "{id_key}::{}::{}",
        target.artist.to_lowercase(),
        target.title.to_lowercase()
    )
}

#[derive(Clone, Debug, Default)]
pub struct LyricsState {
    active_key: Option<String>,
    document: Option<LyricsDocument>,
    loading_key: Option<String>,
    error: Option<(String, String)>,
    request_seq: u64,
}

impl LyricsState {
    pub fn set_active_track(&mut self, key: Option<String>) -> bool {
        if self.active_key == key {
            return false;
        }
        self.active_key = key;
        self.request_seq = self.request_seq.wrapping_add(1);
        self.document = None;
        self.loading_key = None;
        self.error = None;
        true
    }

    pub fn clear(&mut self) {
        self.request_seq = self.request_seq.wrapping_add(1);
        self.document = None;
        self.loading_key = None;
        self.error = None;
    }

    pub fn document_for(&self, key: &str) -> Option<&LyricsDocument> {
        self.document
            .as_ref()
            .filter(|doc| doc.key == key && self.active_key.as_deref() == Some(key))
    }

    pub fn loading_for(&self, key: &str) -> bool {
        self.loading_key.as_deref() == Some(key)
    }

    pub fn error_for(&self, key: &str) -> Option<&str> {
        self.error
            .as_ref()
            .filter(|(err_key, _)| err_key == key)
            .map(|(_, message)| message.as_str())
    }

    pub fn begin_request(&mut self, key: &str, force: bool) -> Option<u64> {
        if self.active_key.as_deref() != Some(key) {
            return None;
        }
        if !force
            && (self.document.as_ref().is_some_and(|d| d.key == key)
                || self.loading_key.as_deref() == Some(key))
        {
            return None;
        }
        self.request_seq = self.request_seq.wrapping_add(1);
        self.document = None;
        self.error = None;
        self.loading_key = Some(key.to_string());
        Some(self.request_seq)
    }

    pub fn apply_response(
        &mut self,
        key: &str,
        request_id: u64,
        mut document: Option<LyricsDocument>,
        error: Option<String>,
    ) -> bool {
        if self.active_key.as_deref() != Some(key) {
            return false;
        }
        if request_id != 0 && request_id != self.request_seq {
            return false;
        }
        if self.loading_key.as_deref() == Some(key) {
            self.loading_key = None;
        }
        if let Some(doc) = document.as_mut() {
            doc.key = key.to_string();
        }
        self.document = document;
        self.error = error.map(|message| (key.to_string(), message));
        true
    }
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
    let raw = raw.strip_prefix('\u{feff}').unwrap_or(raw);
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
            } else if let Some(val) = tag
                .strip_prefix("offset:")
                .or_else(|| tag.strip_prefix("OFFSET:"))
            {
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
                synced.push((ts, cleaned.clone()));
            }
        } else if !cleaned.is_empty() {
            plain.push(LyricLine {
                time_ms: None,
                text: cleaned,
            });
        }
    }

    if !synced.is_empty() {
        for (ts, _) in synced.iter_mut() {
            *ts = (*ts as i64 - header_offset_ms).max(0) as u64;
        }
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

pub fn parse_plain_lyrics(raw: &str) -> Vec<LyricLine> {
    let (_, lines) = parse_lrc(raw);
    lines
        .into_iter()
        .filter_map(|line| {
            let text = line.text.trim().to_string();
            (!text.is_empty()).then_some(LyricLine {
                time_ms: None,
                text,
            })
        })
        .collect()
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

fn find_sidecar_lrc(track_path: &Path) -> Option<PathBuf> {
    let exact = track_path.with_extension("lrc");
    if exact.is_file() {
        return Some(exact);
    }
    let parent = track_path.parent()?;
    let stem = track_path.file_stem()?.to_string_lossy().to_string();
    fs::read_dir(parent).ok()?.flatten().find_map(|entry| {
        let path = entry.path();
        if !path.is_file() {
            return None;
        }
        let is_lrc = path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("lrc"));
        let same_stem = path
            .file_stem()
            .is_some_and(|candidate| candidate.to_string_lossy() == stem.as_str());
        (is_lrc && same_stem).then_some(path)
    })
}

fn pick_embedded_lyrics(candidates: &[String]) -> Option<(LyricsKind, Vec<LyricLine>)> {
    let mut plain: Option<Vec<LyricLine>> = None;
    for raw in candidates {
        if raw.trim().is_empty() {
            continue;
        }
        let (kind, lines) = parse_lrc(raw);
        if lines.is_empty() {
            continue;
        }
        if kind == LyricsKind::Synced {
            return Some((kind, lines));
        }
        if plain.is_none() {
            plain = Some(lines);
        }
    }
    plain.map(|lines| (LyricsKind::Plain, lines))
}

fn vorbis_comment_lyrics(track_path: &Path) -> Vec<String> {
    let is_flac = track_path
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("flac"));
    if !is_flac {
        return Vec::new();
    }
    let Ok(mut file) = fs::File::open(track_path) else {
        return Vec::new();
    };
    let Ok(flac) = lofty::flac::FlacFile::read_from(&mut file, lofty::config::ParseOptions::default())
    else {
        return Vec::new();
    };
    let Some(comments) = flac.vorbis_comments() else {
        return Vec::new();
    };
    let mut synced = Vec::new();
    let mut other = Vec::new();
    for (key, value) in comments.items() {
        if value.trim().is_empty() {
            continue;
        }
        if key.eq_ignore_ascii_case("SYNCEDLYRICS")
            || key.eq_ignore_ascii_case("SYNCED_LYRICS")
            || key.eq_ignore_ascii_case("LRC")
        {
            synced.push(value.to_string());
        } else if key.eq_ignore_ascii_case("LYRICS")
            || key.eq_ignore_ascii_case("UNSYNCEDLYRICS")
        {
            other.push(value.to_string());
        }
    }
    synced.extend(other);
    synced
}

fn load_embedded_lyrics(
    track_path: &Path,
    key: String,
    artist: &str,
    title: &str,
) -> Option<LyricsDocument> {
    let mut candidates = vorbis_comment_lyrics(track_path);
    let mut resolved_title = title.to_string();
    let mut resolved_artist = artist.to_string();
    if let Ok(tagged) = lofty::read_from_path(track_path) {
        if let Some(tag) = tagged.primary_tag().or_else(|| tagged.first_tag()) {
            resolved_title = tag
                .title()
                .map(|t| t.into_owned())
                .unwrap_or_else(|| title.to_string());
            resolved_artist = tag
                .artist()
                .map(|a| a.into_owned())
                .unwrap_or_else(|| artist.to_string());
            for item_key in [ItemKey::Lyrics, ItemKey::UnsyncLyrics] {
                if let Some(raw) = tag.get_string(item_key) {
                    if !raw.trim().is_empty() && !candidates.iter().any(|existing| existing == raw) {
                        candidates.push(raw.to_string());
                    }
                }
            }
        }
    }
    let (kind, lines) = pick_embedded_lyrics(&candidates)?;
    Some(LyricsDocument {
        key,
        title: resolved_title,
        artist: resolved_artist,
        source: "Embedded audio tag".to_string(),
        kind,
        lines,
    })
}

pub fn load_local_lyrics(
    track_path: &Path,
    key: &str,
    artist: &str,
    title: &str,
) -> Option<LyricsDocument> {
    let key = key.to_string();

    // try sidecar lrc first
    if let Some(lrc_path) = find_sidecar_lrc(track_path) {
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

    // fallback to embedded tag
    load_embedded_lyrics(track_path, key, artist, title)
}

fn cache_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("lyrics-cache")
}

pub fn load_cached_lyrics(data_dir: &Path, key: &str) -> Option<LyricsDocument> {
    let path = cache_dir(data_dir).join(cache_filename(key));
    let raw = fs::read_to_string(path).ok()?;
    let doc: LyricsDocument = serde_json::from_str(&raw).ok()?;
    (doc.key == key).then_some(doc)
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
    fn parse_lrc_strips_bom_and_applies_offset_declared_after_lines() {
        let raw = "\u{feff}[00:01.00]First\n[00:02.00]Second\n[offset:500]\n";
        let (kind, lines) = parse_lrc(raw);
        assert_eq!(kind, LyricsKind::Synced);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].time_ms, Some(500));
        assert_eq!(lines[0].text, "First");
        assert_eq!(lines[1].time_ms, Some(1_500));
    }

    #[test]
    fn parse_lrc_keeps_timestamped_blank_lines_and_offset_clamps() {
        let raw = "[offset:500]\n[00:00.20]Early\n[00:05.00]\n";
        let (kind, lines) = parse_lrc(raw);
        assert_eq!(kind, LyricsKind::Synced);
        assert_eq!(lines[0].time_ms, Some(0));
        assert_eq!(lines[1].time_ms, Some(4_500));
        assert_eq!(lines[1].text, "");

        let negative_raw = "[offset:-500]\n[00:01.00]Late\n";
        let (_, late) = parse_lrc(negative_raw);
        assert_eq!(late[0].time_ms, Some(1_500));
    }

    #[test]
    fn parse_plain_lyrics_drops_timestamps_and_blank_breaks() {
        let raw = "[00:01.00]One\n[00:02.00]\n[00:03.00]Two\n";
        let lines = parse_plain_lyrics(raw);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].time_ms, None);
        assert_eq!(lines[0].text, "One");
        assert_eq!(lines[1].text, "Two");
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
    #[test]
    fn clean_metadata_drops_youtube_and_edition_decorations() {
        assert_eq!(clean_metadata_for_lookup("Song | Official Lyric Video"), "Song");
        assert_eq!(clean_metadata_for_lookup("Song (Official Video)"), "Song");
        assert_eq!(clean_metadata_for_lookup("Song (Remastered 2009)"), "Song");
        assert_eq!(clean_metadata_for_lookup("Song - 2019 Remaster"), "Song");
        assert_eq!(clean_metadata_for_lookup("Song feat. Other Artist"), "Song");
        assert_eq!(clean_metadata_for_lookup("Song   -   Live"), "Song");
        assert_eq!(clean_metadata_for_lookup("Song\t(Official Audio)"), "Song");
        assert_eq!(clean_metadata_for_lookup("   Song   "), "Song");
    }

    #[test]
    fn clean_metadata_keeps_meaningful_title_parts() {
        assert_eq!(
            clean_metadata_for_lookup("Video Games (Album Version)"),
            "Video Games"
        );
        assert_eq!(
            clean_metadata_for_lookup("Song - Single Ladies"),
            "Song - Single Ladies"
        );
        assert_eq!(
            clean_metadata_for_lookup("Song - Live Forever"),
            "Song - Live Forever"
        );
        assert_eq!(clean_metadata_for_lookup("Song (Part 2)"), "Song (Part 2)");
        assert_eq!(clean_metadata_for_lookup("Song | Part 2"), "Song | Part 2");
    }

    #[test]
    fn clean_artist_drops_channel_suffixes() {
        assert_eq!(clean_artist_for_lookup("Artist - Topic"), "Artist");
        assert_eq!(clean_artist_for_lookup("Artist-Topic"), "Artist");
        assert_eq!(clean_artist_for_lookup("Artist VEVO"), "Artist");
        assert_eq!(clean_artist_for_lookup("ArtistVEVO"), "Artist");
    }

    #[test]
    fn clean_title_for_ovh_drops_only_decorations() {
        assert_eq!(clean_title_for_ovh("Song (Live at Wembley)"), "Song");
        assert_eq!(clean_title_for_ovh("Song (2019 Remaster) (Remix)"), "Song");
        assert_eq!(clean_title_for_ovh("Song"), "Song");
    }

    #[test]
    fn build_target_splits_dash_and_falls_back_to_channel() {
        let split = build_lyrics_target("Test Artist", "Artist - Song", 180_000);
        assert_eq!(split.artist, "Artist");
        assert_eq!(split.title, "Song");
        assert_eq!(split.full_title, "Artist - Song");
        let fallback = build_lyrics_target("Test Artist", "Just A Song", 0);
        assert_eq!(fallback.artist, "Test Artist");
        assert_eq!(fallback.title, "Just A Song");
        assert_eq!(fallback.duration_sec, 0.0);
    }

    #[test]
    fn build_target_drops_trailing_artist_suffix_from_title() {
        let target = build_lyrics_target("Trivium", "Snøfall - Trivium", 88_400);
        assert_eq!(target.artist, "Trivium");
        assert_eq!(target.title, "Snøfall");
        assert_eq!(target.full_title, "Snøfall - Trivium");
        assert!(matches_target(&target, "Snøfall", "Trivium"));
        assert!(!matches_target(&target, "Trivium", "Trivium"));
    }

    #[test]
    fn title_matching_is_exact_after_cleaning() {
        assert!(title_matches("Song", "Song", "Song"));
        assert!(!title_matches("Song 2", "Song", "Song"));
        assert!(!title_matches("Song for Someone", "Song", "Song"));
        assert!(!title_matches("Song (Part 2)", "Song", "Song"));
        assert!(title_matches("Song - Remastered 2009", "Song", "Song"));
        assert!(title_matches("Song (Live at Wembley)", "Song", "Song"));
        assert!(title_matches("Song feat. Other Artist", "Song", "Song"));
        assert!(title_matches("Beyoncé (Live)", "Beyonce", "Beyonce"));
        assert!(!title_matches("Completely Different", "Song", "Song"));
        assert!(!title_matches("", "Song", "Song"));
    }

    #[test]
    fn artist_matching_requires_subset_without_filler_overlap() {
        let target = "A Perfect Circle";
        assert!(!artist_matches("A Somebody", target));
        assert!(artist_matches("Perfect Circle", target));
        assert!(artist_matches("A Perfect Circle", target));
        assert!(artist_matches("A Perfect Circle & Another Act", target));
        assert!(artist_matches("Perfect Circle, Another Act", target));
        assert!(artist_matches("A Perfect Circle feat. Another Act", target));
        assert!(!artist_matches("Perfect Darkness", target));
        assert!(!artist_matches("", target));
    }

    #[test]
    fn pick_best_match_requires_title_and_artist_and_uses_duration_for_sync_fit() {
        let target = build_lyrics_target("A Perfect Circle", "Song", 200_000);
        let candidate = |title: &str, artist: &str, duration: f64, synced: bool, value: &str| {
            MatchCandidate {
                title: title.to_string(),
                artist: artist.to_string(),
                duration_sec: duration,
                has_synced: synced,
                value: value.to_string(),
            }
        };
        let fits = vec![candidate("Song", "A Perfect Circle", 215.0, true, "fits")];
        assert_eq!(pick_best_match(&fits, &target).map(|(_, sync)| sync), Some(true));
        let beyond = vec![candidate("Song", "A Perfect Circle", 216.0, true, "plain")];
        assert_eq!(pick_best_match(&beyond, &target).map(|(_, sync)| sync), Some(false));
        let wrong_artist = vec![
            candidate("Song", "Someone Else", 230.0, true, "wrong"),
            candidate("Song", "Someone Else", 200.0, true, "wrong"),
            candidate("Song", "Perfect Darkness", 201.0, true, "wrong"),
        ];
        assert!(pick_best_match(&wrong_artist, &target).is_none());
        let wrong_title = vec![
            candidate("Song 2", "A Perfect Circle", 200.0, true, "wrong"),
            candidate("Song for Someone", "A Perfect Circle", 200.0, true, "wrong"),
        ];
        assert!(pick_best_match(&wrong_title, &target).is_none());
    }

    #[test]
    fn track_key_includes_identity_not_just_artist_title() {
        let first = TrackIdentity {
            provider: "local".into(),
            id: "/music/a.flac".into(),
            artist: "Test Artist".into(),
            title: "Shared Song".into(),
            duration_ms: 180_000,
        };
        let second = TrackIdentity {
            id: "/music/b.flac".into(),
            ..first.clone()
        };
        let same = first.clone();
        assert_eq!(track_key(&first), track_key(&same));
        assert_ne!(track_key(&first), track_key(&second));

        let provider_a = TrackIdentity {
            provider: "youtube".into(),
            id: "abc".into(),
            ..first.clone()
        };
        let provider_b = TrackIdentity {
            provider: "archive.org".into(),
            ..provider_a.clone()
        };
        assert_ne!(track_key(&provider_a), track_key(&provider_b));

        let other_metadata = TrackIdentity {
            title: "Other Song".into(),
            ..first.clone()
        };
        assert_ne!(track_key(&first), track_key(&other_metadata));
    }

    #[test]
    fn cache_is_keyed_by_track_identity_and_rejects_mismatched_docs() {
        let dir = tempfile::tempdir().unwrap();
        let key_a = track_key(&TrackIdentity {
            provider: "local".into(),
            id: "/music/a.flac".into(),
            artist: "Test Artist".into(),
            title: "Shared Song".into(),
            duration_ms: 180_000,
        });
        let key_b = track_key(&TrackIdentity {
            provider: "local".into(),
            id: "/music/b.flac".into(),
            artist: "Test Artist".into(),
            title: "Shared Song".into(),
            duration_ms: 180_000,
        });
        let doc_a = LyricsDocument {
            key: key_a.clone(),
            title: "Shared Song".into(),
            artist: "Test Artist".into(),
            source: "test".into(),
            kind: LyricsKind::Plain,
            lines: vec![LyricLine { time_ms: None, text: "Lyrics A".into() }],
        };
        let doc_b = LyricsDocument {
            key: key_b.clone(),
            source: "test".into(),
            lines: vec![LyricLine { time_ms: None, text: "Lyrics B".into() }],
            ..doc_a.clone()
        };
        save_cached_lyrics(dir.path(), &doc_a);
        save_cached_lyrics(dir.path(), &doc_b);
        assert_eq!(
            load_cached_lyrics(dir.path(), &key_a).unwrap().lines[0].text,
            "Lyrics A"
        );
        assert_eq!(
            load_cached_lyrics(dir.path(), &key_b).unwrap().lines[0].text,
            "Lyrics B"
        );
        assert!(load_cached_lyrics(dir.path(), "unknown::key").is_none());

        // A file at key_b's path holding key_a's document must not be accepted.
        let dir2 = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir2.path().join("lyrics-cache")).unwrap();
        std::fs::write(
            dir2.path()
                .join("lyrics-cache")
                .join(cache_filename(&key_b)),
            serde_json::to_string(&doc_a).unwrap(),
        )
        .unwrap();
        assert!(load_cached_lyrics(dir2.path(), &key_b).is_none());
    }

    #[test]
    fn local_lyrics_use_the_tracks_own_sidecar_and_identity_key() {
        let dir = tempfile::tempdir().unwrap();
        let audio = dir.path().join("song.flac");
        std::fs::write(&audio, b"not audio").unwrap();
        std::fs::write(dir.path().join("song.lrc"), "[00:01.00]Local line\n").unwrap();
        std::fs::write(dir.path().join("other.lrc"), "[00:01.00]Other line\n").unwrap();
        let key = track_key(&TrackIdentity {
            provider: "local".into(),
            id: audio.to_string_lossy().to_string(),
            artist: "Local Artist".into(),
            title: "Local Song".into(),
            duration_ms: 120_000,
        });
        let doc = load_local_lyrics(&audio, &key, "Local Artist", "Local Song").unwrap();
        assert_eq!(doc.key, key);
        assert_eq!(doc.source, "Local sidecar (song.lrc)");
        assert_eq!(doc.lines[0].text, "Local line");
    }

    #[test]
    fn local_sidecar_is_case_insensitive_and_strips_bom() {
        let dir = tempfile::tempdir().unwrap();
        let audio = dir.path().join("Song.FLAC");
        std::fs::write(&audio, b"not audio").unwrap();
        std::fs::write(
            dir.path().join("Song.LRC"),
            "\u{feff}[offset:250]\n[00:02.00]Upper line\n",
        )
        .unwrap();
        let doc = load_local_lyrics(&audio, "k", "Artist", "Song").unwrap();
        assert_eq!(doc.source, "Local sidecar (Song.LRC)");
        assert_eq!(doc.kind, LyricsKind::Synced);
        assert_eq!(doc.lines[0].time_ms, Some(1_750));
        assert_eq!(doc.lines[0].text, "Upper line");
    }

    #[test]
    fn embedded_candidates_prefer_synced_lyrics_over_plain() {
        let plain = "Plain line one\nPlain line two".to_string();
        let synced = "[00:01.00]Synced one\n[00:02.00]Synced two".to_string();
        let picked = pick_embedded_lyrics(&[plain.clone(), synced.clone()]).unwrap();
        assert_eq!(picked.0, LyricsKind::Synced);
        assert_eq!(picked.1[0].text, "Synced one");
        let plain_only = pick_embedded_lyrics(&[plain]).unwrap();
        assert_eq!(plain_only.0, LyricsKind::Plain);
        assert!(pick_embedded_lyrics(&[]).is_none());
        assert!(pick_embedded_lyrics(&["[ar:Only metadata]".to_string()]).is_none());
    }

    #[test]
    fn offsets_round_trip_per_track_key() {
        let dir = tempfile::tempdir().unwrap();
        let mut offsets = BTreeMap::new();
        offsets.insert("local:/a::artist::song".to_string(), -300);
        offsets.insert("local:/b::artist::song".to_string(), 100);
        save_offsets(dir.path(), &offsets);
        assert_eq!(load_offsets(dir.path()), offsets);
    }

    #[test]
    fn lyrics_state_clears_immediately_and_ignores_stale_responses() {
        let mut state = LyricsState::default();
        let key_a = "local:/a::artist::song-a".to_string();
        let key_b = "local:/b::artist::song-b".to_string();
        let doc_for = |key: &str, text: &str| LyricsDocument {
            key: key.to_string(),
            title: "Song".into(),
            artist: "Artist".into(),
            source: "test".into(),
            kind: LyricsKind::Plain,
            lines: vec![LyricLine { time_ms: None, text: text.into() }],
        };

        // Track A starts loading and finishes.
        state.set_active_track(Some(key_a.clone()));
        let req_a = state.begin_request(&key_a, false).unwrap();
        assert!(state.loading_for(&key_a));
        assert!(state.apply_response(&key_a, req_a, Some(doc_for(&key_a, "A line")), None));
        assert!(!state.loading_for(&key_a));
        assert_eq!(state.document_for(&key_a).unwrap().lines[0].text, "A line");

        // Track B starts: previous lyrics vanish immediately, before any lookup.
        state.set_active_track(Some(key_b.clone()));
        assert!(state.document_for(&key_a).is_none());
        assert!(state.document_for(&key_b).is_none());
        assert!(!state.loading_for(&key_a));
        assert!(state.error_for(&key_b).is_none());

        let req_b = state.begin_request(&key_b, false).unwrap();
        assert!(state.loading_for(&key_b));

        // Late response for old track A is ignored and cannot touch B's state.
        assert!(!state.apply_response(
            &key_a,
            req_a,
            Some(doc_for(&key_a, "stale A line")),
            Some("old error".into())
        ));
        assert!(state.loading_for(&key_b));
        assert!(state.document_for(&key_b).is_none());
        assert!(state.error_for(&key_b).is_none());

        // Late older request for B itself is also ignored once a new request starts.
        let req_b2 = state.begin_request(&key_b, true).unwrap();
        assert!(!state.apply_response(&key_b, req_b, Some(doc_for(&key_b, "old B")), None));
        assert!(state.loading_for(&key_b));
        assert!(state.document_for(&key_b).is_none());

        // Current response lands.
        assert!(state.apply_response(&key_b, req_b2, Some(doc_for(&key_b, "B line")), None));
        assert_eq!(state.document_for(&key_b).unwrap().lines[0].text, "B line");

        // An in-flight lookup cleared by stopping playback stays stale.
        let req_b3 = state.begin_request(&key_b, true).unwrap();
        state.clear();
        assert!(!state.loading_for(&key_b));
        assert!(!state.apply_response(&key_b, req_b3, Some(doc_for(&key_b, "late B")), None));
        assert!(state.document_for(&key_b).is_none());
    }

    #[test]
    fn lyrics_state_errors_are_tied_to_the_active_track() {
        let mut state = LyricsState::default();
        let key_a = "local:/a::artist::song-a".to_string();
        let key_b = "local:/b::artist::song-b".to_string();
        state.set_active_track(Some(key_a.clone()));
        let req = state.begin_request(&key_a, false).unwrap();
        assert!(state.apply_response(&key_a, req, None, Some("offline".into())));
        assert_eq!(state.error_for(&key_a), Some("offline"));
        state.set_active_track(Some(key_b.clone()));
        assert!(state.error_for(&key_a).is_none());
        assert!(state.error_for(&key_b).is_none());
    }


}
