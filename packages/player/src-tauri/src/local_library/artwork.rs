use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use sha2::{Digest, Sha256};

pub const MAX_IMAGE_BYTES: u64 = 5 * 1024 * 1024;
pub const MAX_TOTAL_BYTES: u64 = 1024 * 1024 * 1024;
pub const PRUNE_GRACE: Duration = Duration::from_secs(60 * 60);

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Debug)]
pub struct ArtworkCache {
    dir: PathBuf,
    max_image_bytes: u64,
    max_total_bytes: u64,
    grace: Duration,
}

impl ArtworkCache {
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            max_image_bytes: MAX_IMAGE_BYTES,
            max_total_bytes: MAX_TOTAL_BYTES,
            grace: PRUNE_GRACE,
        }
    }

    pub fn with_limits(
        dir: PathBuf,
        max_image_bytes: u64,
        max_total_bytes: u64,
        grace: Duration,
    ) -> Self {
        Self {
            dir,
            max_image_bytes,
            max_total_bytes,
            grace,
        }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn path(&self, hash: &str, ext: &str) -> PathBuf {
        self.dir.join(format!("{hash}.{ext}"))
    }

    /// Stores an image under its sha256 content address. Oversized or
    /// unsupported images are skipped without failing the track import.
    pub fn store(&self, bytes: &[u8]) -> Option<(String, String)> {
        let bytes_len = bytes.len() as u64;
        if bytes.is_empty() || bytes_len > self.max_image_bytes {
            return None;
        }
        let ext = detect_image_ext(bytes)?;
        let hash = sha256_hex(bytes);
        let target = self.path(&hash, ext);
        if target.is_file() {
            return Some((hash, ext.to_string()));
        }
        if fs::create_dir_all(&self.dir).is_err() {
            return None;
        }
        let counter = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let temp = self
            .dir
            .join(format!(".{hash}.{}-{counter}.tmp", std::process::id()));
        if fs::write(&temp, bytes).is_err() {
            let _ = fs::remove_file(&temp);
            return None;
        }
        if let Err(err) = fs::rename(&temp, &target) {
            if !target.is_file() {
                let _ = fs::remove_file(&temp);
                log::warn!("Failed to store artwork cache entry: {err}");
                return None;
            }
            let _ = fs::remove_file(&temp);
        }
        Some((hash, ext.to_string()))
    }

    pub fn read(&self, hash: &str, ext: &str) -> Result<Option<Vec<u8>>, String> {
        if !is_hash(hash) || !is_safe_ext(ext) {
            return Ok(None);
        }
        let path = self.path(hash, ext);
        match fs::read(&path) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(err) => Err(format!("Failed to read cached artwork: {err}")),
        }
    }

    /// Deletes oldest unreferenced files once the cache exceeds its size cap.
    /// Referenced artwork is never evicted, even when it alone exceeds the cap.
    pub fn prune(&self, referenced: &HashSet<String>, now: SystemTime) -> Result<usize, String> {
        let entries = match fs::read_dir(&self.dir) {
            Ok(entries) => entries,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(0),
            Err(err) => return Err(format!("Failed to read artwork cache: {err}")),
        };

        let mut total = 0u64;
        let mut orphans: Vec<(SystemTime, PathBuf, u64)> = Vec::new();

        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if !meta.is_file() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            let hash = name.split('.').next().unwrap_or_default().to_string();
            let size = meta.len();
            total = total.saturating_add(size);
            if referenced.contains(&hash) {
                continue;
            }
            let modified = meta.modified().unwrap_or(UNIX_EPOCH);
            let old_enough = now
                .duration_since(modified)
                .map(|age| age >= self.grace)
                .unwrap_or(false);
            if old_enough {
                orphans.push((modified, path, size));
            }
        }

        if total <= self.max_total_bytes {
            return Ok(0);
        }

        orphans.sort_by(|left, right| left.0.cmp(&right.0).then_with(|| left.1.cmp(&right.1)));
        let mut removed = 0;
        for (_modified, path, size) in orphans {
            if total <= self.max_total_bytes {
                break;
            }
            match fs::remove_file(&path) {
                Ok(()) => {
                    total = total.saturating_sub(size);
                    removed += 1;
                }
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
                Err(err) => return Err(format!("Failed to prune artwork cache: {err}")),
            }
        }
        Ok(removed)
    }

    pub async fn prune_from_db(&self, pool: sqlx::sqlite::SqlitePool) -> Result<usize, String> {
        let hashes: Vec<String> = sqlx::query_scalar(
            "SELECT DISTINCT artwork_hash FROM tracks WHERE artwork_hash IS NOT NULL",
        )
        .fetch_all(&pool)
        .await
        .map_err(|err| format!("Failed to read referenced artwork: {err}"))?;
        let referenced: HashSet<String> = hashes.into_iter().collect();
        let cache = self.clone();
        tokio::task::spawn_blocking(move || cache.prune(&referenced, SystemTime::now()))
            .await
            .map_err(|err| format!("Artwork prune task failed: {err}"))?
    }
}

pub fn mime_for_ext(ext: &str) -> &'static str {
    match ext {
        "jpg" => "image/jpeg",
        "png" => "image/png",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        _ => "application/octet-stream",
    }
}

pub fn is_hash(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn is_safe_ext(ext: &str) -> bool {
    matches!(ext, "jpg" | "png" | "gif" | "webp" | "bmp")
}

fn detect_image_ext(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some("jpg");
    }
    if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        return Some("png");
    }
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        return Some("gif");
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Some("webp");
    }
    if bytes.starts_with(b"BM") {
        return Some("bmp");
    }
    None
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(out, "{byte:02x}");
    }
    out
}
