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

#[cfg(target_os = "macos")]
fn user_data_base() -> Option<PathBuf> {
    env::var_os("HOME").map(|home| PathBuf::from(home).join("Library/Application Support"))
}

#[cfg(not(target_os = "macos"))]
fn user_data_base() -> Option<PathBuf> {
    env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|path| !path.as_os_str().is_empty())
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")))
}

pub fn data_dir() -> PathBuf {
    if let Some(dir) = env::var_os("SONARIUM_DATA_DIR") {
        return PathBuf::from(dir);
    }
    #[cfg(target_os = "macos")]
    let app_dir = "Sonarium";
    #[cfg(not(target_os = "macos"))]
    let app_dir = "sonarium-gpui";
    user_data_base()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(app_dir)
}

pub fn desktop_data_dir() -> Option<PathBuf> {
    let dir = user_data_base()?.join("com.sonarium.desktop");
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
                    if art.is_file() && crate::metadata::is_image_file(art) {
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
    tracks.sort_by(compare_tracks);
    tracks
}

pub fn compare_tracks(a: &Track, b: &Track) -> std::cmp::Ordering {
    a.artist
        .trim()
        .to_lowercase()
        .cmp(&b.artist.trim().to_lowercase())
        .then_with(|| {
            a.album
                .trim()
                .to_lowercase()
                .cmp(&b.album.trim().to_lowercase())
        })
        .then_with(|| {
            a.track_no
                .unwrap_or(u32::MAX)
                .cmp(&b.track_no.unwrap_or(u32::MAX))
        })
        .then_with(|| {
            a.title
                .trim()
                .to_lowercase()
                .cmp(&b.title.trim().to_lowercase())
        })
        .then_with(|| a.path.cmp(&b.path))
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
            refine_filename_fallback(
                path,
                artist_from_filename(path),
                title_from_filename(path),
            )
        };
    let fallback_album = folder_album_name(path);
    let sidecar_art = crate::metadata::find_sidecar_artwork(path);

    match lofty::read_from_path(path) {
        Ok(tagged) => {
            let properties = tagged.properties();
            let duration_ms = properties.duration().as_millis().min(u64::MAX as u128) as u64;
            let tag = tagged.primary_tag().or_else(|| tagged.first_tag());
            let tag_title = tag
                .and_then(|tag| tag.title())
                .map(|value| fix_cp1251_mojibake(value.trim()))
                .filter(|value| !value.is_empty());
            let tag_artist = tag
                .and_then(|tag| tag.artist())
                .map(|value| fix_cp1251_mojibake(value.trim()))
                .filter(|value| !value.is_empty());
            let album_artist = tag
                .and_then(|tag| tag.get_string(lofty::tag::ItemKey::AlbumArtist))
                .map(|value| fix_cp1251_mojibake(value.trim()))
                .filter(|value| !value.is_empty());
            let album = tag
                .and_then(|tag| tag.album())
                .map(|value| fix_cp1251_mojibake(value.trim()))
                .filter(|value| !value.is_empty())
                .unwrap_or(fallback_album);
            let artist = tag_artist
                .or_else(|| album_artist.clone())
                .unwrap_or(fallback_artist);
            let raw_title = tag_title.unwrap_or(fallback_title);
            let title = strip_trailing_artist(&raw_title, &artist, album_artist.as_deref());
            let genre = tag
                .and_then(|tag| tag.genre())
                .map(|value| fix_cp1251_mojibake(value.trim()))
                .filter(|value| !value.is_empty());
            let year = tag
                .and_then(|tag| tag.date())
                .and_then(|date| u32::try_from(date.year).ok())
                .filter(|year| *year > 0)
                .or_else(|| {
                    tag.and_then(|tag| tag.get_string(lofty::tag::ItemKey::Year))
                        .and_then(parse_year)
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
                    let mut ordered: Vec<&lofty::picture::Picture> = pictures
                        .iter()
                        .filter(|picture| {
                            picture.pic_type() == lofty::picture::PictureType::CoverFront
                        })
                        .collect();
                    ordered.extend(
                        pictures
                            .iter()
                            .filter(|picture| {
                                picture.pic_type() != lofty::picture::PictureType::CoverFront
                            }),
                    );
                    ordered
                        .into_iter()
                        .find_map(|picture| {
                            artwork_cache.and_then(|cache| cache.store(picture.data()))
                        })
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
        Err(_) => {
            let title = strip_trailing_artist(&fallback_title, &fallback_artist, None);
            Track {
                path: path.to_path_buf(),
                title,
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
            }
        }
    }
}

fn refine_filename_fallback(
    path: &Path,
    artist: String,
    title: String,
) -> (String, String) {
    let Some(parent) = path.parent() else {
        return (artist, title);
    };
    if let Some((prefix, _)) = parent
        .file_name()
        .and_then(|name| name.to_str())
        .and_then(|name| name.trim().split_once(" - "))
    {
        let prefix = prefix.trim();
        if artist.eq_ignore_ascii_case("Unknown Artist")
            && !prefix.is_empty()
            && parent
                .parent()
                .and_then(|dir| dir.file_name())
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.trim().eq_ignore_ascii_case(prefix))
        {
            return (prefix.to_string(), title);
        }
    }
    let grandparent = parent
        .parent()
        .and_then(|dir| dir.file_name())
        .and_then(|name| name.to_str())
        .map(str::trim)
        .unwrap_or("");
    if !grandparent.is_empty()
        && title.eq_ignore_ascii_case(grandparent)
        && !artist.eq_ignore_ascii_case(grandparent)
        && !artist.eq_ignore_ascii_case("Unknown Artist")
    {
        return (title, artist);
    }
    (artist, title)
}

fn folder_album_name(path: &Path) -> String {
    let Some(parent) = path.parent() else {
        return "Singles".to_string();
    };
    let Some(name) = parent.file_name().and_then(|name| name.to_str()) else {
        return "Singles".to_string();
    };
    let name = name.trim();
    if name.is_empty() || crate::metadata::is_generic_folder_name(name) {
        return "Singles".to_string();
    }
    let grandparent = parent
        .parent()
        .and_then(|dir| dir.file_name())
        .and_then(|dir| dir.to_str())
        .map(str::trim);
    if let Some((prefix, rest)) = name.split_once(" - ") {
        let prefix = prefix.trim();
        let rest = rest.trim();
        if !rest.is_empty()
            && !prefix.is_empty()
            && (grandparent.is_some_and(|parent_name| parent_name.eq_ignore_ascii_case(prefix)))
        {
            return rest.to_string();
        }
    }
    name.to_string()
}

pub fn parse_year(raw: &str) -> Option<u32> {
    let trimmed = raw.trim();
    if trimmed.len() >= 4 && trimmed.as_bytes()[..4].iter().all(u8::is_ascii_digit) {
        return trimmed[..4].parse::<u32>().ok();
    }
    trimmed
        .split(|c: char| !c.is_ascii_digit())
        .find(|part| part.len() == 4)
        .and_then(|part| part.parse::<u32>().ok())
}

pub fn strip_trailing_artist(title: &str, artist: &str, album_artist: Option<&str>) -> String {
    let trimmed = title.trim();
    let mut candidates = vec![artist.trim()];
    if let Some(value) = album_artist {
        let value = value.trim();
        if !value.is_empty() && !candidates.iter().any(|c| c.eq_ignore_ascii_case(value)) {
            candidates.push(value);
        }
    }
    for candidate in candidates {
        if candidate.is_empty() {
            continue;
        }
        let suffix = format!(" - {candidate}");
        if trimmed.len() <= suffix.len() {
            continue;
        }
        let start = trimmed.len() - suffix.len();
        if !trimmed.is_char_boundary(start) {
            continue;
        }
        if trimmed[start..].eq_ignore_ascii_case(&suffix) {
            let base = trimmed[..start].trim();
            if !base.is_empty() {
                return base.to_string();
            }
        }
    }
    trimmed.to_string()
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
        if let Ok(meta) = fs::metadata(&target) {
            if meta.is_file() && meta.len() == bytes.len() as u64 {
                use std::io::Read;
                let mut header = [0u8; 32];
                let matches = fs::File::open(&target)
                    .and_then(|mut file| file.read(&mut header))
                    .map(|read| read == bytes.len().min(header.len()) && header[..read] == bytes[..read])
                    .unwrap_or(false);
                if matches {
                    return Some(target);
                }
            }
        }
        if fs::create_dir_all(&self.dir).is_err() {
            return None;
        }
        let tmp = self
            .dir
            .join(format!(".{hash}.{}.tmp", std::process::id()));
        if fs::write(&tmp, bytes).is_err() {
            let _ = fs::remove_file(&tmp);
            return None;
        }
        if fs::rename(&tmp, &target).is_err() {
            let repaired = fs::write(&target, bytes).is_ok();
            let _ = fs::remove_file(&tmp);
            if repaired {
                return Some(target);
            }
            return None;
        }
        Some(target)
    }
}

pub fn detect_image_ext(bytes: &[u8]) -> Option<&'static str> {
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
    let mut stem = strip_track_number(stem);
    stem = strip_paren_track_number(stem);
    if let Some((_, rest)) = bracket_artist(stem) {
        stem = rest;
    }
    if let Some((_, title)) = split_track_marker(stem) {
        return title.to_string();
    }
    if let Some((_, title)) = stem.split_once(" - ") {
        let title = title.trim();
        if !title.is_empty() {
            return title.to_string();
        }
    }
    let trimmed = stem.trim();
    if trimmed.is_empty() {
        "Untitled".to_string()
    } else {
        trimmed.to_string()
    }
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

fn strip_paren_track_number(stem: &str) -> &str {
    let Some(rest) = stem.trim_start().strip_prefix('(') else {
        return stem;
    };
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    if digits == 0 || rest.as_bytes().get(digits) != Some(&b')') {
        return stem;
    }
    rest[digits + 1..].trim_start_matches([' ', '.', '-', '_'])
}

fn bracket_artist(stem: &str) -> Option<(&str, &str)> {
    let rest = stem.trim_start().strip_prefix('[')?;
    let end = rest.find(']')?;
    let artist = rest[..end].trim();
    let title = rest[end + 1..].trim_start_matches([' ', '.', '-', '_']).trim();
    if artist.is_empty() || title.is_empty() {
        return None;
    }
    Some((artist, title))
}

fn split_track_marker(stem: &str) -> Option<(&str, &str)> {
    let separator = " - ";
    let mut search = 0;
    while let Some(relative) = stem[search..].find(separator) {
        let index = search + relative;
        let after = &stem[index + separator.len()..];
        let digits = after.bytes().take_while(u8::is_ascii_digit).count();
        if digits > 0 {
            let rest = &after[digits..];
            if rest.is_empty() || rest.starts_with([' ', '.', '-', '_']) {
                let title = rest.trim_start_matches([' ', '.', '-', '_']).trim();
                if !title.is_empty() {
                    return Some((stem[..index].trim(), title));
                }
            }
        }
        search = index + 1;
    }
    None
}

pub fn artist_from_filename(path: &Path) -> String {
    let stem = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("Unknown Artist");
    let stem = strip_track_number(stem);
    let stem = strip_paren_track_number(stem);
    if let Some((artist, _)) = bracket_artist(stem) {
        return artist.to_string();
    }
    if let Some((prefix, _)) = split_track_marker(stem) {
        if let Some((artist, _)) = prefix.split_once(" - ") {
            if !artist.trim().is_empty() {
                return artist.trim().to_string();
            }
        } else if !prefix.trim().is_empty() {
            return prefix.trim().to_string();
        }
    }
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

pub fn normalize_search_text(value: &str) -> String {
    value
        .chars()
        .flat_map(char::to_lowercase)
        .filter_map(|c| {
            if !c.is_alphanumeric() {
                return None;
            }
            let folded = match c {
                'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => 'a',
                'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => 'c',
                'ď' | 'đ' => 'd',
                'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => 'e',
                'ĝ' | 'ğ' | 'ġ' | 'ģ' => 'g',
                'ĥ' | 'ħ' => 'h',
                'ì' | 'í' | 'î' | 'ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' => 'i',
                'ĵ' => 'j',
                'ķ' => 'k',
                'ĺ' | 'ļ' | 'ľ' | 'ł' => 'l',
                'ñ' | 'ń' | 'ņ' | 'ň' => 'n',
                'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ŏ' | 'ő' => 'o',
                'ŕ' | 'ŗ' | 'ř' => 'r',
                'ś' | 'ŝ' | 'ş' | 'š' => 's',
                'ţ' | 'ť' | 'ŧ' => 't',
                'ù' | 'ú' | 'û' | 'ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => 'u',
                'ŵ' => 'w',
                'ý' | 'ÿ' | 'ŷ' => 'y',
                'ź' | 'ż' | 'ž' => 'z',
                other => other,
            };
            Some(folded)
        })
        .collect()
}

pub fn matches_query(track: &Track, query: &str) -> bool {
    let tokens: Vec<String> = query
        .split_whitespace()
        .map(normalize_search_text)
        .filter(|token| !token.is_empty())
        .collect();
    if tokens.is_empty() {
        return true;
    }
    let haystack = format!(
        "{} {} {}",
        normalize_search_text(&track.title),
        normalize_search_text(&track.artist),
        normalize_search_text(&track.album)
    );
    tokens.iter().all(|token| haystack.contains(token))
}

pub fn resolve_library_index(library: &[Track], path: &Path) -> Option<usize> {
    if let Some(index) = library.iter().position(|track| track.path == path) {
        return Some(index);
    }
    let target = fs::canonicalize(path).ok()?;
    library
        .iter()
        .position(|track| fs::canonicalize(&track.path).ok().as_deref() == Some(target.as_path()))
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
        } else if let Some(index) = resolve_library_index(library, path) {
            push(index);
        }
    }
    for playlist in playlists {
        for path in &playlist.tracks {
            if let Some(&index) = by_path.get(path.as_path()) {
                push(index);
            } else if let Some(index) = resolve_library_index(library, path) {
                push(index);
            }
        }
    }
    for index in 0..library.len() {
        push(index);
    }
    results
}

pub fn album_artist_for(track: &Track) -> &str {
    track
        .album_artist
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(track.artist.trim())
}

fn album_name_for(track: &Track) -> &str {
    let album = track.album.trim();
    if album.is_empty() {
        "Unknown Album"
    } else {
        album
    }
}

fn sort_album_track_indices(tracks: &[Track], indices: &mut [usize]) {
    indices.sort_by(|&a, &b| {
        tracks[a]
            .track_no
            .unwrap_or(u32::MAX)
            .cmp(&tracks[b].track_no.unwrap_or(u32::MAX))
            .then_with(|| {
                tracks[a]
                    .title
                    .trim()
                    .to_lowercase()
                    .cmp(&tracks[b].title.trim().to_lowercase())
            })
            .then_with(|| tracks[a].path.cmp(&tracks[b].path))
    });
}

pub fn album_groups(tracks: &[Track]) -> Vec<AlbumGroup> {
    let mut groups: BTreeMap<(String, String), (String, String, Vec<usize>)> = BTreeMap::new();
    for (index, track) in tracks.iter().enumerate() {
        let album = album_name_for(track).to_string();
        let artist = {
            let value = album_artist_for(track);
            if value.is_empty() {
                "Unknown Artist".to_string()
            } else {
                value.to_string()
            }
        };
        let key = (album.to_lowercase(), artist.to_lowercase());
        groups
            .entry(key)
            .or_insert_with(|| (album, artist, Vec::new()))
            .2
            .push(index);
    }
    groups
        .into_values()
        .map(|(album, artist, mut track_indices)| {
            sort_album_track_indices(tracks, &mut track_indices);
            AlbumGroup {
                album,
                artist,
                track_indices,
            }
        })
        .collect()
}

pub fn album_track_indices(tracks: &[Track], album: &str, artist: &str) -> Vec<usize> {
    let mut indices: Vec<usize> = tracks
        .iter()
        .enumerate()
        .filter(|(_, track)| {
            album_name_for(track).eq_ignore_ascii_case(album.trim())
                && album_artist_for(track).eq_ignore_ascii_case(artist.trim())
        })
        .map(|(index, _)| index)
        .collect();
    sort_album_track_indices(tracks, &mut indices);
    indices
}

#[allow(dead_code)]
pub fn track_in_album(track: &Track, album: &str, artist: &str) -> bool {
    album_name_for(track).eq_ignore_ascii_case(album.trim())
        && album_artist_for(track).eq_ignore_ascii_case(artist.trim())
}

pub fn artist_groups(tracks: &[Track]) -> Vec<(String, Vec<usize>)> {
    let mut groups: BTreeMap<String, (String, Vec<usize>)> = BTreeMap::new();
    for (index, track) in tracks.iter().enumerate() {
        let artist = track.artist.trim();
        let display = if artist.is_empty() {
            "Unknown Artist".to_string()
        } else {
            artist.to_string()
        };
        let key = display.to_lowercase();
        groups.entry(key).or_insert_with(|| (display, Vec::new())).1.push(index);
    }
    groups
        .into_values()
        .map(|(artist, indices)| (artist, indices))
        .collect()
}

pub fn artist_track_indices(tracks: &[Track], artist: &str) -> Vec<usize> {
    tracks
        .iter()
        .enumerate()
        .filter(|(_, track)| track.artist.trim().eq_ignore_ascii_case(artist.trim()))
        .map(|(index, _)| index)
        .collect()
}

pub fn unique_artists(tracks: &[Track]) -> usize {
    artist_groups(tracks).len()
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

pub fn unique_playlist_name(playlists: &[Playlist], base: &str) -> String {
    let base = base.trim();
    let base = if base.is_empty() { "Playlist" } else { base };
    if !playlists
        .iter()
        .any(|playlist| playlist.name.trim().eq_ignore_ascii_case(base))
    {
        return base.to_string();
    }
    let mut suffix = 2u32;
    loop {
        let candidate = format!("{base} {suffix}");
        if !playlists
            .iter()
            .any(|playlist| playlist.name.trim().eq_ignore_ascii_case(&candidate))
        {
            return candidate;
        }
        suffix += 1;
    }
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
    normalize_search_text(s)
}

fn track_artist_matches(track: &Track, norm_artist: &str) -> bool {
    if norm_artist.is_empty() {
        return false;
    }
    let track_artist = normalize_match_key(&track.artist);
    let album_artist = normalize_match_key(album_artist_for(track));
    track_artist.contains(norm_artist)
        || norm_artist.contains(&track_artist)
        || album_artist.contains(norm_artist)
        || norm_artist.contains(&album_artist)
}

pub fn find_matching_track(library: &[Track], title: &str, artist: &str) -> Option<PathBuf> {
    find_matching_track_in_album(library, title, artist, "")
}

pub fn find_matching_track_in_album(
    library: &[Track],
    title: &str,
    artist: &str,
    album: &str,
) -> Option<PathBuf> {
    let norm_title = normalize_match_key(title);
    if norm_title.is_empty() {
        return None;
    }
    let norm_artist = normalize_match_key(artist);
    let norm_album = normalize_match_key(album);
    let exact: Vec<&Track> = library
        .iter()
        .filter(|track| normalize_match_key(&track.title) == norm_title)
        .collect();
    let with_album = |tracks: &[&Track]| -> Option<PathBuf> {
        if norm_album.is_empty() {
            return None;
        }
        tracks
            .iter()
            .find(|track| normalize_match_key(&track.album) == norm_album)
            .map(|track| track.path.clone())
    };
    if !norm_artist.is_empty() {
        let artist_matches: Vec<&Track> = exact
            .iter()
            .copied()
            .filter(|track| track_artist_matches(track, &norm_artist))
            .collect();
        if let Some(path) = with_album(&artist_matches) {
            return Some(path);
        }
        if let Some(track) = artist_matches.first() {
            return Some(track.path.clone());
        }
    }
    if let Some(path) = with_album(&exact) {
        return Some(path);
    }
    if let Some(track) = exact.first() {
        return Some(track.path.clone());
    }
    // Fallback: match by normalized title (also handles downloaded filenames like artist__title_hash.m4a)
    let loose: Vec<&Track> = library
        .iter()
        .filter(|track| {
            let candidate = normalize_match_key(&track.title);
            norm_title.len() >= 6 && candidate.contains(&norm_title)
        })
        .collect();
    if !norm_artist.is_empty() {
        if let Some(track) = loose
            .iter()
            .find(|track| track_artist_matches(track, &norm_artist))
        {
            return Some(track.path.clone());
        }
    }
    if let Some(path) = with_album(&loose) {
        return Some(path);
    }
    loose.first().map(|track| track.path.clone())
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct M3uImport {
    pub name: Option<String>,
    pub tracks: Vec<PathBuf>,
    pub remote_tracks: Vec<RemoteTrackRef>,
}

fn file_uri_to_path(raw: &str) -> Option<PathBuf> {
    if !raw.starts_with("file://") {
        return None;
    }
    url::Url::parse(raw).ok()?.to_file_path().ok()
}

fn is_remote_url(raw: &str) -> bool {
    let lower = raw.to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}

fn parse_extinf(rest: &str) -> (u64, Option<String>) {
    let (duration_part, title_part) = rest.split_once(',').unwrap_or(("", rest));
    let duration_ms = duration_part
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|secs| secs.is_finite() && *secs > 0.0)
        .map(|secs| (secs * 1000.0).round() as u64)
        .unwrap_or(0);
    let title = title_part.trim();
    let title = if title.is_empty() {
        None
    } else {
        Some(title.to_string())
    };
    (duration_ms, title)
}

fn split_extinf_artist_title(raw: &str) -> (String, String) {
    let trimmed = raw.trim();
    if let Some((artist, title)) = trimmed.split_once(" - ") {
        let artist = artist.trim();
        let title = title.trim();
        if !artist.is_empty() && !title.is_empty() {
            return (artist.to_string(), title.to_string());
        }
    }
    (String::new(), trimmed.to_string())
}

pub fn parse_m3u8(raw: &str, base: &Path, library: &[Track]) -> M3uImport {
    let mut result = M3uImport::default();
    let raw = raw.strip_prefix('\u{feff}').unwrap_or(raw);
    let mut pending_duration_ms = 0u64;
    let mut pending_title: Option<String> = None;
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("#EXTINF:") {
            let (duration, title) = parse_extinf(rest);
            pending_duration_ms = duration;
            pending_title = title;
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("#PLAYLIST:") {
            let name = rest.trim();
            if !name.is_empty() {
                result.name = Some(name.to_string());
            }
            continue;
        }
        if trimmed.starts_with('#') {
            continue;
        }
        if is_remote_url(trimmed) {
            let fallback_title = trimmed
                .split(['?', '#'])
                .next()
                .and_then(|url| url.rsplit('/').next())
                .filter(|name| !name.is_empty())
                .unwrap_or("Stream");
            let raw_title = pending_title.as_deref().unwrap_or(fallback_title);
            let (artist, title) = split_extinf_artist_title(raw_title);
            if !title.is_empty() {
                result.remote_tracks.push(RemoteTrackRef {
                    title,
                    artist,
                    album: String::new(),
                    duration_ms: pending_duration_ms,
                });
            }
            pending_duration_ms = 0;
            pending_title = None;
            continue;
        }
        let candidate = if let Some(path) = file_uri_to_path(trimmed) {
            Some(path)
        } else if trimmed.contains("://") {
            None
        } else {
            let path = PathBuf::from(trimmed);
            Some(if path.is_absolute() { path } else { base.join(path) })
        };
        if let Some(candidate) = candidate {
            if candidate.is_file() {
                let resolved = resolve_library_index(library, &candidate)
                    .map(|index| library[index].path.clone())
                    .unwrap_or(candidate);
                result.tracks.push(resolved);
            }
        }
        pending_duration_ms = 0;
        pending_title = None;
    }
    result
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct DesktopImportSummary {
    pub favorites_added: usize,
    pub playlists_imported: usize,
    pub playlist_tracks_matched: usize,
}

fn json_track_title(track: &serde_json::Value) -> &str {
    track.get("title").and_then(|v| v.as_str()).unwrap_or("")
}

fn json_track_artist(track: &serde_json::Value) -> &str {
    track
        .get("artists")
        .and_then(|v| v.as_array())
        .and_then(|artists| artists.first())
        .and_then(|artist| artist.get("name"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
}

fn json_track_album(track: &serde_json::Value) -> String {
    track
        .get("album")
        .and_then(|album| {
            album
                .get("title")
                .and_then(|v| v.as_str())
                .or_else(|| album.as_str())
        })
        .unwrap_or("")
        .to_string()
}

fn json_track_duration_ms(track: &serde_json::Value) -> u64 {
    track
        .get("durationMs")
        .or_else(|| track.get("duration_ms"))
        .and_then(|v| v.as_u64())
        .unwrap_or(0)
}

fn desktop_track_local_paths(track: &serde_json::Value, desktop_dir: &Path) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    for key in ["localFile", "local_file"] {
        let Some(local) = track.get(key) else { continue };
        let raw = local
            .get("fileUri")
            .or_else(|| local.get("file_uri"))
            .or_else(|| local.get("path"))
            .or_else(|| local.get("uri"))
            .and_then(|v| v.as_str());
        let Some(raw) = raw else { continue };
        if let Some(path) = file_uri_to_path(raw) {
            paths.push(path);
        } else if is_remote_url(raw) || raw.contains("://") {
            continue;
        } else {
            let path = PathBuf::from(raw);
            paths.push(if path.is_absolute() {
                path
            } else {
                desktop_dir.join(path)
            });
        }
    }
    paths
}

fn desktop_track_ref(track: &serde_json::Value) -> RemoteTrackRef {
    RemoteTrackRef {
        title: json_track_title(track).trim().to_string(),
        artist: json_track_artist(track).trim().to_string(),
        album: json_track_album(track),
        duration_ms: json_track_duration_ms(track),
    }
}

fn next_desktop_playlist_id(pl: &serde_json::Value, playlists: &[Playlist], ids: &mut HashSet<String>) -> String {
    let base = pl
        .get("id")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| format!("desktop-{}", playlists.len() + 1));
    if !ids.contains(&base) && !playlists.iter().any(|p| p.id == base) {
        ids.insert(base.clone());
        return base;
    }
    let mut suffix = 2u32;
    loop {
        let candidate = format!("{base}-{suffix}");
        if !ids.contains(&candidate) && !playlists.iter().any(|p| p.id == candidate) {
            ids.insert(candidate.clone());
            return candidate;
        }
        suffix += 1;
    }
}

/// Non-destructively imports favorites and playlists from the Tauri desktop
/// data directory (`~/.local/share/com.sonarium.desktop`) by matching tracks
/// against the scanned local library.
#[allow(dead_code)]
pub fn import_from_desktop(
    desktop_dir: &Path,
    library: &[Track],
    favorites: &mut HashSet<PathBuf>,
    playlists: &mut Vec<Playlist>,
) -> DesktopImportSummary {
    import_from_desktop_with_remote(desktop_dir, library, favorites, playlists, None)
}

pub fn import_from_desktop_with_remote(
    desktop_dir: &Path,
    library: &[Track],
    favorites: &mut HashSet<PathBuf>,
    playlists: &mut Vec<Playlist>,
    mut remote_favorites: Option<&mut Vec<RemoteTrackRef>>,
) -> DesktopImportSummary {
    let mut summary = DesktopImportSummary::default();

    // 1. Favorites
    if let Ok(raw) = fs::read_to_string(desktop_dir.join("favorites.json")) {
        if let Ok(json) = serde_json::from_str::<serde_json::Value>(&raw) {
            let items = json
                .get("favorites.tracks")
                .or_else(|| json.get("tracks"))
                .and_then(|v| v.as_array())
                .or_else(|| json.as_array());
            if let Some(items) = items {
                for entry in items {
                    let tref = entry.get("ref").unwrap_or(entry);
                    let title = json_track_title(tref);
                    let artist = json_track_artist(tref);
                    let album = json_track_album(tref);
                    let matched = desktop_track_local_paths(tref, desktop_dir)
                        .into_iter()
                        .find_map(|path| {
                            resolve_library_index(library, &path)
                                .map(|index| library[index].path.clone())
                        })
                        .or_else(|| find_matching_track_in_album(library, title, artist, &album));
                    if let Some(path) = matched {
                        if favorites.insert(path) {
                            summary.favorites_added += 1;
                        }
                    } else if let Some(remote) = remote_favorites.as_deref_mut() {
                        let remote_ref = desktop_track_ref(tref);
                        if remote_ref.title.is_empty() {
                            continue;
                        }
                        let exists = remote.iter().any(|item| {
                            item.title.eq_ignore_ascii_case(&remote_ref.title)
                                && item.artist.eq_ignore_ascii_case(&remote_ref.artist)
                        });
                        if !exists {
                            remote.push(remote_ref);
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
        let mut ids: HashSet<String> = playlists.iter().map(|p| p.id.clone()).collect();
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
            let id = next_desktop_playlist_id(pl, playlists, &mut ids);
            let mut matched = Vec::new();
            let mut remote_tracks = Vec::new();
            let mut seen_paths = HashSet::new();
            let mut seen_remote = HashSet::new();
            if let Some(items) = pl.get("items").and_then(|v| v.as_array()) {
                for item in items {
                    let Some(track) = item.get("track") else { continue };
                    let title = json_track_title(track);
                    let artist = json_track_artist(track);
                    let album = json_track_album(track);
                    let duration_ms = json_track_duration_ms(track);
                    let local_match = desktop_track_local_paths(track, desktop_dir)
                        .into_iter()
                        .find_map(|path| {
                            resolve_library_index(library, &path)
                                .map(|index| library[index].path.clone())
                        })
                        .or_else(|| find_matching_track_in_album(library, title, artist, &album));
                    if let Some(path) = local_match {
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
    let items: Vec<RemoteTrackRef> = fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default();
    let mut seen = HashSet::new();
    items
        .into_iter()
        .filter(|item| !item.title.trim().is_empty())
        .filter(|item| {
            seen.insert(format!(
                "{}::{}",
                item.title.trim().to_lowercase(),
                item.artist.trim().to_lowercase()
            ))
        })
        .collect()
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

fn canonical_dir_key(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

pub fn effective_music_dirs(data_dir: &Path) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let mut seen = HashSet::new();
    for dir in music_dirs() {
        if seen.insert(canonical_dir_key(&dir)) {
            dirs.push(dir);
        }
    }
    for dir in load_custom_music_dirs(data_dir) {
        if dir.is_dir() {
            let key = canonical_dir_key(&dir);
            if seen.insert(key) {
                dirs.push(dir);
            }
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
    fn search_folds_unicode_case() {
        let item = track("Віктор", "Кино", "Группа крови");
        assert!(matches_query(&item, "віктор"));
        assert!(matches_query(&item, "КИНО"));
        assert!(matches_query(&item, "группа крови"));
        let polish = track("Ojcze Nasz", "Mgła", "With Hearts Toward None");
        assert!(matches_query(&polish, "MGŁA"));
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
    #[test]
    fn search_matches_real_tracks_artists_albums_and_punctuation() {
        let abyss = Track {
            path: PathBuf::from("/music/death palace/The Abyss/02.flac"),
            title: "The Abyss, II".into(),
            artist: "death palace".into(),
            album: "The Abyss".into(),
            album_artist: Some("death palace".into()),
            genre: None,
            year: None,
            track_no: Some(2),
            duration_ms: 302_000,
            modified_s: 0,
            artwork_path: None,
            artwork_url: None,
            replaygain_track_gain_db: None,
            replaygain_track_peak: None,
        };
        assert!(matches_query(&abyss, "death palace"));
        assert!(matches_query(&abyss, "The Abyss II"));
        assert!(matches_query(&abyss, "the abyss, ii"));
        assert!(matches_query(&abyss, "  DEATH   abyss  "));
        assert!(!matches_query(&abyss, "alien autopsy"));

        let mut diabolic = abyss.clone();
        diabolic.title = "Puckish visiong".into();
        diabolic.artist = "Diabolic Phantasma".into();
        diabolic.album = "Abaddon's 5th Chord".into();
        diabolic.album_artist = Some("Diabolic Phantasma".into());
        assert!(matches_query(&diabolic, "diabolic phantasma"));
        assert!(matches_query(&diabolic, "Abaddons 5th Chord"));
        assert!(matches_query(&diabolic, "abaddon's 5th"));

        let mut eskimo = abyss.clone();
        eskimo.title = "F.D.M.D.H.".into();
        eskimo.artist = "Eskimo Callboy".into();
        eskimo.album = "Crystals".into();
        assert!(matches_query(&eskimo, "Eskimo Callboy"));
        assert!(matches_query(&eskimo, "fdmdh"));
        assert!(matches_query(&eskimo, "crystals fdmdh"));

        let mut dont = abyss.clone();
        dont.title = "Don’t Wanna Go Home Tonight".into();
        dont.artist = "Three Days Grace".into();
        dont.album = "Alienation".into();
        assert!(matches_query(&dont, "dont wanna"));
        assert!(matches_query(&dont, "Don't Wanna"));

        let mut trivium = abyss.clone();
        trivium.title = "Snøfall".into();
        trivium.artist = "Trivium".into();
        trivium.album = "Silence In The Snow".into();
        assert!(matches_query(&trivium, "snøfall"));
        assert!(matches_query(&trivium, "SNØFALL"));
        assert!(matches_query(&trivium, "snofall"));

        let mut deja = abyss.clone();
        deja.title = "Déjà Vu".into();
        deja.artist = "Seremedy".into();
        deja.album = "Welcome To Our MADNESS".into();
        assert!(matches_query(&deja, "deja vu"));
        assert!(matches_query(&deja, "DÉJÀ"));
    }

    #[test]
    fn parses_real_library_filenames_and_cleans_trailing_artist() {
        assert_eq!(title_from_filename(Path::new("01 - Radiohead - Creep.flac")), "Creep");
        assert_eq!(artist_from_filename(Path::new("01 - Radiohead - Creep.flac")), "Radiohead");

        let ages = Path::new(
            "/music/Ages Of Atrophy/The Great Ascendancy Fraud/Ages Of Atrophy - AGES OF ATROPHY - The Great Ascendancy Fraud - 01 Mortal Elegies (Intro).flac",
        );
        assert_eq!(title_from_filename(ages), "Mortal Elegies (Intro)");
        assert_eq!(artist_from_filename(ages), "Ages Of Atrophy");

        let abyss = Path::new(
            "/music/death palace/death palace - The Abyss/death palace - The Abyss - 02 The Abyss, II.flac",
        );
        assert_eq!(title_from_filename(abyss), "The Abyss, II");
        assert_eq!(artist_from_filename(abyss), "death palace");

        let diabolic = Path::new(
            "/music/Diabolic Phantasma/ Abaddons 5th Chord/(01) [Diabolic Phantasma] And Then There Were None....flac",
        );
        assert_eq!(title_from_filename(diabolic), "And Then There Were None...");
        assert_eq!(artist_from_filename(diabolic), "Diabolic Phantasma");

        let yohio = Path::new("/music/YOHIO/Reach The Sky/01 - YOHIO - REACH.flac");
        assert_eq!(title_from_filename(yohio), "REACH");
        assert_eq!(artist_from_filename(yohio), "YOHIO");

        let sere = Path::new("/music/Seremedy/01.Welcome To Our Madness -Intro-.mp3");
        assert_eq!(title_from_filename(sere), "Welcome To Our Madness -Intro-");

        assert_eq!(
            strip_trailing_artist("Snøfall - Trivium", "Trivium", Some("Trivium")),
            "Snøfall"
        );
        assert_eq!(
            strip_trailing_artist("Silence In The Snow - Trivium", "Trivium", Some("Trivium")),
            "Silence In The Snow"
        );
        assert_eq!(
            strip_trailing_artist("The Abyss, II", "death palace", Some("death palace")),
            "The Abyss, II"
        );
        assert_eq!(parse_year("2016.10.09"), Some(2016));
        assert_eq!(parse_year("2012-01-01"), Some(2012));
        assert_eq!(parse_year("no date"), None);
    }

    #[test]
    fn groups_albums_by_album_artist_and_sorts_tracks() {
        let mut first = track("Pitch Blease", "Eskimo Callboy", "Crystals");
        first.album_artist = Some("Eskimo Callboy".into());
        first.track_no = Some(1);
        let mut featured = track("Best Day", "Eskimo Callboy feat. Sido", "Crystals");
        featured.album_artist = Some("Eskimo Callboy".into());
        featured.track_no = Some(7);
        let mut second = track("Baby (T.U.M.H.)", "Eskimo Callboy", "Crystals");
        second.album_artist = Some("Eskimo Callboy".into());
        second.track_no = Some(2);
        let tracks = vec![featured, second, first];
        let albums = album_groups(&tracks);
        assert_eq!(albums.len(), 1);
        assert_eq!(albums[0].album, "Crystals");
        assert_eq!(albums[0].artist, "Eskimo Callboy");
        assert_eq!(albums[0].track_indices, vec![2, 1, 0]);
        assert_eq!(
            album_track_indices(&tracks, "Crystals", "Eskimo Callboy"),
            vec![2, 1, 0]
        );
        assert!(track_in_album(&tracks[0], "Crystals", "Eskimo Callboy"));
        assert!(track_in_album(&tracks[0], "crystals", "eskimo callboy"));
        assert!(!track_in_album(&tracks[0], "Alienation", "Eskimo Callboy"));
    }

    #[test]
    fn sorts_artists_and_albums_case_insensitively() {
        let mut alien = track("Seek The Core", "Alien Autopsy", "Paranormal EP");
        alien.album_artist = Some("Alien Autopsy".into());
        let mut death = track("The Abyss, I", "death palace", "The Abyss");
        death.album_artist = Some("death palace".into());
        let mut trivium = track("Snøfall", "Trivium", "Silence In The Snow");
        trivium.album_artist = Some("Trivium".into());
        let mut yohio = track("REACH", "YOHIO", "Reach The Sky");
        yohio.album_artist = Some("YOHIO".into());
        let tracks = vec![yohio, death, trivium, alien];
        let artists: Vec<String> = artist_groups(&tracks)
            .into_iter()
            .map(|(artist, _)| artist)
            .collect();
        assert_eq!(
            artists,
            vec!["Alien Autopsy", "death palace", "Trivium", "YOHIO"]
        );
        assert_eq!(
            artist_track_indices(&tracks, "DEATH PALACE"),
            vec![1]
        );
        let album_names: Vec<String> = album_groups(&tracks)
            .into_iter()
            .map(|album| album.album)
            .collect();
        assert_eq!(
            album_names,
            vec![
                "Paranormal EP",
                "Reach The Sky",
                "Silence In The Snow",
                "The Abyss"
            ]
        );
        assert_eq!(unique_artists(&tracks), 4);
    }

    #[test]
    fn reads_untagged_fallback_with_sidecar_artwork() {
        let root = tempfile::tempdir().unwrap();
        let album_dir = root.path().join("Artist").join("Artist - Album");
        fs::create_dir_all(&album_dir).unwrap();
        fs::write(album_dir.join("cover.jpg"), [0xFF, 0xD8, 0xFF, 0xE0, 0, 0]).unwrap();
        let path = album_dir.join("(01) [Artist] The Song.flac");
        fs::write(&path, b"").unwrap();
        let item = read_track(&path, None);
        assert_eq!(item.title, "The Song");
        assert_eq!(item.artist, "Artist");
        assert_eq!(item.album, "Album");
        assert_eq!(item.duration_ms, 0);
        assert_eq!(item.artwork_path, Some(album_dir.join("cover.jpg")));
    }

    #[test]
    fn reads_untagged_artist_album_folder_fallbacks() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("Capharnaum").join("Capharnaum - Fractured");
        fs::create_dir_all(&dir).unwrap();
        let track_path = dir.join("01 - Ingrained.flac");
        fs::write(&track_path, b"").unwrap();
        let item = read_track(&track_path, None);
        assert_eq!(item.title, "Ingrained");
        assert_eq!(item.artist, "Capharnaum");
        assert_eq!(item.album, "Fractured");

        let trivium_dir = root.path().join("Trivium").join("Silence In The Snow");
        fs::create_dir_all(&trivium_dir).unwrap();
        let trivium_track = trivium_dir.join("01 - Snøfall - Trivium.flac");
        fs::write(&trivium_track, b"").unwrap();
        let item = read_track(&trivium_track, None);
        assert_eq!(item.title, "Snøfall");
        assert_eq!(item.artist, "Trivium");
        assert_eq!(item.album, "Silence In The Snow");
    }

    #[test]
    fn artwork_cache_detects_formats_and_repairs_corrupt_files() {
        let root = tempfile::tempdir().unwrap();
        let cache = ArtworkCache::new(root.path().join("artwork"));
        let png = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 1, 2, 3, 4];
        let stored = cache.store(&png).unwrap();
        assert_eq!(stored.extension().and_then(|e| e.to_str()), Some("png"));
        assert_eq!(stored.file_name().and_then(|n| n.to_str()).unwrap(), format!("{}.png", sha256_hex(&png)));
        assert_eq!(fs::read(&stored).unwrap(), png);
        assert_eq!(cache.store(&png), Some(stored.clone()));

        // A corrupt/truncated cache entry must be repaired, not trusted.
        fs::write(&stored, b"").unwrap();
        assert_eq!(cache.store(&png), Some(stored.clone()));
        assert_eq!(fs::read(&stored).unwrap(), png);

        let jpeg = [0xFF, 0xD8, 0xFF, 0xE0, 0, 0];
        let stored_jpg = cache.store(&jpeg).unwrap();
        assert_eq!(stored_jpg.extension().and_then(|e| e.to_str()), Some("jpg"));
        let webp = b"RIFF\x10\0\0\0WEBPVP8 ";
        let stored_webp = cache.store(webp).unwrap();
        assert_eq!(stored_webp.extension().and_then(|e| e.to_str()), Some("webp"));

        assert!(cache.store(b"").is_none());
        assert!(cache.store(b"not an image").is_none());
    }

    #[test]
    fn parses_m3u8_with_bom_playlist_relative_file_uri_and_remote_tracks() {
        let root = tempfile::tempdir().unwrap();
        let root_path = root.path();
        let first = root_path.join("Artist").join("a.flac");
        fs::create_dir_all(first.parent().unwrap()).unwrap();
        fs::write(&first, b"").unwrap();
        let sub = root_path.join("sub");
        fs::create_dir_all(&sub).unwrap();
        let second = sub.join("b.mp3");
        fs::write(&second, b"").unwrap();
        let spaced = root_path.join("c d.flac");
        fs::write(&spaced, b"").unwrap();
        let alias_root = tempfile::tempdir().unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(root_path, alias_root.path().join("alias")).unwrap();
        let alias_first = alias_root.path().join("alias").join("Artist").join("a.flac");
        let lib = vec![
            {
                let mut t = track("A", "Artist", "Album");
                t.path = first.clone();
                t
            },
            {
                let mut t = track("B", "Artist", "Album");
                t.path = second.clone();
                t
            },
        ];
        let file_uri = url::Url::from_file_path(&spaced).unwrap().to_string();
        let m3u = format!(
            "\u{feff}#EXTM3U\r\n#PLAYLIST:My Mix\r\n#EXTINF:123,Artist - A\r\n{}\r\nsub/b.mp3\r\nmissing.flac\r\n#EXTINF:198,Eskimo Callboy - Pitch Blease\r\nhttps://example.com/track?id=1\r\n{}\r\n",
            alias_first.display(),
            file_uri
        );
        let parsed = parse_m3u8(&m3u, root_path, &lib);
        assert_eq!(parsed.name.as_deref(), Some("My Mix"));
        assert_eq!(parsed.tracks, vec![first.clone(), second.clone(), spaced.clone()]);
        assert_eq!(parsed.remote_tracks.len(), 1);
        assert_eq!(parsed.remote_tracks[0].title, "Pitch Blease");
        assert_eq!(parsed.remote_tracks[0].artist, "Eskimo Callboy");
        assert_eq!(parsed.remote_tracks[0].duration_ms, 198_000);
    }

    #[test]
    fn imports_desktop_remote_favorites_and_local_file_uris() {
        let root = tempfile::tempdir().unwrap();
        let desktop = root.path().join("desktop");
        fs::create_dir_all(desktop.join("playlists")).unwrap();
        let audio = root.path().join("Artist").join("Song.flac");
        fs::create_dir_all(audio.parent().unwrap()).unwrap();
        fs::write(&audio, b"").unwrap();
        let file_uri = url::Url::from_file_path(&audio).unwrap().to_string();
        let favorites = serde_json::json!({
            "favorites.tracks": [
                {"ref": {"title": "Different Title", "artists": [{"name": "Different", "roles": ["main"]}], "localFile": {"fileUri": file_uri}}},
                {"ref": {"title": "Remote Song", "artists": [{"name": "Remote Artist", "roles": ["main"]}], "album": {"title": "Remote Album"}, "durationMs": 200000}},
                {"ref": {"title": "Remote Song", "artists": [{"name": "Remote Artist", "roles": ["main"]}]}}
            ]
        });
        fs::write(desktop.join("favorites.json"), favorites.to_string()).unwrap();
        fs::write(
            desktop.join("playlists/pl1.json"),
            serde_json::json!({
                "playlist": {
                    "id": "shared",
                    "name": "Mix One",
                    "items": [
                        {"track": {"title": "Whatever", "artists": [{"name": "Nobody"}], "localFile": {"fileUri": file_uri}}},
                        {"track": {"title": "Stream One", "artists": [{"name": "Streamer"}], "durationMs": 1000}}
                    ]
                }
            })
            .to_string(),
        )
        .unwrap();
        fs::write(
            desktop.join("playlists/pl2.json"),
            serde_json::json!({
                "playlist": {"id": "shared", "name": "Empty Mix", "items": []}
            })
            .to_string(),
        )
        .unwrap();

        let mut lib_item = track("Local Song", "Artist", "Album");
        lib_item.path = audio.clone();
        let library = vec![lib_item];
        let mut favs = HashSet::new();
        let mut playlists: Vec<Playlist> = vec![Playlist {
            id: "shared".into(),
            name: "Existing".into(),
            tracks: Vec::new(),
            remote_tracks: Vec::new(),
            artwork_path: None,
        }];
        let mut remote = Vec::new();
        let summary = import_from_desktop_with_remote(
            &desktop,
            &library,
            &mut favs,
            &mut playlists,
            Some(&mut remote),
        );
        assert_eq!(summary.favorites_added, 1);
        assert_eq!(summary.playlists_imported, 2);
        assert_eq!(summary.playlist_tracks_matched, 2);
        assert!(favs.contains(&audio));
        assert_eq!(remote.len(), 1);
        assert_eq!(remote[0].title, "Remote Song");
        assert_eq!(playlists.len(), 3);
        assert_eq!(playlists[1].name, "Mix One");
        assert_eq!(playlists[1].id, "shared-2");
        assert_eq!(playlists[1].tracks, vec![audio.clone()]);
        assert_eq!(playlists[1].remote_tracks.len(), 1);
        assert_eq!(playlists[2].name, "Empty Mix");
        assert_eq!(playlists[2].id, "shared-3");

        let summary2 = import_from_desktop_with_remote(
            &desktop,
            &library,
            &mut favs,
            &mut playlists,
            Some(&mut remote),
        );
        assert_eq!(summary2, DesktopImportSummary::default());
        assert_eq!(playlists.len(), 3);
        assert_eq!(remote.len(), 1);
    }

    #[test]
    fn matches_duplicate_titles_by_artist_and_album() {
        let mut first = track("Closure", "Eskimo Callboy", "Crystals");
        first.path = PathBuf::from("/music/Eskimo Callboy/13 - Closure.flac");
        let mut second = track("Closure", "Seremedy", "Welcome To Our MADNESS");
        second.path = PathBuf::from("/music/Seremedy/12.Closure.mp3");
        let mut featured = track("Best Day", "Eskimo Callboy feat. Sido", "Crystals");
        featured.album_artist = Some("Eskimo Callboy".into());
        featured.path = PathBuf::from("/music/Eskimo Callboy/07 - Best Day.flac");
        let library = vec![first, second, featured];
        assert_eq!(
            find_matching_track(&library, "Closure", "Seremedy"),
            Some(PathBuf::from("/music/Seremedy/12.Closure.mp3"))
        );
        assert_eq!(
            find_matching_track_in_album(&library, "Closure", "", "Welcome To Our Madness"),
            Some(PathBuf::from("/music/Seremedy/12.Closure.mp3"))
        );
        assert_eq!(
            find_matching_track(&library, "Best Day", "Eskimo Callboy feat. Sido"),
            Some(PathBuf::from("/music/Eskimo Callboy/07 - Best Day.flac"))
        );
        assert_eq!(
            find_matching_track(&library, "best day", "Eskimo Callboy"),
            Some(PathBuf::from("/music/Eskimo Callboy/07 - Best Day.flac"))
        );
    }

    #[test]
    fn custom_music_dirs_round_trip_and_unique_playlist_names() {
        let root = tempfile::tempdir().unwrap();
        let dirs = vec![PathBuf::from("/music/extra"), PathBuf::from("/tmp/more")];
        save_custom_music_dirs(root.path(), &dirs);
        assert_eq!(load_custom_music_dirs(root.path()), dirs);
        let playlists = vec![
            Playlist {
                id: "1".into(),
                name: "Playlist 1".into(),
                tracks: Vec::new(),
                remote_tracks: Vec::new(),
                artwork_path: None,
            },
            Playlist {
                id: "2".into(),
                name: "My Playlist".into(),
                tracks: Vec::new(),
                remote_tracks: Vec::new(),
                artwork_path: None,
            },
        ];
        assert_eq!(unique_playlist_name(&playlists, "My Playlist"), "My Playlist 2");
        assert_eq!(unique_playlist_name(&playlists, "Mix"), "Mix");
    }

    #[test]
    fn remote_favorites_round_trip_and_dedupe() {
        let root = tempfile::tempdir().unwrap();
        let items = vec![
            RemoteTrackRef {
                title: " Song ".into(),
                artist: "Artist".into(),
                album: "Album".into(),
                duration_ms: 1000,
            },
            RemoteTrackRef {
                title: "song".into(),
                artist: "artist".into(),
                album: String::new(),
                duration_ms: 0,
            },
            RemoteTrackRef {
                title: "   ".into(),
                artist: "Nobody".into(),
                album: String::new(),
                duration_ms: 0,
            },
        ];
        save_remote_favorites(root.path(), &items);
        let loaded = load_remote_favorites(root.path());
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].title.trim(), "Song");
        fs::write(root.path().join("favorites.json"), "{not json").unwrap();
        fs::write(root.path().join("playlists.json"), "{not json").unwrap();
        assert!(load_favorites(root.path()).is_empty());
        assert!(load_playlists(root.path()).is_empty());
    }

    #[test]
    fn resolve_library_index_follows_symlink_aliases() {
        let root = tempfile::tempdir().unwrap();
        let first = root.path().join("a.flac");
        fs::write(&first, b"").unwrap();
        let alias = tempfile::tempdir().unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(root.path(), alias.path().join("music")).unwrap();
        let mut item = track("A", "Artist", "Album");
        item.path = first.clone();
        let library = vec![item];
        let alias_path = alias.path().join("music").join("a.flac");
        assert_eq!(resolve_library_index(&library, &alias_path), Some(0));
    }

}
