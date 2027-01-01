//! Local music library scanning, playlists and small persistence helpers for
//! the native GPUI shell. Everything here is plain Rust + filesystem reads.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use lofty::prelude::*;
use serde::{Deserialize, Serialize};

pub const AUDIO_EXTENSIONS: &[&str] = &[
    "mp3", "flac", "wav", "ogg", "oga", "opus", "m4a", "mp4", "aac", "aiff", "aif",
];

#[derive(Clone, Debug, PartialEq)]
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
    /// Public artwork URL from metadata enrichment, safe to hand to Discord.
    pub artwork_url: Option<String>,
    pub replaygain_track_gain_db: Option<f32>,
    pub replaygain_track_peak: Option<f32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteTrackRef {
    pub title: String,
    pub artist: String,
    #[serde(default)]
    pub album: String,
    #[serde(default)]
    pub duration_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Playlist {
    pub id: String,
    pub name: String,
    pub tracks: Vec<PathBuf>,
    #[serde(default)]
    pub remote_tracks: Vec<RemoteTrackRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artwork_path: Option<PathBuf>,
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

pub fn desktop_data_dir() -> Option<PathBuf> {
    let base = env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|path| !path.as_os_str().is_empty())
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")))?;
    let dir = base.join("com.sonarium.desktop");
    if dir.is_dir() {
        Some(dir)
    } else {
        None
    }
}

pub fn music_dirs() -> Vec<PathBuf> {
    if let Some(dir) = env::var_os("SONARIUM_MUSIC_DIR") {
        return vec![PathBuf::from(dir)];
    }
    let mut dirs = Vec::new();
    if let Some(home) = env::var_os("HOME").map(PathBuf::from) {
        let candidates = [
            home.join("Music"),
            home.join("Downloads/Sonarium"),
        ];
        for path in candidates {
            if path.is_dir() && !dirs.contains(&path) {
                dirs.push(path);
            }
        }
    }
    if let Some(desktop) = desktop_data_dir() {
        let downloads = desktop.join("downloads");
        if downloads.is_dir() && !dirs.contains(&downloads) {
            dirs.push(downloads);
        }
    }
    dirs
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
    let overrides = crate::metadata::load_overrides(&data_dir());
    let mut tracks: Vec<Track> = paths
        .iter()
        .map(|path| {
            let mut track = read_track(path, Some(&artwork_cache));
            if let Some(ov) = overrides.get(&crate::metadata::path_key(path)) {
                if let Some(t) = &ov.title {
                    if !t.trim().is_empty() {
                        track.title = t.clone();
                    }
                }
                if let Some(a) = &ov.artist {
                    if !a.trim().is_empty() {
                        track.artist = a.clone();
                    }
                }
                if let Some(al) = &ov.album {
                    if !al.trim().is_empty() {
                        track.album = al.clone();
                    }
                }
                if ov.genre.is_some() {
                    track.genre = ov.genre.clone();
                }
                if ov.year.is_some() {
                    track.year = ov.year;
                }
                if let Some(art) = &ov.artwork_path {
                    if art.is_file() {
                        track.artwork_path = Some(art.clone());
                    }
                }
                if let Some(url) = &ov.artwork_url {
                    track.artwork_url = crate::discord_artwork::public_artwork_url(url);
                }
            }
            track
        })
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

    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("");
    let (fallback_artist, fallback_title) =
        if let Some((a, t)) = crate::metadata::parse_sonarium_download_stem(stem) {
            (a, t)
        } else {
            (artist_from_filename(path), title_from_filename(path))
        };
    let fallback_album = path
        .parent()
        .and_then(|parent| parent.file_name())
        .and_then(|name| name.to_str())
        .filter(|name| !crate::metadata::is_generic_folder_name(name))
        .map(str::to_string)
        .unwrap_or_else(|| "Singles".to_string());
    let sidecar_art = crate::metadata::find_sidecar_artwork(path);

    match lofty::read_from_path(path) {
        Ok(tagged) => {
            let properties = tagged.properties();
            let duration_ms = properties.duration().as_millis().min(u64::MAX as u128) as u64;
            let tag = tagged.primary_tag().or_else(|| tagged.first_tag());
            let title = tag
                .and_then(|tag| tag.title())
                .map(|value| fix_cp1251_mojibake(value.trim()))
                .filter(|value| !value.is_empty())
                .unwrap_or(fallback_title);
            let artist = tag
                .and_then(|tag| tag.artist())
                .map(|value| fix_cp1251_mojibake(value.trim()))
                .filter(|value| !value.is_empty())
                .unwrap_or(fallback_artist);
            let album = tag
                .and_then(|tag| tag.album())
                .map(|value| fix_cp1251_mojibake(value.trim()))
                .filter(|value| !value.is_empty())
                .unwrap_or(fallback_album);
            let album_artist = tag
                .and_then(|tag| tag.get_string(lofty::tag::ItemKey::AlbumArtist))
                .map(|value| fix_cp1251_mojibake(value.trim()))
                .filter(|value| !value.is_empty());
            let genre = tag
                .and_then(|tag| tag.genre())
                .map(|value| fix_cp1251_mojibake(value.trim()))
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
            let replaygain_track_gain_db = tag
                .and_then(|tag| tag.get_string(lofty::tag::ItemKey::ReplayGainTrackGain))
                .and_then(parse_replaygain_db);
            let replaygain_track_peak = tag
                .and_then(|tag| tag.get_string(lofty::tag::ItemKey::ReplayGainTrackPeak))
                .and_then(|value| value.trim().parse::<f32>().ok())
                .filter(|value| value.is_finite());
            let artwork_path = tag
                .and_then(|tag| {
                    let pictures = tag.pictures();
                    let picture = pictures
                        .iter()
                        .find(|picture| picture.pic_type() == lofty::picture::PictureType::CoverFront)
                        .or_else(|| pictures.first())?;
                    artwork_cache.and_then(|cache| cache.store(picture.data()))
                })
                .or(sidecar_art);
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
                artwork_url: None,
                replaygain_track_gain_db,
                replaygain_track_peak,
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
            artwork_path: sidecar_art,
            artwork_url: None,
            replaygain_track_gain_db: None,
            replaygain_track_peak: None,
        },
    }
}

pub fn parse_replaygain_db(raw: &str) -> Option<f32> {
    let cleaned = raw
        .trim()
        .trim_end_matches(|c: char| c.eq_ignore_ascii_case(&'d') || c.eq_ignore_ascii_case(&'b'))
        .trim();
    cleaned
        .parse::<f32>()
        .ok()
        .filter(|value| value.is_finite())
}

pub fn replay_gain_linear(track: &Track) -> f32 {
    crate::dsp::replay_gain_linear(track.replaygain_track_gain_db, track.replaygain_track_peak)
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

/// Offline/local search across everything playable without internet: the
/// scanned library (which includes downloaded tracks), favorites, and local
/// playlist tracks. Remote playlist/favorite refs need a stream and are not
/// returned. Results are deduplicated by path and ordered with favorites and
/// playlists first, then the rest of the library.
pub fn offline_search_indices(
    library: &[Track],
    favorites: &HashSet<PathBuf>,
    playlists: &[Playlist],
    query: &str,
) -> Vec<usize> {
    if query.trim().is_empty() {
        return Vec::new();
    }
    let by_path: HashMap<&Path, usize> = library
        .iter()
        .enumerate()
        .map(|(index, track)| (track.path.as_path(), index))
        .collect();
    let mut seen = HashSet::new();
    let mut results = Vec::new();
    let mut push = |index: usize| {
        if seen.insert(index) && matches_query(&library[index], query) {
            results.push(index);
        }
    };

    let mut favorite_paths: Vec<&PathBuf> = favorites.iter().collect();
    favorite_paths.sort();
    for path in favorite_paths {
        if let Some(&index) = by_path.get(path.as_path()) {
            push(index);
        }
    }
    for playlist in playlists {
        for path in &playlist.tracks {
            if let Some(&index) = by_path.get(path.as_path()) {
                push(index);
            }
        }
    }
    for index in 0..library.len() {
        push(index);
    }
    results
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

/// Desktop media privacy shield is opt-in so system media controls, MPRIS and
/// Discord presence work out of the box; turning it on hides shared metadata.
pub const MEDIA_SHIELD_DEFAULT: bool = false;

pub fn load_media_shield(dir: &Path) -> bool {
    fs::read_to_string(dir.join("media_shield.txt"))
        .ok()
        .map(|raw| {
            let value = raw.trim();
            if value == "1" || value.eq_ignore_ascii_case("true") {
                true
            } else if value == "0" || value.eq_ignore_ascii_case("false") {
                false
            } else {
                MEDIA_SHIELD_DEFAULT
            }
        })
        .unwrap_or(MEDIA_SHIELD_DEFAULT)
}

pub fn save_media_shield(dir: &Path, enabled: bool) {
    let _ = fs::create_dir_all(dir);
    let _ = fs::write(dir.join("media_shield.txt"), if enabled { "1" } else { "0" });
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

/// Decodes Windows-1251 Cyrillic strings that were mistakenly stored/read as
/// ISO-8859-1 (Latin-1), e.g. `Áëàòíàÿ æèçíü` -> `Блатная жизнь`.
pub fn fix_cp1251_mojibake(input: &str) -> String {
    if input.is_ascii() {
        return input.to_string();
    }
    // If the string already contains real Cyrillic or any char > U+00FF, leave it alone.
    if input.chars().any(|c| c as u32 > 0xFF) {
        return input.to_string();
    }
    let non_ascii: Vec<u8> = input
        .chars()
        .filter_map(|c| {
            let b = c as u32;
            if (0x80..=0xFF).contains(&b) {
                Some(b as u8)
            } else {
                None
            }
        })
        .collect();
    if non_ascii.len() < 2 {
        return input.to_string();
    }
    // In CP1251, Cyrillic letters live in 0xC0..=0xFF (plus Ё=0xA8, ё=0xB8).
    // Mojibake Cyrillic text has a very high ratio of bytes in 0xC0..=0xFF,
    // whereas Western European Latin-1 text has occasional accented letters
    // mixed with mostly ASCII letters.
    let cyrillic_like = non_ascii
        .iter()
        .filter(|&&b| b >= 0xC0 || b == 0xA8 || b == 0xB8)
        .count();
    let ascii_letters = input.chars().filter(|c| c.is_ascii_alphabetic()).count();
    if cyrillic_like * 10 < non_ascii.len() * 8 || cyrillic_like <= ascii_letters {
        return input.to_string();
    }

    let mut out = String::with_capacity(input.len() * 2);
    for ch in input.chars() {
        let b = ch as u8;
        out.push(cp1251_byte_to_char(b));
    }
    out
}

fn cp1251_byte_to_char(b: u8) -> char {
    match b {
        0x00..=0x7F => b as char,
        0xA8 => 'Ё',
        0xB8 => 'ё',
        0xC0..=0xFF => char::from_u32(0x0410 + (b - 0xC0) as u32).unwrap_or('?'),
        0x80 => 'Ђ',
        0x81 => 'Ѓ',
        0x82 => '‚',
        0x83 => 'ѓ',
        0x84 => '„',
        0x85 => '…',
        0x86 => '†',
        0x87 => '‡',
        0x88 => '€',
        0x89 => '‰',
        0x8A => 'Љ',
        0x8B => '‹',
        0x8C => 'Њ',
        0x8D => 'Ќ',
        0x8E => 'Ћ',
        0x8F => 'Џ',
        0x90 => 'ђ',
        0x91 => '‘',
        0x92 => '’',
        0x93 => '“',
        0x94 => '”',
        0x95 => '•',
        0x96 => '–',
        0x97 => '—',
        0x99 => '™',
        0x9A => 'љ',
        0x9B => '›',
        0x9C => 'њ',
        0x9D => 'ќ',
        0x9E => 'ћ',
        0x9F => 'џ',
        0xA0 => '\u{00A0}',
        0xA1 => 'Ў',
        0xA2 => 'ў',
        0xA3 => 'Ј',
        0xA4 => '¤',
        0xA5 => 'Ґ',
        0xA6 => '¦',
        0xA7 => '§',
        0xA9 => '©',
        0xAA => 'Є',
        0xAB => '«',
        0xAC => '¬',
        0xAD => '\u{00AD}',
        0xAE => '®',
        0xAF => 'Ї',
        0xB0 => '°',
        0xB1 => '±',
        0xB2 => 'І',
        0xB3 => 'і',
        0xB4 => 'ґ',
        0xB5 => 'µ',
        0xB6 => '¶',
        0xB7 => '·',
        0xB9 => '№',
        0xBA => 'є',
        0xBB => '»',
        0xBC => 'ј',
        0xBD => 'Ѕ',
        0xBE => 'ѕ',
        0xBF => 'ї',
        _ => b as char,
    }
}

pub fn normalize_match_key(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

pub fn find_matching_track(library: &[Track], title: &str, artist: &str) -> Option<PathBuf> {
    let norm_title = normalize_match_key(title);
    if norm_title.is_empty() {
        return None;
    }
    let norm_artist = normalize_match_key(artist);
    if !norm_artist.is_empty() {
        if let Some(track) = library.iter().find(|t| {
            normalize_match_key(&t.title) == norm_title
                && (normalize_match_key(&t.artist).contains(&norm_artist)
                    || norm_artist.contains(&normalize_match_key(&t.artist)))
        }) {
            return Some(track.path.clone());
        }
    }
    // Fallback: match by normalized title (also handles downloaded filenames like artist__title_hash.m4a)
    library
        .iter()
        .find(|t| {
            let t_title = normalize_match_key(&t.title);
            t_title == norm_title || (norm_title.len() >= 6 && t_title.contains(&norm_title))
        })
        .map(|t| t.path.clone())
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct DesktopImportSummary {
    pub favorites_added: usize,
    pub playlists_imported: usize,
    pub playlist_tracks_matched: usize,
}

/// Non-destructively imports favorites and playlists from the Tauri desktop
/// data directory (`~/.local/share/com.sonarium.desktop`) by matching tracks
/// against the scanned local library.
pub fn import_from_desktop(
    desktop_dir: &Path,
    library: &[Track],
    favorites: &mut HashSet<PathBuf>,
    playlists: &mut Vec<Playlist>,
) -> DesktopImportSummary {
    let mut summary = DesktopImportSummary::default();

    // 1. Favorites
    if let Ok(raw) = fs::read_to_string(desktop_dir.join("favorites.json")) {
        if let Ok(json) = serde_json::from_str::<serde_json::Value>(&raw) {
            if let Some(items) = json.get("favorites.tracks").and_then(|v| v.as_array()) {
                for entry in items {
                    let Some(tref) = entry.get("ref") else { continue };
                    let title = tref.get("title").and_then(|v| v.as_str()).unwrap_or("");
                    let artist = tref
                        .get("artists")
                        .and_then(|v| v.as_array())
                        .and_then(|a| a.first())
                        .and_then(|a| a.get("name"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("");
                    if let Some(path) = find_matching_track(library, title, artist) {
                        if favorites.insert(path) {
                            summary.favorites_added += 1;
                        }
                    }
                }
            }
        }
    }

    // 2. Playlists
    let playlists_dir = desktop_dir.join("playlists");
    if let Ok(entries) = fs::read_dir(&playlists_dir) {
        let mut existing_names: HashSet<String> = playlists
            .iter()
            .map(|p| p.name.trim().to_ascii_lowercase())
            .collect();
        let mut files: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.extension().and_then(|e| e.to_str()) == Some("json")
                    && p.file_name().and_then(|n| n.to_str()) != Some("index.json")
            })
            .collect();
        files.sort();

        for file in files {
            let Ok(raw) = fs::read_to_string(&file) else { continue };
            let Ok(json) = serde_json::from_str::<serde_json::Value>(&raw) else { continue };
            let Some(pl) = json.get("playlist") else { continue };
            let name = pl
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            if name.is_empty() || existing_names.contains(&name.to_ascii_lowercase()) {
                continue;
            }
            let id = pl
                .get("id")
                .and_then(|v| v.as_str())
                .map(str::to_string)
                .unwrap_or_else(|| format!("desktop-{}", playlists.len() + 1));
            let mut matched = Vec::new();
            let mut remote_tracks = Vec::new();
            let mut seen_paths = HashSet::new();
            let mut seen_remote = HashSet::new();
            if let Some(items) = pl.get("items").and_then(|v| v.as_array()) {
                for item in items {
                    let Some(track) = item.get("track") else { continue };
                    let title = track.get("title").and_then(|v| v.as_str()).unwrap_or("");
                    let artist = track
                        .get("artists")
                        .and_then(|v| v.as_array())
                        .and_then(|a| a.first())
                        .and_then(|a| a.get("name"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("");
                    let album = track
                        .get("album")
                        .and_then(|a| a.get("title").and_then(|v| v.as_str()).or_else(|| a.as_str()))
                        .unwrap_or("")
                        .to_string();
                    let duration_ms = track
                        .get("durationMs")
                        .or_else(|| track.get("duration_ms"))
                        .and_then(|v| v.as_u64())
                        .unwrap_or(0);
                    if let Some(path) = find_matching_track(library, title, artist) {
                        if seen_paths.insert(path.clone()) {
                            matched.push(path);
                        }
                    } else if !title.trim().is_empty() {
                        let key = format!(
                            "{}::{}",
                            artist.trim().to_ascii_lowercase(),
                            title.trim().to_ascii_lowercase()
                        );
                        if seen_remote.insert(key) {
                            remote_tracks.push(RemoteTrackRef {
                                title: title.trim().to_string(),
                                artist: artist.trim().to_string(),
                                album,
                                duration_ms,
                            });
                        }
                    }
                }
            }
            if !matched.is_empty() || !remote_tracks.is_empty() {
                summary.playlist_tracks_matched += matched.len() + remote_tracks.len();
                summary.playlists_imported += 1;
                existing_names.insert(name.to_ascii_lowercase());
                playlists.push(Playlist {
                    id,
                    name,
                    tracks: matched,
                    remote_tracks,
                    artwork_path: None,
                });
            }
        }
    }

    summary
}

/// Snapshot of on-disk session state reloaded after a backup restore so
/// stale in-memory copies cannot overwrite the restored files.
#[derive(Clone, Debug, PartialEq)]
pub struct RestoredSession {
    pub favorites: HashSet<PathBuf>,
    pub playlists: Vec<Playlist>,
    pub remote_favorites: Vec<RemoteTrackRef>,
    pub playback_prefs: PlaybackPrefs,
    pub volume: f32,
    pub discord_enabled: bool,
    pub media_shield: bool,
    pub strict_offline: bool,
    pub theme_name: Option<String>,
}

pub fn load_restored_session(dir: &Path) -> RestoredSession {
    RestoredSession {
        favorites: load_favorites(dir),
        playlists: load_playlists(dir),
        remote_favorites: load_remote_favorites(dir),
        playback_prefs: load_playback_prefs(dir),
        volume: load_volume(dir),
        discord_enabled: load_discord_enabled(dir),
        media_shield: load_media_shield(dir),
        strict_offline: fs::read_to_string(dir.join("offline.txt"))
            .ok()
            .is_some_and(|s| s.trim() == "1"),
        theme_name: load_theme_name(dir),
    }
}

pub fn load_plugin_settings(dir: &Path, plugin_id: &str) -> BTreeMap<String, serde_json::Value> {
    let safe = plugin_id.replace(['/', '\\', '.'], "_");
    let path = dir.join("plugin-settings").join(format!("{safe}.json"));
    fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

pub fn save_plugin_settings(
    dir: &Path,
    plugin_id: &str,
    values: &BTreeMap<String, serde_json::Value>,
) {
    let folder = dir.join("plugin-settings");
    let _ = fs::create_dir_all(&folder);
    let safe = plugin_id.replace(['/', '\\', '.'], "_");
    if let Ok(raw) = serde_json::to_string_pretty(values) {
        let _ = fs::write(folder.join(format!("{safe}.json")), raw);
    }
}

pub fn load_theme_name(dir: &Path) -> Option<String> {
    fs::read_to_string(dir.join("theme.txt"))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

pub fn save_theme_name(dir: &Path, name: &str) {
    let _ = fs::create_dir_all(dir);
    let _ = fs::write(dir.join("theme.txt"), format!("{name}\n"));
}

/// Discovers additional JSON theme files in `<data_dir>/themes` and
/// `~/.local/share/com.sonarium.desktop/themes/store`.
pub fn discover_theme_files(dir: &Path) -> Vec<PathBuf> {
    let mut roots = vec![dir.join("themes")];
    if let Some(desktop) = desktop_data_dir() {
        roots.push(desktop.join("themes/store"));
    }
    let mut files = Vec::new();
    for root in roots {
        let Ok(entries) = fs::read_dir(&root) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file() && path.extension().and_then(|e| e.to_str()) == Some("json") {
                files.push(path);
            }
        }
    }
    files.sort();
    files
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlaybackPrefs {
    pub speed: f32,
    pub crossfade_secs: u8,
    pub show_lyric_ticker: bool,
}

impl Default for PlaybackPrefs {
    fn default() -> Self {
        Self {
            speed: 1.0,
            crossfade_secs: 0,
            show_lyric_ticker: true,
        }
    }
}

pub fn load_playback_prefs(data_dir: &Path) -> PlaybackPrefs {
    let path = data_dir.join("playback_prefs.json");
    let mut prefs: PlaybackPrefs = fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default();
    prefs.speed = if prefs.speed.is_finite() {
        prefs.speed.clamp(0.5, 2.0)
    } else {
        1.0
    };
    prefs.crossfade_secs = prefs.crossfade_secs.min(10);
    prefs
}

pub fn save_playback_prefs(data_dir: &Path, prefs: &PlaybackPrefs) {
    if fs::create_dir_all(data_dir).is_err() {
        return;
    }
    let path = data_dir.join("playback_prefs.json");
    if let Ok(json) = serde_json::to_string_pretty(prefs) {
        let _ = fs::write(path, json);
    }
}

pub fn load_remote_favorites(data_dir: &Path) -> Vec<RemoteTrackRef> {
    let path = data_dir.join("remote_favorites.json");
    fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

pub fn save_remote_favorites(data_dir: &Path, items: &[RemoteTrackRef]) {
    if fs::create_dir_all(data_dir).is_err() {
        return;
    }
    let path = data_dir.join("remote_favorites.json");
    if let Ok(json) = serde_json::to_string_pretty(items) {
        let _ = fs::write(path, json);
    }
}

pub fn load_custom_music_dirs(data_dir: &Path) -> Vec<PathBuf> {
    let path = data_dir.join("sources.json");
    fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

pub fn save_custom_music_dirs(data_dir: &Path, dirs: &[PathBuf]) {
    if fs::create_dir_all(data_dir).is_err() {
        return;
    }
    let path = data_dir.join("sources.json");
    if let Ok(json) = serde_json::to_string_pretty(dirs) {
        let _ = fs::write(path, json);
    }
}

pub fn effective_music_dirs(data_dir: &Path) -> Vec<PathBuf> {
    let mut dirs = music_dirs();
    for dir in load_custom_music_dirs(data_dir) {
        if dir.is_dir() && !dirs.contains(&dir) {
            dirs.push(dir);
        }
    }
    dirs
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
            artwork_url: None,
            replaygain_track_gain_db: None,
            replaygain_track_peak: None,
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
    fn offline_search_covers_library_favorites_playlists_and_dedupes() {
        let tracks = vec![
            track("Creep", "Radiohead", "Pablo Honey"),
            track("Around The World", "Daft Punk", "Homework"),
            track("Windowlicker", "Aphex Twin", "Windowlicker"),
        ];
        let favorites: HashSet<PathBuf> = [tracks[0].path.clone()].into_iter().collect();
        let playlists = vec![Playlist {
            id: "p1".into(),
            name: "Mix".into(),
            tracks: vec![tracks[0].path.clone(), tracks[1].path.clone()],
            remote_tracks: vec![RemoteTrackRef {
                title: "Remote Creep".into(),
                artist: "Someone".into(),
                album: String::new(),
                duration_ms: 0,
            }],
            artwork_path: None,
        }];

        let hits = offline_search_indices(&tracks, &favorites, &playlists, "creep");
        assert_eq!(hits, vec![0]);
        let hits = offline_search_indices(&tracks, &favorites, &playlists, "daft world");
        assert_eq!(hits, vec![1]);
        let hits = offline_search_indices(&tracks, &favorites, &playlists, "a");
        assert_eq!(hits.len(), 3);
        assert_eq!(hits.iter().collect::<HashSet<_>>().len(), 3);
        assert!(offline_search_indices(&tracks, &favorites, &playlists, "   ").is_empty());
        assert!(offline_search_indices(&tracks, &HashSet::new(), &[], "creep")
            .contains(&0));
    }

    #[test]
    fn offline_search_prioritises_favorites_and_playlists() {
        let tracks = vec![
            track("Creep", "Radiohead", "Pablo Honey"),
            track("Creep (Acoustic)", "Radiohead", "Pablo Honey"),
        ];
        let favorites: HashSet<PathBuf> = [tracks[1].path.clone()].into_iter().collect();
        let hits = offline_search_indices(&tracks, &favorites, &[], "creep");
        assert_eq!(hits, vec![1, 0]);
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
            remote_tracks: Vec::new(),
            artwork_path: None,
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

    #[test]
    fn decodes_cp1251_mojibake_without_mangling_normal_text() {
        assert_eq!(fix_cp1251_mojibake("Áëàòíàÿ æèçíü"), "Блатная жизнь");
        assert_eq!(fix_cp1251_mojibake("Áëàòíîé Øàíñîí"), "Блатной Шансон");
        assert_eq!(fix_cp1251_mojibake("Café del Mar"), "Café del Mar");
        assert_eq!(fix_cp1251_mojibake("Björk"), "Björk");
        assert_eq!(fix_cp1251_mojibake("Кино - Группа крови"), "Кино - Группа крови");
    }

    #[test]
    fn imports_desktop_favorites_and_playlists_non_destructively() {
        let base = env::temp_dir().join(format!(
            "sonarium-gpui-import-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(base.join("playlists")).unwrap();
        fs::write(
            base.join("favorites.json"),
            r#"{"favorites.tracks":[{"ref":{"title":"Creep","artists":[{"name":"Radiohead"}]}}]}"#,
        )
        .unwrap();
        fs::write(
            base.join("playlists/pl1.json"),
            r#"{"playlist":{"id":"p1","name":"Alt Rock","items":[{"track":{"title":"Creep","artists":[{"name":"Radiohead"}]}}]}}"#,
        )
        .unwrap();
        // index.json must be ignored
        fs::write(base.join("playlists/index.json"), r#"{"entries":[]}"#).unwrap();

        let lib = vec![track("Creep", "Radiohead", "Pablo Honey")];
        let mut favs = HashSet::new();
        let mut pls = Vec::new();
        let summary = import_from_desktop(&base, &lib, &mut favs, &mut pls);
        assert_eq!(summary.favorites_added, 1);
        assert_eq!(summary.playlists_imported, 1);
        assert_eq!(summary.playlist_tracks_matched, 1);

        // Re-running import must be idempotent (no duplicate playlists/favorites)
        let summary2 = import_from_desktop(&base, &lib, &mut favs, &mut pls);
        assert_eq!(summary2.favorites_added, 0);
        assert_eq!(summary2.playlists_imported, 0);
        assert_eq!(pls.len(), 1);

        // Plugin settings round-trip
        let mut settings = BTreeMap::new();
        settings.insert("archive.query".into(), serde_json::json!("Sun Ra"));
        save_plugin_settings(&base, "archive.org", &settings);
        assert_eq!(load_plugin_settings(&base, "archive.org"), settings);

        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn media_privacy_shield_defaults_off_and_persists() {
        let base = env::temp_dir().join(format!(
            "sonarium-gpui-shield-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&base).unwrap();
        assert!(!load_media_shield(&base));
        save_media_shield(&base, true);
        assert!(load_media_shield(&base));
        save_media_shield(&base, false);
        assert!(!load_media_shield(&base));
        fs::write(base.join("media_shield.txt"), "garbage").unwrap();
        assert!(!load_media_shield(&base));
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn parses_replaygain_tags_and_caps_linear_gain() {
        assert_eq!(parse_replaygain_db("-7.50 dB"), Some(-7.5));
        assert_eq!(parse_replaygain_db("+3.0dB"), Some(3.0));
        assert_eq!(parse_replaygain_db("not a number"), None);
        let mut item = track("Song", "Artist", "Album");
        item.replaygain_track_gain_db = Some(200.0);
        assert_eq!(replay_gain_linear(&item), 4.0);
        item.replaygain_track_peak = Some(0.5);
        assert_eq!(replay_gain_linear(&item), 2.0);
    }

    #[test]
    fn restored_session_reloads_files_instead_of_stale_memory() {
        let base = env::temp_dir().join(format!(
            "sonarium-gpui-restore-session-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&base).unwrap();
        save_media_shield(&base, false);
        save_volume(&base, 0.8);
        save_discord_enabled(&base, true);
        fs::write(base.join("offline.txt"), "0\n").unwrap();
        save_playlists(
            &base,
            &[Playlist {
                id: "old".into(),
                name: "Old".into(),
                tracks: Vec::new(),
                remote_tracks: Vec::new(),
                artwork_path: None,
            }],
        );
        let before = load_restored_session(&base);
        assert!(!before.media_shield);
        assert_eq!(before.playlists[0].name, "Old");
        assert!((before.volume - 0.8).abs() < 0.001);

        // Simulate restored files replacing disk state.
        save_media_shield(&base, true);
        save_volume(&base, 0.2);
        save_discord_enabled(&base, false);
        fs::write(base.join("offline.txt"), "1\n").unwrap();
        let mut prefs = PlaybackPrefs::default();
        prefs.speed = 1.25;
        prefs.crossfade_secs = 4;
        save_playback_prefs(&base, &prefs);
        save_playlists(
            &base,
            &[Playlist {
                id: "new".into(),
                name: "Restored".into(),
                tracks: vec![PathBuf::from("/music/restored.flac")],
                remote_tracks: Vec::new(),
                artwork_path: None,
            }],
        );
        save_theme_name(&base, "Restored Theme");

        let after = load_restored_session(&base);
        assert!(after.media_shield);
        assert_eq!(after.volume, 0.2);
        assert!(!after.discord_enabled);
        assert!(after.strict_offline);
        assert_eq!(after.playback_prefs.speed, 1.25);
        assert_eq!(after.playback_prefs.crossfade_secs, 4);
        assert_eq!(after.playlists[0].name, "Restored");
        assert_eq!(after.theme_name.as_deref(), Some("Restored Theme"));
        let _ = fs::remove_dir_all(base);
    }
}
