use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StreamOverride {
    pub provider: String,
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub channel: String,
    #[serde(default)]
    pub duration_ms: u64,
}

pub fn track_key(artist: &str, title: &str) -> String {
    format!(
        "{}::{}",
        artist.trim().to_ascii_lowercase(),
        title.trim().to_ascii_lowercase()
    )
}

pub fn load_overrides(data_dir: &Path) -> BTreeMap<String, StreamOverride> {
    let path = data_dir.join("stream_overrides.json");
    fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

pub fn save_overrides(data_dir: &Path, map: &BTreeMap<String, StreamOverride>) {
    if fs::create_dir_all(data_dir).is_err() {
        return;
    }
    let path = data_dir.join("stream_overrides.json");
    if let Ok(json) = serde_json::to_string_pretty(map) {
        let _ = fs::write(path, json);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_track_keys() {
        assert_eq!(
            track_key("  Radiohead ", "Creep  "),
            "radiohead::creep".to_string()
        );
        assert_eq!(
            track_key("RADIOHEAD", "creep"),
            track_key("radiohead", "CREEP")
        );
    }

    #[test]
    fn round_trips_overrides() {
        let dir = tempfile::tempdir().unwrap();
        let mut map = BTreeMap::new();
        map.insert(
            track_key("Radiohead", "Creep"),
            StreamOverride {
                provider: "youtube".to_string(),
                id: "XFkzRNyygfk".to_string(),
                title: "Radiohead - Creep".to_string(),
                channel: "Radiohead".to_string(),
                duration_ms: 236_000,
            },
        );
        save_overrides(dir.path(), &map);
        let loaded = load_overrides(dir.path());
        assert_eq!(loaded, map);
    }
}
