//! Minimal Discord Rich Presence for the GPUI shell.
//! Ported from the Tauri desktop Discord integration (same IPC protocol).

#[path = "discord_ipc.rs"]
mod ipc;

use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

use crate::library::Track;

const DISCORD_APP_ID: &str = "1038970224050962582";
const MAX_TEXT_LENGTH: usize = 128;
const MAX_BUTTON_LABEL_LENGTH: usize = 32;
const MAX_FIELD_URL_LENGTH: usize = 256;
const MAX_BUTTON_URL_LENGTH: usize = 512;
const MAX_BUTTONS: usize = 2;
const MAX_RETRY_DOUBLINGS: u32 = 3;
const MAX_RETRY_MS: u64 = 5_000;
const SONARIUM_ARTWORK_URL: &str =
    "https://raw.githubusercontent.com/sonariumapp/sonarium/dev/assets/sonarium-logo-512.png";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[allow(dead_code)]
pub enum LinkService {
    #[default]
    MusicBrainz,
    Discogs,
    Off,
}

impl LinkService {
    #[allow(dead_code)]
    pub fn from_setting(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "discogs" => Self::Discogs,
            "off" => Self::Off,
            _ => Self::MusicBrainz,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct PresenceButton {
    label: String,
    url: String,
}

struct DiscordState {
    connection: Option<ipc::Connection>,
    failed_connects: u32,
    last_failure: Option<Instant>,
}

impl DiscordState {
    fn new() -> Self {
        Self {
            connection: None,
            failed_connects: 0,
            last_failure: None,
        }
    }

    fn retry_remaining(&self, now: Instant) -> Option<Duration> {
        let last_failure = self.last_failure?;
        let delay = retry_delay(self.failed_connects);
        let elapsed = now.saturating_duration_since(last_failure);
        (elapsed < delay).then(|| delay - elapsed)
    }

    fn record_failure(&mut self) {
        self.failed_connects = self
            .failed_connects
            .saturating_add(1)
            .min(MAX_RETRY_DOUBLINGS + 1);
        self.last_failure = Some(Instant::now());
        if let Some(connection) = self.connection.take() {
            connection.close();
        }
    }

    fn record_success(&mut self) {
        self.failed_connects = 0;
        self.last_failure = None;
    }
}

pub struct DiscordPresence {
    state: Mutex<DiscordState>,
    pub enabled: bool,
}

impl DiscordPresence {
    pub fn new(enabled: bool) -> Self {
        Self {
            state: Mutex::new(DiscordState::new()),
            enabled,
        }
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
        if !enabled {
            self.disconnect();
            return;
        }
        if let Ok(mut state) = self.state.lock() {
            state.record_success();
        }
    }

    pub fn disconnect(&self) {
        let mut state = match self.state.lock() {
            Ok(state) => state,
            Err(_) => return,
        };
        if let Some(connection) = state.connection.take() {
            let _ = connection.clear_activity();
            connection.close();
        }
        state.record_success();
    }

    pub fn update(
        &self,
        track: Option<&Track>,
        playing: bool,
        position_ms: u64,
        artwork_url: Option<&str>,
    ) {
        if !self.enabled {
            return;
        }
        let mut state = match self.state.lock() {
            Ok(state) => state,
            Err(_) => return,
        };
        apply_activity(&mut state, track, playing, position_ms, artwork_url);
    }

    /// Reconnect and republish the current playback state if the Discord IPC
    /// connection dropped (client quit, crashed, or was reopened).
    pub fn refresh_if_disconnected(
        &self,
        track: Option<&Track>,
        playing: bool,
        position_ms: u64,
        artwork_url: Option<&str>,
    ) {
        if !self.enabled {
            return;
        }
        let mut state = match self.state.lock() {
            Ok(state) => state,
            Err(_) => return,
        };
        if state
            .connection
            .as_ref()
            .is_some_and(|connection| connection.is_connected())
        {
            return;
        }
        apply_activity(&mut state, track, playing, position_ms, artwork_url);
    }

    pub fn clear(&self) {
        let mut state = match self.state.lock() {
            Ok(state) => state,
            Err(_) => return,
        };
        clear_connection(&mut state.connection);
    }
}

fn retry_delay(failed_connects: u32) -> Duration {
    let doublings = failed_connects.min(MAX_RETRY_DOUBLINGS);
    let millis = 1_000u64.saturating_mul(1u64 << doublings);
    Duration::from_millis(millis.min(MAX_RETRY_MS))
}

fn clear_connection(slot: &mut Option<ipc::Connection>) {
    let Some(connection) = slot.as_ref() else {
        return;
    };
    if connection.is_connected() && connection.clear_activity().is_ok() {
        return;
    }
    if let Some(previous) = slot.take() {
        previous.close();
    }
}

fn apply_activity(
    state: &mut DiscordState,
    track: Option<&Track>,
    playing: bool,
    position_ms: u64,
    artwork_url: Option<&str>,
) {
    let Some(track) = track else {
        clear_connection(&mut state.connection);
        return;
    };
    let activity = build_activity_at(
        track,
        playing,
        position_ms,
        now_secs(),
        LinkService::MusicBrainz,
        artwork_url,
    );
    publish_activity(state, &activity, || {
        ipc::Connection::connect(DISCORD_APP_ID)
    });
}

fn publish_activity(
    state: &mut DiscordState,
    activity: &Value,
    connect: impl FnOnce() -> Result<ipc::Connection, ipc::IpcError>,
) -> bool {
    if let Some(connection) = state.connection.as_ref() {
        if connection.is_connected() {
            match connection.set_activity(Some(activity)) {
                Ok(()) => {
                    state.record_success();
                    return true;
                }
                Err(error) => {
                    log::debug!("discord ipc update failed, reconnecting: {error}");
                }
            }
        }
    }

    if let Some(remaining) = state.retry_remaining(Instant::now()) {
        log::debug!(
            "discord ipc reconnect delayed for {}ms",
            remaining.as_millis()
        );
        return false;
    }

    if let Some(previous) = state.connection.take() {
        previous.close();
    }

    let connection = match connect() {
        Ok(connection) => connection,
        Err(error) => {
            log::debug!("discord ipc connect failed: {error}");
            state.record_failure();
            return false;
        }
    };

    if let Err(error) = connection.set_activity(Some(activity)) {
        log::debug!("discord ipc publish failed: {error}");
        connection.close();
        state.record_failure();
        return false;
    }

    state.connection = Some(connection);
    state.record_success();
    true
}

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs().min(i64::MAX as u64) as i64)
        .unwrap_or(0)
}

/// Collapse whitespace/newlines and fit Discord's text limits without cutting
/// a code point. Truncated text ends with an ellipsis so long words do not feel
/// silently mangled.
fn compact_text(value: &str, max_len: usize) -> String {
    if max_len == 0 {
        return String::new();
    }
    let compact = value.split_whitespace().collect::<Vec<_>>().join(" ");
    if compact.is_empty() {
        return compact;
    }
    if compact.chars().count() <= max_len {
        return compact;
    }
    if max_len == 1 {
        return "…".to_string();
    }
    let cut = compact.chars().take(max_len - 1).collect::<String>();
    let trimmed = cut.trim_end();
    let mut out = trimmed.to_string();
    out.push('…');
    out
}

fn valid_http_url(value: &str, max_len: usize) -> Option<String> {
    let text = value.trim();
    if text.is_empty() || text.chars().count() > max_len {
        return None;
    }
    if text.chars().any(|ch| ch.is_whitespace() || ch.is_control()) {
        return None;
    }
    let parsed = url::Url::parse(text).ok()?;
    if !matches!(parsed.scheme(), "http" | "https") || parsed.host_str().is_none() {
        return None;
    }
    Some(text.to_string())
}

fn encode_component(value: &str) -> String {
    let mut out = String::new();
    for byte in value.as_bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(*byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn escape_query_value(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\\\"")
}

fn clean_text(value: &str) -> String {
    value.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn musicbrainz_link(query: &str, kind: &str) -> Option<String> {
    let url = format!(
        "https://musicbrainz.org/search?query={}&type={kind}",
        encode_component(query)
    );
    valid_http_url(&url, MAX_FIELD_URL_LENGTH)
}

fn musicbrainz_links(
    artist: &str,
    album: &str,
    title: &str,
) -> (Option<String>, Option<String>, Option<String>) {
    let artist_url = if artist.is_empty() {
        None
    } else {
        musicbrainz_link(
            &format!("artist:\"{}\"", escape_query_value(artist)),
            "artist",
        )
    };
    let album_url = if album.is_empty() {
        None
    } else {
        let query = if artist.is_empty() {
            format!("release:\"{}\"", escape_query_value(album))
        } else {
            format!(
                "release:\"{}\" AND artist:\"{}\"",
                escape_query_value(album),
                escape_query_value(artist)
            )
        };
        musicbrainz_link(&query, "release")
    };
    let recording_url = if title.is_empty() {
        None
    } else {
        let query = if artist.is_empty() {
            format!("recording:\"{}\"", escape_query_value(title))
        } else {
            format!(
                "recording:\"{}\" AND artist:\"{}\"",
                escape_query_value(title),
                escape_query_value(artist)
            )
        };
        musicbrainz_link(&query, "recording")
    };
    (artist_url, album_url.clone(), album_url.or(recording_url))
}

fn discogs_links(
    artist: &str,
    album: &str,
    title: &str,
) -> (Option<String>, Option<String>, Option<String>) {
    let artist_url = if artist.is_empty() {
        None
    } else {
        valid_http_url(
            &format!(
                "https://www.discogs.com/search/?q={}&type=artist",
                encode_component(artist)
            ),
            MAX_FIELD_URL_LENGTH,
        )
    };
    let album_query = [artist, album]
        .into_iter()
        .filter(|value| !value.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let album_url = if album_query.is_empty() {
        None
    } else {
        valid_http_url(
            &format!(
                "https://www.discogs.com/search/?q={}&type=release",
                encode_component(&album_query)
            ),
            MAX_FIELD_URL_LENGTH,
        )
    };
    let track_query = [artist, title]
        .into_iter()
        .filter(|value| !value.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let track_url = album_url.clone().or_else(|| {
        if track_query.is_empty() {
            None
        } else {
            valid_http_url(
                &format!(
                    "https://www.discogs.com/search/?q={}&type=release",
                    encode_component(&track_query)
                ),
                MAX_FIELD_URL_LENGTH,
            )
        }
    });
    (artist_url, album_url, track_url)
}

fn entity_links(
    track: &Track,
    service: LinkService,
) -> (Option<String>, Option<String>, Option<String>) {
    if service == LinkService::Off {
        return (None, None, None);
    }
    let artist = clean_text(&track.artist);
    let album = clean_text(&track.album);
    let title = clean_text(&track.title);
    if artist.is_empty() && album.is_empty() && title.is_empty() {
        return (None, None, None);
    }
    match service {
        LinkService::Discogs => discogs_links(&artist, &album, &title),
        _ => musicbrainz_links(&artist, &album, &title),
    }
}

fn timestamp_bounds(start: Option<i64>, end: Option<i64>) -> (Option<i64>, Option<i64>) {
    let Some(start) = start.filter(|value| *value > 0) else {
        return (None, None);
    };
    let end = end.filter(|value| *value > start);
    (Some(start), end)
}

fn track_timestamps(
    track: &Track,
    playing: bool,
    position_ms: u64,
    now_secs: i64,
) -> (Option<i64>, Option<i64>) {
    if !playing || now_secs <= 0 {
        return (None, None);
    }
    let duration_secs = (track.duration_ms / 1000).min(i64::MAX as u64) as i64;
    let mut position_secs = (position_ms / 1000).min(i64::MAX as u64) as i64;
    if duration_secs > 0 {
        position_secs = position_secs.min(duration_secs);
    }
    let start = now_secs.saturating_sub(position_secs);
    let end = if duration_secs > 0 {
        start.checked_add(duration_secs)
    } else {
        None
    };
    timestamp_bounds(Some(start), end)
}

fn normalize_buttons(buttons: &[PresenceButton]) -> Vec<PresenceButton> {
    let mut out: Vec<PresenceButton> = Vec::new();
    for button in buttons {
        if out.len() >= MAX_BUTTONS {
            break;
        }
        let label = compact_text(&button.label, MAX_BUTTON_LABEL_LENGTH);
        if label.is_empty() {
            continue;
        }
        let Some(url) = valid_http_url(&button.url, MAX_BUTTON_URL_LENGTH) else {
            continue;
        };
        if out
            .iter()
            .any(|existing| existing.label == label && existing.url == url)
        {
            continue;
        }
        out.push(PresenceButton { label, url });
    }
    out
}

struct ActivityInput<'a> {
    title: &'a str,
    artist: &'a str,
    album: Option<&'a str>,
    artwork_url: Option<&'a str>,
    details_url: Option<&'a str>,
    state_url: Option<&'a str>,
    large_url: Option<&'a str>,
    start_timestamp: Option<i64>,
    end_timestamp: Option<i64>,
    buttons: &'a [PresenceButton],
}

fn build_activity(input: &ActivityInput<'_>) -> Value {
    let title = compact_text(input.title, MAX_TEXT_LENGTH);
    let title = if title.is_empty() {
        "Unknown track".to_string()
    } else {
        title
    };
    let artist = compact_text(input.artist, MAX_TEXT_LENGTH);
    let artist = if artist.is_empty() {
        "Unknown artist".to_string()
    } else {
        artist
    };

    let mut activity = json!({
        "name": "Sonarium",
        "type": 2,
        "details": title,
        "state": artist,
        "instance": true,
    });

    if let Some(url) = input
        .details_url
        .and_then(|url| valid_http_url(url, MAX_FIELD_URL_LENGTH))
    {
        activity["details_url"] = Value::String(url);
    }
    if let Some(url) = input
        .state_url
        .and_then(|url| valid_http_url(url, MAX_FIELD_URL_LENGTH))
    {
        activity["state_url"] = Value::String(url);
    }

    let mut assets = serde_json::Map::new();
    let artwork = input
        .artwork_url
        .and_then(crate::discord_artwork::public_artwork_url)
        .unwrap_or_else(|| SONARIUM_ARTWORK_URL.to_string());
    assets.insert("large_image".to_string(), Value::String(artwork));
    let album = input
        .album
        .map(|album| compact_text(album, MAX_TEXT_LENGTH))
        .unwrap_or_default();
    assets.insert(
        "large_text".to_string(),
        Value::String(if album.is_empty() {
            "Sonarium".to_string()
        } else {
            album
        }),
    );
    if let Some(url) = input
        .large_url
        .and_then(|url| valid_http_url(url, MAX_FIELD_URL_LENGTH))
    {
        assets.insert("large_url".to_string(), Value::String(url));
    }
    if !assets.is_empty() {
        activity["assets"] = Value::Object(assets);
    }

    let (start, end) = timestamp_bounds(input.start_timestamp, input.end_timestamp);
    if let Some(start) = start {
        let mut timestamps = serde_json::Map::new();
        timestamps.insert("start".to_string(), json!(start));
        if let Some(end) = end {
            timestamps.insert("end".to_string(), json!(end));
        }
        activity["timestamps"] = Value::Object(timestamps);
    }

    let buttons = normalize_buttons(input.buttons);
    if !buttons.is_empty() {
        let payload = buttons
            .iter()
            .map(|button| json!({ "label": button.label, "url": button.url }))
            .collect::<Vec<_>>();
        activity["buttons"] = Value::Array(payload);
    }

    activity
}

fn build_activity_at(
    track: &Track,
    playing: bool,
    position_ms: u64,
    now_secs: i64,
    link_service: LinkService,
    artwork_url: Option<&str>,
) -> Value {
    let (artist_url, album_url, track_url) = entity_links(track, link_service);
    let (start, end) = track_timestamps(track, playing, position_ms, now_secs);
    let buttons = [PresenceButton {
        label: "Get Sonarium".to_string(),
        url: "https://sonariumapp.github.io/".to_string(),
    }];
    build_activity(&ActivityInput {
        title: &track.title,
        artist: &track.artist,
        album: Some(&track.album),
        artwork_url,
        details_url: track_url.as_deref(),
        state_url: artist_url.as_deref(),
        large_url: album_url.as_deref(),
        start_timestamp: start,
        end_timestamp: end,
        buttons: &buttons,
    })
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::path::PathBuf;
    use std::thread;
    #[cfg(unix)]
    use std::thread::JoinHandle;

    use super::*;

    fn track() -> Track {
        Track {
            path: PathBuf::from("/music/song.flac"),
            title: "Song".into(),
            artist: "Artist".into(),
            album: "Album".into(),
            album_artist: None,
            genre: None,
            year: None,
            track_no: None,
            duration_ms: 200_000,
            modified_s: 0,
            artwork_path: None,
            artwork_url: None,
            replaygain_track_gain_db: None,
            replaygain_track_peak: None,
        }
    }

    #[test]
    fn compacts_whitespace_and_truncates_code_points_with_ellipsis() {
        assert_eq!(compact_text("  a\n\tb   c  ", 64), "a b c");
        let long = "x".repeat(200);
        let fitted = compact_text(&long, MAX_TEXT_LENGTH);
        assert_eq!(fitted.chars().count(), MAX_TEXT_LENGTH);
        assert!(fitted.ends_with('…'));

        let emoji = "🎵".repeat(40);
        let fitted = compact_text(&emoji, 32);
        assert_eq!(fitted.chars().count(), 32);
        assert!(fitted.ends_with('…'));
        assert_eq!(fitted.chars().filter(|ch| *ch == '🎵').count(), 31);
        assert_eq!(compact_text("abc", 1), "…");
    }

    #[test]
    fn validates_http_urls_and_rejects_control_characters() {
        assert!(valid_http_url(
            "https://musicbrainz.org/search?query=release&type=release",
            256
        )
        .is_some());
        assert!(valid_http_url("HTTP://example.com/a", 256).is_some());
        assert!(valid_http_url("ftp://example.com/a", 256).is_none());
        assert!(valid_http_url("javascript:alert(1)", 256).is_none());
        assert!(valid_http_url("https://", 256).is_none());
        assert!(valid_http_url("https://example.com/a b", 256).is_none());
        assert!(valid_http_url("https://example.com/a\u{0}b", 256).is_none());
        let long_url = format!("https://example.com/{}", "a".repeat(300));
        assert!(valid_http_url(&long_url, 256).is_none());
        assert!(valid_http_url(&long_url, 512).is_some());
    }

    #[test]
    fn builds_activity_with_links_assets_and_no_stats() {
        let activity = build_activity_at(
            &track(),
            true,
            10_000,
            1_700_000_000,
            LinkService::MusicBrainz,
            None,
        );
        assert_eq!(activity["name"], "Sonarium");
        assert_eq!(activity["type"], 2);
        assert_eq!(activity["details"], "Song");
        assert_eq!(activity["state"], "Artist");
        assert_eq!(activity["assets"]["large_text"], "Album");
        assert_eq!(activity["assets"]["large_image"], SONARIUM_ARTWORK_URL);
        assert_eq!(activity["buttons"][0]["label"], "Get Sonarium");
        assert_eq!(activity["buttons"][0]["url"], "https://sonariumapp.github.io/");
        assert!(activity["assets"]["large_url"]
            .as_str()
            .unwrap()
            .starts_with("https://musicbrainz.org/search?query=release"));
        assert!(activity["details_url"]
            .as_str()
            .unwrap()
            .starts_with("https://musicbrainz.org/search?query=release"));
        assert!(activity["state_url"]
            .as_str()
            .unwrap()
            .starts_with("https://musicbrainz.org/search?query=artist"));
        assert_eq!(activity["timestamps"]["start"], 1_699_999_990);
        assert_eq!(activity["timestamps"]["end"], 1_700_000_190);
        assert!(activity.get("listeningStats").is_none());
        assert!(activity.to_string().to_lowercase().find("paused").is_none());
    }

    #[test]
    fn paused_activity_keeps_artist_only_without_timestamps() {
        let activity = build_activity_at(
            &track(),
            false,
            10_000,
            1_700_000_000,
            LinkService::MusicBrainz,
            None,
        );
        assert_eq!(activity["details"], "Song");
        assert_eq!(activity["state"], "Artist");
        assert!(activity.get("timestamps").is_none());
        assert!(!activity.to_string().to_lowercase().contains("paused"));
    }

    #[test]
    fn supports_discogs_and_off_link_services() {
        let discogs = build_activity_at(&track(), true, 0, 1_700_000_000, LinkService::Discogs, None);
        assert!(discogs["state_url"]
            .as_str()
            .unwrap()
            .starts_with("https://www.discogs.com/search/?q=Artist&type=artist"));
        assert!(discogs["assets"]["large_url"]
            .as_str()
            .unwrap()
            .contains("type=release"));
        assert_eq!(discogs["details_url"], discogs["assets"]["large_url"]);

        let musicbrainz =
            build_activity_at(&track(), true, 0, 1_700_000_000, LinkService::MusicBrainz, None);
        assert!(musicbrainz["details_url"]
            .as_str()
            .unwrap()
            .contains("musicbrainz.org"));

        let off = build_activity_at(&track(), true, 0, 1_700_000_000, LinkService::Off, None);
        assert!(off.get("details_url").is_none());
        assert!(off.get("state_url").is_none());
        assert!(off["assets"].get("large_url").is_none());
    }

    #[test]
    fn drops_overlong_links_instead_of_truncating_them() {
        let mut long = track();
        long.title = "x".repeat(200);
        long.album = String::new();
        let activity = build_activity_at(&long, true, 0, 1_700_000_000, LinkService::MusicBrainz, None);
        assert_eq!(
            activity["details"].as_str().unwrap().chars().count(),
            MAX_TEXT_LENGTH
        );
        assert!(activity["details"].as_str().unwrap().ends_with('…'));
        assert!(activity.get("details_url").is_none());
        assert!(activity.get("state_url").is_some());
    }

    #[test]
    fn normalizes_long_text_buttons_and_drops_invalid_ones() {
        let buttons = vec![
            PresenceButton {
                label: "  Get\nSonarium  ".into(),
                url: "https://sonariumapp.github.io/".into(),
            },
            PresenceButton {
                label: "y".repeat(60),
                url: "https://example.com/two".into(),
            },
            PresenceButton {
                label: "Duplicate".into(),
                url: "https://sonariumapp.github.io/".into(),
            },
            PresenceButton {
                label: "Get Sonarium".into(),
                url: "https://sonariumapp.github.io/".into(),
            },
            PresenceButton {
                label: "Bad".into(),
                url: "javascript:alert(1)".into(),
            },
            PresenceButton {
                label: "".into(),
                url: "https://example.com/empty-label".into(),
            },
            PresenceButton {
                label: "Long URL".into(),
                url: format!("https://example.com/{}", "a".repeat(600)),
            },
        ];
        let mut track = track();
        track.title = "  Long\n\ttitle  ".into();
        track.artist = "A".repeat(200);
        track.album = "B".repeat(200);
        let long_url = format!("https://example.com/{}", "a".repeat(300));
        let activity = build_activity(&ActivityInput {
            title: &track.title,
            artist: &track.artist,
            album: Some(&track.album),
            artwork_url: Some("https://cdn.example/art.jpg"),
            details_url: Some("https://example.com/track"),
            state_url: Some("https://example.com/a\u{7}b"),
            large_url: Some(long_url.as_str()),
            start_timestamp: Some(20),
            end_timestamp: Some(10),
            buttons: &buttons,
        });
        assert_eq!(activity["details"], "Long title");
        assert_eq!(
            activity["state"].as_str().unwrap().chars().count(),
            MAX_TEXT_LENGTH
        );
        assert!(activity["state"].as_str().unwrap().ends_with('…'));
        assert_eq!(
            activity["assets"]["large_text"]
                .as_str()
                .unwrap()
                .chars()
                .count(),
            MAX_TEXT_LENGTH
        );
        assert_eq!(
            activity["assets"]["large_image"],
            "https://cdn.example/art.jpg"
        );
        assert_eq!(activity["details_url"], "https://example.com/track");
        assert!(activity.get("state_url").is_none());
        assert!(activity["assets"].get("large_url").is_none());
        assert_eq!(activity["timestamps"]["start"], 20);
        assert!(activity["timestamps"].get("end").is_none());

        let buttons = activity["buttons"].as_array().unwrap();
        assert_eq!(buttons.len(), 2);
        assert_eq!(buttons[0]["label"], "Get Sonarium");
        assert_eq!(buttons[0]["url"], "https://sonariumapp.github.io/");
        assert_eq!(
            buttons[1]["label"].as_str().unwrap().chars().count(),
            MAX_BUTTON_LABEL_LENGTH
        );
        assert!(buttons[1]["label"].as_str().unwrap().ends_with('…'));
        assert_eq!(buttons[1]["url"], "https://example.com/two");
    }

    #[test]
    fn validates_timestamps_and_falls_back_for_empty_metadata() {
        let long_url = "https://example.com/".repeat(20);
        let activity = build_activity(&ActivityInput {
            title: "   ",
            artist: "\n",
            album: Some("  "),
            artwork_url: Some("https://127.0.0.1/art.jpg"), // loopback fails Discord's media proxy
            details_url: Some(long_url.as_str()),
            state_url: None,
            large_url: None,
            start_timestamp: Some(0),
            end_timestamp: Some(50),
            buttons: &[],
        });
        assert_eq!(activity["name"], "Sonarium");
        assert_eq!(activity["details"], "Unknown track");
        assert_eq!(activity["state"], "Unknown artist");
        assert_eq!(activity["assets"]["large_text"], "Sonarium");
        assert_eq!(activity["assets"]["large_image"], SONARIUM_ARTWORK_URL);
        assert!(activity.get("timestamps").is_none());

        let public_art = build_activity(&ActivityInput {
            title: "Song",
            artist: "Artist",
            album: Some("Album"),
            artwork_url: Some("https://is1-ssl.mzstatic.com/image/thumb/Music/a/600x600bb.jpg"),
            details_url: None,
            state_url: None,
            large_url: None,
            start_timestamp: None,
            end_timestamp: None,
            buttons: &[],
        });
        assert_eq!(
            public_art["assets"]["large_image"],
            "https://is1-ssl.mzstatic.com/image/thumb/Music/a/600x600bb.jpg"
        );

        let valid = build_activity(&ActivityInput {
            title: "Song",
            artist: "Artist",
            album: None,
            artwork_url: None,
            details_url: None,
            state_url: None,
            large_url: None,
            start_timestamp: Some(100),
            end_timestamp: Some(120),
            buttons: &[],
        });
        assert_eq!(valid["assets"]["large_image"], SONARIUM_ARTWORK_URL);
        assert_eq!(valid["timestamps"]["start"], 100);
        assert_eq!(valid["timestamps"]["end"], 120);
    }

    #[test]
    fn retry_delays_stay_responsive_and_bounded() {
        assert_eq!(retry_delay(0), Duration::from_secs(1));
        assert_eq!(retry_delay(1), Duration::from_secs(2));
        assert_eq!(retry_delay(2), Duration::from_secs(4));
        assert_eq!(retry_delay(3), Duration::from_secs(5));
        assert_eq!(retry_delay(99), Duration::from_secs(5));
    }

    #[cfg(unix)]
    fn read_test_frame(
        stream: &mut std::os::unix::net::UnixStream,
    ) -> Result<(u32, Value), String> {
        let mut header = [0u8; 8];
        stream.read_exact(&mut header).map_err(|e| e.to_string())?;
        let opcode = u32::from_le_bytes(header[0..4].try_into().unwrap());
        let length = u32::from_le_bytes(header[4..8].try_into().unwrap()) as usize;
        let mut body = vec![0u8; length];
        stream.read_exact(&mut body).map_err(|e| e.to_string())?;
        let value = serde_json::from_slice(&body).map_err(|e| e.to_string())?;
        Ok((opcode, value))
    }

    #[cfg(unix)]
    fn write_test_frame(
        stream: &mut std::os::unix::net::UnixStream,
        opcode: u32,
        payload: &Value,
    ) -> Result<(), String> {
        let body = serde_json::to_vec(payload).map_err(|e| e.to_string())?;
        stream
            .write_all(&opcode.to_le_bytes())
            .map_err(|e| e.to_string())?;
        stream
            .write_all(&(body.len() as u32).to_le_bytes())
            .map_err(|e| e.to_string())?;
        stream.write_all(&body).map_err(|e| e.to_string())
    }

    #[cfg(unix)]
    fn serve_one_activity(listener: std::os::unix::net::UnixListener) -> JoinHandle<Value> {
        thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let (opcode, handshake) = read_test_frame(&mut stream).unwrap();
            assert_eq!(opcode, 0);
            assert_eq!(handshake["client_id"], DISCORD_APP_ID);
            write_test_frame(
                &mut stream,
                1,
                &json!({ "cmd": "DISPATCH", "evt": "READY", "data": {} }),
            )
            .unwrap();
            let (opcode, frame) = read_test_frame(&mut stream).unwrap();
            assert_eq!(opcode, 1);
            assert_eq!(frame["cmd"], "SET_ACTIVITY");
            frame
        })
    }

    #[cfg(unix)]
    #[test]
    fn reconnects_and_publishes_latest_activity_after_discord_restarts() {
        use std::os::unix::net::UnixListener;

        let directory = tempfile::tempdir().unwrap();
        let socket = directory.path().join("discord-ipc-0");
        let listener = UnixListener::bind(&socket).unwrap();
        let server = serve_one_activity(listener);

        let mut state = DiscordState::new();
        let first = json!({ "details": "First" });
        assert!(publish_activity(&mut state, &first, || {
            ipc::Connection::connect_path(DISCORD_APP_ID, &socket)
        }));
        let received = server.join().unwrap();
        assert_eq!(received["args"]["activity"]["details"], "First");

        let deadline = Instant::now() + Duration::from_secs(3);
        while state
            .connection
            .as_ref()
            .is_some_and(|connection| connection.is_connected())
            && Instant::now() < deadline
        {
            thread::sleep(Duration::from_millis(20));
        }
        assert!(!state.connection.as_ref().unwrap().is_connected());

        std::fs::remove_file(&socket).unwrap();
        let listener = UnixListener::bind(&socket).unwrap();
        let server = serve_one_activity(listener);
        let second = json!({ "details": "Second" });
        assert!(publish_activity(&mut state, &second, || {
            ipc::Connection::connect_path(DISCORD_APP_ID, &socket)
        }));
        let received = server.join().unwrap();
        assert_eq!(received["args"]["activity"]["details"], "Second");
    }

    #[test]
    fn failed_publish_backs_off_before_retrying() {
        let mut state = DiscordState::new();
        let activity = json!({});
        assert!(!publish_activity(&mut state, &activity, || {
            Err(ipc::IpcError("no discord".into()))
        }));
        assert!(state.retry_remaining(Instant::now()).is_some());
        let calls = std::cell::Cell::new(0);
        assert!(!publish_activity(&mut state, &activity, || {
            calls.set(calls.get() + 1);
            Err(ipc::IpcError("no discord".into()))
        }));
        assert_eq!(calls.get(), 0);
    }
}
