use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use futures::future::join_all;
use sqlx::sqlite::SqlitePool;
use walkdir::WalkDir;

use super::changes::{bump_version_tx, current_version, emit_changed};
use super::jobs;
use super::roots::{self, canonicalize_dir};
use super::tags::{self, is_audio_path, ReadTrack};
use super::types::{ImportJob, ImportJobStatus};
use super::{now_ms, Library};

const BATCH_SIZE: usize = 16;

#[derive(sqlx::FromRow)]
struct ExistingTrack {
    file_size: i64,
    modified_ms: i64,
    available: bool,
}

struct FileMeta {
    size: i64,
    modified_ms: i64,
}

impl Library {
    pub async fn create_import_job(&self, path: &str) -> Result<ImportJob, String> {
        let canonical = canonicalize_dir(Path::new(path))?;
        let canonical_str = canonical.to_string_lossy().into_owned();
        let root = roots::add_root(&self.pool, &canonical_str).await?;

        let root_for_walk = canonical.clone();
        let (paths, skipped) =
            tokio::task::spawn_blocking(move || walk_audio_files(&root_for_walk))
                .await
                .map_err(|err| format!("Folder scan task failed: {err}"))??;

        let now = now_ms();
        let job_id = uuid::Uuid::new_v4().to_string();
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|err| format!("Failed to start import transaction: {err}"))?;
        sqlx::query(
            "INSERT INTO import_jobs \
             (id, root_id, root_path, status, created_at, updated_at, total, processed, imported, \
              updated, unchanged, skipped, failed, current_path, error) \
             VALUES (?, ?, ?, 'pending', ?, ?, ?, 0, 0, 0, 0, ?, 0, NULL, NULL)",
        )
        .bind(&job_id)
        .bind(root.id)
        .bind(&canonical_str)
        .bind(now)
        .bind(now)
        .bind(paths.len() as i64)
        .bind(skipped)
        .execute(&mut *tx)
        .await
        .map_err(|err| format!("Failed to create import job: {err}"))?;

        for path in &paths {
            sqlx::query(
                "INSERT INTO import_job_items (job_id, path, status, error, updated_at) \
                 VALUES (?, ?, 'pending', NULL, ?)",
            )
            .bind(&job_id)
            .bind(path)
            .bind(now)
            .execute(&mut *tx)
            .await
            .map_err(|err| format!("Failed to persist import job items: {err}"))?;
        }
        tx.commit()
            .await
            .map_err(|err| format!("Failed to commit import job: {err}"))?;

        self.register_job(&job_id);
        jobs::get_job(&self.pool, &job_id).await
    }

    pub fn register_job(&self, job_id: &str) {
        let mut flags = self.cancel_flags();
        flags
            .entry(job_id.to_string())
            .or_insert_with(|| Arc::new(AtomicBool::new(false)));
    }

    pub fn cancel_flag(&self, job_id: &str) -> Arc<AtomicBool> {
        let mut flags = self.cancel_flags();
        flags
            .entry(job_id.to_string())
            .or_insert_with(|| Arc::new(AtomicBool::new(false)))
            .clone()
    }

    pub async fn cancel_import(&self, job_id: &str) -> Result<bool, String> {
        {
            let flags = self.cancel_flags();
            if let Some(flag) = flags.get(job_id) {
                flag.store(true, Ordering::SeqCst);
                return Ok(true);
            }
        }
        let job = jobs::get_job(&self.pool, job_id).await?;
        if matches!(
            job.status,
            ImportJobStatus::Pending | ImportJobStatus::Interrupted | ImportJobStatus::Cancelled
        ) {
            sqlx::query(
                "UPDATE import_jobs SET status = 'cancelled', current_path = NULL, updated_at = ? \
                 WHERE id = ?",
            )
            .bind(now_ms())
            .bind(job_id)
            .execute(&self.pool)
            .await
            .map_err(|err| format!("Failed to cancel import job: {err}"))?;
            return Ok(true);
        }
        Ok(false)
    }

    pub async fn import_folder(&self, path: &str) -> Result<ImportJob, String> {
        let job = self.create_import_job(path).await?;
        self.run_import_job(&job.id).await
    }

    pub async fn spawn_import(&self, path: &str) -> Result<ImportJob, String> {
        let job = self.create_import_job(path).await?;
        let library = self.clone();
        let job_id = job.id.clone();
        tokio::spawn(async move {
            if let Err(err) = library.run_import_job(&job_id).await {
                log::error!("Library import job {job_id} failed: {err}");
            }
        });
        Ok(job)
    }

    pub async fn resume_import_job(&self, job_id: &str) -> Result<ImportJob, String> {
        let job = jobs::get_job(&self.pool, job_id).await?;
        if job.status == ImportJobStatus::Running {
            return Err("Import job is already running".to_string());
        }
        sqlx::query(
            "UPDATE import_jobs SET status = 'pending', error = NULL, current_path = NULL, \
             updated_at = ? WHERE id = ?",
        )
        .bind(now_ms())
        .bind(job_id)
        .execute(&self.pool)
        .await
        .map_err(|err| format!("Failed to prepare import resume: {err}"))?;
        self.register_job(job_id);
        jobs::get_job(&self.pool, job_id).await
    }

    pub async fn resume_import(&self, job_id: &str) -> Result<ImportJob, String> {
        self.resume_import_job(job_id).await?;
        self.run_import_job(job_id).await
    }

    pub async fn spawn_resume_import(&self, job_id: &str) -> Result<ImportJob, String> {
        let job = self.resume_import_job(job_id).await?;
        let library = self.clone();
        let job_id = job.id.clone();
        tokio::spawn(async move {
            if let Err(err) = library.run_import_job(&job_id).await {
                log::error!("Library import job {job_id} failed: {err}");
            }
        });
        Ok(job)
    }

    pub async fn run_import_job(&self, job_id: &str) -> Result<ImportJob, String> {
        let cancel = self.cancel_flag(job_id);
        let start_version = current_version(&self.pool).await.unwrap_or(0);
        let result = self.run_import_inner(job_id, &cancel, start_version).await;
        self.unregister_job(job_id);
        if let Err(err) = &result {
            let _ = jobs::fail_job(&self.pool, job_id, err).await;
        }
        result
    }

    fn unregister_job(&self, job_id: &str) {
        let mut flags = self.cancel_flags();
        flags.remove(job_id);
    }

    async fn run_import_inner(
        &self,
        job_id: &str,
        cancel: &AtomicBool,
        start_version: i64,
    ) -> Result<ImportJob, String> {
        let job = jobs::get_job(&self.pool, job_id).await?;
        jobs::mark_running(&self.pool, job_id).await?;

        let mut cancelled = false;
        loop {
            if cancel.load(Ordering::SeqCst) {
                cancelled = true;
                break;
            }
            let batch = jobs::pending_items(&self.pool, job_id, BATCH_SIZE as i64).await?;
            if batch.is_empty() {
                break;
            }

            let mut unchanged = Vec::new();
            let mut failed_meta = Vec::new();
            let mut to_read: Vec<(String, Option<ExistingTrack>)> = Vec::new();
            for path in batch {
                let existing = existing_track(&self.pool, &path).await?;
                match file_meta(Path::new(&path)) {
                    Ok(meta) => {
                        let same = existing
                            .as_ref()
                            .map(|track| {
                                track.file_size == meta.size
                                    && track.modified_ms == meta.modified_ms
                                    && track.available
                            })
                            .unwrap_or(false);
                        if same {
                            unchanged.push(path);
                        } else {
                            to_read.push((path, existing));
                        }
                    }
                    Err(err) => failed_meta.push((path, err)),
                }
            }

            for path in unchanged {
                if cancel.load(Ordering::SeqCst) {
                    cancelled = true;
                    break;
                }
                self.mark_unchanged(job_id, &path).await?;
            }
            if cancelled {
                break;
            }

            for (path, error) in failed_meta {
                if cancel.load(Ordering::SeqCst) {
                    cancelled = true;
                    break;
                }
                self.mark_failed(job_id, &path, &error).await?;
            }
            if cancelled {
                break;
            }

            if !to_read.is_empty() {
                let mut reads = Vec::with_capacity(to_read.len());
                for (path, existing) in to_read {
                    let library = self.clone();
                    let read_path = path.clone();
                    reads.push(async move {
                        let result = library.read_track_limited(&read_path).await;
                        (path, existing, result)
                    });
                }
                let results = join_all(reads).await;

                for (path, existing, result) in results {
                    if cancel.load(Ordering::SeqCst) {
                        cancelled = true;
                        break;
                    }
                    match result {
                        Ok(read) => {
                            self.save_track(job_id, &job.root_id, &path, existing.is_some(), read)
                                .await?;
                        }
                        Err(err) => {
                            self.mark_failed(job_id, &path, &err).await?;
                        }
                    }
                }
            }
            if cancelled {
                break;
            }
        }

        if cancelled {
            sqlx::query(
                "UPDATE import_jobs SET status = 'cancelled', current_path = NULL, updated_at = ? \
                 WHERE id = ?",
            )
            .bind(now_ms())
            .bind(job_id)
            .execute(&self.pool)
            .await
            .map_err(|err| format!("Failed to record cancelled import: {err}"))?;
            let finished = jobs::get_job(&self.pool, job_id).await?;
            let version = current_version(&self.pool).await.unwrap_or(start_version);
            if version != start_version {
                emit_changed(&self.app, version);
            }
            return Ok(finished);
        }

        let now = now_ms();
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|err| format!("Failed to start reconcile transaction: {err}"))?;
        let missing = sqlx::query(
            "UPDATE tracks SET available = 0, unavailable_since = COALESCE(unavailable_since, ?), \
             updated_at = ? WHERE root_id = ? AND available = 1 AND path NOT IN \
             (SELECT path FROM import_job_items WHERE job_id = ?)",
        )
        .bind(now)
        .bind(now)
        .bind(&job.root_id)
        .bind(job_id)
        .execute(&mut *tx)
        .await
        .map_err(|err| format!("Failed to reconcile missing tracks: {err}"))?
        .rows_affected();
        if missing > 0 {
            bump_version_tx(&mut tx).await?;
        }
        sqlx::query("UPDATE library_roots SET last_scan_at = ? WHERE id = ?")
            .bind(now)
            .bind(&job.root_id)
            .execute(&mut *tx)
            .await
            .map_err(|err| format!("Failed to update folder scan time: {err}"))?;
        sqlx::query(
            "UPDATE import_jobs SET status = 'completed', current_path = NULL, error = NULL, \
             updated_at = ? WHERE id = ?",
        )
        .bind(now)
        .bind(job_id)
        .execute(&mut *tx)
        .await
        .map_err(|err| format!("Failed to complete import job: {err}"))?;
        tx.commit()
            .await
            .map_err(|err| format!("Failed to commit import completion: {err}"))?;

        if let Err(err) = self.artwork.prune_from_db(self.pool.clone()).await {
            log::warn!("Failed to prune artwork cache: {err}");
        }
        let finished = jobs::get_job(&self.pool, job_id).await?;
        let version = current_version(&self.pool).await.unwrap_or(start_version);
        if version != start_version {
            emit_changed(&self.app, version);
        }
        Ok(finished)
    }

    async fn read_track_limited(&self, path: &str) -> Result<ReadTrack, String> {
        let permit = self
            .tag_semaphore
            .clone()
            .acquire_owned()
            .await
            .map_err(|_| "Tag reader limiter closed".to_string())?;
        let cache = self.artwork.clone();
        let path = PathBuf::from(path);
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            tags::read_track_file(&path, &cache)
        })
        .await
        .map_err(|err| format!("Tag read task failed: {err}"))?
    }

    async fn mark_unchanged(&self, job_id: &str, path: &str) -> Result<(), String> {
        let now = now_ms();
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|err| format!("Failed to start import update: {err}"))?;
        let updated_item = sqlx::query(
            "UPDATE import_job_items SET status = 'done', error = NULL, updated_at = ? \
             WHERE job_id = ? AND path = ? AND status = 'pending'",
        )
        .bind(now)
        .bind(job_id)
        .bind(path)
        .execute(&mut *tx)
        .await
        .map_err(|err| format!("Failed to update import item: {err}"))?
        .rows_affected();
        if updated_item == 0 {
            tx.commit()
                .await
                .map_err(|err| format!("Failed to commit import update: {err}"))?;
            return Ok(());
        }
        sqlx::query(
            "UPDATE import_jobs SET processed = processed + 1, unchanged = unchanged + 1, \
             current_path = ?, updated_at = ? WHERE id = ?",
        )
        .bind(path)
        .bind(now)
        .bind(job_id)
        .execute(&mut *tx)
        .await
        .map_err(|err| format!("Failed to update import progress: {err}"))?;
        tx.commit()
            .await
            .map_err(|err| format!("Failed to commit import update: {err}"))?;
        Ok(())
    }

    async fn mark_failed(&self, job_id: &str, path: &str, error: &str) -> Result<(), String> {
        let now = now_ms();
        let error = jobs::truncate_error(error);
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|err| format!("Failed to start import update: {err}"))?;
        let updated_item = sqlx::query(
            "UPDATE import_job_items SET status = 'failed', error = ?, updated_at = ? \
             WHERE job_id = ? AND path = ? AND status = 'pending'",
        )
        .bind(&error)
        .bind(now)
        .bind(job_id)
        .bind(path)
        .execute(&mut *tx)
        .await
        .map_err(|err| format!("Failed to update import item: {err}"))?
        .rows_affected();
        if updated_item == 0 {
            tx.commit()
                .await
                .map_err(|err| format!("Failed to commit import update: {err}"))?;
            return Ok(());
        }
        sqlx::query(
            "UPDATE import_jobs SET processed = processed + 1, failed = failed + 1, \
             current_path = ?, updated_at = ? WHERE id = ?",
        )
        .bind(path)
        .bind(now)
        .bind(job_id)
        .execute(&mut *tx)
        .await
        .map_err(|err| format!("Failed to update import progress: {err}"))?;
        tx.commit()
            .await
            .map_err(|err| format!("Failed to commit import update: {err}"))?;
        Ok(())
    }

    async fn save_track(
        &self,
        job_id: &str,
        root_id: &i64,
        path: &str,
        existing: bool,
        read: ReadTrack,
    ) -> Result<(), String> {
        let now = now_ms();
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|err| format!("Failed to start track save: {err}"))?;

        let updated_item = sqlx::query(
            "UPDATE import_job_items SET status = 'done', error = NULL, updated_at = ? \
             WHERE job_id = ? AND path = ? AND status = 'pending'",
        )
        .bind(now)
        .bind(job_id)
        .bind(path)
        .execute(&mut *tx)
        .await
        .map_err(|err| format!("Failed to update import item: {err}"))?
        .rows_affected();
        if updated_item == 0 {
            tx.commit()
                .await
                .map_err(|err| format!("Failed to commit track save: {err}"))?;
            return Ok(());
        }

        sqlx::query(
            "INSERT INTO tracks \
             (root_id, path, file_name, title, artist, album, duration_ms, track_no, format, \
              file_size, modified_ms, artwork_hash, artwork_ext, available, unavailable_since, \
              indexed_at, updated_at) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 1, NULL, ?, ?) \
             ON CONFLICT(path) DO UPDATE SET \
              root_id = excluded.root_id, file_name = excluded.file_name, title = excluded.title, \
              artist = excluded.artist, album = excluded.album, \
              duration_ms = excluded.duration_ms, track_no = excluded.track_no, \
              format = excluded.format, file_size = excluded.file_size, \
              modified_ms = excluded.modified_ms, artwork_hash = excluded.artwork_hash, \
              artwork_ext = excluded.artwork_ext, available = 1, unavailable_since = NULL, \
              updated_at = excluded.updated_at",
        )
        .bind(root_id)
        .bind(path)
        .bind(&read.file_name)
        .bind(&read.title)
        .bind(&read.artist)
        .bind(&read.album)
        .bind(read.duration_ms)
        .bind(read.track_no)
        .bind(&read.format)
        .bind(read.file_size)
        .bind(read.modified_ms)
        .bind(&read.artwork_hash)
        .bind(&read.artwork_ext)
        .bind(now)
        .bind(now)
        .execute(&mut *tx)
        .await
        .map_err(|err| format!("Failed to save track: {err}"))?;

        if existing {
            sqlx::query(
                "UPDATE import_jobs SET processed = processed + 1, updated = updated + 1, \
                 current_path = ?, updated_at = ? WHERE id = ?",
            )
            .bind(path)
            .bind(now)
            .bind(job_id)
            .execute(&mut *tx)
            .await
            .map_err(|err| format!("Failed to update import progress: {err}"))?;
        } else {
            sqlx::query(
                "UPDATE import_jobs SET processed = processed + 1, imported = imported + 1, \
                 current_path = ?, updated_at = ? WHERE id = ?",
            )
            .bind(path)
            .bind(now)
            .bind(job_id)
            .execute(&mut *tx)
            .await
            .map_err(|err| format!("Failed to update import progress: {err}"))?;
        }
        bump_version_tx(&mut tx).await?;
        tx.commit()
            .await
            .map_err(|err| format!("Failed to commit track save: {err}"))?;
        Ok(())
    }
}

async fn existing_track(pool: &SqlitePool, path: &str) -> Result<Option<ExistingTrack>, String> {
    sqlx::query_as::<_, ExistingTrack>(
        "SELECT file_size, modified_ms, available FROM tracks WHERE path = ?",
    )
    .bind(path)
    .fetch_optional(pool)
    .await
    .map_err(|err| format!("Failed to look up existing track: {err}"))
}

fn file_meta(path: &Path) -> Result<FileMeta, String> {
    let meta = fs::metadata(path).map_err(|err| format!("Could not stat file: {err}"))?;
    if !meta.is_file() {
        return Err("Path is not a regular file".to_string());
    }
    let modified_ms = meta
        .modified()
        .ok()
        .and_then(|modified| modified.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|duration| duration.as_millis().min(i64::MAX as u128) as i64)
        .unwrap_or(0);
    Ok(FileMeta {
        size: meta.len().min(i64::MAX as u64) as i64,
        modified_ms,
    })
}

fn walk_audio_files(root: &Path) -> Result<(Vec<String>, i64), String> {
    let mut paths = Vec::new();
    let mut skipped = 0i64;

    let walker = WalkDir::new(root)
        .follow_links(false)
        .sort_by_file_name()
        .into_iter()
        .filter_entry(|entry| entry.depth() == 0 || !entry.path_is_symlink());

    for entry in walker {
        let entry = match entry {
            Ok(entry) => entry,
            Err(err) => {
                log::warn!("Skipping unreadable library entry: {err}");
                skipped += 1;
                continue;
            }
        };
        if entry.depth() == 0 {
            continue;
        }
        let file_type = entry.file_type();
        if file_type.is_dir() {
            continue;
        }
        let path = entry.path();
        if file_type.is_file() && is_audio_path(path) {
            paths.push(path.to_string_lossy().into_owned());
        } else {
            skipped += 1;
        }
    }
    paths.sort();
    Ok((paths, skipped))
}
