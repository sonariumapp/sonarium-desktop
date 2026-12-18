use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePool, SqliteSynchronous};

const BUSY_TIMEOUT: Duration = Duration::from_secs(5);

pub fn configure(options: SqliteConnectOptions) -> SqliteConnectOptions {
    options
        .journal_mode(SqliteJournalMode::Wal)
        // WAL keeps NORMAL durable across app crashes while skipping an fsync
        // per commit. Keep the page cache bounded per connection (KiB).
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
/// failing an integrity check). Schema/migration errors are not corruption and
/// are left to the migration step.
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
                // SQLite can clean up its sidecars as the last connection closes.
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
/// Returns where the damaged file (and any sidecars) were moved, if anywhere.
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
        assert_eq!(busy_timeout, 5_000);
        assert_eq!(cache_size, -8_192);
        pool.close().await;
    }

    #[tokio::test]
    async fn corrupt_database_is_quarantined_and_reopened_fresh() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("history.db");
        let original = b"this is not a sqlite database, just noise";
        std::fs::write(&db, original).unwrap();

        let (pool, moved) = open_recovering(&db).await.unwrap();
        let moved = moved.expect("the damaged file is reported");
        assert_eq!(std::fs::read(&moved).unwrap(), original);
        let check: String = sqlx::query_scalar("PRAGMA quick_check")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(check, "ok");
        pool.close().await;

        let (pool, moved) = open_recovering(&db).await.unwrap();
        assert!(moved.is_none(), "a healthy database is not touched");
        pool.close().await;
    }

    #[tokio::test]
    async fn truncated_database_is_quarantined() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("history.db");
        let pool = open(&db).await.unwrap();
        sqlx::query("CREATE TABLE notes (body TEXT NOT NULL)")
            .execute(&pool)
            .await
            .unwrap();
        for _ in 0..200 {
            sqlx::query("INSERT INTO notes (body) VALUES (?)")
                .bind("x".repeat(100))
                .execute(&pool)
                .await
                .unwrap();
        }
        pool.close().await;

        let bytes = std::fs::read(&db).unwrap();
        let truncated = bytes[..bytes.len() / 2].to_vec();
        std::fs::write(&db, &truncated).unwrap();
        assert!(is_corrupt(&db).await);

        let (pool, moved) = open_recovering(&db).await.unwrap();
        let moved = moved.expect("the truncated file is reported");
        assert_eq!(std::fs::read(&moved).unwrap(), truncated);
        let check: String = sqlx::query_scalar("PRAGMA quick_check")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(check, "ok");
        pool.close().await;
    }

    #[test]
    fn quarantine_moves_wal_and_shm_sidecars_with_the_database() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("history.db");
        let wal = dir.path().join("history.db-wal");
        let shm = dir.path().join("history.db-shm");
        std::fs::write(&db, b"database bytes").unwrap();
        std::fs::write(&wal, b"wal bytes").unwrap();
        std::fs::write(&shm, b"shm bytes").unwrap();

        let moved = quarantine(&db).unwrap();

        assert!(!db.exists());
        assert!(!wal.exists());
        assert!(!shm.exists());
        assert_eq!(std::fs::read(&moved).unwrap(), b"database bytes");
        let moved_wal = PathBuf::from(format!("{}-wal", moved.display()));
        let moved_shm = PathBuf::from(format!("{}-shm", moved.display()));
        assert_eq!(std::fs::read(&moved_wal).unwrap(), b"wal bytes");
        assert_eq!(std::fs::read(&moved_shm).unwrap(), b"shm bytes");
        assert!(moved
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("history.db.corrupt-"));
    }
}
