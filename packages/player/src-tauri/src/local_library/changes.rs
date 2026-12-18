use sqlx::sqlite::{Sqlite, SqlitePool};

pub const LIBRARY_CHANGED_EVENT: &str = "library://changed";

pub async fn current_version(pool: &SqlitePool) -> Result<i64, String> {
    let value: String =
        sqlx::query_scalar("SELECT value FROM library_meta WHERE key = 'catalog_version'")
            .fetch_one(pool)
            .await
            .map_err(|err| format!("Failed to read catalog version: {err}"))?;
    value
        .parse::<i64>()
        .map_err(|err| format!("Invalid catalog version: {err}"))
}

pub async fn bump_version_tx(tx: &mut sqlx::Transaction<'_, Sqlite>) -> Result<i64, String> {
    sqlx::query(
        "UPDATE library_meta SET value = CAST(CAST(value AS INTEGER) + 1 AS TEXT) \
         WHERE key = 'catalog_version'",
    )
    .execute(&mut **tx)
    .await
    .map_err(|err| format!("Failed to bump catalog version: {err}"))?;
    let value: String =
        sqlx::query_scalar("SELECT value FROM library_meta WHERE key = 'catalog_version'")
            .fetch_one(&mut **tx)
            .await
            .map_err(|err| format!("Failed to read catalog version: {err}"))?;
    value
        .parse::<i64>()
        .map_err(|err| format!("Invalid catalog version: {err}"))
}

pub fn emit_changed(app: &Option<tauri::AppHandle>, version: i64) {
    let Some(app) = app else {
        return;
    };
    use tauri::Emitter;
    if let Err(err) = app.emit(
        LIBRARY_CHANGED_EVENT,
        serde_json::json!({ "version": version }),
    ) {
        log::warn!("Failed to emit library change event: {err}");
    }
}
