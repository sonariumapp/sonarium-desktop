use std::net::IpAddr;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use tauri::{command, AppHandle, Manager};

/// Setting key written by the JS settings store.
pub const STRICT_OFFLINE_SETTING_KEY: &str = "core.privacy.strictOffline";

static STRICT_OFFLINE: AtomicBool = AtomicBool::new(false);

pub fn is_strict_offline() -> bool {
    STRICT_OFFLINE.load(Ordering::SeqCst)
}

pub fn set_strict_offline_enabled(enabled: bool) {
    STRICT_OFFLINE.store(enabled, Ordering::SeqCst);
}

/// Kotlin-side network paths (currently the media service artwork loader) query
/// the same process-wide flag through JNI so strict offline covers them too.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_com_sonarium_app_SonariumNative_isStrictOffline(
    _env: *mut std::ffi::c_void,
    _class: *mut std::ffi::c_void,
) -> u8 {
    u8::from(is_strict_offline())
}

/// Loopback and unspecified local addresses stay usable so the stream proxy,
/// MPD, and Sonarium Jam keep working while strict offline is on.
pub fn is_loopback_host(host: Option<&str>) -> bool {
    let Some(host) = host else {
        return false;
    };
    let host = host.trim();
    if host.eq_ignore_ascii_case("localhost") {
        return true;
    }

    let bare = host
        .strip_prefix('[')
        .and_then(|value| value.strip_suffix(']'))
        .unwrap_or(host);

    match bare.parse::<IpAddr>() {
        Ok(IpAddr::V4(ip)) => ip.is_loopback() || ip.is_unspecified(),
        Ok(IpAddr::V6(ip)) => {
            ip.is_loopback()
                || ip.is_unspecified()
                || ip.to_ipv4_mapped().is_some_and(|ip| ip.is_loopback())
        }
        Err(_) => false,
    }
}

fn strict_offline_error(host: &str) -> String {
    format!("strict offline mode is enabled: blocked request to {host}")
}

pub fn check_url_with(url: &reqwest::Url, enabled: bool) -> Result<(), String> {
    if !enabled || is_loopback_host(url.host_str()) {
        return Ok(());
    }
    Err(strict_offline_error(url.host_str().unwrap_or("<unknown>")))
}

pub fn check_url(url: &reqwest::Url) -> Result<(), String> {
    check_url_with(url, is_strict_offline())
}

pub fn check_network_with(enabled: bool) -> Result<(), String> {
    if enabled {
        Err(strict_offline_error("<network>"))
    } else {
        Ok(())
    }
}

pub fn check_network() -> Result<(), String> {
    check_network_with(is_strict_offline())
}

#[command]
#[specta::specta]
pub fn set_strict_offline(enabled: bool) {
    set_strict_offline_enabled(enabled);
    log::info!(
        "[offline] strict offline mode {}",
        if enabled { "enabled" } else { "disabled" }
    );
}

/// Read the persisted JS setting at startup so an app restart keeps enforcing
/// strict offline before the frontend calls `set_strict_offline`.
pub fn sync_from_settings(app_handle: &AppHandle) {
    let path = match app_handle.path().app_data_dir() {
        Ok(dir) => dir.join("settings.json"),
        Err(error) => {
            log::warn!("[offline] Failed to resolve app data dir: {error}");
            return;
        }
    };

    if let Some(enabled) = persisted_strict_offline(&path) {
        set_strict_offline_enabled(enabled);
        log::info!(
            "[offline] strict offline mode {} from persisted settings",
            if enabled { "enabled" } else { "disabled" }
        );
    }
}

fn persisted_strict_offline(path: &Path) -> Option<bool> {
    let contents = std::fs::read_to_string(path).ok()?;
    let json: serde_json::Value = serde_json::from_str(&contents).ok()?;
    json.get(STRICT_OFFLINE_SETTING_KEY)
        .and_then(|value| value.as_bool())
}

#[cfg(test)]
pub(crate) static OFFLINE_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_loopback_hosts() {
        assert!(is_loopback_host(Some("localhost")));
        assert!(is_loopback_host(Some("LOCALHOST")));
        assert!(is_loopback_host(Some("127.0.0.1")));
        assert!(is_loopback_host(Some("127.10.0.2")));
        assert!(is_loopback_host(Some("::1")));
        assert!(is_loopback_host(Some("[::1]")));
        assert!(is_loopback_host(Some("0.0.0.0")));
        assert!(is_loopback_host(Some("::ffff:127.0.0.1")));
        assert!(!is_loopback_host(Some("example.com")));
        assert!(!is_loopback_host(Some("128.0.0.1")));
        assert!(!is_loopback_host(None));
    }

    fn url(target: &str) -> reqwest::Url {
        reqwest::Url::parse(target).unwrap()
    }

    #[test]
    fn allows_loopback_urls_when_offline() {
        assert!(check_url_with(&url("http://127.0.0.1:9100/stream/x"), true).is_ok());
        assert!(check_url_with(&url("http://localhost:6600/status"), true).is_ok());
        assert!(check_url_with(&url("http://[::1]:9100/local/x"), true).is_ok());
    }

    #[test]
    fn blocks_remote_urls_when_offline() {
        let error = check_url_with(&url("https://www.youtube.com/watch?v=dQw4w9WgXcQ"), true)
            .expect_err("remote URL must be blocked");
        assert!(error.contains("strict offline mode"));
        assert!(error.contains("www.youtube.com"));

        let error = check_network_with(true).expect_err("network access must be blocked");
        assert!(error.contains("strict offline mode"));
    }

    #[test]
    fn allows_remote_urls_when_online() {
        assert!(check_url_with(&url("https://www.youtube.com/watch?v=dQw4w9WgXcQ"), false).is_ok());
        assert!(check_network_with(false).is_ok());
    }

    #[test]
    fn reads_persisted_setting() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");

        std::fs::write(&path, r#"{"core.privacy.strictOffline":true,"other":1}"#).unwrap();
        assert_eq!(persisted_strict_offline(&path), Some(true));

        std::fs::write(&path, r#"{"core.privacy.strictOffline":false}"#).unwrap();
        assert_eq!(persisted_strict_offline(&path), Some(false));

        std::fs::write(&path, r#"{"other":1}"#).unwrap();
        assert_eq!(persisted_strict_offline(&path), None);

        std::fs::write(&path, "not json").unwrap();
        assert_eq!(persisted_strict_offline(&path), None);
    }

    #[test]
    fn process_flag_round_trips() {
        let _guard = OFFLINE_TEST_LOCK.lock().unwrap();
        set_strict_offline_enabled(true);
        assert!(is_strict_offline());
        set_strict_offline_enabled(false);
        assert!(!is_strict_offline());
    }
}
