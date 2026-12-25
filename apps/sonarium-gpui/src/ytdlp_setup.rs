use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use futures_util::StreamExt;
use log::{error, info};
use sha2::{Digest, Sha256};
use tokio::io::AsyncWriteExt;
use tokio::sync::Mutex;

use crate::ytdlp_verify::{verify_hash, verify_sums, VerifyError, YTDLP_PUBLIC_KEY};

const RELEASE_BASE_URL: &str =
    "https://github.com/yt-dlp/yt-dlp-nightly-builds/releases/latest/download";

static DOWNLOAD_LOCK: Mutex<()> = Mutex::const_new(());

pub fn release_filename() -> &'static str {
    #[cfg(target_os = "macos")]
    {
        "yt-dlp_macos.zip"
    }
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    {
        "yt-dlp_linux.zip"
    }
    #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
    {
        "yt-dlp_linux_aarch64.zip"
    }
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    {
        "yt-dlp_win.zip"
    }
    #[cfg(all(target_os = "windows", target_arch = "aarch64"))]
    {
        "yt-dlp_win_arm64.zip"
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    {
        "yt-dlp_linux_aarch64.zip"
    }
}

pub fn binary_name() -> &'static str {
    #[cfg(target_os = "macos")]
    {
        "yt-dlp_macos"
    }
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    {
        "yt-dlp_linux"
    }
    #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
    {
        "yt-dlp_linux_aarch64"
    }
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    {
        "yt-dlp.exe"
    }
    #[cfg(all(target_os = "windows", target_arch = "aarch64"))]
    {
        "yt-dlp_win_arm64.exe"
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    {
        "yt-dlp_linux_aarch64"
    }
}

pub fn ytdlp_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("ytdlp")
}

pub fn managed_binary_path(data_dir: &Path) -> PathBuf {
    ytdlp_dir(data_dir).join(binary_name())
}

/// Prefer the managed PGP-verified yt-dlp binary if installed, unless the user
/// explicitly configured a custom path other than `"yt-dlp"`.
#[allow(dead_code)]
pub fn resolve_ytdlp_binary(data_dir: &Path, configured: &str) -> String {
    let trimmed = configured.trim();
    if !trimmed.is_empty() && trimmed != "yt-dlp" {
        return trimmed.to_string();
    }
    let managed = managed_binary_path(data_dir);
    if managed.is_file() {
        return managed.to_string_lossy().to_string();
    }
    "yt-dlp".to_string()
}

fn release_url(filename: &str) -> String {
    format!("{RELEASE_BASE_URL}/{filename}")
}

fn percent(downloaded: u64, total: Option<u64>) -> Option<u8> {
    total.map(|total| (downloaded.min(total) * 100 / total) as u8)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn verification_failed(error: VerifyError) -> String {
    error!(
        "[yt-dlp] Verification of {} failed: {}",
        release_filename(),
        error
    );
    format!("yt-dlp download failed PGP/SHA-256 verification: {error}")
}

async fn fetch_bytes(client: &reqwest::Client, url: &str) -> Result<Vec<u8>, String> {
    let response = client
        .get(url)
        .send()
        .await
        .map_err(|error| format!("Download of {url} failed: {error}"))?;

    if !response.status().is_success() {
        return Err(format!("HTTP error for {url}: {}", response.status()));
    }

    response
        .bytes()
        .await
        .map(|b| b.to_vec())
        .map_err(|error| format!("Read of {url} failed: {error}"))
}

async fn fetch_expected_hash(client: &reqwest::Client) -> Result<String, String> {
    let sums = fetch_bytes(client, &release_url("SHA2-256SUMS")).await?;
    let signature = fetch_bytes(client, &release_url("SHA2-256SUMS.sig")).await?;

    let expected_hash = verify_sums(&sums, &signature, release_filename(), YTDLP_PUBLIC_KEY)
        .map_err(verification_failed)?;

    info!(
        "[yt-dlp] Verified PGP signature of SHA2-256SUMS, expecting {} = {}",
        release_filename(),
        expected_hash
    );
    Ok(expected_hash)
}

async fn download_zip(
    client: &reqwest::Client,
    url: &str,
    dest: &Path,
    on_progress: impl Fn(Option<u8>),
) -> Result<String, String> {
    let response = client
        .get(url)
        .send()
        .await
        .map_err(|error| format!("Download failed: {error}"))?;

    if !response.status().is_success() {
        return Err(format!("HTTP error: {}", response.status()));
    }

    let mut file = tokio::fs::File::create(dest)
        .await
        .map_err(|error| format!("Failed to create file: {error}"))?;

    let total = response.content_length().filter(|length| *length > 0);
    let mut downloaded = 0u64;
    let mut last_percent = percent(downloaded, total);
    on_progress(last_percent);

    let mut hasher = Sha256::new();
    let mut stream = response.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|error| format!("Download stream error: {error}"))?;
        file.write_all(&chunk)
            .await
            .map_err(|error| format!("Write error: {error}"))?;
        hasher.update(&chunk);

        downloaded += chunk.len() as u64;
        let current_percent = percent(downloaded, total);
        if current_percent != last_percent {
            on_progress(current_percent);
            last_percent = current_percent;
        }
    }

    Ok(hex(&hasher.finalize()))
}

fn extract_zip(zip_path: &Path, dest: &Path) -> Result<(), String> {
    use std::io::BufReader;
    use zip::ZipArchive;

    let file = fs::File::open(zip_path).map_err(|error| format!("Failed to open zip: {error}"))?;
    let mut archive =
        ZipArchive::new(BufReader::new(file)).map_err(|error| format!("Invalid zip: {error}"))?;

    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|error| format!("Zip entry error: {error}"))?;
        let out_path = dest.join(entry.mangled_name());

        if entry.is_dir() {
            fs::create_dir_all(&out_path)
                .map_err(|error| format!("Failed to create dir: {error}"))?;
        } else {
            if let Some(parent) = out_path.parent() {
                fs::create_dir_all(parent)
                    .map_err(|error| format!("Failed to create parent dir: {error}"))?;
            }
            let mut out_file = fs::File::create(&out_path)
                .map_err(|error| format!("Failed to create file: {error}"))?;
            std::io::copy(&mut entry, &mut out_file)
                .map_err(|error| format!("Failed to extract file: {error}"))?;

            #[cfg(unix)]
            if let Some(mode) = entry.unix_mode() {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&out_path, fs::Permissions::from_mode(mode & 0o777)).ok();
            }
        }
    }

    Ok(())
}

pub async fn install_or_update_ytdlp(
    data_dir: &Path,
    on_progress: impl Fn(Option<u8>),
) -> Result<PathBuf, String> {
    let _guard = DOWNLOAD_LOCK.lock().await;
    let dir = ytdlp_dir(data_dir);
    let binary_path = managed_binary_path(data_dir);
    let zip_path = dir.join(".download.zip");

    fs::create_dir_all(&dir).map_err(|error| format!("Failed to create ytdlp dir: {error}"))?;
    on_progress(None);

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(300))
        .connect_timeout(Duration::from_secs(30))
        .user_agent("sonarium-gpui")
        .build()
        .map_err(|error| format!("HTTP client error: {error}"))?;

    let expected_hash = fetch_expected_hash(&client).await?;
    let actual_hash = download_zip(
        &client,
        &release_url(release_filename()),
        &zip_path,
        on_progress,
    )
    .await
    .inspect_err(|_| {
        fs::remove_file(&zip_path).ok();
    })?;

    if let Err(err) = verify_hash(&expected_hash, &actual_hash).map_err(verification_failed) {
        fs::remove_file(&zip_path).ok();
        return Err(err);
    }

    let extract_result = {
        let zip_path = zip_path.clone();
        let dir = dir.clone();
        tokio::task::spawn_blocking(move || extract_zip(&zip_path, &dir))
            .await
            .map_err(|error| format!("Extract task failed: {error}"))?
    };
    fs::remove_file(&zip_path).ok();
    extract_result?;

    if !binary_path.exists() {
        return Err(format!("Binary not found after extraction: {binary_path:?}"));
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&binary_path, fs::Permissions::from_mode(0o755))
            .map_err(|error| format!("Failed to set permissions: {error}"))?;
    }

    Ok(binary_path)
}
