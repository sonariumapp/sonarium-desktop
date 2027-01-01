use std::net::IpAddr;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// Setting key written by the JS settings store.
pub const STRICT_OFFLINE_SETTING_KEY: &str = "core.privacy.strictOffline";

static STRICT_OFFLINE: AtomicBool = AtomicBool::new(false);
static ONLINE: AtomicBool = AtomicBool::new(true);

const PROBE_URLS: &[&str] = &[
    "https://connectivitycheck.gstatic.com/generate_204",
    "https://api.sonarium.app/health",
];

pub fn is_strict_offline() -> bool {
    STRICT_OFFLINE.load(Ordering::SeqCst)
}

pub fn set_strict_offline_enabled(enabled: bool) {
    STRICT_OFFLINE.store(enabled, Ordering::SeqCst);
}

/// Cached reachability state updated by the desktop connectivity monitor.
/// Defaults to online so startup never blocks on a reachability probe.
pub fn is_online() -> bool {
    ONLINE.load(Ordering::SeqCst)
}

/// Update the connectivity state, returning true when the value changed.
pub fn set_online(online: bool) -> bool {
    let previous = ONLINE.swap(online, Ordering::SeqCst);
    previous != online
}

/// Cheap reachability check against neutral 204/health endpoints. Callers run
/// this off the UI thread on a slow interval (faster while offline).
pub async fn probe_online_with(client: &reqwest::Client, urls: &[&str]) -> bool {
    for url in urls {
        match client.get(*url).send().await {
            Ok(response) if response.status().is_success() || response.status().is_redirection() => {
                return true;
            }
            _ => {}
        }
    }
    false
}

pub async fn probe_online() -> bool {
    static PROBE_CLIENT: std::sync::OnceLock<reqwest::Client> = std::sync::OnceLock::new();
    let client = PROBE_CLIENT.get_or_init(|| {
        crate::net::http_client_builder()
            .connect_timeout(Duration::from_secs(2))
            .timeout(Duration::from_secs(4))
            .user_agent("Sonarium/0.1 connectivity")
            .build()
            .expect("connectivity probe client")
    });
    probe_online_with(client, PROBE_URLS).await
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
    check_url_state(url, enabled, true)
}

/// Strict offline and physical connectivity are separate gates: loopback
/// requests always stay usable, strict offline has its own error, and a known
/// offline state fails remote requests fast with an offline error.
pub fn check_url_state(url: &reqwest::Url, strict: bool, online: bool) -> Result<(), String> {
    if is_loopback_host(url.host_str()) {
        return Ok(());
    }
    let host = url.host_str().unwrap_or("<unknown>");
    if strict {
        return Err(strict_offline_error(host));
    }
    if !online {
        return Err(format!("no internet connection: offline request blocked to {host}"));
    }
    Ok(())
}

pub fn check_url(url: &reqwest::Url) -> Result<(), String> {
    check_url_state(url, is_strict_offline(), is_online())
}

pub fn check_network_with(enabled: bool) -> Result<(), String> {
    check_network_state(enabled, true)
}

pub fn check_network_state(strict: bool, online: bool) -> Result<(), String> {
    if strict {
        return Err(strict_offline_error("<network>"));
    }
    if !online {
        return Err("no internet connection: offline".to_string());
    }
    Ok(())
}

pub fn check_network() -> Result<(), String> {
    check_network_state(is_strict_offline(), is_online())
}

pub fn set_strict_offline(enabled: bool) {
    set_strict_offline_enabled(enabled);
    log::info!(
        "[offline] strict offline mode {}",
        if enabled { "enabled" } else { "disabled" }
    );
}

/// Read the persisted JS setting at startup so a restart keeps enforcing
/// strict offline before the frontend changes the flag.
pub fn sync_from_settings(path: &Path) {
    if let Some(enabled) = persisted_strict_offline(path) {
        set_strict_offline_enabled(enabled);
        log::info!(
            "[offline] strict offline mode {} from persisted settings",
            if enabled { "enabled" } else { "disabled" }
        );
    }
}

pub fn persisted_strict_offline(path: &Path) -> Option<bool> {
    let contents = std::fs::read_to_string(path).ok()?;
    let json: serde_json::Value = serde_json::from_str(&contents).ok()?;
    json.get(STRICT_OFFLINE_SETTING_KEY)
        .and_then(|value| value.as_bool())
}

#[cfg(test)]
pub static OFFLINE_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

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

    #[test]
    fn connectivity_state_round_trips_and_keeps_strict_separate() {
        let _guard = OFFLINE_TEST_LOCK.lock().unwrap();
        set_strict_offline_enabled(false);
        set_online(true);
        assert!(is_online());
        assert!(check_network().is_ok());

        assert!(set_online(false));
        assert!(!set_online(false));
        assert!(!is_online());
        assert!(!is_strict_offline());
        let error = check_network().expect_err("offline network must fail fast");
        assert!(error.contains("offline"), "{error}");
        assert!(!error.contains("strict offline"));

        let error = check_url(&url("https://example.com/track"))
            .expect_err("offline remote URL must fail fast");
        assert!(error.contains("offline"), "{error}");
        assert!(check_url(&url("http://127.0.0.1:9100/stream/x")).is_ok());
        assert!(check_url(&url("http://localhost:6600/status")).is_ok());

        set_strict_offline_enabled(true);
        let error = check_network().expect_err("strict offline must stay strict");
        assert!(error.contains("strict offline mode"), "{error}");
        set_strict_offline_enabled(false);
        set_online(true);
    }

    #[test]
    fn network_state_helper_distinguishes_strict_and_offline() {
        assert!(check_network_state(false, true).is_ok());
        assert!(check_network_state(true, true)
            .unwrap_err()
            .contains("strict offline mode"));
        assert!(check_network_state(false, false)
            .unwrap_err()
            .contains("no internet connection"));
    }

    #[tokio::test]
    async fn probe_reports_reachable_and_unreachable_hosts() {
        use axum::routing::get;
        use axum::Router;

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            let _ = axum::serve(listener, Router::new().route("/generate_204", get(|| async { axum::http::StatusCode::NO_CONTENT }))).await;
        });
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(2))
            .build()
            .unwrap();
        let ok_url = format!("http://127.0.0.1:{port}/generate_204");
        assert!(probe_online_with(&client, &[&ok_url]).await);

        let closed = {
            let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            l.local_addr().unwrap().port()
        };
        let dead_url = format!("http://127.0.0.1:{closed}/generate_204");
        // A dead endpoint falls through to the next probe URL.
        assert!(probe_online_with(&client, &[&dead_url, &ok_url]).await);
        assert!(!probe_online_with(&client, &[&dead_url]).await);
    }
}
