use std::collections::BTreeMap;
use std::path::PathBuf;

use crate::library::{Playlist, Track};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LibraryHealthReport {
    pub missing_files: Vec<(String, String, PathBuf)>,
    pub duplicate_groups: Vec<Vec<usize>>,
    pub missing_artwork: Vec<usize>,
    pub missing_tags: Vec<usize>,
}

pub fn audit_library(tracks: &[Track], playlists: &[Playlist]) -> LibraryHealthReport {
    let mut missing_files = Vec::new();
    for pl in playlists {
        for path in &pl.tracks {
            if !path.is_file() {
                missing_files.push((pl.id.clone(), pl.name.clone(), path.clone()));
            }
        }
    }

    let mut by_key: BTreeMap<(String, String), Vec<usize>> = BTreeMap::new();
    let mut missing_artwork = Vec::new();
    let mut missing_tags = Vec::new();

    for (idx, track) in tracks.iter().enumerate() {
        let artist_norm = track.artist.trim().to_ascii_lowercase();
        let title_norm = track.title.trim().to_ascii_lowercase();
        by_key
            .entry((artist_norm, title_norm))
            .or_default()
            .push(idx);

        if track.artwork_path.is_none() {
            missing_artwork.push(idx);
        }

        let artist_missing =
            track.artist.trim().is_empty() || track.artist.trim() == "Unknown Artist";
        let album_missing = track.album.trim().is_empty() || track.album.trim() == "Singles";
        if artist_missing || album_missing {
            missing_tags.push(idx);
        }
    }

    let duplicate_groups = by_key
        .into_values()
        .filter(|indices| indices.len() >= 2)
        .collect();

    LibraryHealthReport {
        missing_files,
        duplicate_groups,
        missing_artwork,
        missing_tags,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_track(title: &str, artist: &str, album: &str, art: Option<PathBuf>) -> Track {
        Track {
            path: PathBuf::from(format!("/nonexistent/{title}.mp3")),
            title: title.to_string(),
            artist: artist.to_string(),
            album: album.to_string(),
            album_artist: None,
            genre: None,
            year: None,
            track_no: None,
            duration_ms: 180_000,
            modified_s: 0,
            artwork_path: art,
            artwork_url: None,
            replaygain_track_gain_db: None,
            replaygain_track_peak: None,
        }
    }

    #[test]
    fn detects_all_health_categories() {
        let tmp = tempfile::NamedTempFile::new().unwrap();
        let existing = tmp.path().to_path_buf();
        let missing = PathBuf::from("/definitely/does/not/exist-sonarium.mp3");

        let tracks = vec![
            mk_track("Song A", "Artist One", "Album X", Some(existing.clone())),
            mk_track("song a", "artist one", "Album Y", None),
            mk_track("Loose", "Unknown Artist", "Singles", None),
        ];
        let playlists = vec![Playlist {
            id: "pl1".to_string(),
            name: "Mix".to_string(),
            tracks: vec![existing, missing.clone()],
            remote_tracks: Vec::new(),
            artwork_path: None,
        }];

        let report = audit_library(&tracks, &playlists);
        assert_eq!(report.missing_files, vec![("pl1".into(), "Mix".into(), missing)]);
        assert_eq!(report.duplicate_groups, vec![vec![0, 1]]);
        assert_eq!(report.missing_artwork, vec![1, 2]);
        assert_eq!(report.missing_tags, vec![2]);
    }
}
