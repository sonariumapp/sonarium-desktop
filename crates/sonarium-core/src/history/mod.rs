//! Shared listening history database.
//!
//! Both Sonarium Android and gpui desktop open the same SQLite schema and call
//! the same queries. Platform shells only wrap these methods in their own
//! command/RPC layer.

pub mod fingerprint;
pub mod reads;
pub mod stats;
pub mod types;
pub mod writes;

use std::path::{Path, PathBuf};

use sqlx::sqlite::SqlitePool;
use tokio::sync::{RwLock, RwLockReadGuard, RwLockWriteGuard};

pub struct HistoryDb {
    pool: RwLock<SqlitePool>,
}

impl HistoryDb {
    pub fn new(pool: SqlitePool) -> Self {
        Self {
            pool: RwLock::new(pool),
        }
    }

    pub async fn pool(&self) -> RwLockReadGuard<'_, SqlitePool> {
        self.pool.read().await
    }

    /// Held by backup restore while the database is closed, replaced and
    /// reopened, so no query can run against a closed or half-replaced file.
    pub(crate) async fn write_pool(&self) -> RwLockWriteGuard<'_, SqlitePool> {
        self.pool.write().await
    }

    /// Close every pooled connection. Active queries finish first.
    pub async fn close(&self) {
        let pool = self.pool().await.clone();
        pool.close().await;
    }
}

/// Open the history database and run its migrations.
pub async fn open_history(path: &Path) -> Result<(HistoryDb, Option<PathBuf>), String> {
    let (pool, moved) = crate::db::open_recovering(path).await?;
    if let Err(err) = sqlx::migrate!("./migrations/history").run(&pool).await {
        log::error!("Failed to run history migrations; leaving the database in place: {err}");
        pool.close().await;
        return Err(format!("Failed to run history migrations: {err}"));
    }
    Ok((HistoryDb::new(pool), moved))
}

/// Open an already-validated file without the corruption quarantine step.
/// Used by backup restore validation.
pub async fn open_and_migrate(path: &Path) -> Result<HistoryDb, String> {
    let pool = crate::db::open(path).await?;
    if let Err(err) = sqlx::migrate!("./migrations/history").run(&pool).await {
        pool.close().await;
        return Err(format!("Failed to run history migrations: {err}"));
    }
    Ok(HistoryDb::new(pool))
}

const RETENTION_SETTING_KEY: &str = "core.history.retentionDays";
const MS_PER_DAY: i64 = 24 * 60 * 60 * 1000;

pub fn retention_amount_from_settings(path: &Path) -> Option<i64> {
    let contents = std::fs::read_to_string(path).ok()?;
    let json: serde_json::Value = serde_json::from_str(&contents).ok()?;
    let value = json.get(RETENTION_SETTING_KEY)?;
    let days = value
        .as_i64()
        .or_else(|| value.as_str()?.trim().parse::<i64>().ok())?;
    (days > 0).then_some(days)
}

pub async fn prune_to_retention(db: &HistoryDb, path: &Path, now_ms: i64) -> Result<u32, String> {
    let Some(days) = retention_amount_from_settings(path) else {
        return Ok(0);
    };
    let cutoff = now_ms.saturating_sub(days.saturating_mul(MS_PER_DAY));
    db.prune_before(cutoff).await
}

#[cfg(test)]
pub mod fixtures;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_retention_days_from_persisted_settings() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");

        std::fs::write(&path, r#"{"core.history.retentionDays":"90"}"#).unwrap();
        assert_eq!(retention_amount_from_settings(&path), Some(90));

        std::fs::write(&path, r#"{"core.history.retentionDays":30}"#).unwrap();
        assert_eq!(retention_amount_from_settings(&path), Some(30));

        std::fs::write(&path, r#"{"core.history.retentionDays":"0"}"#).unwrap();
        assert_eq!(retention_amount_from_settings(&path), None);

        std::fs::write(&path, r#"{"other":1}"#).unwrap();
        assert_eq!(retention_amount_from_settings(&path), None);

        std::fs::write(&path, "not json").unwrap();
        assert_eq!(retention_amount_from_settings(&path), None);
    }
}
