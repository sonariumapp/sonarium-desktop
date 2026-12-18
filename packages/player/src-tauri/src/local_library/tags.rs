use std::fs;
use std::path::Path;
use std::time::UNIX_EPOCH;

use lofty::file::{AudioFile, TaggedFileExt};
use lofty::picture::PictureType;
use lofty::tag::Accessor;

use super::artwork::ArtworkCache;

#[derive(Clone, Debug, PartialEq)]
pub struct ReadTrack {
    pub title: String,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub duration_ms: Option<i64>,
    pub track_no: Option<i64>,
    pub format: String,
    pub file_size: i64,
    pub modified_ms: i64,
    pub artwork_hash: Option<String>,
    pub artwork_ext: Option<String>,
    pub file_name: String,
}

pub fn read_track_file(path: &Path, cache: &ArtworkCache) -> Result<ReadTrack, String> {
    let meta = fs::metadata(path).map_err(|err| format!("Could not read file metadata: {err}"))?;
    if !meta.is_file() {
        return Err("Path is not a regular file".to_string());
    }
    let modified_ms = meta
        .modified()
        .ok()
        .and_then(|modified| modified.duration_since(UNIX_EPOCH).ok())
        .map(|duration| duration.as_millis().min(i64::MAX as u128) as i64)
        .unwrap_or(0);

    let tagged = lofty::read_from_path(path)
        .map_err(|err| format!("Could not read audio metadata: {err}"))?;
    let duration = tagged.properties().duration();
    let duration_ms = duration.as_millis().min(i64::MAX as u128) as i64;
    let duration_ms = (duration_ms > 0).then_some(duration_ms);

    let tag = tagged.primary_tag().or_else(|| tagged.first_tag());
    let file_name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let format = path
        .extension()
        .map(|ext| ext.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();

    let mut title = None;
    let mut artist = None;
    let mut album = None;
    let mut track_no = None;
    let mut artwork_hash = None;
    let mut artwork_ext = None;

    if let Some(tag) = tag {
        title = clean_text(tag.title());
        artist = clean_text(tag.artist());
        album = clean_text(tag.album());
        track_no = tag.track().map(i64::from);

        let pictures = tag.pictures();
        let picture = pictures
            .iter()
            .find(|picture| picture.pic_type() == PictureType::CoverFront)
            .or_else(|| pictures.first());
        if let Some(picture) = picture {
            if let Some((hash, ext)) = cache.store(picture.data()) {
                artwork_hash = Some(hash);
                artwork_ext = Some(ext);
            }
        }
    }

    let title = title.unwrap_or_else(|| {
        path.file_stem()
            .map(|name| name.to_string_lossy().into_owned())
            .filter(|name| !name.trim().is_empty())
            .unwrap_or_else(|| "Unknown Track".to_string())
    });

    Ok(ReadTrack {
        title,
        artist,
        album,
        duration_ms,
        track_no,
        format,
        file_size: meta.len().min(i64::MAX as u64) as i64,
        modified_ms,
        artwork_hash,
        artwork_ext,
        file_name,
    })
}

fn clean_text(value: Option<std::borrow::Cow<'_, str>>) -> Option<String> {
    value
        .map(|text| text.trim().to_string())
        .filter(|text| !text.is_empty())
}

pub fn is_audio_path(path: &Path) -> bool {
    let Some(ext) = path.extension() else {
        return false;
    };
    matches!(
        ext.to_string_lossy().to_ascii_lowercase().as_str(),
        "mp3"
            | "flac"
            | "wav"
            | "ogg"
            | "oga"
            | "opus"
            | "m4a"
            | "aac"
            | "aiff"
            | "aif"
            | "wma"
            | "ape"
            | "wv"
            | "mpc"
            | "mp4"
    )
}
