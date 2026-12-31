//! Minimal Discord Rich Presence for the GPUI shell.
//! Ported from the Tauri desktop Discord integration (same IPC protocol).

#[path = "discord_ipc.rs"]
mod ipc;

use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

use crate::library::Track;

const DISCORD_APP_ID: &str = "1038970224050962582";

pub struct DiscordPresence {
    connection: Mutex<Option<ipc::Connection>>,
    pub enabled: bool,
}

impl DiscordPresence {
    pub fn new(enabled: bool) -> Self {
        Self {
            connection: Mutex::new(None),
            enabled,
        }
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
        if !enabled {
            self.disconnect();
        }
    }

    pub fn disconnect(&self) {
        let mut slot = match self.connection.lock() {
            Ok(slot) => slot,
            Err(_) => return,
        };
        if let Some(connection) = slot.take() {
            let _ = connection.clear_activity();
            connection.close();
        }
    }

    pub fn update(&self, track: Option<&Track>, playing: bool, position_ms: u64) {
        if !self.enabled {
            return;
        }
        let mut slot = match self.connection.lock() {
            Ok(slot) => slot,
            Err(_) => return,
        };
        apply_activity(&mut slot, track, playing, position_ms);
    }

    /// Reconnect and republish the current playback state if the Discord IPC
    /// connection dropped (client quit, crashed, or was reopened).
    pub fn refresh_if_disconnected(
        &self,
        track: Option<&Track>,
        playing: bool,
        position_ms: u64,
    ) {
        if !self.enabled {
            return;
        }
        let mut slot = match self.connection.lock() {
            Ok(slot) => slot,
            Err(_) => return,
        };
        if slot.as_ref().is_some_and(|connection| connection.is_connected()) {
            return;
        }
        apply_activity(&mut slot, track, playing, position_ms);
    }

    pub fn clear(&self) {
        let mut slot = match self.connection.lock() {
            Ok(slot) => slot,
            Err(_) => return,
        };
        clear_connection(&mut slot);
    }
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
    slot: &mut Option<ipc::Connection>,
    track: Option<&Track>,
    playing: bool,
    position_ms: u64,
) {
    let Some(track) = track else {
        clear_connection(slot);
        return;
    };
    let activity = build_activity(track, playing, position_ms);
    let _ = with_connection(slot, |c| c.set_activity(Some(&activity)));
}

fn with_connection<T>(
    slot: &mut Option<ipc::Connection>,
    operation: impl Fn(&ipc::Connection) -> Result<T, ipc::IpcError>,
) -> Result<T, String> {
    if let Some(connection) = slot.as_ref() {
        if connection.is_connected() {
            match operation(connection) {
                Ok(value) => return Ok(value),
                Err(_) => {
                    // reconnect below
                }
            }
        }
    }

    if let Some(previous) = slot.take() {
        previous.close();
    }

    let connection = ipc::Connection::connect(DISCORD_APP_ID).map_err(|error| error.to_string())?;
    let value = operation(&connection).map_err(|error| error.to_string())?;
    *slot = Some(connection);
    Ok(value)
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

fn musicbrainz_link(query: &str, kind: &str) -> Option<String> {
    let url = format!(
        "https://musicbrainz.org/search?query={}&type={kind}",
        encode_component(query)
    );
    if url.len() <= 256 {
        Some(url)
    } else {
        None
    }
}

fn entity_links(track: &Track) -> (Option<String>, Option<String>, Option<String>) {
    let artist = track.artist.replace(char::is_whitespace, " ").trim().to_string();
    let album = track.album.replace(char::is_whitespace, " ").trim().to_string();
    let title = track.title.replace(char::is_whitespace, " ").trim().to_string();
    let artist_url = if artist.is_empty() {
        None
    } else {
        musicbrainz_link(
            &format!("artist:\"{}\"", escape_query_value(&artist)),
            "artist",
        )
    };
    let album_url = if album.is_empty() {
        None
    } else {
        let query = if artist.is_empty() {
            format!("release:\"{}\"", escape_query_value(&album))
        } else {
            format!(
                "release:\"{}\" AND artist:\"{}\"",
                escape_query_value(&album),
                escape_query_value(&artist)
            )
        };
        musicbrainz_link(&query, "release")
    };
    let recording_url = if title.is_empty() {
        None
    } else {
        let query = if artist.is_empty() {
            format!("recording:\"{}\"", escape_query_value(&title))
        } else {
            format!(
                "recording:\"{}\" AND artist:\"{}\"",
                escape_query_value(&title),
                escape_query_value(&artist)
            )
        };
        musicbrainz_link(&query, "recording")
    };
    (artist_url, album_url.clone(), album_url.or(recording_url))
}

fn build_activity(track: &Track, playing: bool, position_ms: u64) -> Value {
    let title = if track.title.trim().is_empty() {
        "Unknown track"
    } else {
        track.title.trim()
    };
    let artist = if track.artist.trim().is_empty() {
        "Unknown artist"
    } else {
        track.artist.trim()
    };

    let mut activity = json!({
        "type": 2,
        "details": title,
        "state": artist,
        "instance": true,
    });

    let (artist_url, album_url, track_url) = entity_links(track);
    if let Some(url) = track_url {
        activity["details_url"] = Value::String(url);
    }
    if let Some(url) = artist_url {
        activity["state_url"] = Value::String(url);
    }

    let mut assets = serde_json::Map::new();
    let album_text = track.album.trim();
    if !album_text.is_empty() {
        assets.insert("large_text".to_string(), Value::String(album_text.to_string()));
    }
    if let Some(url) = album_url {
        assets.insert("large_url".to_string(), Value::String(url));
    }
    if !assets.is_empty() {
        activity["assets"] = Value::Object(assets);
    }

    if playing {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as i64;
        let start = now - (position_ms / 1000) as i64;
        let mut timestamps = serde_json::Map::new();
        timestamps.insert("start".to_string(), json!(start));
        if track.duration_ms > 0 {
            let end = start + (track.duration_ms / 1000) as i64;
            timestamps.insert("end".to_string(), json!(end));
        }
        activity["timestamps"] = Value::Object(timestamps);
    }

    activity
}
