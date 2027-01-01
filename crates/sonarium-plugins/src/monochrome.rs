//! Monochrome v2 playback protocol helpers.
//!
//! Playback lives on the v2 API: `/v2/play/{id}` returns a JSON stream
//! descriptor and `/v2/report/{rid}` records playback telemetry. URL building,
//! response parsing and session URL rewriting stay pure so the desktop host
//! and tests share the exact same rules.

use serde_json::Value;

pub const API_ROOT: &str = "https://api.jukebox.work";
pub const PLAY_PATH: &str = "/v2/play";
pub const REPORT_PATH: &str = "/v2/report";
pub const QUALITY: &str = "lossless";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayDescriptor {
    pub stream_url: String,
    pub source: String,
    pub rid: Option<String>,
    pub format: Option<String>,
    pub lossless: bool,
    pub bitrate: Option<u32>,
    pub bit_depth: Option<u32>,
    pub sample_rate_hz: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StreamFormat {
    pub container: String,
    pub codec: Option<String>,
}

pub fn api_root(root: &str) -> String {
    let trimmed = root.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        API_ROOT.to_string()
    } else {
        trimmed.to_string()
    }
}

pub fn catalog_root(root: &str) -> String {
    format!("{}/catalog", api_root(root))
}

pub fn encode_id(id: &str) -> String {
    let mut out = String::with_capacity(id.len());
    for byte in id.as_bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(*byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

pub fn play_url(id: &str, session: &str, failed: Option<&str>, root: &str) -> Result<String, String> {
    if id.trim().is_empty() {
        return Err("Invalid Monochrome track id".to_string());
    }
    let base = format!("{}{}/{}", api_root(root), PLAY_PATH, encode_id(id));
    let mut url = url::Url::parse(&base).map_err(|_| "Invalid Monochrome track id".to_string())?;
    {
        let mut pairs = url.query_pairs_mut();
        pairs.append_pair("q", QUALITY);
        if !session.trim().is_empty() {
            pairs.append_pair("s", session);
        }
        if let Some(failed) = failed.map(str::trim).filter(|value| !value.is_empty()) {
            pairs.append_pair("failed", failed);
        }
    }
    Ok(url.to_string())
}

pub fn report_url(rid: &str, root: &str) -> Result<String, String> {
    if rid.trim().is_empty() {
        return Err("Invalid Monochrome report id".to_string());
    }
    let base = format!("{}{}/{}", api_root(root), REPORT_PATH, encode_id(rid));
    let url = url::Url::parse(&base).map_err(|_| "Invalid Monochrome report id".to_string())?;
    Ok(url.to_string())
}

pub fn search_url(root: &str, query: &str, limit: usize) -> Result<String, String> {
    let base = format!("{}/default/search/tracks", api_root(root));
    let mut url = url::Url::parse(&base).map_err(|_| "Invalid Monochrome search URL".to_string())?;
    let limit = limit.clamp(1, 50);
    {
        let mut pairs = url.query_pairs_mut();
        pairs.append_pair("q", query.trim());
        pairs.append_pair("limit", &limit.to_string());
    }
    Ok(url.to_string())
}

pub fn parse_play_response(body: &str, root: &str) -> Option<PlayDescriptor> {
    let json: Value = serde_json::from_str(body).ok()?;
    let object = json.as_object()?;
    let raw_url = text_value(object.get("url"));
    if raw_url.is_empty() {
        return None;
    }
    let source = {
        let value = text_value(object.get("source"));
        if value.is_empty() {
            "unknown".to_string()
        } else {
            value
        }
    };
    let format = {
        let value = text_value(object.get("format")).to_lowercase();
        if value.is_empty() {
            None
        } else {
            Some(value)
        }
    };
    let rid = {
        let value = text_value(object.get("rid"));
        if value.is_empty() {
            None
        } else {
            Some(value)
        }
    };
    Some(PlayDescriptor {
        stream_url: absolute_url(&raw_url, root),
        source,
        rid,
        format,
        lossless: parse_lossless(object),
        bitrate: first_positive_int(object, &["bitrate", "bit_rate", "bitRate"]),
        bit_depth: first_positive_int(
            object,
            &[
                "bit_depth",
                "bitDepth",
                "bits_per_sample",
                "bitsPerSample",
            ],
        ),
        sample_rate_hz: first_positive_int(
            object,
            &["sample_rate", "sampleRate", "sample_rate_hz"],
        ),
    })
}

pub fn stream_format(format: Option<&str>, lossless: bool) -> StreamFormat {
    let normalized = format
        .map(|value| value.trim().to_lowercase())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| {
            if lossless {
                "flac".to_string()
            } else {
                "m4a".to_string()
            }
        });
    let container = match normalized.as_str() {
        "mp4" | "m4a" | "aac" => "m4a".to_string(),
        "flac" | "mp3" | "webm" | "ogg" => normalized,
        other => other.to_string(),
    };
    let codec = match container.as_str() {
        "flac" => Some("flac".to_string()),
        "m4a" => Some("mp4a.40.2".to_string()),
        "mp3" => Some("mp3".to_string()),
        "webm" => Some("opus".to_string()),
        "ogg" => Some("vorbis".to_string()),
        _ => None,
    };
    StreamFormat { container, codec }
}

/// Only Monochrome-owned HTTPS hosts may receive the playback session.
pub fn with_session(raw_url: &str, session: &str) -> String {
    if session.trim().is_empty() {
        return raw_url.to_string();
    }
    let Ok(mut parsed) = url::Url::parse(raw_url) else {
        return raw_url.to_string();
    };
    if parsed.scheme() != "https" || !is_protected_host(parsed.host_str().unwrap_or("")) {
        return raw_url.to_string();
    }
    let existing: Vec<(String, String)> = parsed
        .query_pairs()
        .filter(|(key, _)| key != "s")
        .map(|(key, value)| (key.into_owned(), value.into_owned()))
        .collect();
    {
        let mut pairs = parsed.query_pairs_mut();
        pairs.clear();
        for (key, value) in existing {
            pairs.append_pair(&key, &value);
        }
        pairs.append_pair("s", session);
    }
    parsed.to_string()
}

pub fn is_protected_host(host: &str) -> bool {
    let host = host.trim().trim_end_matches('.').to_ascii_lowercase();
    host == "monochrome.st"
        || host.ends_with(".monochrome.st")
        || host == "jukebox.work"
        || host.ends_with(".jukebox.work")
}

pub fn is_track_page_url(raw_url: &str) -> bool {
    let Ok(parsed) = url::Url::parse(raw_url) else {
        return false;
    };
    let path = parsed.path().to_lowercase();
    path.starts_with("/default/track/") || path.starts_with("/track/")
}

pub fn is_null_body_status(status: u16) -> bool {
    matches!(status, 204 | 205 | 304)
}

pub fn normalize_track_id(track_id: Option<&str>, url: Option<&str>) -> Result<String, String> {
    let raw = track_id
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .or_else(|| url.map(str::trim).filter(|value| !value.is_empty()))
        .ok_or_else(|| "Either trackId or url must be provided".to_string())?;

    let stripped = strip_track_prefix(raw);
    if is_valid_track_id(stripped) {
        return Ok(stripped.to_string());
    }
    find_track_id(raw).ok_or_else(|| "Could not find a Monochrome track id".to_string())
}

fn strip_track_prefix(raw: &str) -> &str {
    let mut value = raw;
    if let Some(rest) = value.strip_prefix("tracks:") {
        value = rest;
    } else if let Some(rest) = value.strip_prefix("mono:") {
        value = rest;
    } else {
        return value;
    }
    value.strip_prefix("track:").unwrap_or(value)
}

fn is_valid_track_id(value: &str) -> bool {
    if (17..=20).contains(&value.len()) && value.bytes().all(|byte| byte.is_ascii_digit()) {
        return true;
    }
    for prefix in ["newapi", "fallback2", "fallback", "default", "pooh", "senl", "x"] {
        if let Some(rest) = value.strip_prefix(prefix).and_then(|rest| rest.strip_prefix(':')) {
            if !rest.is_empty()
                && rest
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
            {
                return true;
            }
        }
    }
    false
}

fn find_track_id(raw: &str) -> Option<String> {
    let bytes = raw.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index].is_ascii_digit() {
            let start = index;
            while index < bytes.len() && bytes[index].is_ascii_digit() {
                index += 1;
            }
            let len = index - start;
            if (17..=20).contains(&len) {
                return Some(raw[start..index].to_string());
            }
            continue;
        }
        for prefix in ["newapi", "fallback2", "fallback", "default", "pooh", "senl", "x"] {
            if raw[index..].starts_with(prefix) {
                let colon = index + prefix.len();
                if bytes.get(colon) == Some(&b':') {
                    let mut end = colon + 1;
                    while end < bytes.len()
                        && (bytes[end].is_ascii_alphanumeric()
                            || bytes[end] == b'_'
                            || bytes[end] == b'-')
                    {
                        end += 1;
                    }
                    if end > colon + 1 {
                        return Some(raw[index..end].to_string());
                    }
                }
            }
        }
        index += 1;
    }
    None
}

fn absolute_url(raw_url: &str, root: &str) -> String {
    let lower = raw_url.to_ascii_lowercase();
    if lower.starts_with("https://") || lower.starts_with("http://") {
        raw_url.to_string()
    } else if let Some(rest) = raw_url.strip_prefix("//") {
        format!("https://{rest}")
    } else if raw_url.starts_with('/') {
        format!("{}{raw_url}", api_root(root))
    } else {
        format!("{}/{raw_url}", api_root(root))
    }
}

fn text_value(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(value)) => value.trim().to_string(),
        Some(Value::Null) | None => String::new(),
        Some(other) => other.to_string().trim_matches('"').to_string(),
    }
}

fn int_value(value: Option<&Value>) -> Option<u32> {
    match value? {
        Value::Number(number) => number
            .as_u64()
            .or_else(|| number.as_f64().filter(|value| *value > 0.0).map(|value| value as u64))
            .and_then(|value| u32::try_from(value).ok()),
        Value::String(value) => value.trim().parse::<u32>().ok(),
        _ => None,
    }
}

fn first_positive_int(object: &serde_json::Map<String, Value>, keys: &[&str]) -> Option<u32> {
    for key in keys {
        if let Some(value) = int_value(object.get(*key)).filter(|value| *value > 0) {
            return Some(value);
        }
    }
    None
}

fn parse_lossless(object: &serde_json::Map<String, Value>) -> bool {
    if let Some(value) = object.get("lossless") {
        match value {
            Value::Bool(value) => return *value,
            Value::Number(number) => return number.as_i64().unwrap_or(0) != 0,
            Value::String(value) => {
                let trimmed = value.trim().to_ascii_lowercase();
                return trimmed == "true" || trimmed == "1" || trimmed == "lossless";
            }
            _ => return true,
        }
    }
    match text_value(object.get("quality")).to_ascii_lowercase().as_str() {
        "high" | "low" | "lossy" => false,
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_current_playback_and_report_routes() {
        let play = play_url(
            "155142491052445696",
            "session-token",
            Some("rid-1"),
            API_ROOT,
        )
        .unwrap();
        assert_eq!(
            play,
            "https://api.jukebox.work/v2/play/155142491052445696?q=lossless&s=session-token&failed=rid-1"
        );
        assert_eq!(
            report_url("rid-1", API_ROOT).unwrap(),
            "https://api.jukebox.work/v2/report/rid-1"
        );
        assert_eq!(
            play_url("x:abc_DEF-123", "", None, API_ROOT).unwrap(),
            "https://api.jukebox.work/v2/play/x%3Aabc_DEF-123?q=lossless"
        );
        assert_eq!(
            search_url("https://api.jukebox.work/", "Radiohead Creep", 10).unwrap(),
            "https://api.jukebox.work/default/search/tracks?q=Radiohead+Creep&limit=10"
        );
    }

    #[test]
    fn parses_play_descriptor_with_quality_and_format_fields() {
        let descriptor = parse_play_response(
            r#"{
                "url": "https://api.jukebox.work/v2/stream/abc",
                "source": "qobuz",
                "rid": "rid-42",
                "quality": "lossless",
                "format": "FLAC",
                "bitrate": 1411,
                "bit_depth": 24,
                "sample_rate": 96000
            }"#,
            API_ROOT,
        )
        .unwrap();
        assert_eq!(descriptor.stream_url, "https://api.jukebox.work/v2/stream/abc");
        assert_eq!(descriptor.source, "qobuz");
        assert_eq!(descriptor.rid.as_deref(), Some("rid-42"));
        assert_eq!(descriptor.format.as_deref(), Some("flac"));
        assert!(descriptor.lossless);
        assert_eq!(descriptor.bitrate, Some(1411));
        assert_eq!(descriptor.bit_depth, Some(24));
        assert_eq!(descriptor.sample_rate_hz, Some(96000));
    }

    #[test]
    fn parses_lossy_replies_and_relative_urls() {
        let descriptor = parse_play_response(
            r#"{
                "url": "/v2/stream/abc",
                "lossless": false,
                "quality": "high",
                "bitsPerSample": 16,
                "sampleRate": 44100
            }"#,
            API_ROOT,
        )
        .unwrap();
        assert_eq!(descriptor.stream_url, "https://api.jukebox.work/v2/stream/abc");
        assert_eq!(descriptor.source, "unknown");
        assert_eq!(descriptor.rid, None);
        assert_eq!(descriptor.format, None);
        assert!(!descriptor.lossless);
        assert_eq!(descriptor.bit_depth, Some(16));
        assert_eq!(descriptor.sample_rate_hz, Some(44100));

        assert!(parse_play_response(r#"{"source":"qobuz"}"#, API_ROOT).is_none());
        assert!(parse_play_response("", API_ROOT).is_none());
        assert!(parse_play_response("not json", API_ROOT).is_none());
    }

    #[test]
    fn maps_container_and_codec_to_provider_values() {
        assert_eq!(stream_format(Some("flac"), true), StreamFormat { container: "flac".into(), codec: Some("flac".into()) });
        assert_eq!(stream_format(None, true), StreamFormat { container: "flac".into(), codec: Some("flac".into()) });
        assert_eq!(stream_format(Some("mp4"), false), StreamFormat { container: "m4a".into(), codec: Some("mp4a.40.2".into()) });
        assert_eq!(stream_format(None, false), StreamFormat { container: "m4a".into(), codec: Some("mp4a.40.2".into()) });
        assert_eq!(stream_format(Some("webm"), false), StreamFormat { container: "webm".into(), codec: Some("opus".into()) });
    }

    #[test]
    fn attaches_session_only_to_protected_https_hosts() {
        assert_eq!(
            with_session("https://api.jukebox.work/v2/stream/abc?x=1", "session"),
            "https://api.jukebox.work/v2/stream/abc?x=1&s=session"
        );
        assert_eq!(
            with_session("https://apiv2.monochrome.st/listen/1", "session"),
            "https://apiv2.monochrome.st/listen/1?s=session"
        );
        assert_eq!(
            with_session("https://monochrome.st/track/1", "session"),
            "https://monochrome.st/track/1?s=session"
        );
        assert_eq!(
            with_session("https://cdn.example/audio.flac", "session"),
            "https://cdn.example/audio.flac"
        );
        assert_eq!(
            with_session("http://apiv2.monochrome.st/listen/1", "session"),
            "http://apiv2.monochrome.st/listen/1"
        );
        assert_eq!(
            with_session("https://api.jukebox.work/v2/stream/abc", ""),
            "https://api.jukebox.work/v2/stream/abc"
        );
        assert_eq!(
            with_session("https://api.jukebox.work/v2/stream/abc?s=old&x=1", "new"),
            "https://api.jukebox.work/v2/stream/abc?x=1&s=new"
        );
    }

    #[test]
    fn detects_track_pages_but_not_playback_urls() {
        assert!(is_track_page_url(
            "https://apiv2.monochrome.st/default/track/155142491052445696"
        ));
        assert!(is_track_page_url(
            "https://monochrome.st/track/155142491052445696"
        ));
        assert!(!is_track_page_url(
            "https://api.jukebox.work/v2/play/155142491052445696?q=lossless&s=session"
        ));
        assert!(!is_track_page_url(
            "https://api.jukebox.work/v2/stream/155142491052445696"
        ));
    }

    #[test]
    fn normalizes_track_ids_from_ids_and_urls() {
        assert_eq!(
            normalize_track_id(Some("155142491052445696"), None).unwrap(),
            "155142491052445696"
        );
        assert_eq!(
            normalize_track_id(Some("mono:track:x:abc_DEF-123"), None).unwrap(),
            "x:abc_DEF-123"
        );
        assert_eq!(
            normalize_track_id(
                None,
                Some("https://monochrome.st/track/155142491052445696")
            )
            .unwrap(),
            "155142491052445696"
        );
        assert_eq!(
            normalize_track_id(None, Some("https://monochrome.st/default/track/x:abc-1")).unwrap(),
            "x:abc-1"
        );
        assert!(normalize_track_id(None, None).is_err());
        assert!(normalize_track_id(Some("not-a-track"), None).is_err());
    }

    #[test]
    fn treats_null_body_statuses_as_bodyless() {
        assert!(is_null_body_status(204));
        assert!(is_null_body_status(205));
        assert!(is_null_body_status(304));
        assert!(!is_null_body_status(200));
        assert!(!is_null_body_status(404));
    }
}
