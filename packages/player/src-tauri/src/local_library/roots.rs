use std::fs;
use std::path::Path;

use sqlx::sqlite::SqlitePool;

use super::now_ms;
use super::types::LibraryRoot;

pub fn canonicalize_dir(path: &Path) -> Result<std::path::PathBuf, String> {
    let canonical = fs::canonicalize(path)
        .map_err(|err| format!("Could not resolve folder '{}': {err}", path.display()))?;
    let meta = fs::metadata(&canonical)
        .map_err(|err| format!("Could not read folder '{}': {err}", canonical.display()))?;
    if !meta.is_dir() {
        return Err(format!("'{}' is not a folder", path.display()));
    }
    Ok(canonical)
}

pub fn canonicalize_file(path: &Path) -> Result<std::path::PathBuf, String> {
    let canonical = fs::canonicalize(path)
        .map_err(|err| format!("Could not resolve file '{}': {err}", path.display()))?;
    let meta = fs::metadata(&canonical)
        .map_err(|err| format!("Could not read file '{}': {err}", canonical.display()))?;
    if !meta.is_file() {
        return Err(format!("'{}' is not a file", path.display()));
    }
    Ok(canonical)
}

pub async fn add_root(pool: &SqlitePool, canonical_path: &str) -> Result<LibraryRoot, String> {
    let now = now_ms();
    sqlx::query(
        "INSERT INTO library_roots (path, added_at) VALUES (?, ?) ON CONFLICT(path) DO NOTHING",
    )
    .bind(canonical_path)
    .bind(now)
    .execute(pool)
    .await
    .map_err(|err| format!("Failed to add library folder: {err}"))?;
    root_by_path(pool, canonical_path).await
}

pub async fn root_by_path(pool: &SqlitePool, path: &str) -> Result<LibraryRoot, String> {
    sqlx::query_as::<_, LibraryRoot>(
        "SELECT id, path, added_at, last_scan_at FROM library_roots WHERE path = ?",
    )
    .bind(path)
    .fetch_one(pool)
    .await
    .map_err(|err| format!("Failed to load library folder: {err}"))
}

pub async fn list_roots(pool: &SqlitePool) -> Result<Vec<LibraryRoot>, String> {
    sqlx::query_as::<_, LibraryRoot>(
        "SELECT id, path, added_at, last_scan_at FROM library_roots ORDER BY path COLLATE NOCASE, id",
    )
    .fetch_all(pool)
    .await
    .map_err(|err| format!("Failed to list library folders: {err}"))
}

pub async fn find_root_for_path(
    pool: &SqlitePool,
    canonical_path: &str,
) -> Result<Option<i64>, String> {
    let roots = list_roots(pool).await?;
    let target = Path::new(canonical_path);
    let mut best: Option<(usize, i64)> = None;
    for root in roots {
        if target.starts_with(Path::new(&root.path)) {
            let len = root.path.len();
            if best.map(|(best_len, _)| len > best_len).unwrap_or(true) {
                best = Some((len, root.id));
            }
        }
    }
    Ok(best.map(|(_, id)| id))
}
