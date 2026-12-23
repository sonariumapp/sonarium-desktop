use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePool, SqliteSynchronous};

const BUSY_TIMEOUT: Duration = Duration::from_secs(5);

pub fn configure(options: SqliteConnectOptions) -> SqliteConnectOptions {
    options
        .journal_mode(SqliteJournalMode::Wal)
        .synchronous(SqliteSynchronous::Normal)
        .foreign_keys(true)
        .busy_timeout(BUSY_TIMEOUT)
        .pragma("cache_size", "-8192")
        .pragma("temp_store", "MEMORY")
}

pub async fn open(path: &Path) -> Result<SqlitePool, String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|err| format!("Failed to create database directory: {err}"))?;
    }

    let options = configure(
        SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(true),
    );

    SqlitePool::connect_with(options)
        .await
        .map_err(|err| format!("Failed to open database: {err}"))
}

/// True when the file cannot be used as a database at all (garbage, truncated,
/// failing an integrity check). Schema/migration errors are not corruption.
pub async fn is_corrupt(path: &Path) -> bool {
    if !path.exists() {
        return false;
    }
    let Ok(pool) = open(path).await else {
        return true;
    };
    let ok = sqlx::query_scalar::<_, String>("PRAGMA quick_check")
        .fetch_all(&pool)
        .await
        .map(|rows| rows == ["ok"])
        .unwrap_or(false);
    pool.close().await;
    !ok
}

/// Moves an unreadable database and its WAL/SHM sidecars aside as
/// `<name>.corrupt-<unix seconds>` without deleting anything.
pub fn quarantine(path: &Path) -> Result<PathBuf, String> {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0);
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();

    let mut target = path.with_file_name(format!("{name}.corrupt-{stamp}"));
    let mut attempt = 1;
    while target.exists() {
        target = path.with_file_name(format!("{name}.corrupt-{stamp}-{attempt}"));
        attempt += 1;
    }

    std::fs::rename(path, &target)
        .map_err(|err| format!("Could not set the damaged database aside: {err}"))?;
    for suffix in ["-wal", "-shm"] {
        let sidecar = path.with_file_name(format!("{name}{suffix}"));
        if sidecar.exists() {
            let target_sidecar = target.with_file_name(format!(
                "{}{suffix}",
                target
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_default()
            ));
            match std::fs::rename(&sidecar, &target_sidecar) {
                Ok(()) => {}
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
                Err(err) => {
                    return Err(format!(
                        "Could not set the damaged database sidecar aside: {err}"
                    ));
                }
            }
        }
    }

    Ok(target)
}

/// Opens a database, setting a corrupt file aside first and starting fresh.
pub async fn open_recovering(path: &Path) -> Result<(SqlitePool, Option<PathBuf>), String> {
    let mut moved = None;
    if path.exists() && is_corrupt(path).await {
        moved = Some(quarantine(path)?);
    }
    Ok((open(path).await?, moved))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn open_sets_bounded_sqlite_pragmas() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("history.db");
        let pool = open(&db).await.unwrap();

        let journal: String = sqlx::query_scalar("PRAGMA journal_mode")
            .fetch_one(&pool)
            .await
            .unwrap();
        let synchronous: i64 = sqlx::query_scalar("PRAGMA synchronous")
            .fetch_one(&pool)
            .await
            .unwrap();
        let foreign_keys: i64 = sqlx::query_scalar("PRAGMA foreign_keys")
            .fetch_one(&pool)
            .await
            .unwrap();
        let busy_timeout: i64 = sqlx::query_scalar("PRAGMA busy_timeout")
            .fetch_one(&pool)
            .await
            .unwrap();
        let cache_size: i64 = sqlx::query_scalar("PRAGMA cache_size")
            .fetch_one(&pool)
            .await
            .unwrap();

        assert_eq!(journal.to_ascii_lowercase(), "wal");
        assert_eq!(synchronous, 1);
        assert_eq!(foreign_keys, 1);
        assert_eq!(busy_timeout, 5000);
        assert_eq!(cache_size, -8192);
        pool.close().await;
    }

    #[tokio::test]
    async fn corrupt_database_is_quarantined_and_reopened() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("history.db");
        std::fs::write(&db, b"not a sqlite database at all").unwrap();

        let (pool, moved) = open_recovering(&db).await.unwrap();
        let moved = moved.expect("corrupt file should be moved aside");
        assert!(moved.exists());
        assert_eq!(
            std::fs::read(&moved).unwrap(),
            b"not a sqlite database at all"
        );
        let ok: String = sqlx::query_scalar("PRAGMA quick_check")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(ok, "ok");
        pool.close().await;
    }
}
