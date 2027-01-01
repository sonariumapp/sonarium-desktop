use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

pub const MONOCHROME_PROVIDER: &str = "Monochrome";
pub const YOUTUBE_PROVIDER: &str = "YouTube";
pub const ARCHIVE_PROVIDER: &str = "archive.org";
pub const DEFAULT_STREAMING_PROVIDER: &str = YOUTUBE_PROVIDER;
pub const MAX_STREAM_ATTEMPTS: u8 = 2;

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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecoveryPlan {
    pub provider: String,
    pub ignore_override: bool,
    pub allow_fallback: bool,
    pub attempt: u8,
}

pub fn canonical_provider(raw: &str) -> String {
    let trimmed = raw.trim();
    match trimmed.to_ascii_lowercase().as_str() {
        "monochrome" | "sonarium-monochrome" => MONOCHROME_PROVIDER.to_string(),
        "youtube" | "yt" => YOUTUBE_PROVIDER.to_string(),
        "archive" | "archive.org" | "archiveorg" | "internet archive" => {
            ARCHIVE_PROVIDER.to_string()
        }
        _ => trimmed.to_string(),
    }
}

pub fn load_active_provider(data_dir: &Path) -> String {
    let provider = fs::read_to_string(data_dir.join("streaming_provider.txt"))
        .ok()
        .map(|raw| canonical_provider(&raw))
        .filter(|provider| !provider.is_empty())
        .unwrap_or_else(|| DEFAULT_STREAMING_PROVIDER.to_string());
    canonical_provider(&provider)
}

pub fn save_active_provider(data_dir: &Path, provider: &str) {
    if fs::create_dir_all(data_dir).is_err() {
        return;
    }
    let provider = canonical_provider(provider);
    if provider.is_empty() {
        return;
    }
    let _ = fs::write(
        data_dir.join("streaming_provider.txt"),
        format!("{provider}\n"),
    );
}

pub fn candidate_matches_provider(candidate_provider: &str, active_provider: &str) -> bool {
    let active = canonical_provider(active_provider);
    if active.is_empty() {
        return true;
    }
    let candidate = canonical_provider(candidate_provider);
    let lower = candidate.to_ascii_lowercase();
    if matches!(lower.as_str(), "" | "local" | "offline" | "query") {
        return true;
    }
    candidate.eq_ignore_ascii_case(&active)
}

/// Recovery stays on the selected provider. An explicitly picked candidate
/// from another provider retries the active provider without reusing the
/// failed override; a failure on the active provider retries the active
/// provider itself instead of silently switching to YouTube.
pub fn plan_stream_recovery(
    active_provider: &str,
    failed_provider: &str,
    attempts: u8,
    _explicit_override: bool,
) -> Option<RecoveryPlan> {
    if attempts >= MAX_STREAM_ATTEMPTS {
        return None;
    }
    let active = {
        let provider = canonical_provider(active_provider);
        if provider.is_empty() {
            DEFAULT_STREAMING_PROVIDER.to_string()
        } else {
            provider
        }
    };
    let failed = canonical_provider(failed_provider);
    let ignore_override = !failed.is_empty() && !failed.eq_ignore_ascii_case(&active);
    Some(RecoveryPlan {
        provider: active,
        ignore_override,
        allow_fallback: false,
        attempt: attempts + 1,
    })
}

pub fn monochrome_fallback_allowed(
    active_provider: &str,
    failed_provider: &str,
    fallback_attempted: bool,
    fallback_enabled: bool,
    network_allowed: bool,
) -> bool {
    !fallback_attempted
        && network_allowed
        && fallback_enabled
        && canonical_provider(active_provider) == MONOCHROME_PROVIDER
        && canonical_provider(failed_provider) == MONOCHROME_PROVIDER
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
    fn canonicalizes_provider_aliases() {
        assert_eq!(canonical_provider("sonarium-monochrome"), "Monochrome");
        assert_eq!(canonical_provider(" MONOCHROME "), "Monochrome");
        assert_eq!(canonical_provider("youtube"), "YouTube");
        assert_eq!(canonical_provider("archive"), "archive.org");
        assert_eq!(canonical_provider("archive.org"), "archive.org");
    }

    #[test]
    fn persists_active_streaming_provider() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(load_active_provider(dir.path()), "YouTube");
        save_active_provider(dir.path(), "sonarium-monochrome");
        assert_eq!(load_active_provider(dir.path()), "Monochrome");
    }

    #[test]
    fn scopes_cached_candidates_to_the_active_provider() {
        assert!(candidate_matches_provider("Monochrome", "monochrome"));
        assert!(!candidate_matches_provider("YouTube", "Monochrome"));
        assert!(!candidate_matches_provider("archive.org", "YouTube"));
        assert!(candidate_matches_provider("local", "Monochrome"));
        assert!(candidate_matches_provider("", "Monochrome"));
        assert!(candidate_matches_provider("YouTube", "YouTube"));
    }

    #[test]
    fn recovery_retries_the_active_provider_without_silent_fallback() {
        let retry = plan_stream_recovery("Monochrome", "Monochrome", 1, false).unwrap();
        assert_eq!(retry.provider, "Monochrome");
        assert!(!retry.ignore_override);
        assert!(!retry.allow_fallback);
        assert_eq!(retry.attempt, 2);
        assert!(plan_stream_recovery("Monochrome", "Monochrome", 2, false).is_none());

        // An explicit candidate from another provider retries the active
        // provider first with a fresh lookup instead of reusing it.
        let retry = plan_stream_recovery("Monochrome", "YouTube", 1, true).unwrap();
        assert_eq!(retry.provider, "Monochrome");
        assert!(retry.ignore_override);
        assert!(!retry.allow_fallback);

        let retry = plan_stream_recovery("archive.org", "YouTube", 1, false).unwrap();
        assert_eq!(retry.provider, "archive.org");
        assert!(retry.ignore_override);
        assert!(!retry.allow_fallback);
    }

    #[test]
    fn monochrome_fallback_only_runs_once_for_monochrome_errors() {
        assert!(monochrome_fallback_allowed(
            "Monochrome",
            "Monochrome",
            false,
            true,
            true
        ));
        assert!(!monochrome_fallback_allowed(
            "Monochrome",
            "Monochrome",
            true,
            true,
            true
        ));
        assert!(!monochrome_fallback_allowed(
            "Monochrome",
            "Monochrome",
            false,
            false,
            true
        ));
        assert!(!monochrome_fallback_allowed(
            "Monochrome",
            "Monochrome",
            false,
            true,
            false
        ));
        assert!(!monochrome_fallback_allowed(
            "YouTube",
            "Monochrome",
            false,
            true,
            true
        ));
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
