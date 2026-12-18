use sqlx::sqlite::SqlitePool;

use super::now_ms;
use super::types::{ImportJob, ImportJobStatus};

pub async fn get_job(pool: &SqlitePool, job_id: &str) -> Result<ImportJob, String> {
    sqlx::query_as::<_, ImportJob>(
        "SELECT id, root_id, root_path, status, created_at, updated_at, total, processed, \
         imported, updated, unchanged, skipped, failed, current_path, error \
         FROM import_jobs WHERE id = ?",
    )
    .bind(job_id)
    .fetch_one(pool)
    .await
    .map_err(|err| format!("Failed to load import job: {err}"))
}

pub async fn list_jobs(pool: &SqlitePool) -> Result<Vec<ImportJob>, String> {
    sqlx::query_as::<_, ImportJob>(
        "SELECT id, root_id, root_path, status, created_at, updated_at, total, processed, \
         imported, updated, unchanged, skipped, failed, current_path, error \
         FROM import_jobs ORDER BY created_at DESC, id LIMIT 50",
    )
    .fetch_all(pool)
    .await
    .map_err(|err| format!("Failed to list import jobs: {err}"))
}

pub async fn mark_interrupted(pool: &SqlitePool) -> Result<(), String> {
    sqlx::query(
        "UPDATE import_jobs SET status = 'interrupted', updated_at = ? WHERE status = 'running'",
    )
    .bind(now_ms())
    .execute(pool)
    .await
    .map_err(|err| format!("Failed to reset stale import jobs: {err}"))?;
    Ok(())
}

pub async fn mark_running(pool: &SqlitePool, job_id: &str) -> Result<(), String> {
    sqlx::query(
        "UPDATE import_jobs SET status = 'running', error = NULL, updated_at = ? WHERE id = ?",
    )
    .bind(now_ms())
    .bind(job_id)
    .execute(pool)
    .await
    .map_err(|err| format!("Failed to start import job: {err}"))?;
    Ok(())
}

pub async fn fail_job(pool: &SqlitePool, job_id: &str, error: &str) -> Result<(), String> {
    sqlx::query(
        "UPDATE import_jobs SET status = 'failed', error = ?, current_path = NULL, updated_at = ? \
         WHERE id = ? AND status <> 'completed'",
    )
    .bind(truncate_error(error))
    .bind(now_ms())
    .bind(job_id)
    .execute(pool)
    .await
    .map_err(|err| format!("Failed to record import job failure: {err}"))?;
    Ok(())
}

pub async fn pending_items(
    pool: &SqlitePool,
    job_id: &str,
    limit: i64,
) -> Result<Vec<String>, String> {
    sqlx::query_scalar(
        "SELECT path FROM import_job_items WHERE job_id = ? AND status = 'pending' \
         ORDER BY path LIMIT ?",
    )
    .bind(job_id)
    .bind(limit)
    .fetch_all(pool)
    .await
    .map_err(|err| format!("Failed to load pending import items: {err}"))
}

pub fn is_active_status(status: ImportJobStatus) -> bool {
    matches!(
        status,
        ImportJobStatus::Pending | ImportJobStatus::Running | ImportJobStatus::Interrupted
    )
}

pub fn truncate_error(error: &str) -> String {
    const MAX: usize = 500;
    if error.len() <= MAX {
        return error.to_string();
    }
    let mut end = MAX;
    while !error.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…", &error[..end])
}
