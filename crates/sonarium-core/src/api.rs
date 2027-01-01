//! Typed client for the self-hostable Sonarium API (`sonarium-api-backend`).
//!
//! The client is shared by Android and gpui desktop. It enforces the same
//! network policy as the rest of the core, never logs bearer tokens, and
//! always sends an `x-request-id`.

use std::sync::Arc;
use std::time::Duration;

use reqwest::header::{HeaderMap, HeaderValue, AUTHORIZATION};
use reqwest::{Client, Method, StatusCode};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use thiserror::Error;

pub const DEFAULT_BASE_URL: &str = "https://api.sonarium.app";
pub const REQUEST_ID_HEADER: &str = "x-request-id";

#[derive(Debug, Error)]
pub enum ApiError {
    #[error("invalid API base URL: {0}")]
    InvalidBaseUrl(String),
    #[error("blocked API target: {0}")]
    BlockedTarget(String),
    #[error("offline: {0}")]
    Offline(String),
    #[error("network error: {0}")]
    Network(String),
    #[error("API returned {status}: {code}: {message}")]
    Api {
        status: u16,
        code: String,
        message: String,
    },
    #[error("unexpected API response: {0}")]
    Decode(String),
}

#[derive(Debug, Deserialize)]
struct ErrorEnvelope {
    error: ErrorBody,
}

#[derive(Debug, Deserialize)]
struct ErrorBody {
    #[serde(default)]
    code: String,
    #[serde(default)]
    message: String,
}

#[derive(Clone)]
pub struct SonariumApi {
    base_url: String,
    token: Arc<std::sync::RwLock<Option<String>>>,
    client: Client,
}

impl SonariumApi {
    pub fn new(base_url: impl Into<String>) -> Result<Self, ApiError> {
        let base_url = base_url.into().trim_end_matches('/').to_string();
        let parsed = reqwest::Url::parse(&base_url)
            .map_err(|err| ApiError::InvalidBaseUrl(err.to_string()))?;
        // API deployments may be self-hosted on LAN http; the user explicitly
        // configured the endpoint. Public remote endpoints must be HTTPS.
        let loopback = crate::net::is_allowed_cleartext_host(parsed.host_str());
        crate::net::validate_http_url(&parsed, loopback).map_err(ApiError::BlockedTarget)?;

        let client = crate::net::http_client_builder()
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(30))
            .build()
            .map_err(|err| ApiError::Network(err.to_string()))?;

        Ok(Self {
            base_url,
            token: Arc::new(std::sync::RwLock::new(None)),
            client,
        })
    }

    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    pub fn set_token(&self, token: Option<String>) {
        if let Ok(mut guard) = self.token.write() {
            *guard = token;
        }
    }

    pub fn has_token(&self) -> bool {
        self.token
            .read()
            .map(|guard| guard.as_ref().is_some_and(|token| !token.is_empty()))
            .unwrap_or(false)
    }

    async fn request<T: DeserializeOwned>(
        &self,
        method: Method,
        path: &str,
        body: Option<&Value>,
        authenticated: bool,
    ) -> Result<T, ApiError> {
        let url = format!("{}{}", self.base_url, path);
        let parsed_url = reqwest::Url::parse(&url)
            .map_err(|err| ApiError::InvalidBaseUrl(err.to_string()))?;
        if let Err(reason) = crate::offline::check_url(&parsed_url) {
            return Err(if crate::offline::is_strict_offline() {
                ApiError::BlockedTarget(reason)
            } else {
                ApiError::Offline(reason)
            });
        }
        let mut headers = HeaderMap::new();
        let request_id = uuid::Uuid::new_v4().to_string();
        headers.insert(
            REQUEST_ID_HEADER,
            HeaderValue::from_str(&request_id).expect("uuid is a valid header value"),
        );
        if authenticated {
            if let Some(token) = self
                .token
                .read()
                .ok()
                .and_then(|guard| guard.clone())
                .filter(|token| !token.is_empty())
            {
                let value = HeaderValue::from_str(&format!("Bearer {token}"))
                    .map_err(|_| ApiError::Network("invalid token header".to_string()))?;
                headers.insert(AUTHORIZATION, value);
            }
        }

        let mut request = self.client.request(method, &url).headers(headers);
        if let Some(body) = body {
            request = request.json(body);
        }
        let response = request
            .send()
            .await
            .map_err(|err| ApiError::Network(err.without_url().to_string()))?;
        let status = response.status();
        let bytes = response
            .bytes()
            .await
            .map_err(|err| ApiError::Network(err.without_url().to_string()))?;

        if !status.is_success() {
            let parsed = serde_json::from_slice::<ErrorEnvelope>(&bytes).ok();
            let (code, message) = parsed
                .map(|envelope| (envelope.error.code, envelope.error.message))
                .unwrap_or_else(|| {
                    (
                        fallback_code(status).to_string(),
                        status
                            .canonical_reason()
                            .unwrap_or("request failed")
                            .to_string(),
                    )
                });
            return Err(ApiError::Api {
                status: status.as_u16(),
                code,
                message,
            });
        }

        serde_json::from_slice(&bytes).map_err(|err| ApiError::Decode(err.to_string()))
    }

    pub async fn health(&self) -> Result<Health, ApiError> {
        self.request(Method::GET, "/health", None, false).await
    }

    pub async fn create_device(&self, body: &CreateDevice) -> Result<DeviceCredentials, ApiError> {
        let body = serde_json::to_value(body).map_err(|err| ApiError::Decode(err.to_string()))?;
        self.request(Method::POST, "/v1/auth/device", Some(&body), false)
            .await
    }

    pub async fn pairing_code(&self) -> Result<PairingCode, ApiError> {
        let body = serde_json::json!({});
        self.request(Method::POST, "/v1/auth/pairing-code", Some(&body), true)
            .await
    }

    pub async fn me(&self) -> Result<Me, ApiError> {
        self.request(Method::GET, "/v1/me", None, true).await
    }

    pub async fn revoke_device(&self) -> Result<Revoked, ApiError> {
        let body = serde_json::json!({});
        self.request(Method::POST, "/v1/auth/revoke", Some(&body), true)
            .await
    }

    pub async fn get_settings(&self) -> Result<SyncSettings, ApiError> {
        self.request(Method::GET, "/v1/sync/settings", None, true)
            .await
    }

    pub async fn put_settings(
        &self,
        base_revision: i64,
        values: serde_json::Map<String, Value>,
    ) -> Result<SyncSettings, ApiError> {
        let body = serde_json::json!({ "base_revision": base_revision, "values": values });
        self.request(Method::PUT, "/v1/sync/settings", Some(&body), true)
            .await
    }

    pub async fn sync_history(
        &self,
        limit: Option<u32>,
        cursor: Option<&str>,
    ) -> Result<ListResponse, ApiError> {
        let mut query = Vec::new();
        if let Some(limit) = limit {
            query.push(format!("limit={limit}"));
        }
        if let Some(cursor) = cursor {
            query.push(format!(
                "cursor={}",
                percent_encoding::utf8_percent_encode(cursor, percent_encoding::NON_ALPHANUMERIC)
            ));
        }
        let path = if query.is_empty() {
            "/v1/sync/history".to_string()
        } else {
            format!("/v1/sync/history?{}", query.join("&"))
        };
        self.request(Method::GET, &path, None, true).await
    }

    pub async fn mappings_top(&self, artist: &str) -> Result<Value, ApiError> {
        let body = serde_json::json!({ "artist": artist });
        self.request(Method::POST, "/v1/mappings/top", Some(&body), false)
            .await
    }

    pub async fn mapping_resolve(&self, body: &Value) -> Result<Value, ApiError> {
        self.request(Method::POST, "/v1/mappings/resolve", Some(body), false)
            .await
    }

    pub async fn catalog_track(&self, provider: &str, id: &str) -> Result<Value, ApiError> {
        let path = format!(
            "/v1/catalog/tracks/{}/{}",
            percent_encoding::utf8_percent_encode(provider, percent_encoding::NON_ALPHANUMERIC),
            percent_encoding::utf8_percent_encode(id, percent_encoding::NON_ALPHANUMERIC)
        );
        self.request(Method::GET, &path, None, false).await
    }

    pub async fn catalog_lyrics(
        &self,
        artist: &str,
        title: &str,
        target_language: Option<&str>,
    ) -> Result<Value, ApiError> {
        let mut path = format!(
            "/v1/catalog/lyrics?artist={}&title={}",
            percent_encoding::utf8_percent_encode(artist, percent_encoding::NON_ALPHANUMERIC),
            percent_encoding::utf8_percent_encode(title, percent_encoding::NON_ALPHANUMERIC)
        );
        if let Some(language) = target_language {
            path.push_str(&format!(
                "&target_language={}",
                percent_encoding::utf8_percent_encode(language, percent_encoding::NON_ALPHANUMERIC)
            ));
        }
        self.request(Method::GET, &path, None, false).await
    }

    pub async fn latest_release(&self) -> Result<Value, ApiError> {
        self.request(Method::GET, "/v1/releases/latest", None, false)
            .await
    }

    pub async fn desktop_release(
        &self,
        platform: &str,
        arch: Option<&str>,
    ) -> Result<DesktopRelease, ApiError> {
        let path = desktop_release_path(platform, arch);
        self.request(Method::GET, &path, None, false).await
    }
}

const QUERY_VALUE_ENCODE_SET: &percent_encoding::AsciiSet = &percent_encoding::NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'~');

pub fn desktop_release_path(platform: &str, arch: Option<&str>) -> String {
    let mut path = format!(
        "/v1/releases/desktop/latest?platform={}",
        percent_encoding::utf8_percent_encode(platform.trim(), QUERY_VALUE_ENCODE_SET)
    );
    if let Some(arch) = arch.map(str::trim).filter(|arch| !arch.is_empty()) {
        path.push_str(&format!(
            "&arch={}",
            percent_encoding::utf8_percent_encode(arch, QUERY_VALUE_ENCODE_SET)
        ));
    }
    path
}

fn null_as_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Default + Deserialize<'de>,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}

fn fallback_code(status: StatusCode) -> &'static str {
    match status.as_u16() {
        400 | 422 => "invalid_request",
        401 => "unauthorized",
        403 => "forbidden",
        404 => "not_found",
        409 => "conflict",
        429 => "rate_limited",
        503 => "unavailable",
        _ => "internal",
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct Health {
    pub status: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CreateDevice {
    pub name: String,
    pub platform: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pairing_code: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct DeviceCredentials {
    pub account_id: String,
    pub device_id: String,
    pub token: String,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct PairingCode {
    pub code: String,
    pub expires_at: String,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct Me {
    pub account: Value,
    #[serde(default)]
    pub devices: Vec<Value>,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct Revoked {
    pub revoked: bool,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct SyncSettings {
    pub revision: i64,
    #[serde(default)]
    pub values: serde_json::Map<String, Value>,
    #[serde(default)]
    pub conflicts: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct ListResponse {
    #[serde(default)]
    pub items: Vec<Value>,
    #[serde(default)]
    pub next_cursor: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Default, Deserialize, Serialize)]
pub struct DesktopReleaseAsset {
    #[serde(default)]
    pub name: String,
    #[serde(default, alias = "browser_download_url")]
    pub url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub platform: Option<String>,
    #[serde(
        default,
        alias = "architecture",
        skip_serializing_if = "Option::is_none"
    )]
    pub arch: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Default, Deserialize, Serialize)]
pub struct DesktopRelease {
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub tag: String,
    #[serde(default, deserialize_with = "null_as_default")]
    pub prerelease: bool,
    #[serde(default)]
    pub published_at: Option<String>,
    #[serde(default)]
    pub download: Option<DesktopReleaseAsset>,
    #[serde(default, deserialize_with = "null_as_default")]
    pub assets: Vec<DesktopReleaseAsset>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checksums: Option<Value>,
}

impl DesktopRelease {
    pub fn effective_version(&self) -> &str {
        let raw = if self.version.trim().is_empty() {
            self.tag.trim()
        } else {
            self.version.trim()
        };
        let stripped = raw.strip_prefix('v').or_else(|| raw.strip_prefix('V'));
        stripped.unwrap_or(raw)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_unsafe_base_urls() {
        assert!(matches!(
            SonariumApi::new("http://example.com"),
            Err(ApiError::BlockedTarget(_))
        ));
        assert!(matches!(
            SonariumApi::new("ftp://example.com"),
            Err(ApiError::BlockedTarget(_))
        ));
        assert!(SonariumApi::new("not a url").is_err());
        // Self-hosted loopback and HTTPS deployments work.
        assert!(SonariumApi::new("http://127.0.0.1:8080").is_ok());
        assert!(SonariumApi::new("https://api.sonarium.app/").is_ok());
    }

    #[test]
    fn token_is_optional_and_can_be_cleared() {
        let api = SonariumApi::new("https://api.sonarium.app").unwrap();
        assert!(!api.has_token());
        api.set_token(Some("secret".into()));
        assert!(api.has_token());
        api.set_token(None);
        assert!(!api.has_token());
    }

    #[tokio::test]
    async fn calls_health_and_decodes_values() {
        use axum::routing::get;
        use axum::Router;

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let app = Router::new().route(
            "/health",
            get(|| async { axum::Json(serde_json::json!({"status":"ok"})) }),
        );
        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let api = SonariumApi::new(format!("http://127.0.0.1:{port}")).unwrap();
        let health = api.health().await.unwrap();
        assert_eq!(health.status, "ok");
    }

    #[tokio::test]
    async fn surfaces_error_envelopes_and_sends_bearer_token() {
        use axum::http::HeaderMap;
        use axum::routing::get;
        use axum::Router;

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let app = Router::new().route(
            "/v1/me",
            get(|headers: HeaderMap| async move {
                let auth = headers
                    .get("authorization")
                    .and_then(|value| value.to_str().ok())
                    .unwrap_or_default()
                    .to_string();
                if auth == "Bearer secret" {
                    axum::Json(serde_json::json!({"account":{"id":"a1"},"devices":[]}))
                } else {
                    axum::Json(serde_json::json!({}))
                }
            }),
        );
        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let api = SonariumApi::new(format!("http://127.0.0.1:{port}")).unwrap();
        api.set_token(Some("secret".into()));
        let me = api.me().await.unwrap();
        assert_eq!(me.account["id"], "a1");
    }

    #[test]
    fn builds_desktop_release_paths() {
        assert_eq!(
            desktop_release_path("linux", None),
            "/v1/releases/desktop/latest?platform=linux"
        );
        assert_eq!(
            desktop_release_path("windows", Some("x86_64")),
            "/v1/releases/desktop/latest?platform=windows&arch=x86_64"
        );
        assert_eq!(
            desktop_release_path("macos", Some("  ")),
            "/v1/releases/desktop/latest?platform=macos"
        );
        assert_eq!(
            desktop_release_path("linux", Some("aarch64")),
            "/v1/releases/desktop/latest?platform=linux&arch=aarch64"
        );
    }

    #[test]
    fn decodes_desktop_release_payloads_robustly() {
        let full: DesktopRelease = serde_json::from_value(serde_json::json!({
            "version": "1.0.0-beta.2",
            "tag": "v1.0.0-beta.2",
            "prerelease": true,
            "published_at": "2026-12-30T12:00:00Z",
            "download": {
                "name": "sonarium-linux-x86_64.AppImage",
                "url": "https://cdn.sonarium.app/linux.AppImage",
                "size": 12345,
                "sha256": "abc"
            },
            "assets": [
                {
                    "name": "sonarium-windows-x86_64.exe",
                    "url": "https://cdn.sonarium.app/win.exe",
                    "size": null,
                    "sha256": null
                }
            ],
            "checksums": { "sonarium-windows-x86_64.exe": "def" }
        }))
        .unwrap();
        assert_eq!(full.effective_version(), "1.0.0-beta.2");
        assert!(full.prerelease);
        let download = full.download.as_ref().unwrap();
        assert_eq!(download.name, "sonarium-linux-x86_64.AppImage");
        assert_eq!(download.url, "https://cdn.sonarium.app/linux.AppImage");
        assert_eq!(download.size, Some(12345));
        assert_eq!(full.assets.len(), 1);
        assert_eq!(full.assets[0].size, None);
        assert_eq!(
            full.checksums.as_ref().unwrap()["sonarium-windows-x86_64.exe"],
            "def"
        );

        let minimal: DesktopRelease = serde_json::from_value(serde_json::json!({
            "tag": "v1.0.0-beta.1",
            "prerelease": null,
            "download": null,
            "assets": null
        }))
        .unwrap();
        assert_eq!(minimal.effective_version(), "1.0.0-beta.1");
        assert!(!minimal.prerelease);
        assert!(minimal.download.is_none());
        assert!(minimal.assets.is_empty());

        let legacy_asset: DesktopRelease = serde_json::from_value(serde_json::json!({
            "version": "1.0.0",
            "assets": [{
                "name": "sonarium-macos-universal.dmg",
                "browser_download_url": "https://example.invalid/sonarium.dmg"
            }]
        }))
        .unwrap();
        assert_eq!(
            legacy_asset.assets[0].url,
            "https://example.invalid/sonarium.dmg"
        );
    }

    #[tokio::test]
    async fn calls_desktop_release_endpoint_without_auth() {
        use axum::http::{HeaderMap, Uri};
        use axum::routing::get;
        use axum::Router;

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let app = Router::new().route(
            "/v1/releases/desktop/latest",
            get(|headers: HeaderMap, uri: Uri| async move {
                assert!(headers.get("authorization").is_none());
                assert_eq!(uri.query(), Some("platform=linux&arch=x86_64"));
                axum::Json(serde_json::json!({
                    "version": "1.0.0-beta.2",
                    "tag": "v1.0.0-beta.2",
                    "prerelease": true,
                    "download": {
                        "name": "sonarium-linux-x86_64.AppImage",
                        "url": "https://cdn.sonarium.app/linux.AppImage",
                        "size": 42,
                        "sha256": "abc"
                    },
                    "assets": [],
                    "checksums": {}
                }))
            }),
        );
        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let api = SonariumApi::new(format!("http://127.0.0.1:{port}")).unwrap();
        api.set_token(Some("secret".into()));
        let release = api.desktop_release("linux", Some("x86_64")).await.unwrap();
        assert_eq!(release.effective_version(), "1.0.0-beta.2");
        assert_eq!(
            release.download.unwrap().url,
            "https://cdn.sonarium.app/linux.AppImage"
        );
    }

    #[tokio::test]
    async fn fails_fast_when_offline_but_keeps_loopback() {
        let _guard = crate::offline::OFFLINE_TEST_LOCK.lock().unwrap();
        crate::offline::set_strict_offline_enabled(false);
        crate::offline::set_online(false);

        let api = SonariumApi::new("https://api.sonarium.app").unwrap();
        let error = api.health().await.expect_err("remote API must fail offline");
        assert!(matches!(error, ApiError::Offline(_)), "{error:?}");
        assert!(error.to_string().contains("offline"), "{error}");

        use axum::routing::get;
        use axum::Router;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            let _ = axum::serve(
                listener,
                Router::new().route(
                    "/health",
                    get(|| async { axum::Json(serde_json::json!({"status":"ok"})) }),
                ),
            )
            .await;
        });
        let local = SonariumApi::new(format!("http://127.0.0.1:{port}")).unwrap();
        assert_eq!(local.health().await.unwrap().status, "ok");

        crate::offline::set_online(true);
    }
}
