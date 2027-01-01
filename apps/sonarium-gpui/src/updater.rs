use std::cmp::Ordering;
use std::path::Path;

use sonarium_core::api::{DesktopRelease, DesktopReleaseAsset, SonariumApi, DEFAULT_BASE_URL};

pub const BACKEND_URL_FILE: &str = "backend-api-url.txt";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateInfo {
    pub current_version: String,
    pub version: String,
    pub tag: String,
    pub prerelease: bool,
    pub published_at: Option<String>,
    pub download_name: String,
    pub download_url: String,
    pub sha256: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum UpdateStatus {
    #[default]
    Idle,
    Checking,
    UpToDate {
        current: String,
        latest: String,
    },
    Available(UpdateInfo),
    Error(String),
}

impl UpdateStatus {
    pub fn message(&self) -> String {
        match self {
            Self::Idle => "Not checked yet".to_string(),
            Self::Checking => "Checking for updates…".to_string(),
            Self::UpToDate { current, .. } => format!("Up to date (v{current})"),
            Self::Available(info) => format!(
                "Update available: v{} (current v{})",
                info.version, info.current_version
            ),
            Self::Error(message) => format!("Update check failed: {message}"),
        }
    }

    pub fn download_url(&self) -> Option<&str> {
        match self {
            Self::Available(info) => Some(info.download_url.as_str()),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum PrereleaseIdent {
    Numeric(u64),
    Alpha(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ParsedVersion {
    major: u64,
    minor: u64,
    patch: u64,
    prerelease: Vec<PrereleaseIdent>,
}

fn parse_version(raw: &str) -> Option<ParsedVersion> {
    let trimmed = raw.trim();
    let trimmed = trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed);
    let without_build = trimmed.split('+').next().unwrap_or(trimmed);
    let (core, prerelease_raw) = match without_build.split_once('-') {
        Some((core, pre)) => (core, Some(pre)),
        None => (without_build, None),
    };
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next()?.parse::<u64>().ok()?;
    let patch = match parts.next() {
        Some(part) => part.parse::<u64>().ok()?,
        None => 0,
    };
    if parts.next().is_some() {
        return None;
    }
    let prerelease = match prerelease_raw {
        Some(pre) if !pre.is_empty() => pre
            .split('.')
            .map(|part| {
                if !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()) {
                    part.parse::<u64>()
                        .map(PrereleaseIdent::Numeric)
                        .unwrap_or_else(|_| PrereleaseIdent::Alpha(part.to_string()))
                } else {
                    PrereleaseIdent::Alpha(part.to_string())
                }
            })
            .collect(),
        _ => Vec::new(),
    };
    Some(ParsedVersion {
        major,
        minor,
        patch,
        prerelease,
    })
}

fn compare_prerelease(a: &[PrereleaseIdent], b: &[PrereleaseIdent]) -> Ordering {
    match (a.is_empty(), b.is_empty()) {
        (true, true) => return Ordering::Equal,
        (true, false) => return Ordering::Greater,
        (false, true) => return Ordering::Less,
        (false, false) => {}
    }
    for (left, right) in a.iter().zip(b.iter()) {
        let ordering = match (left, right) {
            (PrereleaseIdent::Numeric(x), PrereleaseIdent::Numeric(y)) => x.cmp(y),
            (PrereleaseIdent::Numeric(_), PrereleaseIdent::Alpha(_)) => Ordering::Less,
            (PrereleaseIdent::Alpha(_), PrereleaseIdent::Numeric(_)) => Ordering::Greater,
            (PrereleaseIdent::Alpha(x), PrereleaseIdent::Alpha(y)) => x.cmp(y),
        };
        if ordering != Ordering::Equal {
            return ordering;
        }
    }
    a.len().cmp(&b.len())
}

pub fn compare_versions(candidate: &str, current: &str) -> Option<Ordering> {
    let a = parse_version(candidate)?;
    let b = parse_version(current)?;
    let ordering = a
        .major
        .cmp(&b.major)
        .then(a.minor.cmp(&b.minor))
        .then(a.patch.cmp(&b.patch));
    if ordering != Ordering::Equal {
        return Some(ordering);
    }
    Some(compare_prerelease(&a.prerelease, &b.prerelease))
}

pub fn is_newer_version(candidate: &str, current: &str) -> bool {
    compare_versions(candidate, current) == Some(Ordering::Greater)
}

fn normalize_platform(value: &str) -> String {
    let lower = value.trim().to_ascii_lowercase();
    match lower.as_str() {
        "windows" | "win" | "win32" => "windows".to_string(),
        "macos" | "mac" | "darwin" | "osx" => "macos".to_string(),
        "linux" => "linux".to_string(),
        _ => lower,
    }
}

fn normalize_arch(value: &str) -> String {
    let lower = value.trim().to_ascii_lowercase();
    match lower.as_str() {
        "aarch64" | "arm64" => "arm64".to_string(),
        "x86_64" | "x64" | "amd64" => "x86_64".to_string(),
        _ => lower,
    }
}

fn asset_matches_target(asset: &DesktopReleaseAsset, platform: &str, arch: &str) -> bool {
    if let Some(asset_platform) = asset.platform.as_deref().map(str::trim) {
        if !asset_platform.is_empty() && normalize_platform(asset_platform) != platform {
            return false;
        }
    }
    if let Some(asset_arch) = asset.arch.as_deref().map(str::trim) {
        if !asset_arch.is_empty() && normalize_arch(asset_arch) != arch {
            return false;
        }
    }
    true
}

fn extension_score(name: &str, platform: &str) -> Option<i32> {
    let lower = name.trim().to_ascii_lowercase();
    let score = match platform {
        "windows" => {
            if lower.ends_with(".exe") {
                Some(40)
            } else if lower.ends_with(".msi") {
                Some(30)
            } else if other_platform_extension(&lower) {
                None
            } else {
                Some(0)
            }
        }
        "macos" => {
            if lower.ends_with(".dmg") {
                Some(40)
            } else if lower.ends_with(".pkg") {
                Some(30)
            } else if other_platform_extension(&lower) {
                None
            } else {
                Some(0)
            }
        }
        "linux" => {
            if lower.ends_with(".appimage") {
                Some(40)
            } else if lower.ends_with(".deb") {
                Some(30)
            } else if lower.ends_with(".rpm") {
                Some(25)
            } else if lower.ends_with(".tar.gz") || lower.ends_with(".tar.xz") {
                Some(20)
            } else if lower.ends_with(".flatpak") {
                Some(15)
            } else if other_platform_extension(&lower) {
                None
            } else {
                Some(0)
            }
        }
        _ => Some(0),
    };
    score
}

fn other_platform_extension(lower_name: &str) -> bool {
    [
        ".exe",
        ".msi",
        ".dmg",
        ".pkg",
        ".appimage",
        ".deb",
        ".rpm",
        ".tar.gz",
        ".tar.xz",
        ".flatpak",
    ]
    .iter()
    .any(|ext| lower_name.ends_with(ext))
}

fn arch_name_score(name: &str, arch: &str) -> i32 {
    let lower = name.trim().to_ascii_lowercase();
    let wants_arm = arch == "arm64";
    let has_arm = lower.contains("arm64") || lower.contains("aarch64");
    let has_x86 = lower.contains("x86_64")
        || lower.contains("x86-64")
        || lower.contains("amd64")
        || lower.contains("x64");
    if wants_arm {
        if has_arm {
            10
        } else if has_x86 {
            -20
        } else {
            0
        }
    } else if has_x86 {
        10
    } else if has_arm {
        -20
    } else {
        0
    }
}

fn asset_score(asset: &DesktopReleaseAsset, platform: &str, arch: &str) -> Option<i32> {
    let mut score = extension_score(&asset.name, platform)?;
    if asset
        .platform
        .as_deref()
        .is_some_and(|value| !value.trim().is_empty())
    {
        score += 15;
    }
    if asset
        .arch
        .as_deref()
        .is_some_and(|value| !value.trim().is_empty())
    {
        score += 15;
    }
    score += arch_name_score(&asset.name, arch);
    Some(score)
}

pub fn select_download_asset(
    release: &DesktopRelease,
    platform: &str,
    arch: &str,
) -> Option<DesktopReleaseAsset> {
    let platform = normalize_platform(platform);
    let arch = normalize_arch(arch);

    if let Some(download) = &release.download {
        if !download.url.trim().is_empty()
            && asset_matches_target(download, &platform, &arch)
            && extension_score(&download.name, &platform).is_some()
        {
            return Some(download.clone());
        }
    }

    let mut best: Option<(i32, &DesktopReleaseAsset)> = None;
    for asset in &release.assets {
        if asset.url.trim().is_empty() || !asset_matches_target(asset, &platform, &arch) {
            continue;
        }
        let Some(score) = asset_score(asset, &platform, &arch) else {
            continue;
        };
        if best.is_none_or(|(best_score, _)| score > best_score) {
            best = Some((score, asset));
        }
    }
    if let Some((_, asset)) = best {
        return Some(asset.clone());
    }
    None
}

pub fn evaluate_release(
    current_version: &str,
    release: &DesktopRelease,
    platform: &str,
    arch: &str,
) -> UpdateStatus {
    let raw_version = if release.version.trim().is_empty() {
        release.tag.trim()
    } else {
        release.version.trim()
    };
    let version = raw_version
        .strip_prefix('v')
        .or_else(|| raw_version.strip_prefix('V'))
        .unwrap_or(raw_version)
        .to_string();
    if version.is_empty() {
        return UpdateStatus::Error("release response has no version".to_string());
    }
    if compare_versions(&version, current_version).is_none() {
        return UpdateStatus::Error(format!("could not parse release version '{raw_version}'"));
    }
    if !is_newer_version(&version, current_version) {
        return UpdateStatus::UpToDate {
            current: current_version.to_string(),
            latest: version,
        };
    }
    let Some(asset) = select_download_asset(release, platform, arch) else {
        return UpdateStatus::Error(format!(
            "no download available for {}/{}",
            normalize_platform(platform),
            normalize_arch(arch)
        ));
    };
    let tag = if release.tag.trim().is_empty() {
        format!("v{version}")
    } else {
        release.tag.trim().to_string()
    };
    let download_url = asset.url.trim().to_string();
    if download_url.is_empty() {
        return UpdateStatus::Error(format!(
            "no download available for {}/{}",
            normalize_platform(platform),
            normalize_arch(arch)
        ));
    }
    UpdateStatus::Available(UpdateInfo {
        current_version: current_version.to_string(),
        prerelease: release.prerelease || version.contains('-'),
        version,
        tag,
        published_at: release.published_at.clone(),
        download_name: asset.name.trim().to_string(),
        download_url,
        sha256: asset.sha256.clone(),
    })
}

pub fn current_platform() -> &'static str {
    if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else {
        "linux"
    }
}

pub fn current_arch() -> &'static str {
    std::env::consts::ARCH
}

pub fn normalize_backend_url(raw: &str) -> String {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        DEFAULT_BASE_URL.to_string()
    } else {
        trimmed.to_string()
    }
}

pub fn load_backend_url(dir: &Path) -> String {
    let raw = std::fs::read_to_string(dir.join(BACKEND_URL_FILE)).unwrap_or_default();
    normalize_backend_url(&raw)
}

pub fn save_backend_url(dir: &Path, url: &str) -> std::io::Result<()> {
    let normalized = normalize_backend_url(url);
    std::fs::create_dir_all(dir)?;
    std::fs::write(dir.join(BACKEND_URL_FILE), format!("{normalized}\n"))
}

pub async fn check_latest_release(base_url: &str, platform: &str, arch: &str) -> UpdateStatus {
    let api = match SonariumApi::new(base_url) {
        Ok(api) => api,
        Err(error) => return UpdateStatus::Error(error.to_string()),
    };
    match api.desktop_release(platform, Some(arch)).await {
        Ok(release) => evaluate_release(env!("CARGO_PKG_VERSION"), &release, platform, arch),
        Err(error) => UpdateStatus::Error(error.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asset(name: &str, url: &str) -> DesktopReleaseAsset {
        DesktopReleaseAsset {
            name: name.to_string(),
            url: url.to_string(),
            size: None,
            sha256: None,
            platform: None,
            arch: None,
        }
    }

    #[test]
    fn compares_stable_and_prerelease_versions() {
        assert!(is_newer_version("1.0.0-beta.2", "1.0.0-beta.1"));
        assert!(is_newer_version("1.0.0", "1.0.0-beta.1"));
        assert!(is_newer_version("v1.1.0", "1.0.0-beta.1"));
        assert!(!is_newer_version("1.0.0-beta.1", "1.0.0-beta.1"));
        assert!(!is_newer_version("1.0.0-beta.1", "1.0.0"));
        assert!(is_newer_version("1.0.0-beta.10", "1.0.0-beta.2"));
        assert!(!is_newer_version("1.0.0-alpha", "1.0.0-beta"));
        assert!(is_newer_version("1.0.0-beta.1.1", "1.0.0-beta.1"));
        assert_eq!(
            compare_versions("1.0.0+build.5", "1.0.0"),
            Some(Ordering::Equal)
        );
        assert_eq!(compare_versions("not-a-version", "1.0.0"), None);
        assert!(!is_newer_version("not-a-version", "1.0.0"));
    }

    #[test]
    fn selects_platform_and_arch_specific_downloads() {
        let release = DesktopRelease {
            version: "1.1.0".to_string(),
            download: None,
            assets: vec![
                asset("sonarium-windows-x86_64.exe", "https://cdn.invalid/win.exe"),
                asset(
                    "sonarium-linux-arm64.tar.gz",
                    "https://cdn.invalid/linux-arm.tar.gz",
                ),
                asset(
                    "sonarium-linux-x86_64.AppImage",
                    "https://cdn.invalid/linux.AppImage",
                ),
                asset("sonarium-linux-x86_64.deb", "https://cdn.invalid/linux.deb"),
            ],
            ..Default::default()
        };
        let selected = select_download_asset(&release, "linux", "x86_64").unwrap();
        assert_eq!(selected.url, "https://cdn.invalid/linux.AppImage");
        let arm = select_download_asset(&release, "linux", "aarch64").unwrap();
        assert_eq!(arm.url, "https://cdn.invalid/linux-arm.tar.gz");
        let windows = select_download_asset(&release, "windows", "x86_64").unwrap();
        assert_eq!(windows.url, "https://cdn.invalid/win.exe");

        let with_download = DesktopRelease {
            download: Some(asset("sonarium.AppImage", "https://cdn.invalid/preferred")),
            ..release
        };
        assert_eq!(
            select_download_asset(&with_download, "linux", "x86_64")
                .unwrap()
                .url,
            "https://cdn.invalid/preferred"
        );

        let conflicting_download = DesktopRelease {
            version: "1.1.0".to_string(),
            download: Some(DesktopReleaseAsset {
                platform: Some("windows".to_string()),
                ..asset("sonarium.exe", "https://cdn.invalid/win.exe")
            }),
            assets: vec![asset(
                "sonarium-linux-x86_64.AppImage",
                "https://cdn.invalid/linux.AppImage",
            )],
            ..Default::default()
        };
        assert_eq!(
            select_download_asset(&conflicting_download, "linux", "x86_64")
                .unwrap()
                .url,
            "https://cdn.invalid/linux.AppImage"
        );
    }

    #[test]
    fn evaluates_release_status() {
        let release = DesktopRelease {
            version: String::new(),
            tag: "v1.0.0-beta.2".to_string(),
            prerelease: true,
            published_at: Some("2026-12-30T12:00:00Z".to_string()),
            download: Some(DesktopReleaseAsset {
                sha256: Some("abc".to_string()),
                ..asset("sonarium-linux-x86_64.AppImage", "https://cdn.invalid/app")
            }),
            ..Default::default()
        };
        let status = evaluate_release("1.0.0-beta.1", &release, "linux", "x86_64");
        match status {
            UpdateStatus::Available(info) => {
                assert_eq!(info.version, "1.0.0-beta.2");
                assert_eq!(info.tag, "v1.0.0-beta.2");
                assert!(info.prerelease);
                assert_eq!(info.download_url, "https://cdn.invalid/app");
                assert_eq!(info.download_name, "sonarium-linux-x86_64.AppImage");
                assert_eq!(info.sha256.as_deref(), Some("abc"));
            }
            other => panic!("expected available, got {other:?}"),
        }
        assert_eq!(
            evaluate_release("1.0.0-beta.2", &release, "linux", "x86_64"),
            UpdateStatus::UpToDate {
                current: "1.0.0-beta.2".to_string(),
                latest: "1.0.0-beta.2".to_string(),
            }
        );
        assert_eq!(
            evaluate_release("1.0.0", &release, "linux", "x86_64"),
            UpdateStatus::UpToDate {
                current: "1.0.0".to_string(),
                latest: "1.0.0-beta.2".to_string(),
            }
        );
        assert!(matches!(
            evaluate_release("1.0.0-beta.1", &release, "windows", "x86_64"),
            UpdateStatus::Error(_)
        ));
        let malformed = DesktopRelease {
            version: "nope".to_string(),
            ..Default::default()
        };
        assert!(matches!(
            evaluate_release("1.0.0-beta.1", &malformed, "linux", "x86_64"),
            UpdateStatus::Error(_)
        ));
        assert_eq!(
            UpdateStatus::Available(UpdateInfo {
                current_version: "1.0.0-beta.1".to_string(),
                version: "1.0.0-beta.2".to_string(),
                tag: "v1.0.0-beta.2".to_string(),
                prerelease: true,
                published_at: None,
                download_name: "sonarium.AppImage".to_string(),
                download_url: "https://cdn.invalid/app".to_string(),
                sha256: None,
            })
            .message(),
            "Update available: v1.0.0-beta.2 (current v1.0.0-beta.1)"
        );
    }

    #[test]
    fn persists_backend_api_url() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(load_backend_url(dir.path()), DEFAULT_BASE_URL);
        save_backend_url(dir.path(), " https://self-hosted.example/ ").unwrap();
        assert_eq!(load_backend_url(dir.path()), "https://self-hosted.example");
        assert_eq!(
            std::fs::read_to_string(dir.path().join(BACKEND_URL_FILE))
                .unwrap()
                .trim(),
            "https://self-hosted.example"
        );
        save_backend_url(dir.path(), "   ").unwrap();
        assert_eq!(load_backend_url(dir.path()), DEFAULT_BASE_URL);
        assert_eq!(
            std::fs::read_to_string(dir.path().join(BACKEND_URL_FILE))
                .unwrap()
                .trim(),
            DEFAULT_BASE_URL
        );
    }

    #[tokio::test]
    async fn checks_release_against_local_backend() {
        use axum::routing::get;
        use axum::Router;

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let app = Router::new().route(
            "/v1/releases/desktop/latest",
            get(|| async {
                axum::Json(serde_json::json!({
                    "version": "99.0.0",
                    "tag": "v99.0.0",
                    "prerelease": false,
                    "published_at": "2026-12-30T12:00:00Z",
                    "download": {
                        "name": "sonarium-linux-x86_64.AppImage",
                        "url": "https://cdn.invalid/sonarium.AppImage",
                        "size": 42,
                        "sha256": "abc"
                    },
                    "assets": []
                }))
            }),
        );
        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let status =
            check_latest_release(&format!("http://127.0.0.1:{port}"), "linux", "x86_64").await;
        match status {
            UpdateStatus::Available(info) => {
                assert_eq!(info.version, "99.0.0");
                assert_eq!(info.download_url, "https://cdn.invalid/sonarium.AppImage");
            }
            other => panic!("expected available, got {other:?}"),
        }
    }
}
