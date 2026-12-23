//! Local music library scanning, playlists and small persistence helpers for
//! the native GPUI shell. Everything here is plain Rust + filesystem reads.

use std::collections::{BTreeMap, HashSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use lofty::prelude::*;
use serde::{Deserialize, Serialize};

pub const AUDIO_EXTENSIONS: &[&str] = &[
    "mp3", "flac", "wav", "ogg", "oga", "opus", "m4a", "mp4", "aac", "aiff", "aif",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Track {
    pub path: PathBuf,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub album_artist: Option<String>,
    pub genre: Option<String>,
    pub year: Option<u32>,
    pub track_no: Option<u32>,
    pub duration_ms: u64,
    pub modified_s: u64,
    /// Cached embedded artwork file path (extracted from tags), if any.
    pub artwork_path: Option<PathBuf>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Playlist {
    pub id: String,
    pub name: String,
    pub tracks: Vec<PathBuf>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AlbumGroup {
    pub album: String,
    pub artist: String,
    pub track_indices: Vec<usize>,
}

pub fn data_dir() -> PathBuf {
    if let Some(dir) = env::var_os("SONARIUM_DATA_DIR") {
        return PathBuf::from(dir);
    }
    let base = env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|path| !path.as_os_str().is_empty())
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("sonarium-gpui")
}

pub fn music_dirs() -> Vec<PathBuf> {
    if let Some(dir) = env::var_os("SONARIUM_MUSIC_DIR") {
        return vec![PathBuf::from(dir)];
    }
    match env::var_os("HOME") {
        Some(home) => {
            let music = PathBuf::from(home).join("Music");
            if music.is_dir() {
                vec![music]
            } else {
                Vec::new()
            }
        }
        None => Vec::new(),
    }
}

pub fn is_audio_path(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| AUDIO_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

pub fn scan_library(roots: &[PathBuf]) -> Vec<Track> {
    let mut paths = Vec::new();
    for root in roots {
        collect_audio_files(root, &mut paths, 0);
    }
    paths.sort();
    paths.dedup();
    let artwork_cache = ArtworkCache::new(data_dir().join("artwork"));
    let mut tracks: Vec<Track> = paths
        .iter()
        .map(|path| read_track(path, Some(&artwork_cache)))
        .collect();
    tracks.sort_by(|a, b| {
        a.artist
            .to_ascii_lowercase()
            .cmp(&b.artist.to_ascii_lowercase())
            .then_with(|| {
                a.album
                    .to_ascii_lowercase()
                    .cmp(&b.album.to_ascii_lowercase())
            })
            .then_with(|| a.track_no.unwrap_or(u32::MAX).cmp(&b.track_no.unwrap_or(u32::MAX)))
            .then_with(|| {
                a.title
                    .to_ascii_lowercase()
                    .cmp(&b.title.to_ascii_lowercase())
            })
    });
    tracks
}

fn collect_audio_files(dir: &Path, out: &mut Vec<PathBuf>, depth: usize) {
    if depth > 12 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_dir() {
            let name = entry.file_name();
            if name.to_string_lossy().starts_with('.') {
                continue;
            }
            collect_audio_files(&path, out, depth + 1);
        } else if file_type.is_file() && is_audio_path(&path) {
            out.push(path);
        }
    }
}

pub fn read_track(path: &Path, artwork_cache: Option<&ArtworkCache>) -> Track {
    let modified_s = fs::metadata(path)
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|duration| duration.as_secs())
        .unwrap_or(0);

    let fallback_title = title_from_filename(path);
    let fallback_artist = artist_from_filename(path);
    let fallback_album = path
        .parent()
        .and_then(|parent| parent.file_name())
        .and_then(|name| name.to_str())
        .map(str::to_string)
        .unwrap_or_else(|| "Unknown Album".to_string());

    match lofty::read_from_path(path) {
        Ok(tagged) => {
            let properties = tagged.properties();
            let duration_ms = properties.duration().as_millis().min(u64::MAX as u128) as u64;
            let tag = tagged.primary_tag().or_else(|| tagged.first_tag());
            let title = tag
                .and_then(|tag| tag.title())
                .map(|value| value.trim().to_string())
                .filter(|value| !value.is_empty())
                .unwrap_or(fallback_title);
            let artist = tag
                .and_then(|tag| tag.artist())
                .map(|value| value.trim().to_string())
                .filter(|value| !value.is_empty())
                .unwrap_or(fallback_artist);
            let album = tag
                .and_then(|tag| tag.album())
                .map(|value| value.trim().to_string())
                .filter(|value| !value.is_empty())
                .unwrap_or(fallback_album);
            let album_artist = tag
                .and_then(|tag| tag.get_string(lofty::tag::ItemKey::AlbumArtist))
                .map(|value| value.trim().to_string())
                .filter(|value| !value.is_empty());
            let genre = tag
                .and_then(|tag| tag.genre())
                .map(|value| value.trim().to_string())
                .filter(|value| !value.is_empty());
            let year = tag
                .and_then(|tag| tag.date())
                .and_then(|date| u32::try_from(date.year).ok())
                .or_else(|| {
                    tag.and_then(|tag| tag.get_string(lofty::tag::ItemKey::Year))
                        .and_then(|v| v.trim().get(..4))
                        .and_then(|v| v.parse::<u32>().ok())
                });
            let track_no = tag.and_then(|tag| tag.track());
            let artwork_path = tag.and_then(|tag| {
                let pictures = tag.pictures();
                let picture = pictures
                    .iter()
                    .find(|picture| picture.pic_type() == lofty::picture::PictureType::CoverFront)
                    .or_else(|| pictures.first())?;
                artwork_cache.and_then(|cache| cache.store(picture.data()))
            });
            Track {
                path: path.to_path_buf(),
                title,
                artist,
                album,
                album_artist,
                genre,
                year,
                track_no,
                duration_ms,
                modified_s,
                artwork_path,
            }
        }
        Err(_) => Track {
            path: path.to_path_buf(),
            title: fallback_title,
            artist: fallback_artist,
            album: fallback_album,
            album_artist: None,
            genre: None,
            year: None,
            track_no: None,
            duration_ms: 0,
            modified_s,
            artwork_path: None,
        },
    }
}

#[derive(Clone, Debug)]
pub struct ArtworkCache {
    dir: PathBuf,
}

impl ArtworkCache {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    pub fn store(&self, bytes: &[u8]) -> Option<PathBuf> {
        if bytes.is_empty() || bytes.len() as u64 > 10 * 1024 * 1024 {
            return None;
        }
        let ext = detect_image_ext(bytes)?;
        let hash = sha256_hex(bytes);
        let target = self.dir.join(format!("{hash}.{ext}"));
        if target.is_file() {
            return Some(target);
        }
        if fs::create_dir_all(&self.dir).is_err() {
            return None;
        }
        let tmp = self.dir.join(format!(".{hash}.tmp"));
        if fs::write(&tmp, bytes).is_err() {
            let _ = fs::remove_file(&tmp);
            return None;
        }
        if fs::rename(&tmp, &target).is_err() {
            if target.is_file() {
                let _ = fs::remove_file(&tmp);
                return Some(target);
            }
            let _ = fs::remove_file(&tmp);
            return None;
        }
        Some(target)
    }
}

fn detect_image_ext(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some("jpg");
    }
    if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        return Some("png");
    }
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        return Some("gif");
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Some("webp");
    }
    if bytes.starts_with(b"BM") {
        return Some("bmp");
    }
    None
}

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

pub fn title_from_filename(path: &Path) -> String {
    let stem = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("Untitled");
    let stem = strip_track_number(stem);
    if let Some((_, title)) = stem.split_once(" - ") {
        let title = title.trim();
        if !title.is_empty() {
            return title.to_string();
        }
    }
    stem.trim().to_string()
}

fn strip_track_number(stem: &str) -> &str {
    let bytes = stem.as_bytes();
    let mut index = 0;
    while index < bytes.len() && bytes[index].is_ascii_digit() {
        index += 1;
    }
    if index > 0 && index < bytes.len() {
        let rest = stem[index..].trim_start_matches([' ', '.', '-', '_']);
        if rest.len() < stem.len() {
            return rest;
        }
    }
    stem
}

pub fn artist_from_filename(path: &Path) -> String {
    let stem = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("Unknown Artist");
    let stem = strip_track_number(stem);
    match stem.split_once(" - ") {
        Some((artist, _)) if !artist.trim().is_empty() => artist.trim().to_string(),
        _ => "Unknown Artist".to_string(),
    }
}

pub fn format_duration(duration_ms: u64) -> String {
    let total_secs = duration_ms / 1000;
    let hours = total_secs / 3600;
    let minutes = (total_secs % 3600) / 60;
    let seconds = total_secs % 60;
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

pub fn matches_query(track: &Track, query: &str) -> bool {
    let tokens: Vec<String> = query
        .split_whitespace()
        .map(|token| token.to_ascii_lowercase())
        .collect();
    if tokens.is_empty() {
        return true;
    }
    let haystack = format!(
        "{} {} {}",
        track.title.to_ascii_lowercase(),
        track.artist.to_ascii_lowercase(),
        track.album.to_ascii_lowercase()
    );
    tokens.iter().all(|token| haystack.contains(token))
}

pub fn album_groups(tracks: &[Track]) -> Vec<AlbumGroup> {
    let mut groups: BTreeMap<(String, String), Vec<usize>> = BTreeMap::new();
    for (index, track) in tracks.iter().enumerate() {
        let album = if track.album.trim().is_empty() {
            "Unknown Album".to_string()
        } else {
            track.album.clone()
        };
        groups
            .entry((album, track.artist.clone()))
            .or_default()
            .push(index);
    }
    groups
        .into_iter()
        .map(|((album, artist), track_indices)| AlbumGroup {
            album,
            artist,
            track_indices,
        })
        .collect()
}

pub fn unique_artists(tracks: &[Track]) -> usize {
    tracks
        .iter()
        .map(|track| track.artist.to_ascii_lowercase())
        .collect::<HashSet<_>>()
        .len()
}

/// Conservative default gain: loud masters (clipped FLAC/MP3) are common in
/// local libraries and opening straight into a 0.8 gain is uncomfortably loud.
pub const DEFAULT_VOLUME: f32 = 0.30;

pub fn clamp_volume(volume: f32) -> f32 {
    if volume.is_finite() {
        volume.clamp(0.0, 1.0)
    } else {
        DEFAULT_VOLUME
    }
}

pub fn load_volume(dir: &Path) -> f32 {
    fs::read_to_string(dir.join("volume.txt"))
        .ok()
        .and_then(|raw| raw.trim().parse::<f32>().ok())
        .map(clamp_volume)
        .unwrap_or(DEFAULT_VOLUME)
}

pub fn save_volume(dir: &Path, volume: f32) {
    let _ = fs::create_dir_all(dir);
    let _ = fs::write(
        dir.join("volume.txt"),
        format!("{:.4}\n", clamp_volume(volume)),
    );
}

pub fn load_discord_enabled(dir: &Path) -> bool {
    fs::read_to_string(dir.join("discord-rpc.txt"))
        .ok()
        .map(|raw| raw.trim() == "1" || raw.trim().eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

pub fn save_discord_enabled(dir: &Path, enabled: bool) {
    let _ = fs::create_dir_all(dir);
    let _ = fs::write(dir.join("discord-rpc.txt"), if enabled { "1" } else { "0" });
}

pub fn load_favorites(dir: &Path) -> HashSet<PathBuf> {
    fs::read_to_string(dir.join("favorites.json"))
        .ok()
        .and_then(|raw| serde_json::from_str::<Vec<PathBuf>>(&raw).ok())
        .map(|paths| paths.into_iter().collect())
        .unwrap_or_default()
}

pub fn save_favorites(dir: &Path, favorites: &HashSet<PathBuf>) {
    let _ = fs::create_dir_all(dir);
    let mut paths: Vec<&PathBuf> = favorites.iter().collect();
    paths.sort();
    if let Ok(raw) = serde_json::to_string_pretty(&paths) {
        let _ = fs::write(dir.join("favorites.json"), raw);
    }
}

pub fn load_playlists(dir: &Path) -> Vec<Playlist> {
    fs::read_to_string(dir.join("playlists.json"))
        .ok()
        .and_then(|raw| serde_json::from_str::<Vec<Playlist>>(&raw).ok())
        .unwrap_or_default()
}

pub fn save_playlists(dir: &Path, playlists: &[Playlist]) {
    let _ = fs::create_dir_all(dir);
    if let Ok(raw) = serde_json::to_string_pretty(playlists) {
        let _ = fs::write(dir.join("playlists.json"), raw);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(title: &str, artist: &str, album: &str) -> Track {
        Track {
            path: PathBuf::from(format!("/music/{artist}/{album}/{title}.flac")),
            title: title.to_string(),
            artist: artist.to_string(),
            album: album.to_string(),
            album_artist: None,
            genre: None,
            year: None,
            track_no: None,
            duration_ms: 185_000,
            modified_s: 0,
            artwork_path: None,
        }
    }

    #[test]
    fn recognises_audio_extensions_case_insensitively() {
        assert!(is_audio_path(Path::new("/music/a.FLAC")));
        assert!(is_audio_path(Path::new("/music/a.mp3")));
        assert!(is_audio_path(Path::new("/music/a.m4a")));
        assert!(!is_audio_path(Path::new("/music/a.lrc")));
        assert!(!is_audio_path(Path::new("/music/a.jpg")));
    }

    #[test]
    fn parses_title_and_artist_from_filenames() {
        let path = Path::new("/music/01 - Radiohead - Creep.flac");
        assert_eq!(title_from_filename(path), "Creep");
        assert_eq!(artist_from_filename(path), "Radiohead");
        let plain = Path::new("/music/Some Song.mp3");
        assert_eq!(title_from_filename(plain), "Some Song");
        assert_eq!(artist_from_filename(plain), "Unknown Artist");
    }

    #[test]
    fn formats_durations() {
        assert_eq!(format_duration(0), "0:00");
        assert_eq!(format_duration(185_000), "3:05");
        assert_eq!(format_duration(3_725_000), "1:02:05");
    }

    #[test]
    fn search_matches_all_tokens_across_fields() {
        let item = track("Creep", "Radiohead", "Pablo Honey");
        assert!(matches_query(&item, "radio creep"));
        assert!(matches_query(&item, "pablo"));
        assert!(!matches_query(&item, "radiohead metal"));
        assert!(matches_query(&item, "   "));
    }

    #[test]
    fn groups_albums_by_name_and_artist() {
        let tracks = vec![
            track("Creep", "Radiohead", "Pablo Honey"),
            track("You", "Radiohead", "Pablo Honey"),
            track("Other", "Other", "Other"),
        ];
        let albums = album_groups(&tracks);
        assert_eq!(albums.len(), 2);
        let pablo = albums
            .iter()
            .find(|album| album.album == "Pablo Honey")
            .unwrap();
        assert_eq!(pablo.track_indices, vec![0, 1]);
    }

    #[test]
    fn round_trips_playlists_and_favorites() {
        let base = env::temp_dir().join(format!(
            "sonarium-gpui-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&base).unwrap();
        let playlists = vec![Playlist {
            id: "1".into(),
            name: "Night drive".into(),
            tracks: vec![PathBuf::from("/music/a.flac")],
        }];
        save_playlists(&base, &playlists);
        assert_eq!(load_playlists(&base), playlists);

        let mut favorites = HashSet::new();
        favorites.insert(PathBuf::from("/music/a.flac"));
        save_favorites(&base, &favorites);
        assert_eq!(load_favorites(&base), favorites);

        assert_eq!(load_volume(&base), DEFAULT_VOLUME);
        save_volume(&base, 0.42);
        assert!((load_volume(&base) - 0.42).abs() < 0.001);
        save_volume(&base, 9.0);
        assert_eq!(load_volume(&base), 1.0);
        let _ = fs::remove_dir_all(base);
    }
}
