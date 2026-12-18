pub mod commands;
pub mod fingerprint;
pub mod reads;
pub mod stats;
pub mod types;
pub mod writes;

use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use sqlx::sqlite::SqlitePool;
use tauri::Manager;
use tokio::sync::watch;

pub struct HistoryDb(pub SqlitePool);

impl HistoryDb {
    pub(crate) fn pool(&self) -> &SqlitePool {
        &self.0
    }
}

#[derive(Default)]
pub struct RecoveryNotice(Mutex<Option<String>>);

impl RecoveryNotice {
    fn set(&self, path: &Path) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) =
            Some(path.to_string_lossy().into_owned());
    }

    pub fn take(&self) -> Option<String> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).take()
    }
}

/// Startup state shared with `history_take_recovery_notice`. Commands wait
/// until history initialization finishes before reading the notice.
pub struct HistoryRecovery {
    ready: watch::Receiver<bool>,
    notice: RecoveryNotice,
}

impl HistoryRecovery {
    pub async fn take_notice(&self) -> Option<String> {
        let mut ready = self.ready.clone();
        if ready.wait_for(|ready| *ready).await.is_err() {
            return None;
        }
        self.notice.take()
    }
}

pub async fn open_history(path: &Path) -> Result<(SqlitePool, Option<PathBuf>), String> {
    let (pool, moved) = crate::db::open_recovering(path).await?;
    if let Err(err) = sqlx::migrate!("./migrations/history").run(&pool).await {
        log::error!("Failed to run history migrations; leaving the database in place: {err}");
        pool.close().await;
        return Err(format!("Failed to run history migrations: {err}"));
    }
    Ok((pool, moved))
}

const RETENTION_SETTING_KEY: &str = "core.history.retentionDays";
const MS_PER_DAY: i64 = 24 * 60 * 60 * 1000;

fn retention_amount_from_settings(path: &Path) -> Option<i64> {
    let contents = std::fs::read_to_string(path).ok()?;
    let json: serde_json::Value = serde_json::from_str(&contents).ok()?;
    let value = json.get(RETENTION_SETTING_KEY)?;
    let days = value
        .as_i64()
        .or_else(|| value.as_str()?.trim().parse::<i64>().ok())?;
    (days > 0).then_some(days)
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

pub fn init_history(app_handle: tauri::AppHandle) {
    let (ready_tx, ready_rx) = watch::channel(false);
    app_handle.manage(HistoryRecovery {
        ready: ready_rx,
        notice: RecoveryNotice::default(),
    });

    tauri::async_runtime::spawn(async move {
        let data_dir = match app_handle.path().app_data_dir() {
            Ok(dir) => dir,
            Err(err) => {
                log::error!("Failed to resolve app data dir: {err}");
                ready_tx.send_replace(true);
                return;
            }
        };

        match open_history(&data_dir.join("databases").join("history.db")).await {
            Ok((pool, moved)) => {
                if let Some(moved) = moved {
                    log::warn!(
                        "History database was unreadable; moved it to {} and started a fresh one",
                        moved.display()
                    );
                    app_handle.state::<HistoryRecovery>().notice.set(&moved);
                }
                let db = HistoryDb(pool);
                if let Some(days) = retention_amount_from_settings(&data_dir.join("settings.json"))
                {
                    let cutoff = now_ms().saturating_sub(days.saturating_mul(MS_PER_DAY));
                    match db.prune_before(cutoff).await {
                        Ok(0) => {}
                        Ok(pruned) => log::info!(
                            "Pruned {pruned} history {} older than {days} days",
                            if pruned == 1 { "play" } else { "plays" }
                        ),
                        Err(err) => log::warn!("History retention prune failed: {err}"),
                    }
                }
                app_handle.manage(db);
                log::info!("History database initialized");
            }
            Err(err) => {
                log::error!("Failed to initialize history database: {err}");
            }
        }

        ready_tx.send_replace(true);
    });
}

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

#[cfg(test)]
pub mod fixtures;

#[cfg(test)]
#[path = "recovery.test.rs"]
mod recovery_tests;
