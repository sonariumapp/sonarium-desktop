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

        let Some(track) = track else {
            let _ = with_connection(&mut slot, |c| c.clear_activity());
            return;
        };

        let activity = build_activity(track, playing, position_ms);
        let _ = with_connection(&mut slot, |c| c.set_activity(Some(&activity)));
    }

    pub fn clear(&self) {
        let mut slot = match self.connection.lock() {
            Ok(slot) => slot,
            Err(_) => return,
        };
        let _ = with_connection(&mut slot, |c| c.clear_activity());
    }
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

    let mut assets = serde_json::Map::new();
    let album_text = track.album.trim();
    if !album_text.is_empty() {
        assets.insert("large_text".to_string(), Value::String(album_text.to_string()));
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
