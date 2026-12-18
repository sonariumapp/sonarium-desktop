pub mod artwork;
pub mod changes;
pub mod commands;
pub mod import;
pub mod jobs;
pub mod query;
pub mod roots;
pub mod tags;
pub mod tracks;
pub mod types;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, PoisonError};

use sqlx::sqlite::SqlitePool;
use tauri::Manager;
use tokio::sync::watch;

use artwork::ArtworkCache;
use types::{ImportJob, LibraryPage, LibraryPageRequest, LibraryRoot, LibraryStats, LibraryTrack};

pub const TAG_READ_CONCURRENCY: usize = 16;

#[derive(Clone)]
pub struct Library {
    pub(crate) pool: SqlitePool,
    pub(crate) artwork: ArtworkCache,
    pub(crate) tag_semaphore: Arc<tokio::sync::Semaphore>,
    pub(crate) cancel_flags: Arc<Mutex<HashMap<String, Arc<AtomicBool>>>>,
    pub(crate) app: Option<tauri::AppHandle>,
}

impl Library {
    pub fn from_pool(
        pool: SqlitePool,
        artwork_dir: PathBuf,
        app: Option<tauri::AppHandle>,
        tag_read_slots: usize,
    ) -> Self {
        Self {
            pool,
            artwork: ArtworkCache::new(artwork_dir),
            tag_semaphore: Arc::new(tokio::sync::Semaphore::new(tag_read_slots.max(1))),
            cancel_flags: Arc::new(Mutex::new(HashMap::new())),
            app,
        }
    }

    pub fn with_app(mut self, app: tauri::AppHandle) -> Self {
        self.app = Some(app);
        self
    }

    pub(crate) fn artwork(&self) -> &ArtworkCache {
        &self.artwork
    }

    pub(crate) fn cancel_flags(
        &self,
    ) -> std::sync::MutexGuard<'_, HashMap<String, Arc<AtomicBool>>> {
        self.cancel_flags
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    pub async fn version(&self) -> Result<i64, String> {
        changes::current_version(&self.pool).await
    }

    pub async fn page(&self, request: LibraryPageRequest) -> Result<LibraryPage, String> {
        query::page(&self.pool, request).await
    }

    pub async fn stats(&self) -> Result<LibraryStats, String> {
        tracks::stats(&self.pool).await
    }

    pub async fn roots(&self) -> Result<Vec<LibraryRoot>, String> {
        roots::list_roots(&self.pool).await
    }

    pub async fn remove_root(&self, root_id: i64) -> Result<bool, String> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|err| format!("Failed to start root removal: {err}"))?;
        let removed = sqlx::query("DELETE FROM library_roots WHERE id = ?")
            .bind(root_id)
            .execute(&mut *tx)
            .await
            .map_err(|err| format!("Failed to remove library folder: {err}"))?
            .rows_affected()
            > 0;
        if removed {
            let version = changes::bump_version_tx(&mut tx).await?;
            tx.commit()
                .await
                .map_err(|err| format!("Failed to commit root removal: {err}"))?;
            changes::emit_changed(&self.app, version);
        } else {
            tx.commit()
                .await
                .map_err(|err| format!("Failed to commit root removal: {err}"))?;
        }
        Ok(removed)
    }

    pub async fn get_job(&self, job_id: &str) -> Result<ImportJob, String> {
        jobs::get_job(&self.pool, job_id).await
    }

    pub async fn list_jobs(&self) -> Result<Vec<ImportJob>, String> {
        jobs::list_jobs(&self.pool).await
    }

    pub async fn relink(&self, track_id: i64, new_path: &str) -> Result<LibraryTrack, String> {
        tracks::relink(self, track_id, new_path).await
    }

    pub async fn artwork_payload(
        &self,
        hash: &str,
    ) -> Result<Option<types::ArtworkPayload>, String> {
        tracks::artwork_payload(self, hash).await
    }
}

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis().min(i64::MAX as u128) as i64)
        .unwrap_or(0)
}

pub async fn open_library(
    db_path: &Path,
    artwork_dir: &Path,
) -> Result<(Library, Option<PathBuf>), String> {
    let (pool, moved) = crate::db::open_recovering(db_path).await?;
    if let Err(err) = sqlx::migrate!("./migrations/library").run(&pool).await {
        log::error!("Failed to run library migrations; leaving the database in place: {err}");
        pool.close().await;
        return Err(format!("Failed to run library migrations: {err}"));
    }
    if let Err(err) = jobs::mark_interrupted(&pool).await {
        log::warn!("Failed to reset interrupted library jobs: {err}");
    }
    Ok((
        Library::from_pool(pool, artwork_dir.to_path_buf(), None, TAG_READ_CONCURRENCY),
        moved,
    ))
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

pub struct LibraryRecovery {
    ready: watch::Receiver<bool>,
    notice: RecoveryNotice,
}

impl LibraryRecovery {
    pub async fn take_notice(&self) -> Option<String> {
        let mut ready = self.ready.clone();
        if ready.wait_for(|ready| *ready).await.is_err() {
            return None;
        }
        self.notice.take()
    }
}

pub fn init_library(app_handle: tauri::AppHandle) {
    let (ready_tx, ready_rx) = watch::channel(false);
    app_handle.manage(LibraryRecovery {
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

        let db_path = data_dir.join("databases").join("library.db");
        let artwork_dir = data_dir.join("artwork");
        match open_library(&db_path, &artwork_dir).await {
            Ok((library, moved)) => {
                if let Some(moved) = moved {
                    log::warn!(
                        "Library database was unreadable; moved it to {} and started a fresh one",
                        moved.display()
                    );
                    app_handle.state::<LibraryRecovery>().notice.set(&moved);
                }
                app_handle.manage(library.with_app(app_handle.clone()));
                log::info!("Library database initialized");
            }
            Err(err) => {
                log::error!("Failed to initialize library database: {err}");
            }
        }

        ready_tx.send_replace(true);
    });
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
