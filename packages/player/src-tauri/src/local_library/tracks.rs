use std::path::Path;

use base64::prelude::{Engine as _, BASE64_STANDARD};
use sqlx::sqlite::SqlitePool;

use super::artwork::{is_hash, mime_for_ext};
use super::changes::{bump_version_tx, emit_changed};
use super::roots::{canonicalize_file, find_root_for_path};
use super::types::{ArtworkPayload, LibraryStats, LibraryTrack};
use super::{now_ms, Library};

pub async fn get_track(pool: &SqlitePool, id: i64) -> Result<LibraryTrack, String> {
    sqlx::query_as::<_, LibraryTrack>(
        "SELECT id, root_id, path, file_name, title, artist, album, duration_ms, track_no, \
         format, file_size, modified_ms, artwork_hash, available, unavailable_since, \
         indexed_at, updated_at FROM tracks WHERE id = ?",
    )
    .bind(id)
    .fetch_optional(pool)
    .await
    .map_err(|err| format!("Failed to load track: {err}"))?
    .ok_or_else(|| format!("Track {id} was not found"))
}

pub async fn stats(pool: &SqlitePool) -> Result<LibraryStats, String> {
    let row: (i64, i64, i64, i64) = sqlx::query_as(
        "SELECT COUNT(*), COALESCE(SUM(CASE WHEN available = 1 THEN 1 ELSE 0 END), 0), \
         COALESCE(SUM(CASE WHEN available = 0 THEN 1 ELSE 0 END), 0), \
         (SELECT COUNT(*) FROM library_roots) FROM tracks",
    )
    .fetch_one(pool)
    .await
    .map_err(|err| format!("Failed to read library stats: {err}"))?;
    Ok(LibraryStats {
        total_tracks: row.0,
        available_tracks: row.1,
        missing_tracks: row.2,
        roots: row.3,
        version: super::changes::current_version(pool).await?,
    })
}

pub async fn relink(
    library: &Library,
    track_id: i64,
    new_path: &str,
) -> Result<LibraryTrack, String> {
    let canonical = canonicalize_file(Path::new(new_path))?;
    let canonical_str = canonical.to_string_lossy().into_owned();

    get_track(&library.pool, track_id).await?;
    let duplicate: Option<i64> =
        sqlx::query_scalar("SELECT id FROM tracks WHERE path = ? AND id <> ?")
            .bind(&canonical_str)
            .bind(track_id)
            .fetch_optional(&library.pool)
            .await
            .map_err(|err| format!("Failed to check relink target: {err}"))?;
    if let Some(other) = duplicate {
        return Err(format!(
            "Another library track ({other}) already uses that file"
        ));
    }

    let root_id = find_root_for_path(&library.pool, &canonical_str)
        .await?
        .ok_or_else(|| "Relink target is not inside an indexed library folder".to_string())?;

    let cache = library.artwork().clone();
    let path_for_read = canonical.clone();
    let read =
        tokio::task::spawn_blocking(move || super::tags::read_track_file(&path_for_read, &cache))
            .await
            .map_err(|err| format!("Tag read task failed: {err}"))??;

    let now = now_ms();
    let mut tx = library
        .pool
        .begin()
        .await
        .map_err(|err| format!("Failed to start relink transaction: {err}"))?;
    sqlx::query(
        "UPDATE tracks SET root_id = ?, path = ?, file_name = ?, title = ?, artist = ?, \
         album = ?, duration_ms = ?, track_no = ?, format = ?, file_size = ?, modified_ms = ?, \
         artwork_hash = ?, artwork_ext = ?, available = 1, unavailable_since = NULL, \
         updated_at = ? WHERE id = ?",
    )
    .bind(root_id)
    .bind(&canonical_str)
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
    .bind(track_id)
    .execute(&mut *tx)
    .await
    .map_err(|err| format!("Failed to relink track: {err}"))?;
    let version = bump_version_tx(&mut tx).await?;
    tx.commit()
        .await
        .map_err(|err| format!("Failed to commit relink: {err}"))?;

    emit_changed(&library.app, version);
    get_track(&library.pool, track_id).await
}

pub async fn artwork_payload(
    library: &Library,
    hash: &str,
) -> Result<Option<ArtworkPayload>, String> {
    if !is_hash(hash) {
        return Ok(None);
    }
    let ext: Option<String> = sqlx::query_scalar(
        "SELECT artwork_ext FROM tracks WHERE artwork_hash = ? AND artwork_ext IS NOT NULL LIMIT 1",
    )
    .bind(hash)
    .fetch_optional(&library.pool)
    .await
    .map_err(|err| format!("Failed to look up artwork: {err}"))?
    .flatten();
    let Some(ext) = ext else {
        return Ok(None);
    };
    let mime_type = mime_for_ext(&ext).to_string();
    let cache = library.artwork().clone();
    let hash_owned = hash.to_string();
    let bytes = tokio::task::spawn_blocking(move || cache.read(&hash_owned, &ext))
        .await
        .map_err(|err| format!("Artwork read task failed: {err}"))??;
    Ok(bytes.map(|bytes| ArtworkPayload {
        hash: hash.to_string(),
        mime_type,
        data: BASE64_STANDARD.encode(bytes),
    }))
}
