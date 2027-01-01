use std::collections::HashSet;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use argon2::{Algorithm, Argon2, Params, Version};
use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use serde::Serialize;
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

const MAGIC: &[u8; 5] = b"SNRB1";
const SALT_LEN: usize = 16;
const NONCE_LEN: usize = 12;
const KEY_LEN: usize = 32;
const ALLOWED_EXTENSIONS: &[&str] = &["json", "db", "sqlite", "css"];
const DESKTOP_SETTING_TXT_FILES: &[&str] = &[
    "volume.txt",
    "offline.txt",
    "theme.txt",
    "discord-rpc.txt",
    "media_shield.txt",
];
const HISTORY_DB_RELATIVE: &str = "databases/history.db";
const ROOT_HISTORY_DB_RELATIVE: &str = "history.db";
const MAX_ARCHIVE_ENTRIES: usize = 1024;
const MAX_ENTRY_BYTES: u64 = 32 * 1024 * 1024;
const MAX_ARCHIVE_BYTES: u64 = 64 * 1024 * 1024;
const MAX_COMPRESSION_RATIO: u64 = 100;
const COMPRESSION_RATIO_SLACK: u64 = 1024 * 1024;

#[derive(Debug, Serialize)]
pub struct BackupInfo {
    pub files: usize,
    pub bytes: usize,
}

fn derive_key(passphrase: &str, salt: &[u8]) -> Result<[u8; KEY_LEN], String> {
    let params = Params::new(64 * 1024, 3, 1, Some(KEY_LEN))
        .map_err(|error| format!("argon2 params: {error}"))?;
    let argon = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let mut key = [0u8; KEY_LEN];
    argon
        .hash_password_into(passphrase.as_bytes(), salt, &mut key)
        .map_err(|error| format!("derive key: {error}"))?;
    Ok(key)
}

pub fn encrypt(passphrase: &str, plaintext: &[u8]) -> Result<Vec<u8>, String> {
    let mut salt = [0u8; SALT_LEN];
    let mut nonce = [0u8; NONCE_LEN];
    rand::RngCore::fill_bytes(&mut rand::rngs::OsRng, &mut salt);
    rand::RngCore::fill_bytes(&mut rand::rngs::OsRng, &mut nonce);

    let key = derive_key(passphrase, &salt)?;
    let cipher = Aes256Gcm::new_from_slice(&key).map_err(|error| error.to_string())?;
    let ciphertext = cipher
        .encrypt(Nonce::from_slice(&nonce), plaintext)
        .map_err(|_| "encryption failed".to_string())?;

    let mut out = Vec::with_capacity(MAGIC.len() + SALT_LEN + NONCE_LEN + ciphertext.len());
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&salt);
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&ciphertext);
    Ok(out)
}

pub fn decrypt(passphrase: &str, data: &[u8]) -> Result<Vec<u8>, String> {
    if data.len() <= MAGIC.len() + SALT_LEN + NONCE_LEN || &data[..MAGIC.len()] != MAGIC {
        return Err("not a sonarium backup".to_string());
    }
    let salt = &data[MAGIC.len()..MAGIC.len() + SALT_LEN];
    let nonce = &data[MAGIC.len() + SALT_LEN..MAGIC.len() + SALT_LEN + NONCE_LEN];
    let ciphertext = &data[MAGIC.len() + SALT_LEN + NONCE_LEN..];

    let key = derive_key(passphrase, salt)?;
    let cipher = Aes256Gcm::new_from_slice(&key).map_err(|error| error.to_string())?;
    cipher
        .decrypt(Nonce::from_slice(nonce), ciphertext)
        .map_err(|_| "wrong passphrase or corrupt backup".to_string())
}

fn is_backup_file(path: &Path) -> bool {
    if path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ALLOWED_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
    {
        return true;
    }
    path.file_name()
        .and_then(|name| name.to_str())
        .map(|name| {
            DESKTOP_SETTING_TXT_FILES.contains(&name.to_ascii_lowercase().as_str())
        })
        .unwrap_or(false)
}

fn is_history_db_path(relative: &Path) -> bool {
    relative == Path::new(HISTORY_DB_RELATIVE) || relative == Path::new(ROOT_HISTORY_DB_RELATIVE)
}

fn is_skipped_dir(name: &str) -> bool {
    // Case-insensitive so a crafted archive cannot bypass the skip list on
    // case-insensitive desktop filesystems (Plugins/ vs plugins/).
    matches!(
        name.to_ascii_lowercase().as_str(),
        "plugins" | "downloads" | "backups" | "node_modules"
    )
}

fn collect_files(root: &Path, dir: &Path, out: &mut Vec<(String, Vec<u8>)>) -> Result<(), String> {
    let entries = fs::read_dir(dir).map_err(|error| format!("read {}: {error}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|error| error.to_string())?;
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        let file_type = entry.file_type().map_err(|error| error.to_string())?;
        if file_type.is_dir() {
            if is_skipped_dir(&name) {
                continue;
            }
            collect_files(root, &path, out)?;
        } else if file_type.is_file() && is_backup_file(&path) {
            let relative = path
                .strip_prefix(root)
                .map_err(|error| error.to_string())?
                .to_string_lossy()
                .replace('\\', "/");
            let bytes =
                fs::read(&path).map_err(|error| format!("read {}: {error}", path.display()))?;
            out.push((relative, bytes));
        }
    }
    Ok(())
}

fn create_archive_with_snapshot(
    root: &Path,
    snapshot: Option<Vec<u8>>,
) -> Result<(Vec<u8>, BackupInfo), String> {
    let mut files = Vec::new();
    collect_files(root, root, &mut files)?;
    if let Some(bytes) = snapshot {
        let relative = "databases/history.db".to_string();
        if let Some(entry) = files.iter_mut().find(|(path, _)| *path == relative) {
            entry.1 = bytes;
        } else {
            files.push((relative, bytes));
        }
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));

    let mut buffer = std::io::Cursor::new(Vec::new());
    {
        let mut zip = ZipWriter::new(&mut buffer);
        let options =
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        for (path, bytes) in &files {
            zip.start_file(path, options)
                .map_err(|error| format!("zip {path}: {error}"))?;
            zip.write_all(bytes).map_err(|error| error.to_string())?;
        }
        zip.finish().map_err(|error| error.to_string())?;
    }

    let bytes = files.iter().map(|(_, bytes)| bytes.len()).sum();
    Ok((
        buffer.into_inner(),
        BackupInfo {
            files: files.len(),
            bytes,
        },
    ))
}

pub fn create_archive(root: &Path) -> Result<(Vec<u8>, BackupInfo), String> {
    create_archive_with_snapshot(root, None)
}

fn safe_relative(path: &str) -> Option<PathBuf> {
    if path.contains('\\') || path.chars().any(|character| character.is_control()) {
        return None;
    }
    let candidate = Path::new(path);
    if candidate.is_absolute() {
        return None;
    }
    let mut clean = PathBuf::new();
    for component in candidate.components() {
        match component {
            std::path::Component::Normal(value) => {
                if value.to_str().is_some_and(is_skipped_dir) {
                    return None;
                }
                clean.push(value);
            }
            _ => return None,
        }
    }
    if clean.as_os_str().is_empty() || !is_backup_file(&clean) {
        return None;
    }
    Some(clean)
}

fn parse_archive(zip_bytes: &[u8]) -> Result<Vec<(PathBuf, Vec<u8>)>, String> {
    let mut archive = ZipArchive::new(std::io::Cursor::new(zip_bytes))
        .map_err(|error| format!("open archive: {error}"))?;
    if archive.len() > MAX_ARCHIVE_ENTRIES {
        return Err(format!(
            "backup archive has too many entries (limit {MAX_ARCHIVE_ENTRIES})"
        ));
    }

    // Decode and validate every entry before touching the target directory so a
    // corrupt or tampered archive cannot leave a partial restore behind.
    let mut staged = Vec::with_capacity(archive.len());
    let mut seen = HashSet::new();
    let mut total_bytes = 0u64;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(|error| error.to_string())?;
        if entry.is_dir() {
            continue;
        }
        let name = entry.name().to_string();
        let relative =
            safe_relative(&name).ok_or_else(|| format!("unsafe path in archive: {name}"))?;
        if !seen.insert(relative.clone()) {
            return Err(format!("duplicate path in archive: {name}"));
        }
        let declared_size = entry.size();
        if declared_size > MAX_ENTRY_BYTES || declared_size > MAX_ARCHIVE_BYTES {
            return Err(format!("backup entry is too large: {name}"));
        }
        let compressed_size = entry.compressed_size().max(1);
        if declared_size
            > compressed_size
                .saturating_mul(MAX_COMPRESSION_RATIO)
                .saturating_add(COMPRESSION_RATIO_SLACK)
        {
            return Err(format!(
                "backup entry compression ratio is too high: {name}"
            ));
        }
        let remaining = MAX_ARCHIVE_BYTES.saturating_sub(total_bytes);
        let limit = remaining.min(MAX_ENTRY_BYTES);
        if limit == 0 {
            return Err("backup archive is too large".to_string());
        }
        // Reserve only a bounded amount up front: a dishonest entry header can
        // declare a large size while carrying a tiny payload, and reserving the
        // declared size for every entry would amplify the archive into an OOM.
        let initial_capacity = declared_size.min(limit).min(1024 * 1024) as usize;
        let mut contents = Vec::with_capacity(initial_capacity);
        entry
            .by_ref()
            .take(limit + 1)
            .read_to_end(&mut contents)
            .map_err(|error| format!("read {name}: {error}"))?;
        if contents.len() as u64 > limit {
            return Err("backup archive is too large".to_string());
        }
        if contents.len() as u64 != declared_size {
            return Err(format!("backup entry size does not match header: {name}"));
        }
        total_bytes += contents.len() as u64;
        if total_bytes > MAX_ARCHIVE_BYTES {
            return Err("backup archive is too large".to_string());
        }
        staged.push((relative, contents));
    }

    if staged.is_empty() {
        // The format has no manifest: the invariant is that at least one
        // restorable settings/playlist/database file must be present.
        return Err("backup archive contains no files".to_string());
    }
    Ok(staged)
}

fn remove_sqlite_sidecars(path: &Path) {
    for suffix in ["-wal", "-shm"] {
        let mut sidecar = path.as_os_str().to_os_string();
        sidecar.push(suffix);
        let _ = fs::remove_file(PathBuf::from(sidecar));
    }
}

async fn validate_restored_history_bytes(bytes: &[u8]) -> Result<(), String> {
    if bytes.len() < 100 || !bytes.starts_with(b"SQLite format 3\0") {
        return Err("backup history database is not a valid SQLite file".to_string());
    }

    let validation_dir = std::env::temp_dir().join(format!(
        "sonarium-restore-validate-{}",
        uuid::Uuid::new_v4()
    ));
    fs::create_dir_all(&validation_dir)
        .map_err(|error| format!("create validation directory: {error}"))?;
    let path = validation_dir.join("restore-validate.db");
    if let Err(error) = fs::write(&path, bytes) {
        let _ = fs::remove_dir_all(&validation_dir);
        return Err(format!("stage restored database for validation: {error}"));
    }

    let pool = crate::db::open(&path)
        .await
        .map_err(|error| format!("backup history database could not be opened: {error}"))?;
    let result = async {
        // Validate the schema before migrating: a valid SQLite file that
        // belongs to another application must be rejected, not silently
        // upgraded into a Sonarium database.
        let tables: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' \
             AND name IN ('tracks', 'play_events')",
        )
        .fetch_one(&pool)
        .await
        .map_err(|error| format!("inspect backup history database: {error}"))?;
        if tables != 2 {
            return Err(
                "backup history database does not contain the Sonarium schema".to_string(),
            );
        }

        sqlx::migrate!("./migrations/history")
            .run(&pool)
            .await
            .map_err(|error| format!("migrate backup history database: {error}"))?;

        let integrity: Vec<String> = sqlx::query_scalar("PRAGMA integrity_check")
            .fetch_all(&pool)
            .await
            .map_err(|error| format!("check backup history database: {error}"))?;
        if integrity.len() != 1 || integrity[0] != "ok" {
            return Err("backup history database failed integrity check".to_string());
        }

        for (table, sql) in [
            ("tracks", "SELECT COUNT(*) FROM tracks"),
            ("play_events", "SELECT COUNT(*) FROM play_events"),
            (
                "play_listening_time",
                "SELECT COUNT(*) FROM play_listening_time",
            ),
        ] {
            sqlx::query_scalar::<_, i64>(sql)
                .fetch_one(&pool)
                .await
                .map_err(|error| {
                    format!("backup history database is missing {table}: {error}")
                })?;
        }
        Ok(())
    }
    .await;
    pool.close().await;
    remove_sqlite_sidecars(&path);
    let _ = fs::remove_dir_all(&validation_dir);
    result
}

async fn validate_restored_history_db(
    _root: &Path,
    staged: &[(PathBuf, Vec<u8>)],
) -> Result<(), String> {
    for (relative, bytes) in staged {
        if is_history_db_path(relative) {
            validate_restored_history_bytes(bytes).await?;
        }
    }
    Ok(())
}

fn cleanup_temps(temps: &[(PathBuf, PathBuf)], from: usize) {
    for (tmp, _) in &temps[from..] {
        let _ = fs::remove_file(tmp);
    }
}

fn rollback_committed(committed: &mut Vec<(PathBuf, Option<PathBuf>)>) {
    for (target, backup) in committed.drain(..).rev() {
        let _ = fs::remove_file(&target);
        if let Some(backup) = backup {
            let _ = fs::rename(backup, target);
        }
    }
}

fn write_staged_files(root: &Path, staged: Vec<(PathBuf, Vec<u8>)>) -> Result<BackupInfo, String> {
    let files = staged.len();
    let mut bytes = 0usize;
    let mut temps: Vec<(PathBuf, PathBuf)> = Vec::with_capacity(files);
    for (relative, contents) in staged {
        let target = root.join(&relative);
        let Some(parent) = target.parent() else {
            cleanup_temps(&temps, 0);
            return Err(format!("unsafe target path: {}", target.display()));
        };
        if let Err(error) = fs::create_dir_all(parent) {
            cleanup_temps(&temps, 0);
            return Err(format!("create {}: {error}", parent.display()));
        }
        if target.is_dir() {
            cleanup_temps(&temps, 0);
            return Err(format!("target is a directory: {}", target.display()));
        }
        let tmp_path = parent.join(format!(
            ".{}.restore-{}.tmp",
            target
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("file"),
            uuid::Uuid::new_v4()
        ));
        if let Err(error) = fs::write(&tmp_path, &contents) {
            let _ = fs::remove_file(&tmp_path);
            cleanup_temps(&temps, 0);
            return Err(format!("write {}: {error}", target.display()));
        }
        temps.push((tmp_path, target));
        bytes += contents.len();
    }

    let mut committed: Vec<(PathBuf, Option<PathBuf>)> = Vec::with_capacity(files);
    for index in 0..temps.len() {
        let (tmp_path, target) = &temps[index];
        let old_backup = if target.exists() {
            let backup = target.with_file_name(format!(
                ".{}.restore-{}.old",
                target
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or("file"),
                uuid::Uuid::new_v4()
            ));
            if let Err(error) = fs::rename(target, &backup) {
                cleanup_temps(&temps, index);
                rollback_committed(&mut committed);
                return Err(format!("replace {}: {error}", target.display()));
            }
            Some(backup)
        } else {
            None
        };
        if let Err(error) = fs::rename(tmp_path, target) {
            if let Some(backup) = &old_backup {
                let _ = fs::rename(backup, target);
            }
            cleanup_temps(&temps, index);
            rollback_committed(&mut committed);
            return Err(format!("write {}: {error}", target.display()));
        }
        committed.push((target.clone(), old_backup));
    }

    for (_, backup) in committed {
        if let Some(backup) = backup {
            let _ = fs::remove_file(backup);
        }
    }

    Ok(BackupInfo { files, bytes })
}

async fn restore_archive_with_history(
    root: &Path,
    zip_bytes: &[u8],
    history: Option<&crate::history::HistoryDb>,
) -> Result<BackupInfo, String> {
    let staged = parse_archive(zip_bytes)?;
    let has_history = staged
        .iter()
        .any(|(relative, _)| relative.as_path() == Path::new(HISTORY_DB_RELATIVE));
    validate_restored_history_db(root, &staged).await?;

    if !has_history {
        return write_staged_files(root, staged);
    }

    let Some(history) = history else {
        return write_staged_files(root, staged);
    };
    let db_path = root.join(HISTORY_DB_RELATIVE);
    let mut pool_guard = history.write_pool().await;
    let old_pool = pool_guard.clone();
    old_pool.close().await;

    let write_result = write_staged_files(root, staged);
    let info = match write_result {
        Ok(info) => info,
        Err(error) => {
            if let Ok(reopened) = crate::history::open_and_migrate(&db_path).await {
                *pool_guard = reopened.pool().await.clone();
            }
            return Err(error);
        }
    };

    remove_sqlite_sidecars(&db_path);
    match crate::history::open_and_migrate(&db_path).await {
        Ok(reopened) => {
            *pool_guard = reopened.pool().await.clone();
            Ok(info)
        }
        Err(error) => {
            if let Ok(reopened) = crate::history::open_and_migrate(&db_path).await {
                *pool_guard = reopened.pool().await.clone();
            }
            Err(error)
        }
    }
}

pub async fn restore_archive(root: &Path, zip_bytes: &[u8]) -> Result<BackupInfo, String> {
    restore_archive_with_history(root, zip_bytes, None).await
}

/// Snapshot the live SQLite history database through SQLite itself so WAL
/// contents are included and the archive is transactionally consistent.
pub async fn snapshot_history_db(
    history: &crate::history::HistoryDb,
    root: &Path,
) -> Option<Vec<u8>> {
    let db_dir = root.join("databases");
    if fs::create_dir_all(&db_dir).is_err() {
        return None;
    }
    let tmp_path = db_dir.join(format!(".backup-{}.db", uuid::Uuid::new_v4()));
    let quoted = tmp_path.to_string_lossy().replace('\'', "''");
    let pool = history.pool().await;
    match sqlx::query(sqlx::AssertSqlSafe(format!("VACUUM INTO '{quoted}'")))
        .execute(&*pool)
        .await
    {
        Ok(_) => {
            let bytes = fs::read(&tmp_path).ok();
            let _ = fs::remove_file(&tmp_path);
            remove_sqlite_sidecars(&tmp_path);
            if bytes.is_none() {
                log::warn!("[backup] SQLite snapshot file could not be read");
            }
            bytes
        }
        Err(error) => {
            log::warn!("[backup] SQLite snapshot failed: {error}");
            let _ = fs::remove_file(&tmp_path);
            remove_sqlite_sidecars(&tmp_path);
            if let Err(checkpoint_error) = sqlx::query("PRAGMA wal_checkpoint(TRUNCATE)")
                .execute(&*pool)
                .await
            {
                log::warn!("[backup] SQLite checkpoint failed: {checkpoint_error}");
            }
            None
        }
    }
}

/// Create an encrypted, base64-encoded backup archive for `root`.
pub async fn create_encrypted_backup(
    root: &Path,
    passphrase: &str,
    history: Option<&crate::history::HistoryDb>,
) -> Result<String, String> {
    if passphrase.len() < 8 {
        return Err("passphrase must be at least 8 characters".to_string());
    }
    let snapshot = match history {
        Some(history) => snapshot_history_db(history, root).await,
        None => None,
    };
    let (archive, _) = create_archive_with_snapshot(root, snapshot)?;
    let encrypted = encrypt(passphrase, &archive)?;
    Ok(BASE64.encode(encrypted))
}

/// Decrypt and restore a base64-encoded backup archive into `root`.
pub async fn restore_encrypted_backup(
    root: &Path,
    passphrase: &str,
    data: &str,
    history: Option<&crate::history::HistoryDb>,
) -> Result<BackupInfo, String> {
    let encrypted = BASE64
        .decode(data)
        .map_err(|error| format!("invalid backup data: {error}"))?;
    let archive = decrypt(passphrase, &encrypted)?;
    restore_archive_with_history(root, &archive, history).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encrypts_and_decrypts_a_round_trip() {
        let plaintext = b"sonarium backup";
        let encrypted = encrypt("correct horse battery", plaintext).unwrap();
        assert_ne!(&encrypted[..], plaintext);
        let decrypted = decrypt("correct horse battery", &encrypted).unwrap();
        assert_eq!(decrypted, plaintext);
    }

    #[test]
    fn rejects_a_wrong_passphrase() {
        let encrypted = encrypt("correct horse battery", b"data").unwrap();
        assert!(decrypt("wrong passphrase", &encrypted).is_err());
    }

    #[tokio::test]
    async fn creates_and_restores_an_archive() {
        let source = std::env::temp_dir().join(format!("sonarium-backup-{}", uuid::Uuid::new_v4()));
        let target =
            std::env::temp_dir().join(format!("sonarium-restore-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(source.join("playlists")).unwrap();
        fs::create_dir_all(source.join("downloads")).unwrap();
        fs::write(source.join("settings.json"), b"{\"a\":1}").unwrap();
        fs::write(source.join("playlists/index.json"), b"{\"p\":1}").unwrap();
        fs::write(source.join("downloads/track.mp3"), b"audio").unwrap();
        fs::create_dir_all(&target).unwrap();

        let (archive, info) = create_archive(&source).unwrap();
        assert_eq!(info.files, 2);
        restore_archive(&target, &archive).await.unwrap();

        assert_eq!(
            fs::read(target.join("settings.json")).unwrap(),
            b"{\"a\":1}"
        );
        assert_eq!(
            fs::read(target.join("playlists/index.json")).unwrap(),
            b"{\"p\":1}"
        );
        assert!(!target.join("downloads/track.mp3").exists());

        fs::remove_dir_all(source).ok();
        fs::remove_dir_all(target).ok();
    }

    #[test]
    fn refuses_path_traversal_entries() {
        assert!(safe_relative("../escape.json").is_none());
        assert!(safe_relative("/etc/passwd").is_none());
        assert!(safe_relative("ok/settings.json").is_some());
    }

    fn zip_from(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut buffer = std::io::Cursor::new(Vec::new());
        {
            let mut zip = ZipWriter::new(&mut buffer);
            let options =
                SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
            for (name, contents) in entries {
                zip.start_file(*name, options).unwrap();
                zip.write_all(contents).unwrap();
            }
            zip.finish().unwrap();
        }
        buffer.into_inner()
    }

    #[test]
    fn rejects_truncated_ciphertext() {
        let encrypted = encrypt("correct horse battery", b"data").unwrap();
        let header = MAGIC.len() + SALT_LEN + NONCE_LEN;
        for length in [0, MAGIC.len(), header, header + 1, encrypted.len() - 1] {
            assert!(
                decrypt("correct horse battery", &encrypted[..length]).is_err(),
                "accepted ciphertext truncated to {length} bytes"
            );
        }
    }

    #[test]
    fn rejects_tampered_ciphertext_and_auth_tag() {
        let encrypted = encrypt("correct horse battery", b"plain data").unwrap();
        let header = MAGIC.len() + SALT_LEN + NONCE_LEN;

        let mut ciphertext = encrypted.clone();
        ciphertext[header] ^= 0x01;
        assert!(decrypt("correct horse battery", &ciphertext).is_err());

        let mut tag = encrypted.clone();
        let last = tag.len() - 1;
        tag[last] ^= 0x01;
        assert!(decrypt("correct horse battery", &tag).is_err());
    }

    #[test]
    fn rejects_files_with_foreign_magic() {
        let mut data = encrypt("correct horse battery", b"data").unwrap();
        data[0] = b'X';
        let error = decrypt("correct horse battery", &data).unwrap_err();
        assert_eq!(error, "not a sonarium backup");
    }

    #[tokio::test]
    async fn restore_rejects_a_truncated_archive_without_writing() {
        let root = tempfile::tempdir().unwrap();
        fs::write(root.path().join("settings.json"), b"existing").unwrap();

        let archive = zip_from(&[("a.json", b"alpha"), ("b.json", b"bravo")]);
        let truncated = &archive[..archive.len() / 2];

        assert!(restore_archive(root.path(), truncated).await.is_err());
        assert_eq!(
            fs::read(root.path().join("settings.json")).unwrap(),
            b"existing"
        );
        assert!(!root.path().join("a.json").exists());
    }

    #[tokio::test]
    async fn restore_rejects_a_corrupt_entry_without_partial_state() {
        let root = tempfile::tempdir().unwrap();
        fs::write(root.path().join("settings.json"), b"existing").unwrap();

        // "a.json" decodes fine; "b.json" has a flipped byte and must fail its
        // CRC check. Nothing may be written if any entry is corrupt.
        let mut archive = zip_from(&[("a.json", b"alpha"), ("b.json", b"bravo")]);
        let needle = b"bravo";
        let position = archive
            .windows(needle.len())
            .position(|window| window == &needle[..])
            .expect("stored payload not found");
        archive[position] ^= 0xff;

        assert!(restore_archive(root.path(), &archive).await.is_err());
        assert_eq!(
            fs::read(root.path().join("settings.json")).unwrap(),
            b"existing"
        );
        assert!(!root.path().join("a.json").exists());
        assert!(!root.path().join("b.json").exists());
    }

    #[tokio::test]
    async fn restore_rejects_path_traversal_entries_without_writing() {
        let base = tempfile::tempdir().unwrap();
        let root = base.path().join("app");
        fs::create_dir_all(&root).unwrap();

        let archive = zip_from(&[("settings.json", b"ok"), ("../escape.json", b"pwned")]);

        assert!(restore_archive(&root, &archive).await.is_err());
        assert!(!root.join("settings.json").exists());
        assert!(!base.path().join("escape.json").exists());
    }

    #[tokio::test]
    async fn restore_rejects_an_empty_archive() {
        let root = tempfile::tempdir().unwrap();
        let archive = zip_from(&[]);

        let error = restore_archive(root.path(), &archive).await.unwrap_err();
        assert_eq!(error, "backup archive contains no files");
    }

    #[tokio::test]
    async fn restore_rejects_an_archive_without_restorable_files() {
        // The format has no manifest. The guard is that at least one allowed
        // settings/playlist/database file has to be present.
        let root = tempfile::tempdir().unwrap();
        let archive = zip_from(&[("README.txt", b"not a backup")]);

        assert!(restore_archive(root.path(), &archive).await.is_err());
        assert!(!root.path().join("README.txt").exists());
    }

    #[tokio::test]
    async fn restore_ignores_explicit_directory_entries() {
        let root = tempfile::tempdir().unwrap();
        let archive = zip_from(&[("playlists/", b""), ("playlists/index.json", b"{\"p\":1}")]);

        let info = restore_archive(root.path(), &archive).await.unwrap();

        assert_eq!(info.files, 1);
        assert_eq!(
            fs::read(root.path().join("playlists/index.json")).unwrap(),
            b"{\"p\":1}"
        );
    }
    async fn file_history_setup(root: &Path) -> crate::history::HistoryDb {
        crate::history::open_and_migrate(&root.join(HISTORY_DB_RELATIVE))
            .await
            .unwrap()
    }

    async fn old_schema_history_bytes(dir: &Path) -> Vec<u8> {
        let path = dir.join("old-history.db");
        let pool = crate::db::open(&path).await.unwrap();
        sqlx::migrate!("./migrations/history")
            .run(&pool)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO tracks (fingerprint, title, artists, created_at, updated_at) \
             VALUES ('fp-old', 'Old Copy', '[\"Old Artist\"]', 1000, 1000)",
        )
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO play_events (play_id, track_id, kind, at, position_ms) \
             VALUES ('old-play', 1, 'started', 1000, 0)",
        )
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO play_events (play_id, track_id, kind, at, position_ms) \
             VALUES ('old-play', 1, 'finished', 2000, 1000)",
        )
        .execute(&pool)
        .await
        .unwrap();
        // Simulate a backup taken by a release before the listening-time view
        // migration (schema version 1).
        sqlx::query("DROP VIEW play_listening_time")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("DELETE FROM _sqlx_migrations WHERE version = 2")
            .execute(&pool)
            .await
            .unwrap();
        pool.close().await;
        let bytes = fs::read(&path).unwrap();
        remove_sqlite_sidecars(&path);
        bytes
    }

    #[tokio::test]
    async fn duplicate_zip_entries_collapse_to_a_single_restored_file() {
        let root = tempfile::tempdir().unwrap();
        fs::write(root.path().join("settings.json"), b"existing").unwrap();
        // ZipWriter refuses duplicate names, so build a normal archive and
        // rewrite the equal-length second filename in both headers to create a
        // duplicate-entry zip (as a tampered archive could contain).
        let mut archive = zip_from(&[("a.json", b"one"), ("b.json", b"two")]);
        for index in 0..archive.len().saturating_sub(5) {
            if &archive[index..index + 6] == b"b.json" {
                archive[index..index + 6].copy_from_slice(b"a.json");
            }
        }

        // The zip reader collapses duplicate names to one entry; restore must
        // write that single entry and never process the same path twice.
        let info = restore_archive(root.path(), &archive).await.unwrap();
        assert_eq!(info.files, 1);
        let restored = fs::read(root.path().join("a.json")).unwrap();
        assert!(restored == b"one" || restored == b"two");
        assert_eq!(
            fs::read(root.path().join("settings.json")).unwrap(),
            b"existing"
        );
    }

    #[test]
    fn refuses_backslash_paths_and_skipped_directories() {
        for path in [
            "..\\escape.json",
            "sub\\settings.json",
            "plugins/state.json",
            "Plugins/state.json",
            "downloads/track.json",
            "Downloads/track.json",
            "backups/old.json",
            "Backups/old.json",
            "node_modules/pkg/data.json",
            "Node_Modules/pkg/data.json",
        ] {
            assert!(safe_relative(path).is_none(), "{path} must be rejected");
        }
    }

    #[tokio::test]
    async fn restore_rejects_backslash_archive_entries_without_writing() {
        let root = tempfile::tempdir().unwrap();
        fs::write(root.path().join("settings.json"), b"existing").unwrap();
        let archive = zip_from(&[("settings.json", b"new"), ("..\\escape.json", b"pwned")]);

        assert!(restore_archive(root.path(), &archive).await.is_err());
        assert_eq!(
            fs::read(root.path().join("settings.json")).unwrap(),
            b"existing"
        );
    }

    #[tokio::test]
    async fn restore_rejects_malformed_history_databases_and_preserves_live_state() {
        let root = tempfile::tempdir().unwrap();
        let db = file_history_setup(root.path()).await;
        crate::history::fixtures::seed_finished_play(&db, "live-play", "Live", 1000).await;
        fs::write(root.path().join("settings.json"), b"existing").unwrap();

        let old_schema = old_schema_history_bytes(root.path()).await;
        let mut corrupt_header = b"SQLite format 3\0".to_vec();
        corrupt_header.resize(128, 0xAA);
        let mut truncated = old_schema.clone();
        truncated.truncate(256);

        for bad in [
            Vec::new(),
            b"not a sqlite database".to_vec(),
            corrupt_header,
            truncated,
        ] {
            let archive = zip_from(&[
                ("settings.json", b"new"),
                (HISTORY_DB_RELATIVE, bad.as_slice()),
            ]);
            let error = restore_archive_with_history(root.path(), &archive, Some(&db))
                .await
                .unwrap_err();
            assert!(error.contains("history database"), "{error}");
            assert_eq!(
                fs::read(root.path().join("settings.json")).unwrap(),
                b"existing"
            );
            assert_eq!(db.count_plays().await.unwrap(), 1);
            let entries = db.entries(10, 0).await.unwrap();
            assert_eq!(entries[0].title, "Live");
        }
    }

    #[tokio::test]
    async fn restore_rejects_valid_sqlite_without_sonarium_tables() {
        let root = tempfile::tempdir().unwrap();
        let db = file_history_setup(root.path()).await;
        crate::history::fixtures::seed_finished_play(&db, "live-play", "Live", 1000).await;

        let foreign_dir = tempfile::tempdir().unwrap();
        let foreign_path = foreign_dir.path().join("foreign.db");
        let foreign_pool = crate::db::open(&foreign_path).await.unwrap();
        sqlx::query("CREATE TABLE unrelated (id INTEGER PRIMARY KEY, value TEXT)")
            .execute(&foreign_pool)
            .await
            .unwrap();
        foreign_pool.close().await;
        let foreign_bytes = fs::read(&foreign_path).unwrap();

        let archive = zip_from(&[(HISTORY_DB_RELATIVE, foreign_bytes.as_slice())]);
        let error = restore_archive_with_history(root.path(), &archive, Some(&db))
            .await
            .unwrap_err();
        assert!(error.contains("Sonarium schema"), "{error}");
        assert_eq!(db.count_plays().await.unwrap(), 1);
    }

    #[tokio::test]
    async fn restore_migrates_an_older_history_schema_and_swaps_the_live_pool() {
        let source = tempfile::tempdir().unwrap();
        let old_bytes = old_schema_history_bytes(source.path()).await;

        let root = tempfile::tempdir().unwrap();
        let db = file_history_setup(root.path()).await;
        crate::history::fixtures::seed_finished_play(&db, "live-only", "Live Only", 1000).await;

        let archive = zip_from(&[
            (HISTORY_DB_RELATIVE, old_bytes.as_slice()),
            ("settings.json", b"{\"restored\":true}"),
        ]);
        let info = restore_archive_with_history(root.path(), &archive, Some(&db))
            .await
            .unwrap();
        assert_eq!(info.files, 2);
        assert_eq!(
            fs::read(root.path().join("settings.json")).unwrap(),
            b"{\"restored\":true}"
        );

        // The live pool must point at the restored database, not the old inode.
        let entries = db.entries(10, 0).await.unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].title, "Old Copy");

        // The older schema was migrated in place, so the view exists.
        let pool = db.pool().await;
        let listened: Vec<i64> = sqlx::query_scalar("SELECT ms_played FROM play_listening_time")
            .fetch_all(&*pool)
            .await
            .unwrap();
        assert_eq!(listened, vec![1000]);
        drop(pool);

        // New writes keep working after the swap.
        db.record_event(crate::history::types::PlayEvent {
            play_id: "after-restore".into(),
            kind: crate::history::types::PlayEventKind::Started,
            at: 3000,
            position_ms: 0,
            seek_to_ms: None,
            snapshot: Some(crate::history::fixtures::track_snapshot("After Restore")),
        })
        .await
        .unwrap();
        assert_eq!(db.count_plays().await.unwrap(), 2);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn snapshot_history_db_includes_wal_writes_under_concurrent_writes() {
        use std::sync::Arc;

        let root = tempfile::tempdir().unwrap();
        let db = Arc::new(file_history_setup(root.path()).await);
        crate::history::fixtures::seed_finished_play(&db, "before", "Before", 1000).await;

        let mut writers = Vec::new();
        for worker in 0..4 {
            let db = Arc::clone(&db);
            writers.push(tokio::spawn(async move {
                for index in 0..15 {
                    let play_id = format!("writer-{worker}-{index}");
                    crate::history::fixtures::seed_finished_play(
                        &db,
                        &play_id,
                        "Concurrent",
                        2000 + index * 10,
                    )
                    .await;
                    tokio::task::yield_now().await;
                }
            }));
        }

        let snapshot_db = Arc::clone(&db);
        let snapshot_root = root.path().to_path_buf();
        let snapshot_task =
            tokio::spawn(async move { snapshot_history_db(&snapshot_db, &snapshot_root).await });
        let snapshot = snapshot_task.await.unwrap().expect("snapshot bytes");
        for writer in writers {
            writer.await.unwrap();
        }

        assert_eq!(db.count_plays().await.unwrap(), 1 + 4 * 15);

        let snapshot_dir = tempfile::tempdir().unwrap();
        let snapshot_path = snapshot_dir.path().join("snapshot.db");
        fs::write(&snapshot_path, &snapshot).unwrap();
        let pool = crate::db::open(&snapshot_path).await.unwrap();
        let integrity: Vec<String> = sqlx::query_scalar("PRAGMA integrity_check")
            .fetch_all(&pool)
            .await
            .unwrap();
        assert_eq!(integrity, vec!["ok"]);
        let before: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM play_events WHERE play_id = 'before'")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(before, 2);
        let total: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM play_events")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert!(total >= 2);
        pool.close().await;
    }

    #[tokio::test]
    async fn desktop_text_settings_round_trip_in_archive() {
        let source = tempfile::tempdir().unwrap();
        let target = tempfile::tempdir().unwrap();
        fs::write(source.path().join("volume.txt"), b"0.4200\n").unwrap();
        fs::write(source.path().join("media_shield.txt"), b"0").unwrap();
        fs::write(source.path().join("offline.txt"), b"1").unwrap();
        fs::write(source.path().join("theme.txt"), b"Sonarium Void\n").unwrap();
        fs::write(source.path().join("discord-rpc.txt"), b"1").unwrap();
        fs::write(source.path().join("notes.txt"), b"ignored").unwrap();

        let (archive, info) = create_archive(source.path()).unwrap();
        assert_eq!(info.files, 5);
        restore_archive(target.path(), &archive).await.unwrap();
        assert_eq!(fs::read(target.path().join("volume.txt")).unwrap(), b"0.4200\n");
        assert_eq!(fs::read(target.path().join("media_shield.txt")).unwrap(), b"0");
        assert_eq!(fs::read(target.path().join("offline.txt")).unwrap(), b"1");
        assert_eq!(fs::read(target.path().join("theme.txt")).unwrap(), b"Sonarium Void\n");
        assert_eq!(fs::read(target.path().join("discord-rpc.txt")).unwrap(), b"1");
        assert!(!target.path().join("notes.txt").exists());
    }

    #[tokio::test]
    async fn restore_rejects_corrupt_root_history_database_without_writing() {
        let root = tempfile::tempdir().unwrap();
        fs::write(root.path().join("media_shield.txt"), b"1").unwrap();
        let archive = zip_from(&[
            ("media_shield.txt", b"0"),
            (ROOT_HISTORY_DB_RELATIVE, b"not a sqlite database"),
        ]);
        let error = restore_archive(root.path(), &archive).await.unwrap_err();
        assert!(error.contains("history database"), "{error}");
        assert_eq!(fs::read(root.path().join("media_shield.txt")).unwrap(), b"1");
    }
}
