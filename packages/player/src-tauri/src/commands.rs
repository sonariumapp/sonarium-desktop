use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::BufReader;
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;
use tauri::{command, AppHandle, Emitter, Manager, State};
use tokio_util::sync::CancellationToken;
use zip::ZipArchive;

#[command]
#[specta::specta]
pub fn is_flatpak() -> bool {
    std::env::var("FLATPAK_ID").is_ok()
}

#[command]
#[specta::specta]
pub fn copy_dir_recursive(from: PathBuf, to: PathBuf) -> Result<(), String> {
    fn inner(from: &Path, to: &Path) -> Result<(), std::io::Error> {
        fs::create_dir_all(to)?;
        for entry in fs::read_dir(from)? {
            let entry = entry?;
            let file_type = entry.file_type()?;
            let from_path = entry.path();
            let to_path: PathBuf = to.join(entry.file_name());
            if file_type.is_dir() {
                inner(&from_path, &to_path)?;
            } else if file_type.is_file() {
                if let Some(parent) = to_path.parent() {
                    fs::create_dir_all(parent)?;
                }
                fs::copy(&from_path, &to_path)?;
            } else if file_type.is_symlink() {
                let target = fs::read_link(&from_path)?;
                let target_abs = if target.is_absolute() {
                    target
                } else {
                    from_path.parent().unwrap_or(from).join(target)
                };
                if target_abs.is_dir() {
                    inner(&target_abs, &to_path)?;
                } else if target_abs.is_file() {
                    if let Some(parent) = to_path.parent() {
                        fs::create_dir_all(parent)?;
                    }
                    fs::copy(&target_abs, &to_path)?;
                }
            }
        }
        Ok(())
    }

    let from_p = Path::new(&from);
    let to_p = Path::new(&to);
    inner(from_p, to_p).map_err(|e| {
        log::error!("copy_dir_recursive failed: {}", e);
        e.to_string()
    })
}

#[command]
#[specta::specta]
pub fn extract_zip(zip_path: PathBuf, dest_path: PathBuf) -> Result<(), String> {
    fn inner(zip_path: &Path, dest_path: &Path) -> Result<(), Box<dyn std::error::Error>> {
        let file = File::open(zip_path)?;
        let mut archive = ZipArchive::new(BufReader::new(file))?;
        fs::create_dir_all(dest_path)?;

        for i in 0..archive.len() {
            let mut entry = archive.by_index(i)?;
            // Use mangled_name to prevent zip slip attacks
            let out_path = dest_path.join(entry.mangled_name());

            if entry.is_dir() {
                fs::create_dir_all(&out_path)?;
            } else {
                if let Some(parent) = out_path.parent() {
                    fs::create_dir_all(parent)?;
                }
                let mut out_file = File::create(&out_path)?;
                std::io::copy(&mut entry, &mut out_file)?;

                #[cfg(unix)]
                if let Some(mode) = entry.unix_mode() {
                    use std::os::unix::fs::PermissionsExt;
                    // Entries with no usable permission bits (mode 0) would
                    // become unreadable; keep the default file mode instead.
                    if mode & 0o777 != 0 {
                        fs::set_permissions(&out_path, fs::Permissions::from_mode(mode & 0o777))
                            .ok();
                    }
                }
            }
        }
        Ok(())
    }

    inner(&zip_path, &dest_path).map_err(|e| {
        log::error!("extract_zip failed for {:?}: {}", zip_path, e);
        e.to_string()
    })?;

    log::info!("Extracted {:?} to {:?}", zip_path, dest_path);
    Ok(())
}

#[command]
#[specta::specta]
pub fn sha256_file(path: PathBuf) -> Result<String, String> {
    fn inner(path: &Path) -> Result<String, Box<dyn std::error::Error>> {
        let digest = Sha256::digest(fs::read(path)?);
        Ok(digest.iter().map(|byte| format!("{:02x}", byte)).collect())
    }

    inner(&path).map_err(|e| {
        log::error!("sha256_file failed for {:?}: {}", path, e);
        e.to_string()
    })
}

#[command]
#[specta::specta]
pub fn free_space(app: AppHandle) -> Result<u64, String> {
    let root = app
        .path()
        .app_data_dir()
        .map_err(|error| format!("Failed to resolve app data directory: {error}"))?;
    fs::create_dir_all(&root)
        .map_err(|error| format!("Failed to create app data directory: {error}"))?;
    free_space_for_path(&root)
}

#[cfg(unix)]
fn free_space_for_path(path: &Path) -> Result<u64, String> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;

    let path_c = CString::new(path.as_os_str().as_bytes())
        .map_err(|error| format!("Invalid app data path: {error}"))?;
    // SAFETY: statvfs only writes into the zeroed struct and reads path_c.
    let mut stats: libc::statvfs = unsafe { std::mem::zeroed() };
    let result = unsafe { libc::statvfs(path_c.as_ptr(), &mut stats) };
    if result != 0 {
        return Err(std::io::Error::last_os_error().to_string());
    }
    Ok((stats.f_bavail as u64).saturating_mul(stats.f_frsize as u64))
}

#[cfg(not(unix))]
fn free_space_for_path(_path: &Path) -> Result<u64, String> {
    Err("Free space checks are not available on this platform".to_string())
}

#[cfg(all(test, unix))]
mod free_space_tests {
    use super::free_space_for_path;

    #[test]
    fn reports_space_for_existing_directory() {
        let temp = tempfile::tempdir().unwrap();
        let free = free_space_for_path(temp.path()).unwrap();
        assert!(free > 0);
    }

    #[test]
    fn errors_for_missing_path() {
        let temp = tempfile::tempdir().unwrap();
        let missing = temp.path().join("missing");
        assert!(free_space_for_path(&missing).is_err());
    }
}


/// Verify that `target` resolves strictly inside `base_dir` without `..`
/// traversal or symlink escapes.
pub(crate) fn is_path_within_base(base_dir: &Path, target: &Path) -> bool {
    if target
        .components()
        .any(|c| matches!(c, Component::ParentDir))
    {
        return false;
    }
    let Ok(canon_base) = fs::canonicalize(base_dir) else {
        return false;
    };
    let mut ancestor = target;
    let mut suffix_parts: Vec<&std::ffi::OsStr> = Vec::new();
    while !ancestor.exists() {
        let Some(name) = ancestor.file_name() else {
            return false;
        };
        suffix_parts.push(name);
        let Some(parent) = ancestor.parent() else {
            return false;
        };
        ancestor = parent;
    }
    let Ok(mut resolved) = fs::canonicalize(ancestor) else {
        return false;
    };
    for part in suffix_parts.into_iter().rev() {
        resolved.push(part);
    }
    resolved.starts_with(&canon_base)
}

fn ensure_within_app_data(app: &AppHandle, target: &Path) -> Result<(), String> {
    let data_dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("Failed to resolve app data dir: {e}"))?;
    let _ = fs::create_dir_all(&data_dir);
    if is_path_within_base(&data_dir, target) {
        Ok(())
    } else {
        log::warn!("Blocked write outside app data dir: {:?}", target);
        Err("Refusing to write outside app data directory".to_string())
    }
}

fn parse_total_from_content_range(header_val: &str) -> Option<u64> {
    let (_, total_str) = header_val.split_once('/')?;
    if total_str.trim() == "*" {
        return None;
    }
    total_str.trim().parse::<u64>().ok()
}

#[derive(Default)]
pub struct DownloadRegistry {
    tokens: Mutex<HashMap<String, CancellationToken>>,
}

impl DownloadRegistry {
    fn register(&self, id: &str) -> CancellationToken {
        let token = CancellationToken::new();
        self.tokens
            .lock()
            .expect("download registry poisoned")
            .insert(id.to_string(), token.clone());
        token
    }

    fn finish(&self, id: &str) {
        self.tokens
            .lock()
            .expect("download registry poisoned")
            .remove(id);
    }

    fn cancel(&self, id: &str) -> bool {
        let token = self
            .tokens
            .lock()
            .expect("download registry poisoned")
            .get(id)
            .cloned();
        if let Some(token) = token {
            token.cancel();
            true
        } else {
            false
        }
    }
}

#[derive(Clone, serde::Serialize)]
struct DownloadProgress {
    id: String,
    downloaded: u64,
    total: Option<u64>,
}

fn emit_download_progress(
    app: &AppHandle,
    id: &Option<String>,
    downloaded: u64,
    total: Option<u64>,
) {
    let Some(id) = id else {
        return;
    };
    let _ = app.emit(
        "download:progress",
        DownloadProgress {
            id: id.clone(),
            downloaded,
            total,
        },
    );
}

#[command]
#[specta::specta]
pub async fn download_file(
    app: AppHandle,
    registry: State<'_, DownloadRegistry>,
    url: String,
    dest_path: PathBuf,
    download_id: Option<String>,
) -> Result<(), String> {
    use futures::StreamExt;
    use reqwest::header::RANGE;
    use reqwest::StatusCode;
    use std::time::{Duration, Instant};
    use tokio::io::AsyncWriteExt;

    const CHUNK_SIZE: u64 = 4 * 1024 * 1024;
    const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/138.0.0.0 Safari/537.36";

    async fn stream_body_to_file(
        app: &AppHandle,
        download_id: &Option<String>,
        cancel: Option<&CancellationToken>,
        response: reqwest::Response,
        file: &mut tokio::fs::File,
        total: Option<u64>,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let mut stream = response.bytes_stream();
        let mut downloaded = 0u64;
        let mut last_emit = Instant::now();
        while let Some(chunk) = stream.next().await {
            if cancel.is_some_and(|token| token.is_cancelled()) {
                return Err("download cancelled".into());
            }
            let chunk = chunk?;
            file.write_all(&chunk).await?;
            downloaded += chunk.len() as u64;
            if last_emit.elapsed() >= Duration::from_millis(250) {
                emit_download_progress(app, download_id, downloaded, total);
                last_emit = Instant::now();
            }
        }
        emit_download_progress(app, download_id, downloaded, total);
        Ok(())
    }

    async fn inner(
        app: &AppHandle,
        download_id: &Option<String>,
        cancel: Option<&CancellationToken>,
        url: &str,
        raw_dest_path: &Path,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let raw_str = raw_dest_path.to_string_lossy();
        let (dest_str, export_name) = match raw_str.split_once('|') {
            Some((d, e)) => (d.to_string(), Some(e.to_string())),
            None => (raw_str.to_string(), None),
        };
        let dest_path = Path::new(&dest_str);
        ensure_within_app_data(app, dest_path)?;

        if cancel.is_some_and(|token| token.is_cancelled()) {
            return Err("download cancelled".into());
        }

        log::info!("Downloading {} to {:?}", url, dest_path);

        let client = crate::net::http_client_builder()
            .user_agent(USER_AGENT)
            .timeout(Duration::from_secs(120))
            .connect_timeout(Duration::from_secs(20))
            .build()?;
        let stream_client = crate::net::http_client_builder()
            .user_agent(USER_AGENT)
            .connect_timeout(Duration::from_secs(20))
            .read_timeout(Duration::from_secs(120))
            .build()?;

        if let Some(parent) = dest_path.parent() {
            fs::create_dir_all(parent)?;
        }

        let tmp_path = dest_path.with_extension("part");
        let download_result: Result<(), Box<dyn std::error::Error>> = async {
            let mut file = tokio::fs::File::create(&tmp_path).await?;

            // Use Range-chunked requests first: avoids YouTube googlevideo.com non-Range throttling/stalls
            let first_range = format!("bytes=0-{}", CHUNK_SIZE - 1);
            let first_resp = client.get(url).header(RANGE, &first_range).send().await?;
            let status = first_resp.status();

            if status == StatusCode::PARTIAL_CONTENT {
                let total_len = first_resp
                    .headers()
                    .get(reqwest::header::CONTENT_RANGE)
                    .and_then(|v| v.to_str().ok())
                    .and_then(parse_total_from_content_range);

                let first_bytes = first_resp.bytes().await?;
                file.write_all(&first_bytes).await?;
                let mut offset = first_bytes.len() as u64;
                emit_download_progress(app, download_id, offset, total_len);

                if !first_bytes.is_empty() {
                    while total_len.map_or(true, |t| offset < t) {
                        if cancel.is_some_and(|token| token.is_cancelled()) {
                            return Err("download cancelled".into());
                        }
                        let range_end = total_len
                            .map(|t| (offset + CHUNK_SIZE - 1).min(t - 1))
                            .unwrap_or(offset + CHUNK_SIZE - 1);
                        let range_hdr = format!("bytes={offset}-{range_end}");

                        let mut chunk_data = None;
                        let mut reached_eof = false;
                        let mut last_err: Option<String> = None;

                        for _attempt in 0..3 {
                            match client.get(url).header(RANGE, &range_hdr).send().await {
                                Ok(resp) => {
                                    let st = resp.status();
                                    if st == StatusCode::RANGE_NOT_SATISFIABLE
                                        && total_len.is_none()
                                    {
                                        reached_eof = true;
                                        break;
                                    }
                                    if !st.is_success() && st != StatusCode::PARTIAL_CONTENT {
                                        last_err = Some(format!("HTTP error: {st}"));
                                        continue;
                                    }
                                    match resp.bytes().await {
                                        Ok(b) => {
                                            chunk_data = Some(b);
                                            break;
                                        }
                                        Err(e) => {
                                            last_err = Some(e.to_string());
                                        }
                                    }
                                }
                                Err(e) => {
                                    last_err = Some(e.to_string());
                                }
                            }
                        }

                        if reached_eof {
                            break;
                        }
                        let Some(bytes) = chunk_data else {
                            return Err(last_err
                                .unwrap_or_else(|| "Chunk download failed".to_string())
                                .into());
                        };
                        if bytes.is_empty() {
                            break;
                        }
                        if cancel.is_some_and(|token| token.is_cancelled()) {
                            return Err("download cancelled".into());
                        }
                        file.write_all(&bytes).await?;
                        offset += bytes.len() as u64;
                        emit_download_progress(app, download_id, offset, total_len);
                    }
                }
            } else if status.is_success() {
                // Non-range server (200 OK): stream with a client that has no total timeout
                drop(first_resp);
                let resp = stream_client.get(url).send().await?;
                if !resp.status().is_success() {
                    return Err(format!("HTTP error: {}", resp.status()).into());
                }
                let total = resp.content_length();
                stream_body_to_file(app, download_id, cancel, resp, &mut file, total).await?;
            } else if status == StatusCode::RANGE_NOT_SATISFIABLE {
                let fallback_client = crate::net::http_client_builder()
                    .user_agent(USER_AGENT)
                    .timeout(Duration::from_secs(300))
                    .connect_timeout(Duration::from_secs(20))
                    .build()?;
                let resp = fallback_client.get(url).send().await?;
                if !resp.status().is_success() {
                    return Err(format!("HTTP error: {}", resp.status()).into());
                }
                let total = resp.content_length();
                stream_body_to_file(app, download_id, cancel, resp, &mut file, total).await?;
            } else {
                return Err(format!("HTTP error: {status}").into());
            }

            if cancel.is_some_and(|token| token.is_cancelled()) {
                return Err("download cancelled".into());
            }

            file.flush().await?;
            drop(file);
            Ok(())
        }
        .await;

        if let Err(err) = download_result {
            let _ = fs::remove_file(&tmp_path);
            return Err(err);
        }

        fs::rename(&tmp_path, dest_path)?;

        // On desktop, also save a copy to ~/Downloads/Sonarium if export_name is provided;
        // on Android, NuclearAndroid.exportToPublicDownloads writes via MediaStore.Downloads.
        #[cfg(not(target_os = "android"))]
        if let Some(nice_name) = export_name {
            let safe_name: String = nice_name
                .chars()
                .map(|c| match c {
                    '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
                    _ => c,
                })
                .collect();

            let public_dir = std::env::var("HOME")
                .or_else(|_| std::env::var("USERPROFILE"))
                .map(|h| PathBuf::from(h).join("Downloads").join("Sonarium"))
                .unwrap_or_else(|_| std::env::temp_dir().join("Sonarium"));

            if fs::create_dir_all(&public_dir).is_ok() {
                let public_file = public_dir.join(safe_name);
                let _ = fs::copy(dest_path, &public_file);
            }
        }
        #[cfg(target_os = "android")]
        let _ = export_name;

        log::info!("Download complete: {:?}", dest_path);
        Ok(())
    }

    let cancel_token = download_id.as_ref().map(|id| registry.register(id));
    let result = inner(&app, &download_id, cancel_token.as_ref(), &url, &dest_path).await;

    if let Some(id) = download_id.as_ref() {
        registry.finish(id);
    }

    result.map_err(|e| {
        log::error!("download_file failed for {}: {}", url, e);
        e.to_string()
    })
}

#[command]
#[specta::specta]
pub fn cancel_download(registry: State<'_, DownloadRegistry>, download_id: String) -> bool {
    registry.cancel(&download_id)
}

/// Self-update commands download and run an executable, so only accept
/// release assets from the official Sonarium Desktop GitHub repository.
const OFFICIAL_RELEASE_PREFIX: &str =
    "https://github.com/sonariumapp/sonarium-desktop/releases/download/";

pub(crate) fn is_official_release_url(url: &str) -> bool {
    match reqwest::Url::parse(url) {
        Ok(parsed) => {
            parsed.scheme() == "https"
                && parsed.host_str() == Some("github.com")
                && parsed.username().is_empty()
                && parsed.password().is_none()
                && parsed.port().is_none()
                && !url.contains("..")
                && parsed.as_str().starts_with(OFFICIAL_RELEASE_PREFIX)
        }
        Err(_) => false,
    }
}

fn ensure_official_release_url(url: &str) -> Result<(), String> {
    if is_official_release_url(url) {
        Ok(())
    } else {
        log::warn!("Rejected self-update from untrusted URL: {url}");
        Err("Refusing to update from an untrusted URL".to_string())
    }
}

#[command]
#[specta::specta]
pub async fn self_update_appimage(app: tauri::AppHandle, url: String) -> Result<bool, String> {
    ensure_official_release_url(&url)?;
    #[cfg(target_os = "linux")]
    {
        use futures::StreamExt;
        use std::os::unix::fs::PermissionsExt;
        use std::time::Duration;
        use tauri::Emitter;
        use tokio::io::AsyncWriteExt;

        let Ok(appimage_str) = std::env::var("APPIMAGE") else {
            return Ok(false);
        };
        let appimage_str = appimage_str.trim().to_string();
        if appimage_str.is_empty() {
            return Ok(false);
        }
        let appimage_path = PathBuf::from(&appimage_str);
        if !appimage_path.is_file() {
            return Ok(false);
        }

        let tmp_path = PathBuf::from(format!("{appimage_str}.update.tmp"));
        let client = crate::net::http_client_builder()
            .user_agent("Sonarium-Updater/1.0")
            .timeout(Duration::from_secs(300))
            .connect_timeout(Duration::from_secs(20))
            .build()
            .map_err(|e| e.to_string())?;

        let download_res: Result<(), Box<dyn std::error::Error>> = async {
            let resp = client.get(&url).send().await?;
            if !resp.status().is_success() {
                return Err(format!("HTTP error {}", resp.status()).into());
            }

            let content_len = resp.content_length();
            let mut file = tokio::fs::File::create(&tmp_path).await?;
            let mut stream = resp.bytes_stream();
            let mut total_bytes: u64 = 0;
            let mut magic = [0u8; 4];
            let mut magic_len = 0usize;
            let mut last_pct: i32 = -1;

            while let Some(chunk) = stream.next().await {
                let chunk = chunk?;
                if magic_len < 4 {
                    let take = (4 - magic_len).min(chunk.len());
                    magic[magic_len..magic_len + take].copy_from_slice(&chunk[..take]);
                    magic_len += take;
                }
                total_bytes += chunk.len() as u64;
                file.write_all(&chunk).await?;
                if let Some(len) = content_len {
                    if len > 0 {
                        let pct = ((total_bytes * 100) / len).min(99) as i32;
                        if last_pct < 0 || pct - last_pct >= 2 {
                            last_pct = pct;
                            let _ = app.emit("appimage-update-progress", pct as u32);
                        }
                    }
                }
            }
            file.flush().await?;
            drop(file);

            if magic_len < 4 || &magic != b"\x7fELF" {
                return Err("Downloaded file is not a valid ELF AppImage".into());
            }
            if total_bytes <= 1_000_000 {
                return Err(format!(
                    "Downloaded AppImage unexpectedly small ({total_bytes} bytes)"
                )
                .into());
            }

            fs::set_permissions(&tmp_path, fs::Permissions::from_mode(0o755))?;
            fs::rename(&tmp_path, &appimage_path)?;
            let _ = app.emit("appimage-update-progress", 100u32);
            Ok(())
        }
        .await;

        if let Err(err) = download_res {
            let _ = fs::remove_file(&tmp_path);
            return Err(err.to_string());
        }

        log::info!("Updated AppImage in place: {:?}", appimage_path);
        return Ok(true);
    }

    #[cfg(not(target_os = "linux"))]
    {
        let _ = (app, url);
        Ok(false)
    }
}

#[command]
#[specta::specta]
pub fn relaunch_appimage(app: tauri::AppHandle) -> Result<bool, String> {
    #[cfg(target_os = "linux")]
    {
        let Ok(appimage_str) = std::env::var("APPIMAGE") else {
            return Ok(false);
        };
        let appimage_str = appimage_str.trim();
        if appimage_str.is_empty() {
            return Ok(false);
        }
        let appimage_path = Path::new(appimage_str);
        if !appimage_path.is_file() {
            return Ok(false);
        }

        std::process::Command::new(appimage_path)
            .env_remove("APPIMAGE")
            .env_remove("APPDIR")
            .env_remove("OWD")
            .env_remove("ARGV0")
            .spawn()
            .map_err(|e| e.to_string())?;

        app.exit(0);
        return Ok(true);
    }

    #[cfg(not(target_os = "linux"))]
    {
        let _ = app;
        Ok(false)
    }
}

#[derive(serde::Serialize, specta::Type)]
pub struct RuntimePlatformInfo {
    pub os: String,
    pub arch: String,
    pub package_type: String,
}

#[command]
#[specta::specta]
pub fn get_runtime_platform() -> RuntimePlatformInfo {
    let os = std::env::consts::OS.to_string();
    let arch = std::env::consts::ARCH.to_string();
    let package_type = if cfg!(target_os = "android") {
        "apk".to_string()
    } else if cfg!(target_os = "windows") {
        // NSIS installs under the per-user programs dir, MSI under Program
        // Files. The updater must not run the NSIS setup over an MSI install.
        let exe = std::env::current_exe().unwrap_or_default();
        let path = exe.to_string_lossy().to_ascii_lowercase();
        if path.contains("program files") {
            "msi".to_string()
        } else {
            "nsis".to_string()
        }
    } else if cfg!(target_os = "macos") {
        "dmg".to_string()
    } else if std::env::var("APPIMAGE")
        .map(|v| !v.trim().is_empty())
        .unwrap_or(false)
    {
        "appimage".to_string()
    } else if Path::new("/etc/debian_version").exists() || Path::new("/usr/bin/dpkg").exists() {
        "deb".to_string()
    } else if Path::new("/etc/redhat-release").exists()
        || Path::new("/etc/SuSE-release").exists()
        || Path::new("/usr/bin/rpm").exists()
    {
        "rpm".to_string()
    } else {
        "appimage".to_string()
    };

    RuntimePlatformInfo {
        os,
        arch,
        package_type,
    }
}

#[command]
#[specta::specta]
pub async fn self_update_windows(app: tauri::AppHandle, url: String) -> Result<bool, String> {
    ensure_official_release_url(&url)?;
    #[cfg(target_os = "windows")]
    {
        use futures::StreamExt;
        use std::time::Duration;
        use tauri::Emitter;
        use tokio::io::AsyncWriteExt;

        let setup_path = std::env::temp_dir().join("Sonarium-Update-Setup.exe");
        let tmp_path = std::env::temp_dir().join("Sonarium-Update-Setup.exe.part");
        let client = crate::net::http_client_builder()
            .user_agent("Sonarium-Updater/1.0")
            .timeout(Duration::from_secs(300))
            .connect_timeout(Duration::from_secs(20))
            .build()
            .map_err(|e| e.to_string())?;

        let download_res: Result<(), Box<dyn std::error::Error>> = async {
            let resp = client.get(&url).send().await?;
            if !resp.status().is_success() {
                return Err(format!("HTTP error {}", resp.status()).into());
            }
            let content_len = resp.content_length();
            let mut file = tokio::fs::File::create(&tmp_path).await?;
            let mut stream = resp.bytes_stream();
            let mut total_bytes: u64 = 0;
            let mut magic = [0u8; 2];
            let mut magic_len = 0usize;
            let mut last_pct: i32 = -1;

            while let Some(chunk) = stream.next().await {
                let chunk = chunk?;
                if magic_len < 2 {
                    let take = (2 - magic_len).min(chunk.len());
                    magic[magic_len..magic_len + take].copy_from_slice(&chunk[..take]);
                    magic_len += take;
                }
                total_bytes += chunk.len() as u64;
                file.write_all(&chunk).await?;
                if let Some(len) = content_len {
                    if len > 0 {
                        let pct = ((total_bytes * 100) / len).min(99) as i32;
                        if last_pct < 0 || pct - last_pct >= 2 {
                            last_pct = pct;
                            let _ = app.emit("appimage-update-progress", pct as u32);
                        }
                    }
                }
            }
            file.flush().await?;
            drop(file);

            if magic_len < 2 || &magic != b"MZ" {
                return Err("Downloaded file is not a valid Windows executable".into());
            }
            if total_bytes <= 1_000_000 {
                return Err(format!(
                    "Downloaded installer unexpectedly small ({total_bytes} bytes)"
                )
                .into());
            }

            let _ = fs::remove_file(&setup_path);
            fs::rename(&tmp_path, &setup_path)?;
            let _ = app.emit("appimage-update-progress", 100u32);
            Ok(())
        }
        .await;

        if let Err(err) = download_res {
            let _ = fs::remove_file(&tmp_path);
            return Err(err.to_string());
        }

        std::process::Command::new(&setup_path)
            .arg("/S")
            .spawn()
            .map_err(|e| e.to_string())?;
        app.exit(0);
        return Ok(true);
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = (app, url);
        Ok(false)
    }
}

#[command]
#[specta::specta]
pub async fn self_update_macos(app: tauri::AppHandle, url: String) -> Result<bool, String> {
    ensure_official_release_url(&url)?;
    #[cfg(target_os = "macos")]
    {
        use futures::StreamExt;
        use std::time::Duration;
        use tauri::Emitter;
        use tokio::io::AsyncWriteExt;

        let dmg_path = std::env::temp_dir().join("Sonarium-Update.dmg");
        let tmp_path = std::env::temp_dir().join("Sonarium-Update.dmg.part");
        let client = crate::net::http_client_builder()
            .user_agent("Sonarium-Updater/1.0")
            .timeout(Duration::from_secs(300))
            .connect_timeout(Duration::from_secs(20))
            .build()
            .map_err(|e| e.to_string())?;

        let download_res: Result<(), Box<dyn std::error::Error>> = async {
            let resp = client.get(&url).send().await?;
            if !resp.status().is_success() {
                return Err(format!("HTTP error {}", resp.status()).into());
            }
            let content_len = resp.content_length();
            let mut file = tokio::fs::File::create(&tmp_path).await?;
            let mut stream = resp.bytes_stream();
            let mut total_bytes: u64 = 0;
            let mut last_pct: i32 = -1;

            while let Some(chunk) = stream.next().await {
                let chunk = chunk?;
                total_bytes += chunk.len() as u64;
                file.write_all(&chunk).await?;
                if let Some(len) = content_len {
                    if len > 0 {
                        let pct = ((total_bytes * 100) / len).min(99) as i32;
                        if last_pct < 0 || pct - last_pct >= 2 {
                            last_pct = pct;
                            let _ = app.emit("appimage-update-progress", pct as u32);
                        }
                    }
                }
            }
            file.flush().await?;
            drop(file);

            if total_bytes <= 1_000_000 {
                return Err(format!(
                    "Downloaded macOS image unexpectedly small ({total_bytes} bytes)"
                )
                .into());
            }

            let _ = fs::remove_file(&dmg_path);
            fs::rename(&tmp_path, &dmg_path)?;
            let _ = app.emit("appimage-update-progress", 100u32);
            Ok(())
        }
        .await;

        if let Err(err) = download_res {
            let _ = fs::remove_file(&tmp_path);
            return Err(err.to_string());
        }

        std::process::Command::new("open")
            .arg(&dmg_path)
            .spawn()
            .map_err(|e| e.to_string())?;
        return Ok(true);
    }

    #[cfg(not(target_os = "macos"))]
    {
        let _ = (app, url);
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[test]
    fn scoped_path_check_rejects_outside_and_traversal() {
        let base = tempfile::tempdir().unwrap();
        let inside = base.path().join("downloads").join("song.m4a");
        assert!(is_path_within_base(base.path(), &inside));
        let traversal = base.path().join("downloads").join("..").join("..").join("evil.sh");
        assert!(!is_path_within_base(base.path(), &traversal));
        let outside = std::env::temp_dir().join("outside-sonarium.bin");
        assert!(!is_path_within_base(base.path(), &outside));
    }

    fn only_official_release_urls_are_accepted_for_self_update() {
        assert!(is_official_release_url(
            "https://github.com/sonariumapp/sonarium-desktop/releases/download/v1.0.0/Sonarium.AppImage"
        ));
        for bad in [
            "http://github.com/sonariumapp/sonarium-desktop/releases/download/v1/x.exe",
            "https://github.com/evil/sonarium-desktop/releases/download/v1/x.exe",
            "https://github.com.evil.example/sonariumapp/sonarium-desktop/releases/download/v1/x.exe",
            "https://user@github.com/sonariumapp/sonarium-desktop/releases/download/v1/x.exe",
            "https://github.com/sonariumapp/sonarium-desktop/releases/download/../../../evil/x.exe",
            "file:///tmp/x.exe",
        ] {
            assert!(!is_official_release_url(bad), "{bad}");
        }
    }
    use std::io::Write;
    use zip::write::FileOptions;
    use zip::ZipWriter;

    fn create_test_zip(path: &Path, files: &[(&str, &[u8])]) {
        let file = File::create(path).unwrap();
        let mut zip = ZipWriter::new(file);
        let options: FileOptions<'_, ()> = FileOptions::default();

        for (name, content) in files {
            zip.start_file(*name, options).unwrap();
            zip.write_all(content).unwrap();
        }
        zip.finish().unwrap();
    }

    mod extract_zip {
        use super::*;
        use tempfile::tempdir;

        #[test]
        fn extracts_files() {
            let temp = tempdir().unwrap();
            let zip_path = temp.path().join("test.zip");
            let dest_path = temp.path().join("output");

            create_test_zip(
                &zip_path,
                &[
                    ("file1.txt", b"Content 1"),
                    ("file2.txt", b"Content 2"),
                    ("file3.txt", b"Content 3"),
                ],
            );

            extract_zip(zip_path, dest_path.clone()).unwrap();

            assert_eq!(
                fs::read_to_string(dest_path.join("file1.txt")).unwrap(),
                "Content 1"
            );
            assert_eq!(
                fs::read_to_string(dest_path.join("file2.txt")).unwrap(),
                "Content 2"
            );
            assert_eq!(
                fs::read_to_string(dest_path.join("file3.txt")).unwrap(),
                "Content 3"
            );
        }

        #[test]
        fn extracts_nested_directories() {
            let temp = tempdir().unwrap();
            let zip_path = temp.path().join("test.zip");
            let dest_path = temp.path().join("output");

            create_test_zip(
                &zip_path,
                &[
                    ("root.txt", b"root"),
                    ("sub/nested.txt", b"nested"),
                    ("sub/deep/file.txt", b"deep"),
                ],
            );

            extract_zip(zip_path, dest_path.clone()).unwrap();

            assert_eq!(
                fs::read_to_string(dest_path.join("root.txt")).unwrap(),
                "root"
            );
            assert_eq!(
                fs::read_to_string(dest_path.join("sub/nested.txt")).unwrap(),
                "nested"
            );
            assert_eq!(
                fs::read_to_string(dest_path.join("sub/deep/file.txt")).unwrap(),
                "deep"
            );
        }

        #[test]
        fn creates_destination_directory() {
            let temp = tempdir().unwrap();
            let zip_path = temp.path().join("test.zip");
            let dest_path = temp.path().join("new/nested/output");

            create_test_zip(&zip_path, &[("file.txt", b"content")]);

            assert!(!dest_path.exists());
            extract_zip(zip_path, dest_path.clone()).unwrap();
            assert!(dest_path.exists());
        }

        #[test]
        fn returns_error_for_nonexistent_zip() {
            let temp = tempdir().unwrap();
            let zip_path = temp.path().join("nonexistent.zip");
            let dest_path = temp.path().join("output");

            let result = extract_zip(zip_path, dest_path);

            assert!(result.is_err());
        }

        #[test]
        fn returns_error_for_invalid_zip() {
            let temp = tempdir().unwrap();
            let zip_path = temp.path().join("invalid.zip");
            let dest_path = temp.path().join("output");

            fs::write(&zip_path, b"not a zip file").unwrap();

            let result = extract_zip(zip_path, dest_path);

            assert!(result.is_err());
        }
    }
}
