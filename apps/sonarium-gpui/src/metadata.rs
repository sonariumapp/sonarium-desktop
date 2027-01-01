
use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MetadataOverride {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artist: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub album: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub genre: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub year: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artwork_path: Option<PathBuf>,
    /// Public artwork URL from metadata enrichment, safe to hand to Discord.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artwork_url: Option<String>,
}

pub type MetadataMap = BTreeMap<String, MetadataOverride>;

pub fn path_key(path: &Path) -> String {
    path.to_string_lossy().to_string()
}

pub fn load_overrides(data_dir: &Path) -> MetadataMap {
    let path = data_dir.join("metadata-overrides.json");
    fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

pub fn save_overrides(data_dir: &Path, overrides: &MetadataMap) {
    if fs::create_dir_all(data_dir).is_err() {
        return;
    }
    let path = data_dir.join("metadata-overrides.json");
    if let Ok(json) = serde_json::to_string_pretty(overrides) {
        let _ = fs::write(path, json);
    }
}

fn humanize_slug(raw: &str) -> String {
    raw.split(['_', '-'])
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut chars = w.chars();
            match chars.next() {
                Some(first) => {
                    let mut out = first.to_uppercase().to_string();
                    out.push_str(chars.as_str());
                    out
                }
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn is_hex_hash(s: &str) -> bool {
    (s.len() == 8 || s.len() == 16) && s.chars().all(|c| c.is_ascii_hexdigit())
}

pub fn parse_sonarium_download_stem(stem: &str) -> Option<(String, String)> {
    let (raw_artist, raw_rest) = stem.split_once("__")?;
    let mut title_part = raw_rest.trim();
    if let Some((prefix, tail)) = title_part.rsplit_once('_') {
        if is_hex_hash(tail) && !prefix.is_empty() {
            title_part = prefix;
        }
    }
    let artist = humanize_slug(raw_artist);
    let title = humanize_slug(title_part);
    if artist.is_empty() || title.is_empty() {
        return None;
    }
    Some((artist, title))
}

///i fucking hate coding in rust, this is the worst language ever, PLease, help me
pub fn is_generic_folder_name(name: &str) -> bool {
    matches!(
        name.trim().to_ascii_lowercase().as_str(),
        "music" | "downloads" | "sonarium" | "audio" | "songs" | "tracks" | "stream-cache"
    )
}

pub(crate) fn is_image_file(path: &Path) -> bool {
    let Ok(mut file) = fs::File::open(path) else {
        return false;
    };
    let mut header = [0u8; 16];
    let Ok(read) = file.read(&mut header) else {
        return false;
    };
    read > 0 && crate::library::detect_image_ext(&header[..read]).is_some()
}

fn is_image_extension(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|ext| ext.to_str())
            .map(|ext| ext.to_ascii_lowercase())
            .as_deref(),
        Some("jpg" | "jpeg" | "png" | "webp")
    )
}

pub fn find_sidecar_artwork(track_path: &Path) -> Option<PathBuf> {
    let parent = track_path.parent()?;
    if let Some(stem) = track_path.file_stem().and_then(|s| s.to_str()) {
        for ext in ["jpg", "jpeg", "png", "webp"] {
            let exact = parent.join(format!("{stem}.{ext}"));
            if exact.is_file() && is_image_file(&exact) {
                return Some(exact);
            }
        }
    }
    // dont grab cover.jpg from ~/Music or downloads obv
    let folder_name = parent.file_name().and_then(|n| n.to_str()).unwrap_or("");
    if is_generic_folder_name(folder_name) {
        return None;
    }
    for base in ["cover", "folder", "front", "album", "Cover", "Folder"] {
        for ext in ["jpg", "jpeg", "png", "webp"] {
            let candidate = parent.join(format!("{base}.{ext}"));
            if candidate.is_file() && is_image_file(&candidate) {
                return Some(candidate);
            }
        }
    }
    let mut images: Vec<PathBuf> = fs::read_dir(parent)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_file() && is_image_extension(path) && is_image_file(path))
        .collect();
    images.sort();
    if images.len() == 1 {
        images.pop()
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_sonarium_download_filenames() {
        let (artist, title) =
            parse_sonarium_download_stem("blessed_mane__death_is_no_more_747fb076").unwrap();
        assert_eq!(artist, "Blessed Mane");
        assert_eq!(title, "Death Is No More");

        let (artist2, title2) =
            parse_sonarium_download_stem("blushcrunch_studio__the_perfect_christmas_915b5609")
                .unwrap();
        assert_eq!(artist2, "Blushcrunch Studio");
        assert_eq!(title2, "The Perfect Christmas");

        assert!(parse_sonarium_download_stem("normal - song").is_none());
    }

    #[test]
    fn filters_generic_folder_names() {
        assert!(is_generic_folder_name("downloads"));
        assert!(is_generic_folder_name("Music"));
        assert!(is_generic_folder_name("Sonarium"));
        assert!(!is_generic_folder_name("Discovery"));
    }
    #[test]
    fn sidecar_artwork_skips_corrupt_and_finds_unique_folder_image() {
        let root = tempfile::tempdir().unwrap();
        let album = root.path().join("Artist").join("Album");
        fs::create_dir_all(&album).unwrap();
        let track = album.join("01 - Song.flac");
        fs::write(album.join("cover.jpg"), b"not an image").unwrap();
        fs::write(album.join("folder.jpg"), [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]).unwrap();
        assert_eq!(find_sidecar_artwork(&track), Some(album.join("folder.jpg")));

        fs::remove_file(album.join("folder.jpg")).unwrap();
        let unique = album.join("00600406176677.rgb.jpg");
        fs::write(&unique, [0xFF, 0xD8, 0xFF, 0xE0]).unwrap();
        assert_eq!(find_sidecar_artwork(&track), Some(unique));

        let generic = root.path().join("Music");
        fs::create_dir_all(&generic).unwrap();
        fs::write(generic.join("cover.jpg"), [0xFF, 0xD8, 0xFF, 0xE0]).unwrap();
        assert_eq!(find_sidecar_artwork(&generic.join("song.flac")), None);

        let exact_dir = root.path().join("Exact");
        fs::create_dir_all(&exact_dir).unwrap();
        let exact_track = exact_dir.join("song.flac");
        let exact_art = exact_dir.join("song.png");
        fs::write(&exact_art, [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]).unwrap();
        assert_eq!(find_sidecar_artwork(&exact_track), Some(exact_art));
    }

}
