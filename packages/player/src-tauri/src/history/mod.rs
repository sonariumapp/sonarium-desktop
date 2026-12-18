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
                app_handle.manage(HistoryDb(pool));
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
pub mod fixtures;

#[cfg(test)]
#[path = "recovery.test.rs"]
mod recovery_tests;
