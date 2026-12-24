use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;
use specta_typescript::Number;
use tauri::{command, AppHandle, Manager};

const MAX_SWEEP_DEPTH: usize = 8;
const PROTECTED_DIRS: [&str; 5] = ["downloads", "plugins", "databases", "playlists", "themes"];

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct StorageBreakdown {
    #[specta(type = Number<i64>)]
    pub cache_bytes: u64,
    #[specta(type = Number<i64>)]
    pub downloads_bytes: u64,
    #[specta(type = Number<i64>)]
    pub history_bytes: u64,
    #[specta(type = Number<i64>)]
    pub plugins_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct StorageClearResult {
    #[specta(type = Number<i64>)]
    pub removed_bytes: u64,
    #[specta(type = Number<i64>)]
    pub removed_files: usize,
}

#[derive(Debug, Default, Clone, PartialEq)]
pub struct SweepSummary {
    pub removed_bytes: u64,
    pub removed_files: usize,
}

impl SweepSummary {
    fn add(&mut self, other: SweepSummary) {
        self.removed_bytes = self.removed_bytes.saturating_add(other.removed_bytes);
        self.removed_files = self.removed_files.saturating_add(other.removed_files);
    }
}

pub fn dir_stats(path: &Path) -> (u64, usize) {
    let Ok(metadata) = fs::symlink_metadata(path) else {
        return (0, 0);
    };
    if metadata.file_type().is_symlink() {
        return (0, 0);
    }
    if metadata.is_file() {
        return (metadata.len(), 1);
    }
    if !metadata.is_dir() {
        return (0, 0);
    }
    let mut bytes = 0u64;
    let mut files = 0usize;
    let Ok(entries) = fs::read_dir(path) else {
        return (0, 0);
    };
    for entry in entries.flatten() {
        let (child_bytes, child_files) = dir_stats(&entry.path());
        bytes = bytes.saturating_add(child_bytes);
        files = files.saturating_add(child_files);
    }
    (bytes, files)
}

pub fn dir_size(path: &Path) -> u64 {
    dir_stats(path).0
}

fn file_group_size(paths: &[PathBuf]) -> u64 {
    paths
        .iter()
        .map(|path| {
            fs::symlink_metadata(path)
                .map(|meta| meta.len())
                .unwrap_or(0)
        })
        .sum()
}

fn cache_paths(root: &Path, cache_dir: Option<&Path>) -> Vec<PathBuf> {
    let primary = cache_dir
        .map(Path::to_path_buf)
        .unwrap_or_else(|| root.join("cache"));
    let mut paths = vec![primary];
    let karaoke = root.join("karaoke_cache");
    if !paths.contains(&karaoke) {
        paths.push(karaoke);
    }
    paths
}

pub fn breakdown_for(root: &Path, cache_dir: Option<&Path>) -> StorageBreakdown {
    let database_dir = root.join("databases");
    let history_paths = [
        database_dir.join("history.db"),
        database_dir.join("history.db-wal"),
        database_dir.join("history.db-shm"),
    ];
    let cache_bytes = cache_paths(root, cache_dir)
        .iter()
        .map(|path| dir_size(path))
        .sum();
    StorageBreakdown {
        cache_bytes,
        downloads_bytes: dir_size(&root.join("downloads")),
        history_bytes: file_group_size(&history_paths),
        plugins_bytes: dir_size(&root.join("plugins")),
    }
}

fn is_restore_temp_name(name: &str) -> bool {
    name.starts_with('.')
        && name.contains(".restore-")
        && (name.ends_with(".tmp") || name.ends_with(".old"))
}

fn is_backup_snapshot_name(name: &str) -> bool {
    name.starts_with(".backup-")
        && (name.ends_with(".db") || name.ends_with(".db-wal") || name.ends_with(".db-shm"))
}

fn is_restore_validate_name(name: &str) -> bool {
    name.starts_with(".restore-validate-")
}

fn remove_entry(path: &Path) -> SweepSummary {
    let (bytes, files) = dir_stats(path);
    let removed = match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() => fs::remove_file(path).is_ok(),
        Ok(metadata) if metadata.is_dir() => fs::remove_dir_all(path).is_ok(),
        Ok(_) => fs::remove_file(path).is_ok(),
        Err(_) => false,
    };
    if removed {
        SweepSummary {
            removed_bytes: bytes,
            removed_files: files,
        }
    } else {
        SweepSummary::default()
    }
}

fn sweep_entries(dir: &Path, depth: usize, summary: &mut SweepSummary) {
    if depth > MAX_SWEEP_DEPTH {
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
        let name = entry.file_name().to_string_lossy().to_string();
        if is_restore_temp_name(&name) {
            summary.add(remove_entry(&path));
            continue;
        }
        if !file_type.is_dir() {
            continue;
        }
        match name.as_str() {
            "downloads" => sweep_partial_downloads(&path, summary),
            "plugins" => {
                let downloads_temp = path.join(".downloads");
                if downloads_temp.exists() {
                    summary.add(remove_entry(&downloads_temp));
                }
            }
            "backups" => sweep_backup_temps(&path, summary),
            "databases" => sweep_database_temps(&path, summary),
            _ => sweep_entries(&path, depth + 1, summary),
        }
    }
}

fn sweep_partial_downloads(dir: &Path, summary: &mut SweepSummary) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.ends_with(".part") {
            continue;
        }
        if entry
            .file_type()
            .map(|kind| kind.is_file())
            .unwrap_or(false)
        {
            summary.add(remove_entry(&entry.path()));
        }
    }
}

fn sweep_backup_temps(dir: &Path, summary: &mut SweepSummary) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if is_restore_validate_name(&name) || is_restore_temp_name(&name) {
            summary.add(remove_entry(&entry.path()));
        }
    }
}

fn sweep_database_temps(dir: &Path, summary: &mut SweepSummary) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if is_backup_snapshot_name(&name) || is_restore_temp_name(&name) {
            summary.add(remove_entry(&entry.path()));
        }
    }
}

/// Remove leftovers from interrupted backup, restore, download and plugin
/// operations. Never touches completed user downloads, local files, playlists,
/// settings, history databases or installed plugin code.
pub fn sweep_stale_temp_files(root: &Path) -> SweepSummary {
    let mut summary = SweepSummary::default();
    sweep_entries(root, 0, &mut summary);
    summary
}

fn is_safe_cache_dir(cache_dir: &Path, root: &Path) -> bool {
    if !cache_dir.is_absolute() || cache_dir.as_os_str().is_empty() {
        return false;
    }
    if cache_dir == root || root.starts_with(cache_dir) {
        return false;
    }
    if PROTECTED_DIRS
        .iter()
        .any(|name| cache_dir.starts_with(root.join(name)))
    {
        return false;
    }
    if let (Ok(canon_cache), Ok(canon_root)) =
        (fs::canonicalize(cache_dir), fs::canonicalize(root))
    {
        if canon_cache == canon_root || canon_root.starts_with(&canon_cache) {
            return false;
        }
        if PROTECTED_DIRS
            .iter()
            .any(|name| canon_cache.starts_with(canon_root.join(name)))
        {
            return false;
        }
    }
    true
}

fn clear_directory(path: &Path) -> SweepSummary {
    let mut summary = SweepSummary::default();
    if let Ok(entries) = fs::read_dir(path) {
        for entry in entries.flatten() {
            summary.add(remove_entry(&entry.path()));
        }
    }
    summary
}

pub fn clear_cache_dir(cache_dir: &Path, root: &Path) -> StorageClearResult {
    let mut total = SweepSummary::default();
    if !is_safe_cache_dir(cache_dir, root) {
        log::warn!(
            "[storage] Refusing to clear unsafe cache path {}",
            cache_dir.display()
        );
    } else {
        total.add(clear_directory(cache_dir));
    }

    let karaoke_dir = root.join("karaoke_cache");
    if karaoke_dir != cache_dir && is_safe_cache_dir(&karaoke_dir, root) {
        total.add(clear_directory(&karaoke_dir));
    }

    // Always sweep interrupted temp files; these are limited to known
    // partial/restore/backup/plugin temp names and never touch user data.
    total.add(sweep_stale_temp_files(root));

    StorageClearResult {
        removed_bytes: total.removed_bytes,
        removed_files: total.removed_files,
    }
}

fn app_data_dir(app: &AppHandle) -> Result<PathBuf, String> {
    app.path()
        .app_data_dir()
        .map_err(|error| format!("app data dir: {error}"))
}

#[command]
#[specta::specta]
pub fn storage_breakdown(app: AppHandle) -> Result<StorageBreakdown, String> {
    let root = app_data_dir(&app)?;
    let cache_dir = app.path().app_cache_dir().ok();
    Ok(breakdown_for(&root, cache_dir.as_deref()))
}

#[command]
#[specta::specta]
pub fn storage_clear_cache(app: AppHandle) -> Result<StorageClearResult, String> {
    let root = app_data_dir(&app)?;
    let cache_dir = app
        .path()
        .app_cache_dir()
        .unwrap_or_else(|_| root.join("cache"));
    Ok(clear_cache_dir(&cache_dir, &root))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn breakdown_counts_only_the_reported_categories() {
        let root = tempfile::tempdir().unwrap();
        let cache = tempfile::tempdir().unwrap();
        fs::create_dir_all(root.path().join("downloads")).unwrap();
        fs::create_dir_all(root.path().join("plugins/pkg")).unwrap();
        fs::create_dir_all(root.path().join("databases")).unwrap();
        fs::write(root.path().join("downloads/track.m4a"), b"12345").unwrap();
        fs::write(root.path().join("plugins/pkg/index.js"), b"123").unwrap();
        fs::write(root.path().join("databases/history.db"), b"1234567").unwrap();
        fs::write(root.path().join("databases/history.db-wal"), b"12").unwrap();
        fs::write(root.path().join("settings.json"), b"{}").unwrap();
        fs::write(cache.path().join("art.img"), b"1234").unwrap();

        let breakdown = breakdown_for(root.path(), Some(cache.path()));
        assert_eq!(breakdown.downloads_bytes, 5);
        assert_eq!(breakdown.plugins_bytes, 3);
        assert_eq!(breakdown.history_bytes, 9);
        assert_eq!(breakdown.cache_bytes, 4);
    }

    #[test]
    fn breakdown_includes_karaoke_cache_as_disposable() {
        let root = tempfile::tempdir().unwrap();
        let cache = tempfile::tempdir().unwrap();
        fs::create_dir_all(root.path().join("karaoke_cache")).unwrap();
        fs::write(root.path().join("karaoke_cache/song.wav"), b"123").unwrap();
        fs::write(cache.path().join("art.img"), b"12").unwrap();

        let breakdown = breakdown_for(root.path(), Some(cache.path()));
        assert_eq!(breakdown.cache_bytes, 5);
    }

    #[test]
    fn sweep_removes_interrupted_temp_files_and_keeps_user_data() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir_all(root.path().join("downloads")).unwrap();
        fs::create_dir_all(root.path().join("plugins/installed")).unwrap();
        fs::create_dir_all(root.path().join("plugins/.downloads/pkg")).unwrap();
        fs::create_dir_all(root.path().join("databases")).unwrap();
        fs::create_dir_all(root.path().join("backups")).unwrap();
        fs::create_dir_all(root.path().join("playlists")).unwrap();

        fs::write(root.path().join("downloads/keep.m4a"), b"audio").unwrap();
        fs::write(root.path().join("downloads/keep.part"), b"partial").unwrap();
        fs::write(root.path().join("downloads/local-song.flac"), b"local").unwrap();
        fs::write(root.path().join("plugins/installed/index.js"), b"plugin").unwrap();
        fs::write(root.path().join("plugins/.downloads/pkg.zip"), b"zip").unwrap();
        fs::write(root.path().join("plugins/.downloads/pkg/index.js"), b"tmp").unwrap();
        fs::write(root.path().join("databases/history.db"), b"db").unwrap();
        fs::write(root.path().join("databases/.backup-abc.db"), b"tmp").unwrap();
        fs::write(root.path().join("databases/.backup-abc.db-wal"), b"tmp").unwrap();
        fs::write(root.path().join("backups/keep.snb"), b"backup").unwrap();
        fs::write(root.path().join("backups/.restore-validate-abc.db"), b"tmp").unwrap();
        fs::write(
            root.path().join("backups/.restore-validate-abc.db-shm"),
            b"tmp",
        )
        .unwrap();
        fs::write(root.path().join("playlists/index.json"), b"user").unwrap();
        fs::write(
            root.path().join("playlists/.index.json.restore-abc.tmp"),
            b"tmp",
        )
        .unwrap();
        fs::write(root.path().join(".settings.json.restore-abc.old"), b"old").unwrap();
        fs::write(root.path().join("settings.json"), b"{}").unwrap();

        let summary = sweep_stale_temp_files(root.path());
        assert_eq!(summary.removed_files, 9);
        assert!(root.path().join("downloads/keep.m4a").exists());
        assert!(!root.path().join("downloads/keep.part").exists());
        assert!(root.path().join("downloads/local-song.flac").exists());
        assert!(root.path().join("plugins/installed/index.js").exists());
        assert!(!root.path().join("plugins/.downloads").exists());
        assert!(root.path().join("databases/history.db").exists());
        assert!(!root.path().join("databases/.backup-abc.db").exists());
        assert!(!root.path().join("databases/.backup-abc.db-wal").exists());
        assert!(root.path().join("backups/keep.snb").exists());
        assert!(!root
            .path()
            .join("backups/.restore-validate-abc.db")
            .exists());
        assert!(!root
            .path()
            .join("backups/.restore-validate-abc.db-shm")
            .exists());
        assert!(root.path().join("playlists/index.json").exists());
        assert!(!root
            .path()
            .join("playlists/.index.json.restore-abc.tmp")
            .exists());
        assert!(!root.path().join(".settings.json.restore-abc.old").exists());
        assert!(root.path().join("settings.json").exists());
    }

    #[test]
    fn clear_cache_removes_cache_and_temps_but_keeps_user_storage() {
        let root = tempfile::tempdir().unwrap();
        let cache = root.path().join("cache");
        fs::create_dir_all(cache.join("http")).unwrap();
        fs::create_dir_all(root.path().join("karaoke_cache")).unwrap();
        fs::create_dir_all(root.path().join("downloads")).unwrap();
        fs::create_dir_all(root.path().join("plugins")).unwrap();
        fs::create_dir_all(root.path().join("databases")).unwrap();
        fs::create_dir_all(root.path().join("playlists")).unwrap();
        fs::create_dir_all(root.path().join("backups")).unwrap();
        fs::write(cache.join("http/cover.jpg"), b"12345").unwrap();
        fs::write(root.path().join("karaoke_cache/a.wav"), b"123").unwrap();
        fs::write(root.path().join("downloads/track.m4a"), b"user").unwrap();
        fs::write(root.path().join("plugins/index.js"), b"plugin").unwrap();
        fs::write(root.path().join("databases/history.db"), b"history").unwrap();
        fs::write(root.path().join("playlists/index.json"), b"playlist").unwrap();
        fs::write(root.path().join("backups/user.snb"), b"backup").unwrap();
        fs::write(root.path().join("downloads/x.part"), b"part").unwrap();

        let result = clear_cache_dir(&cache, root.path());
        assert_eq!(result.removed_bytes, 12);
        assert_eq!(result.removed_files, 3);
        assert!(!cache.join("http/cover.jpg").exists());
        assert!(!root.path().join("karaoke_cache/a.wav").exists());
        assert!(root.path().join("downloads/track.m4a").exists());
        assert!(root.path().join("plugins/index.js").exists());
        assert!(root.path().join("databases/history.db").exists());
        assert!(root.path().join("playlists/index.json").exists());
        assert!(root.path().join("backups/user.snb").exists());
        assert!(!root.path().join("downloads/x.part").exists());
    }

    #[test]
    fn clear_cache_refuses_root_or_user_data_paths() {
        let root = tempfile::tempdir().unwrap();
        for dir in ["downloads", "playlists", "plugins", "databases", "themes"] {
            fs::create_dir_all(root.path().join(dir)).unwrap();
            fs::write(root.path().join(dir).join("keep.txt"), b"user").unwrap();
        }

        let result = clear_cache_dir(root.path(), root.path());
        assert_eq!(result.removed_files, 0);
        for dir in ["downloads", "playlists", "plugins", "databases", "themes"] {
            let user_file = root.path().join(dir).join("keep.txt");
            assert!(user_file.exists(), "{dir} must be preserved");
            let result = clear_cache_dir(&root.path().join(dir), root.path());
            assert_eq!(result.removed_files, 0);
            assert!(user_file.exists(), "{dir} must be preserved");
        }
    }

    #[test]
    fn clear_cache_refuses_parent_of_app_data() {
        let parent = tempfile::tempdir().unwrap();
        let root = parent.path().join("sonarium");
        fs::create_dir_all(root.join("downloads")).unwrap();
        fs::write(root.join("downloads/track.m4a"), b"user").unwrap();

        let result = clear_cache_dir(parent.path(), &root);
        assert_eq!(result.removed_files, 0);
        assert!(root.join("downloads/track.m4a").exists());
    }
}
