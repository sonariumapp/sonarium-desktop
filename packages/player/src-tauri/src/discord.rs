use std::sync::Mutex;

use serde::Deserialize;
use serde_json::{json, Value};
use tauri::{command, Manager, State};

mod ipc;

const DISCORD_APP_ID: &str = "1038970224050962582";

pub struct DiscordState {
    connection: Mutex<Option<ipc::Connection>>,
}

fn with_connection<T>(
    slot: &mut Option<ipc::Connection>,
    operation: impl Fn(&ipc::Connection) -> Result<T, ipc::IpcError>,
) -> Result<(T, bool), String> {
    if let Some(connection) = slot.as_ref() {
        if connection.is_connected() {
            match operation(connection) {
                Ok(value) => return Ok((value, false)),
                Err(error) => {
                    log::debug!("discord ipc call failed, reconnecting: {error}");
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
    Ok((value, true))
}

pub fn init_discord(app_handle: tauri::AppHandle) {
    app_handle.manage(DiscordState {
        connection: Mutex::new(None),
    });
}

#[command]
#[specta::specta]
pub fn discord_connect(state: State<'_, DiscordState>) -> Result<(), String> {
    let mut slot = state
        .connection
        .lock()
        .map_err(|_| "discord state lock is poisoned".to_string())?;

    if slot.as_ref().is_some_and(|connection| connection.is_connected()) {
        return Ok(());
    }

    if let Some(previous) = slot.take() {
        previous.close();
    }

    let connection = ipc::Connection::connect(DISCORD_APP_ID).map_err(|error| error.to_string())?;
    *slot = Some(connection);
    Ok(())
}

#[command]
#[specta::specta]
pub fn discord_disconnect(state: State<'_, DiscordState>) -> Result<(), String> {
    let mut slot = state
        .connection
        .lock()
        .map_err(|_| "discord state lock is poisoned".to_string())?;

    if let Some(connection) = slot.take() {
        let _ = connection.clear_activity();
        connection.close();
    }

    Ok(())
}

#[derive(Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct TrackPresence {
    title: String,
    artist: String,
    album: Option<String>,
    artwork_url: Option<String>,
    #[specta(type = Option<specta_typescript::Number<i64>>)]
    start_timestamp: Option<i64>,
    #[specta(type = Option<specta_typescript::Number<i64>>)]
    end_timestamp: Option<i64>,
}

fn public_image_url(url: &str) -> bool {
    let url = url.trim().to_lowercase();
    if url.starts_with("mp:") {
        return true;
    }
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return false;
    }
    !url.contains("127.0.0.1")
        && !url.contains("localhost")
        && !url.contains("[::1]")
        && !url.contains("://0.0.0.0")
}

fn build_activity(track: &TrackPresence) -> Value {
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
    if let Some(url) = track
        .artwork_url
        .as_deref()
        .filter(|url| public_image_url(url))
    {
        // Discord fetches this URL itself. Loopback and local asset URLs are
        // not reachable from Discord, so they are skipped instead of showing
        // a broken image. No small image is set: the album art is the whole
        // presence, without an app logo badge.
        assets.insert("large_image".to_string(), Value::String(url.to_string()));
    }
    if let Some(album) = track.album.as_deref().filter(|album| !album.is_empty()) {
        assets.insert("large_text".to_string(), Value::String(album.to_string()));
    }
    if !assets.is_empty() {
        activity["assets"] = Value::Object(assets);
    }

    let mut timestamps = serde_json::Map::new();
    if let Some(start) = track.start_timestamp {
        timestamps.insert("start".to_string(), json!(start));
    }
    if let Some(end) = track.end_timestamp {
        timestamps.insert("end".to_string(), json!(end));
    }
    if !timestamps.is_empty() {
        activity["timestamps"] = Value::Object(timestamps);
    }

    activity
}

#[command]
#[specta::specta]
pub fn discord_set_activity(
    state: State<'_, DiscordState>,
    track: TrackPresence,
) -> Result<bool, String> {
    let mut slot = state
        .connection
        .lock()
        .map_err(|_| "discord state lock is poisoned".to_string())?;
    let activity = build_activity(&track);

    let (_, reconnected) = with_connection(&mut slot, |connection| {
        connection.set_activity(Some(&activity))
    })?;

    Ok(reconnected)
}

#[command]
#[specta::specta]
pub fn discord_clear_activity(state: State<'_, DiscordState>) -> Result<bool, String> {
    let mut slot = state
        .connection
        .lock()
        .map_err(|_| "discord state lock is poisoned".to_string())?;

    let (_, reconnected) =
        with_connection(&mut slot, |connection| connection.clear_activity())?;

    Ok(reconnected)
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
        assert!(build_activity(&presence)["assets"].get("large_image").is_none());

        presence.artwork_url = Some("https://cdn.example.com/cover.jpg".into());
        assert_eq!(
            build_activity(&presence)["assets"]["large_image"],
            "https://cdn.example.com/cover.jpg"
        );
    }

    #[test]
    fn empty_fields_fall_back() {
        let activity = build_activity(&TrackPresence {
            title: "".into(),
            artist: "".into(),
            album: None,
            artwork_url: None,
            start_timestamp: None,
            end_timestamp: None,
        });

        assert_eq!(activity["details"], "Unknown track");
        assert_eq!(activity["state"], "Unknown artist");
        assert!(activity.get("assets").is_none());
        assert!(activity.get("timestamps").is_none());
    }
}
