use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde_json::{json, Value};
use tauri::{command, Manager, State};

mod ipc;

const DISCORD_APP_ID: &str = "1038970224050962582";
const MAX_TEXT_LENGTH: usize = 128;
const MAX_BUTTON_LABEL_LENGTH: usize = 32;
const MAX_FIELD_URL_LENGTH: usize = 256;
const MAX_BUTTON_URL_LENGTH: usize = 512;
const MAX_BUTTONS: usize = 2;
const MAX_RETRY_DOUBLINGS: u32 = 3;
const MAX_RETRY_MS: u64 = 5_000;

struct DiscordInner {
    connection: Option<ipc::Connection>,
    failed_connects: u32,
    last_failure: Option<Instant>,
}

impl DiscordInner {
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

pub struct DiscordState {
    inner: Mutex<DiscordInner>,
}

fn retry_delay(failed_connects: u32) -> Duration {
    let doublings = failed_connects.min(MAX_RETRY_DOUBLINGS);
    let millis = 1_000u64.saturating_mul(1u64 << doublings);
    Duration::from_millis(millis.min(MAX_RETRY_MS))
}

fn publish_activity(
    state: &mut DiscordInner,
    activity: &Value,
    connect: impl FnOnce() -> Result<ipc::Connection, ipc::IpcError>,
) -> Result<bool, String> {
    if let Some(connection) = state.connection.as_ref() {
        if connection.is_connected() {
            match connection.set_activity(Some(activity)) {
                Ok(()) => {
                    state.record_success();
                    return Ok(false);
                }
                Err(error) => {
                    log::debug!("discord ipc call failed, reconnecting: {error}");
                }
            }
        }
    }

    if let Some(remaining) = state.retry_remaining(Instant::now()) {
        return Err(format!(
            "discord ipc reconnect delayed for {}ms",
            remaining.as_millis()
        ));
    }

    if let Some(previous) = state.connection.take() {
        previous.close();
    }

    let connection = match connect() {
        Ok(connection) => connection,
        Err(error) => {
            state.record_failure();
            return Err(error.to_string());
        }
    };

    if let Err(error) = connection.set_activity(Some(activity)) {
        connection.close();
        state.record_failure();
        return Err(error.to_string());
    }

    state.connection = Some(connection);
    state.record_success();
    Ok(true)
}

pub fn init_discord(app_handle: tauri::AppHandle) {
    app_handle.manage(DiscordState {
        inner: Mutex::new(DiscordInner::new()),
    });
}

#[command]
#[specta::specta]
pub fn discord_connect(state: State<'_, DiscordState>) -> Result<(), String> {
    let mut inner = state
        .inner
        .lock()
        .map_err(|_| "discord state lock is poisoned".to_string())?;

    if inner
        .connection
        .as_ref()
        .is_some_and(|connection| connection.is_connected())
    {
        return Ok(());
    }

    if let Some(previous) = inner.connection.take() {
        previous.close();
    }

    let connection = match ipc::Connection::connect(DISCORD_APP_ID) {
        Ok(connection) => connection,
        Err(error) => {
            inner.record_failure();
            return Err(error.to_string());
        }
    };
    inner.connection = Some(connection);
    inner.record_success();
    Ok(())
}

#[command]
#[specta::specta]
pub fn discord_disconnect(state: State<'_, DiscordState>) -> Result<(), String> {
    let mut inner = state
        .inner
        .lock()
        .map_err(|_| "discord state lock is poisoned".to_string())?;

    if let Some(connection) = inner.connection.take() {
        let _ = connection.clear_activity();
        connection.close();
    }
    inner.record_success();

    Ok(())
}

#[derive(Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct TrackPresenceButton {
    label: String,
    url: String,
}

#[derive(Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct TrackPresence {
    title: String,
    artist: String,
    album: Option<String>,
    artwork_url: Option<String>,
    track_url: Option<String>,
    artist_url: Option<String>,
    album_url: Option<String>,
    buttons: Option<Vec<TrackPresenceButton>>,
    #[specta(type = Option<specta_typescript::Number<i64>>)]
    start_timestamp: Option<i64>,
    #[specta(type = Option<specta_typescript::Number<i64>>)]
    end_timestamp: Option<i64>,
}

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

fn public_web_url(url: &str, max_len: usize) -> Option<String> {
    let trimmed = url.trim();
    if trimmed.is_empty() || trimmed.chars().count() > max_len {
        return None;
    }
    if trimmed
        .chars()
        .any(|ch| ch.is_whitespace() || ch.is_control())
    {
        return None;
    }
    let parsed = url::Url::parse(trimmed).ok()?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return None;
    }
    let host = parsed
        .host_str()?
        .trim_matches(|ch| ch == '[' || ch == ']')
        .to_ascii_lowercase();
    if host == "localhost"
        || host == "127.0.0.1"
        || host == "::1"
        || host == "0.0.0.0"
        || host.ends_with(".localhost")
    {
        return None;
    }
    Some(trimmed.to_string())
}

fn public_image_url(url: &str) -> Option<String> {
    let trimmed = url.trim();
    if trimmed.is_empty() || trimmed.chars().count() > MAX_BUTTON_URL_LENGTH {
        return None;
    }
    if trimmed
        .chars()
        .any(|ch| ch.is_whitespace() || ch.is_control())
    {
        return None;
    }
    if trimmed.to_ascii_lowercase().starts_with("mp:") {
        return Some(trimmed.to_string());
    }
    public_web_url(trimmed, MAX_BUTTON_URL_LENGTH)
}

fn timestamp_bounds(start: Option<i64>, end: Option<i64>) -> (Option<i64>, Option<i64>) {
    let Some(start) = start.filter(|value| *value > 0) else {
        return (None, None);
    };
    let end = end.filter(|value| *value > start);
    (Some(start), end)
}

fn normalize_buttons(buttons: Option<&[TrackPresenceButton]>) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let Some(buttons) = buttons else {
        return out;
    };
    for button in buttons {
        if out.len() >= MAX_BUTTONS {
            break;
        }
        let label = compact_text(&button.label, MAX_BUTTON_LABEL_LENGTH);
        if label.is_empty() {
            continue;
        }
        let Some(url) = public_web_url(&button.url, MAX_BUTTON_URL_LENGTH) else {
            continue;
        };
        if out.iter().any(|(l, u)| *l == label && *u == url) {
            continue;
        }
        out.push((label, url));
    }
    out
}

fn build_activity(track: &TrackPresence) -> Value {
    let title = compact_text(&track.title, MAX_TEXT_LENGTH);
    let title = if title.is_empty() {
        "Unknown track".to_string()
    } else {
        title
    };
    let artist = compact_text(&track.artist, MAX_TEXT_LENGTH);
    let artist = if artist.is_empty() {
        "Unknown artist".to_string()
    } else {
        artist
    };

    let mut activity = json!({
        "type": 2,
        "details": title,
        "state": artist,
        "instance": true,
    });

    if let Some(url) = track
        .track_url
        .as_deref()
        .and_then(|url| public_web_url(url, MAX_FIELD_URL_LENGTH))
    {
        activity["details_url"] = Value::String(url);
    }
    if let Some(url) = track
        .artist_url
        .as_deref()
        .and_then(|url| public_web_url(url, MAX_FIELD_URL_LENGTH))
    {
        activity["state_url"] = Value::String(url);
    }

    let mut assets = serde_json::Map::new();
    if let Some(url) = track.artwork_url.as_deref().and_then(public_image_url) {
        // Discord fetches this URL itself. Loopback and local asset URLs are
        // not reachable from Discord, so they are skipped instead of showing
        // a broken image. No small image is set: the album art is the whole
        // presence, without an app logo badge.
        assets.insert("large_image".to_string(), Value::String(url));
    }
    let album = track
        .album
        .as_deref()
        .map(|album| compact_text(album, MAX_TEXT_LENGTH))
        .unwrap_or_default();
    if !album.is_empty() {
        assets.insert("large_text".to_string(), Value::String(album));
    }
    if let Some(url) = track
        .album_url
        .as_deref()
        .and_then(|url| public_web_url(url, MAX_FIELD_URL_LENGTH))
    {
        assets.insert("large_url".to_string(), Value::String(url));
    }
    if !assets.is_empty() {
        activity["assets"] = Value::Object(assets);
    }

    let (start, end) = timestamp_bounds(track.start_timestamp, track.end_timestamp);
    if let Some(start) = start {
        let mut timestamps = serde_json::Map::new();
        timestamps.insert("start".to_string(), json!(start));
        if let Some(end) = end {
            timestamps.insert("end".to_string(), json!(end));
        }
        activity["timestamps"] = Value::Object(timestamps);
    }

    let buttons = normalize_buttons(track.buttons.as_deref());
    if !buttons.is_empty() {
        let payload = buttons
            .iter()
            .map(|(label, url)| json!({ "label": label, "url": url }))
            .collect::<Vec<_>>();
        activity["buttons"] = Value::Array(payload);
    }

    activity
}

#[command]
#[specta::specta]
pub fn discord_set_activity(
    state: State<'_, DiscordState>,
    track: TrackPresence,
) -> Result<bool, String> {
    let mut inner = state
        .inner
        .lock()
        .map_err(|_| "discord state lock is poisoned".to_string())?;
    let activity = build_activity(&track);

    publish_activity(&mut inner, &activity, || {
        ipc::Connection::connect(DISCORD_APP_ID)
    })
}

#[command]
#[specta::specta]
pub fn discord_clear_activity(state: State<'_, DiscordState>) -> Result<bool, String> {
    let mut inner = state
        .inner
        .lock()
        .map_err(|_| "discord state lock is poisoned".to_string())?;

    // Do not launch a connection just to clear a presence that cannot exist
    // while Discord is not running. Drop a dead connection and let the next
    // set_activity reconnect.
    let Some(connection) = inner.connection.as_ref() else {
        return Ok(false);
    };
    if !connection.is_connected() {
        if let Some(previous) = inner.connection.take() {
            previous.close();
        }
        return Ok(false);
    }
    if connection.clear_activity().is_err() {
        if let Some(previous) = inner.connection.take() {
            previous.close();
        }
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track() -> TrackPresence {
        TrackPresence {
            title: "Song".into(),
            artist: "Artist".into(),
            album: Some("Album".into()),
            artwork_url: Some("https://example.com/cover.jpg".into()),
            track_url: Some("https://musicbrainz.org/search?query=release&type=release".into()),
            artist_url: Some("https://musicbrainz.org/search?query=artist&type=artist".into()),
            album_url: Some("https://musicbrainz.org/search?query=release&type=release".into()),
            buttons: None,
            start_timestamp: Some(10),
            end_timestamp: Some(20),
        }
    }

    #[test]
    fn activity_has_listening_type_and_timestamps() {
        let activity = build_activity(&track());
        assert_eq!(activity["type"], 2);
        assert_eq!(activity["details"], "Song");
        assert_eq!(activity["state"], "Artist");
        assert_eq!(activity["timestamps"]["start"], 10);
        assert_eq!(activity["timestamps"]["end"], 20);
        assert_eq!(activity["assets"]["large_text"], "Album");
        assert!(activity["assets"].get("small_image").is_none());
    }

    #[test]
    fn local_artwork_is_not_sent_to_discord() {
        let mut presence = track();
        presence.artwork_url = Some("http://127.0.0.1:9000/cover.jpg".into());
        let activity = build_activity(&presence);
        assert!(activity["assets"].get("large_image").is_none());

        presence.artwork_url = Some("asset://localhost/cover.jpg".into());
        assert!(build_activity(&presence)["assets"]
            .get("large_image")
            .is_none());

        presence.artwork_url = Some("https://cdn.example.com/cover.jpg".into());
        assert_eq!(
            build_activity(&presence)["assets"]["large_image"],
            "https://cdn.example.com/cover.jpg"
        );
    }

    #[test]
    fn entity_links_are_emitted_and_local_links_are_rejected() {
        let activity = build_activity(&track());
        assert_eq!(
            activity["details_url"],
            "https://musicbrainz.org/search?query=release&type=release"
        );
        assert_eq!(
            activity["state_url"],
            "https://musicbrainz.org/search?query=artist&type=artist"
        );
        assert_eq!(
            activity["assets"]["large_url"],
            "https://musicbrainz.org/search?query=release&type=release"
        );

        let mut presence = track();
        presence.track_url = Some("javascript:alert(1)".into());
        presence.artist_url = Some("http://127.0.0.1/link".into());
        presence.album_url = Some(format!("https://example.com/{}", "a".repeat(300)));
        let activity = build_activity(&presence);
        assert!(activity.get("details_url").is_none());
        assert!(activity.get("state_url").is_none());
        assert!(activity["assets"].get("large_url").is_none());
    }

    #[test]
    fn compacts_and_fits_text_and_buttons() {
        let mut presence = track();
        presence.title = format!("  Long\n\ttitle {}  ", "x".repeat(200));
        presence.artist = "A".repeat(200);
        presence.album = Some("  Album\nname  ".into());
        presence.buttons = Some(vec![
            TrackPresenceButton {
                label: "  Get\nSonarium  ".into(),
                url: "https://sonariumapp.github.io/".into(),
            },
            TrackPresenceButton {
                label: "y".repeat(60),
                url: "https://example.com/two".into(),
            },
            TrackPresenceButton {
                label: "Duplicate".into(),
                url: "https://sonariumapp.github.io/".into(),
            },
            TrackPresenceButton {
                label: "Bad".into(),
                url: "javascript:alert(1)".into(),
            },
            TrackPresenceButton {
                label: "Too long".into(),
                url: format!("https://example.com/{}", "a".repeat(600)),
            },
        ]);
        let activity = build_activity(&presence);
        let details = activity["details"].as_str().unwrap();
        assert_eq!(details.chars().count(), MAX_TEXT_LENGTH);
        assert!(details.starts_with("Long title "));
        assert!(details.ends_with('…'));
        assert_eq!(
            activity["state"].as_str().unwrap().chars().count(),
            MAX_TEXT_LENGTH
        );
        assert_eq!(activity["assets"]["large_text"], "Album name");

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
    fn validates_urls_and_timestamps() {
        assert!(public_web_url("https://example.com/a", MAX_FIELD_URL_LENGTH).is_some());
        assert!(public_web_url("HTTP://example.com/a", MAX_FIELD_URL_LENGTH).is_some());
        assert!(public_web_url("ftp://example.com/a", MAX_FIELD_URL_LENGTH).is_none());
        assert!(public_web_url("https://example.com/a b", MAX_FIELD_URL_LENGTH).is_none());
        assert!(public_web_url("https://example.com/a\u{0}b", MAX_FIELD_URL_LENGTH).is_none());
        assert!(public_web_url("https://", MAX_FIELD_URL_LENGTH).is_none());
        let long_url = format!("https://example.com/{}", "a".repeat(300));
        assert!(public_web_url(&long_url, MAX_FIELD_URL_LENGTH).is_none());
        assert!(public_web_url(&long_url, MAX_BUTTON_URL_LENGTH).is_some());

        let mut presence = track();
        presence.start_timestamp = Some(20);
        presence.end_timestamp = Some(10);
        let activity = build_activity(&presence);
        assert_eq!(activity["timestamps"]["start"], 20);
        assert!(activity["timestamps"].get("end").is_none());

        presence.start_timestamp = Some(0);
        presence.end_timestamp = None;
        assert!(build_activity(&presence).get("timestamps").is_none());
    }

    #[test]
    fn retry_delays_stay_responsive_and_bounded() {
        assert_eq!(retry_delay(0), Duration::from_secs(1));
        assert_eq!(retry_delay(1), Duration::from_secs(2));
        assert_eq!(retry_delay(2), Duration::from_secs(4));
        assert_eq!(retry_delay(3), Duration::from_secs(5));
        assert_eq!(retry_delay(99), Duration::from_secs(5));
    }

    #[test]
    fn empty_fields_fall_back() {
        let activity = build_activity(&TrackPresence {
            title: "".into(),
            artist: "".into(),
            album: None,
            artwork_url: None,
            track_url: None,
            artist_url: None,
            album_url: None,
            buttons: None,
            start_timestamp: None,
            end_timestamp: None,
        });

        assert_eq!(activity["details"], "Unknown track");
        assert_eq!(activity["state"], "Unknown artist");
        assert!(activity.get("assets").is_none());
        assert!(activity.get("timestamps").is_none());
    }
}
