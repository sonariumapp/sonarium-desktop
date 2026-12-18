use super::types::{
    ArtworkPayload, ImportJob, LibraryPage, LibraryPageRequest, LibraryRoot, LibraryStats,
    LibraryTrack,
};
use super::{Library, LibraryRecovery};

#[tauri::command]
#[specta::specta]
pub async fn library_import_start(
    library: tauri::State<'_, Library>,
    path: String,
) -> Result<ImportJob, String> {
    library.spawn_import(&path).await
}

#[tauri::command]
#[specta::specta]
pub async fn library_import_resume(
    library: tauri::State<'_, Library>,
    job_id: String,
) -> Result<ImportJob, String> {
    library.spawn_resume_import(&job_id).await
}

#[tauri::command]
#[specta::specta]
pub async fn library_import_cancel(
    library: tauri::State<'_, Library>,
    job_id: String,
) -> Result<bool, String> {
    library.cancel_import(&job_id).await
}

#[tauri::command]
#[specta::specta]
pub async fn library_import_status(
    library: tauri::State<'_, Library>,
    job_id: String,
) -> Result<ImportJob, String> {
    library.get_job(&job_id).await
}

#[tauri::command]
#[specta::specta]
pub async fn library_import_jobs(
    library: tauri::State<'_, Library>,
) -> Result<Vec<ImportJob>, String> {
    library.list_jobs().await
}

#[tauri::command]
#[specta::specta]
pub async fn library_page(
    library: tauri::State<'_, Library>,
    request: LibraryPageRequest,
) -> Result<LibraryPage, String> {
    library.page(request).await
}

#[tauri::command]
#[specta::specta]
pub async fn library_stats(library: tauri::State<'_, Library>) -> Result<LibraryStats, String> {
    library.stats().await
}

#[tauri::command]
#[specta::specta]
pub async fn library_roots(library: tauri::State<'_, Library>) -> Result<Vec<LibraryRoot>, String> {
    library.roots().await
}

#[tauri::command]
#[specta::specta]
pub async fn library_remove_root(
    library: tauri::State<'_, Library>,
    root_id: i64,
) -> Result<bool, String> {
    library.remove_root(root_id).await
}

#[tauri::command]
#[specta::specta]
pub async fn library_relink(
    library: tauri::State<'_, Library>,
    track_id: i64,
    path: String,
) -> Result<LibraryTrack, String> {
    library.relink(track_id, &path).await
}

#[tauri::command]
#[specta::specta]
pub async fn library_artwork_get(
    library: tauri::State<'_, Library>,
    hash: String,
) -> Result<Option<ArtworkPayload>, String> {
    library.artwork_payload(&hash).await
}

#[tauri::command]
#[specta::specta]
pub async fn library_version(library: tauri::State<'_, Library>) -> Result<i64, String> {
    library.version().await
}

#[tauri::command]
#[specta::specta]
pub async fn library_take_recovery_notice(
    recovery: tauri::State<'_, LibraryRecovery>,
) -> Result<Option<String>, String> {
    Ok(recovery.take_notice().await)
}
