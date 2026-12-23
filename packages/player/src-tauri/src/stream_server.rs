use std::sync::Arc;

use axum::body::Body;
use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderMap, Response, StatusCode};
use axum::routing::get;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use reqwest::Client;
use serde::Deserialize;
use std::time::Duration;
use tauri::{AppHandle, Manager};
use tokio::sync::oneshot;
use tokio_util::sync::CancellationToken;

const PORT_START: u16 = 9100;
const PORT_END: u16 = 9109;

const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/138.0.0.0 Safari/537.36";
pub(crate) const IOS_USER_AGENT: &str =
    "com.google.ios.youtube/20.03.02 (iPhone16,2; U; CPU iOS 18_2_1 like Mac OS X;)";
// Must match NewPipeExtractor's visionOS client user agent (Localization.DEFAULT
// country GB). Sending the Safari UA for a c=VISIONOS URL makes googlevideo
// answer 403, which broke YouTube fallback playback.
pub(crate) const VISIONOS_USER_AGENT: &str =
    "com.google.visionos.youtube/1.04(RealityDevice17,1; U; CPU visionOS 26_6_0 like Mac OS X; GB)";
pub(crate) const PLAYSTATION_USER_AGENT: &str = "Mozilla/5.0 (PlayStation; PlayStation 4/12.00) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/15.4 Safari/605.1.15";

pub(crate) fn user_agent_for_url(url: &str) -> &'static str {
    if url.contains("googlevideo.com") {
        if url.contains("c=IOS") {
            return IOS_USER_AGENT;
        }
        if url.contains("c=TVHTML5") {
            return PLAYSTATION_USER_AGENT;
        }
        if url.contains("c=VISIONOS") {
            return VISIONOS_USER_AGENT;
        }
    }
    USER_AGENT
}

const FORWARD_HEADERS: &[header::HeaderName] = &[
    header::CONTENT_TYPE,
    header::CONTENT_LENGTH,
    header::CONTENT_RANGE,
    header::ACCEPT_RANGES,
];

pub struct StreamServerState {
    port: u16,
    token: String,
}

#[derive(Deserialize)]
struct AuthQuery {
    token: Option<String>,
}

/// 128-bit per-launch bearer token. The loopback proxy is reachable by any
/// app/webview on the device, so every data route requires it. It is handed
/// only to the app WebView through a Tauri command.
fn generate_stream_token() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}

/// Constant-time comparison so a local attacker cannot recover the token
/// byte-by-byte through response timing.
fn token_matches(expected: &str, provided: Option<&str>) -> bool {
    let Some(provided) = provided else {
        return false;
    };
    let expected = expected.as_bytes();
    let provided = provided.as_bytes();
    if expected.is_empty() || expected.len() != provided.len() {
        return false;
    }
    expected
        .iter()
        .zip(provided)
        .fold(0u8, |acc, (left, right)| acc | (left ^ right))
        == 0
}

fn require_token(
    ctx: &ServerContext,
    query: &AuthQuery,
    request_headers: &HeaderMap,
) -> Option<Response<Body>> {
    if token_matches(ctx.token.as_str(), query.token.as_deref()) {
        return None;
    }
    log::warn!("[StreamServer] Rejected request with missing or invalid token");
    Some(error_response(
        StatusCode::FORBIDDEN,
        "Forbidden".to_string(),
        request_headers,
    ))
}

fn decode_local_path(encoded: &str) -> Result<String, String> {
    let bytes = URL_SAFE_NO_PAD
        .decode(encoded)
        .map_err(|err| format!("Invalid base64 path: {err}"))?;
    let path = String::from_utf8(bytes).map_err(|err| format!("Invalid UTF-8 in path: {err}"))?;
    if !path.starts_with('/') {
        return Err("Invalid path. Expected an absolute path".to_string());
    }
    Ok(path)
}

fn decode_stream_url(encoded: &str) -> Result<String, String> {
    let bytes = URL_SAFE_NO_PAD
        .decode(encoded)
        .map_err(|err| format!("Invalid base64 URL: {err}"))?;

    let url = String::from_utf8(bytes).map_err(|err| format!("Invalid UTF-8 in URL: {err}"))?;

    if !url.starts_with("http://") && !url.starts_with("https://") {
        return Err("Invalid URL scheme. Expected http(s)".to_string());
    }

    Ok(url)
}

const ALLOWED_ORIGINS: &[&str] = &["tauri://localhost", "http://tauri.localhost"];

fn is_allowed_origin(origin: &str) -> bool {
    if ALLOWED_ORIGINS.contains(&origin) {
        return true;
    }

    // Local playback and the dev webview run on loopback. Accept loopback
    // origins regardless of port so the stream proxy keeps working there.
    reqwest::Url::parse(origin).is_ok_and(|parsed| {
        parsed.scheme() == "http"
            && matches!(parsed.host_str(), Some("127.0.0.1") | Some("localhost"))
    })
}

fn cors_headers(headers: &mut HeaderMap, request_headers: &HeaderMap) {
    headers.insert(header::VARY, "Origin".parse().unwrap());
    if let Some(origin) = request_headers
        .get(header::ORIGIN)
        .and_then(|value| value.to_str().ok())
        .filter(|origin| is_allowed_origin(origin))
    {
        headers.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, origin.parse().unwrap());
    }
    headers.insert(
        header::ACCESS_CONTROL_ALLOW_METHODS,
        "GET, OPTIONS, HEAD".parse().unwrap(),
    );
    headers.insert(
        header::ACCESS_CONTROL_ALLOW_HEADERS,
        "Range".parse().unwrap(),
    );
    headers.insert(
        header::ACCESS_CONTROL_EXPOSE_HEADERS,
        "Content-Range, Content-Length, Accept-Ranges"
            .parse()
            .unwrap(),
    );
}

fn error_response(
    status: StatusCode,
    message: String,
    request_headers: &HeaderMap,
) -> Response<Body> {
    let mut response = Response::builder()
        .status(status)
        .body(Body::from(message))
        .unwrap();
    cors_headers(response.headers_mut(), request_headers);
    response
}

#[derive(Clone)]
struct ServerContext {
    client: Arc<Client>,
    downloads_dir: std::path::PathBuf,
    karaoke_dir: std::path::PathBuf,
    token: Arc<String>,
}

fn validate_stream_target(target_url: &reqwest::Url) -> Result<(), String> {
    crate::offline::check_url(target_url)?;
    // The proxy is an SSRF boundary: reject non-HTTP schemes, cleartext remote
    // hosts and every private/loopback literal. Hostnames are still checked by
    // the filtered DNS resolver on the shared client.
    crate::net::validate_http_url(target_url, false)
}

async fn proxy_stream(
    State(ctx): State<ServerContext>,
    Path(encoded_url): Path<String>,
    Query(query): Query<AuthQuery>,
    headers: HeaderMap,
) -> Response<Body> {
    if let Some(response) = require_token(&ctx, &query, &headers) {
        return response;
    }
    let client = &ctx.client;
    let url = match decode_stream_url(&encoded_url) {
        Ok(url) => url,
        Err(message) => {
            log::error!("[StreamServer] {message}");
            return error_response(StatusCode::BAD_REQUEST, message, &headers);
        }
    };

    let target_url = match reqwest::Url::parse(&url) {
        Ok(parsed) => parsed,
        Err(_) => {
            log::error!("[StreamServer] Invalid target URL");
            return error_response(StatusCode::BAD_REQUEST, "Invalid URL".to_string(), &headers);
        }
    };

    if let Err(message) = validate_stream_target(&target_url) {
        log::warn!("[StreamServer] {message}");
        return error_response(StatusCode::FORBIDDEN, message, &headers);
    }

    if crate::adblock::is_blocked_host(&target_url) {
        let host = target_url.host_str().unwrap_or_default();
        log::warn!("[StreamServer] Blocked by built-in adblocker: {host}");
        return error_response(
            StatusCode::FORBIDDEN,
            format!("Blocked by built-in adblocker: {host}"),
            &headers,
        );
    }

    log::debug!(
        "[StreamServer] Proxying request, range: {:?}",
        headers.get(header::RANGE)
    );

    let mut upstream_request = client
        .get(&url)
        .header(header::USER_AGENT, user_agent_for_url(&url));
    if let Some(range_value) = headers.get(header::RANGE) {
        upstream_request = upstream_request.header(header::RANGE, range_value);
    }

    let upstream_response = match upstream_request.send().await {
        Ok(response) => response,
        Err(err) => {
            // Never include the signed upstream URL in logs or responses.
            log::error!("[StreamServer] Request failed: {}", err.without_url());
            return error_response(
                StatusCode::BAD_GATEWAY,
                "Failed to fetch stream".to_string(),
                &headers,
            );
        }
    };

    let upstream_status = upstream_response.status();
    if !upstream_status.is_success() && upstream_status != StatusCode::PARTIAL_CONTENT {
        let host = target_url.host_str().unwrap_or("<unknown>");
        let client = target_url
            .query_pairs()
            .find(|(key, _)| key == "c")
            .map(|(_, value)| value.into_owned())
            .unwrap_or_default();
        let expire = target_url
            .query_pairs()
            .find(|(key, _)| key == "expire")
            .map(|(_, value)| value.into_owned())
            .unwrap_or_default();
        log::error!(
            "[StreamServer] Streaming service returned: {upstream_status} host={host} c={client} expire={expire} ua={} range={:?}",
            user_agent_for_url(&url),
            headers.get(header::RANGE)
        );
        return error_response(
            StatusCode::from_u16(upstream_status.as_u16()).unwrap_or(StatusCode::BAD_GATEWAY),
            format!("Streaming service returned error: {upstream_status}"),
            &headers,
        );
    }

    let upstream_headers = upstream_response.headers().clone();
    let body = Body::from_stream(upstream_response.bytes_stream());

    let mut response = Response::builder()
        .status(upstream_status.as_u16())
        .body(body)
        .unwrap();

    for name in FORWARD_HEADERS {
        if let Some(value) = upstream_headers.get(name) {
            response.headers_mut().insert(name, value.clone());
        }
    }

    cors_headers(response.headers_mut(), &headers);
    response
}

async fn options_handler(headers: HeaderMap) -> Response<Body> {
    let mut response = Response::builder()
        .status(StatusCode::NO_CONTENT)
        .body(Body::empty())
        .unwrap();
    cors_headers(response.headers_mut(), &headers);
    response
}

fn audio_content_type(filename: &str) -> &'static str {
    let lower = filename.to_ascii_lowercase();
    if lower.ends_with(".wav") {
        "audio/wav"
    } else if lower.ends_with(".webm") {
        "audio/webm"
    } else if lower.ends_with(".mp3") {
        "audio/mpeg"
    } else if lower.ends_with(".ogg") {
        "audio/ogg"
    } else if lower.ends_with(".flac") {
        "audio/flac"
    } else {
        "audio/mp4"
    }
}

// Serve local files through bounded read buffers instead of loading whole
// files (or whole ranges) into memory; a 100MB+ download would otherwise
// spike RSS by file size and can get the process killed on low-RAM phones.
const LOCAL_STREAM_BUFFER_BYTES: usize = 512 * 1024;

#[derive(Debug, PartialEq)]
enum ByteRange {
    All,
    Partial(u64, u64),
    Unsatisfiable,
}

fn parse_byte_range(header: &str, total_len: u64) -> ByteRange {
    let Some(spec) = header.strip_prefix("bytes=") else {
        return ByteRange::All;
    };
    if spec.contains(',') {
        // Multiple ranges are not supported; a full 200 response is a valid reply.
        return ByteRange::All;
    }
    let (start_str, end_str) = match spec.split_once('-') {
        Some(parts) => parts,
        None => return ByteRange::All,
    };

    if start_str.is_empty() {
        // Suffix form: last N bytes.
        let Ok(suffix) = end_str.parse::<u64>() else {
            return ByteRange::All;
        };
        if suffix == 0 || total_len == 0 {
            return ByteRange::Unsatisfiable;
        }
        return ByteRange::Partial(total_len.saturating_sub(suffix), total_len - 1);
    }

    let Ok(start) = start_str.parse::<u64>() else {
        return ByteRange::All;
    };
    if start >= total_len {
        return ByteRange::Unsatisfiable;
    }
    let end = match end_str.parse::<u64>() {
        Ok(end) => end.min(total_len - 1),
        Err(_) => total_len - 1,
    };
    if start > end {
        return ByteRange::Unsatisfiable;
    }
    ByteRange::Partial(start, end)
}

async fn serve_dir_file(
    base_dir: &std::path::Path,
    filename: &str,
    headers: &HeaderMap,
) -> Response<Body> {
    let safe_name = std::path::Path::new(filename)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("");
    if safe_name.is_empty() {
        return error_response(
            StatusCode::BAD_REQUEST,
            "Invalid filename".to_string(),
            headers,
        );
    }

    let file_path = base_dir.join(safe_name);
    let file = match tokio::fs::File::open(&file_path).await {
        Ok(f) => f,
        Err(_) => {
            return error_response(StatusCode::NOT_FOUND, "File not found".to_string(), headers)
        }
    };

    serve_opened_file(file, safe_name, headers).await
}

fn is_allowed_media_path(path: &std::path::Path) -> bool {
    let allowed_extensions = [
        "mp3", "flac", "m4a", "aac", "ogg", "oga", "opus", "wav", "webm",
    ];
    let extension = path
        .extension()
        .and_then(|value| value.to_str())
        .map(|value| value.to_ascii_lowercase());
    let extension_ok = extension
        .as_deref()
        .is_some_and(|value| allowed_extensions.contains(&value));
    let under_storage = path.starts_with("/storage");
    extension_ok && under_storage
}

async fn serve_media_file(
    State(ctx): State<ServerContext>,
    Path(encoded_path): Path<String>,
    Query(query): Query<AuthQuery>,
    headers: HeaderMap,
) -> Response<Body> {
    if let Some(response) = require_token(&ctx, &query, &headers) {
        return response;
    }
    let decoded = match decode_local_path(&encoded_path) {
        Ok(value) => value,
        Err(message) => {
            return error_response(StatusCode::BAD_REQUEST, message, &headers);
        }
    };
    let canonical = match tokio::fs::canonicalize(&decoded).await {
        Ok(path) => path,
        Err(_) => {
            return error_response(
                StatusCode::NOT_FOUND,
                "File not found".to_string(),
                &headers,
            );
        }
    };
    if !is_allowed_media_path(&canonical) {
        return error_response(
            StatusCode::FORBIDDEN,
            "Only audio files on shared storage are served".to_string(),
            &headers,
        );
    }
    let display_name = canonical
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or("track");
    match tokio::fs::File::open(&canonical).await {
        Ok(file) => serve_opened_file(file, display_name, &headers).await,
        Err(_) => error_response(
            StatusCode::NOT_FOUND,
            "File not found".to_string(),
            &headers,
        ),
    }
}

async fn serve_opened_file(
    mut file: tokio::fs::File,
    display_name: &str,
    headers: &HeaderMap,
) -> Response<Body> {
    use tokio::io::{AsyncReadExt, AsyncSeekExt};
    use tokio_util::io::ReaderStream;

    let meta = match file.metadata().await {
        Ok(m) => m,
        Err(_) => {
            return error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Metadata error".to_string(),
                headers,
            )
        }
    };
    if !meta.is_file() {
        return error_response(StatusCode::NOT_FOUND, "File not found".to_string(), headers);
    }
    let total_len = meta.len();
    if total_len == 0 {
        return error_response(StatusCode::NOT_FOUND, "Empty file".to_string(), headers);
    }

    let content_type = audio_content_type(display_name);

    let (status, start, end) = match headers
        .get(header::RANGE)
        .and_then(|h| h.to_str().ok())
        .map(|h| parse_byte_range(h, total_len))
    {
        Some(ByteRange::Unsatisfiable) => {
            let mut resp = Response::builder()
                .status(StatusCode::RANGE_NOT_SATISFIABLE)
                .header(header::CONTENT_RANGE, format!("bytes */{total_len}"))
                .body(Body::empty())
                .unwrap();
            cors_headers(resp.headers_mut(), headers);
            return resp;
        }
        Some(ByteRange::Partial(start, end)) => (StatusCode::PARTIAL_CONTENT, start, end),
        _ => (StatusCode::OK, 0, total_len - 1),
    };

    if start > 0 && file.seek(std::io::SeekFrom::Start(start)).await.is_err() {
        return error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Seek error".to_string(),
            headers,
        );
    }

    let length = end - start + 1;
    let stream = ReaderStream::with_capacity(file.take(length), LOCAL_STREAM_BUFFER_BYTES);

    let mut builder = Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, content_type)
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::CONTENT_LENGTH, length.to_string());
    if status == StatusCode::PARTIAL_CONTENT {
        builder = builder.header(
            header::CONTENT_RANGE,
            format!("bytes {start}-{end}/{total_len}"),
        );
    }
    let mut resp = builder.body(Body::from_stream(stream)).unwrap();
    cors_headers(resp.headers_mut(), headers);
    resp
}

async fn serve_local_file(
    State(ctx): State<ServerContext>,
    Path(filename): Path<String>,
    Query(query): Query<AuthQuery>,
    headers: HeaderMap,
) -> Response<Body> {
    if let Some(response) = require_token(&ctx, &query, &headers) {
        return response;
    }
    serve_dir_file(&ctx.downloads_dir, &filename, &headers).await
}

async fn serve_karaoke_file(
    State(ctx): State<ServerContext>,
    Path(filename): Path<String>,
    Query(query): Query<AuthQuery>,
    headers: HeaderMap,
) -> Response<Body> {
    if let Some(response) = require_token(&ctx, &query, &headers) {
        return response;
    }
    serve_dir_file(&ctx.karaoke_dir, &filename, &headers).await
}

async fn start_server(ctx: ServerContext, ready: oneshot::Sender<Result<u16, String>>) {
    let cancellation_token = CancellationToken::new();

    let router = axum::Router::new()
        .route(
            "/stream/{encoded_url}",
            get(proxy_stream).options(options_handler),
        )
        .route(
            "/local/{filename}",
            get(serve_local_file).options(options_handler),
        )
        .route(
            "/karaoke/{filename}",
            get(serve_karaoke_file).options(options_handler),
        )
        .route(
            "/media/{encoded_path}",
            get(serve_media_file).options(options_handler),
        )
        .with_state(ctx);

    let tcp_listener =
        match crate::net::bind_first_available_port("127.0.0.1", PORT_START, PORT_END).await {
            Ok(listener) => listener,
            Err(message) => {
                log::error!("Failed to bind stream server: {message}");
                let _ = ready.send(Err(message));
                return;
            }
        };

    let bound_port = tcp_listener.local_addr().unwrap().port();
    log::info!("Stream proxy listening on http://127.0.0.1:{bound_port}");
    let _ = ready.send(Ok(bound_port));

    let _ = axum::serve(tcp_listener, router)
        .with_graceful_shutdown(async move {
            cancellation_token.cancelled().await;
        })
        .await;

    log::info!("Stream server stopped");
}

pub fn init_stream_server(app_handle: AppHandle) {
    let client = Arc::new(
        crate::net::http_client_builder()
            .user_agent(USER_AGENT)
            .read_timeout(Duration::from_secs(300))
            .connect_timeout(Duration::from_secs(30))
            .build()
            .expect("Failed to create HTTP client for stream server"),
    );

    let data_dir = app_handle
        .path()
        .app_data_dir()
        .unwrap_or_else(|_| std::path::PathBuf::from("/tmp"));
    let downloads_dir = data_dir.join("downloads");
    let karaoke_dir = data_dir.join("karaoke_cache");
    let _ = std::fs::create_dir_all(&downloads_dir);
    let _ = std::fs::create_dir_all(&karaoke_dir);

    let token = generate_stream_token();
    let (ready_tx, ready_rx) = oneshot::channel();
    tauri::async_runtime::spawn(start_server(
        ServerContext {
            client,
            downloads_dir,
            karaoke_dir,
            token: Arc::new(token.clone()),
        },
        ready_tx,
    ));

    let handle = app_handle.clone();
    tauri::async_runtime::spawn(async move {
        match ready_rx.await {
            Ok(Ok(port)) => {
                log::info!("Stream server ready on port {port}");
                handle.manage(StreamServerState { port, token });
            }
            Ok(Err(message)) => {
                log::error!("Stream server failed to start: {message}");
            }
            Err(_) => {
                log::error!("Stream server task exited before reporting ready");
            }
        }
    });
}

#[tauri::command]
#[specta::specta]
pub fn stream_server_port(state: tauri::State<'_, StreamServerState>) -> u16 {
    state.port
}

#[tauri::command]
#[specta::specta]
pub fn stream_server_token(state: tauri::State<'_, StreamServerState>) -> String {
    state.token.clone()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn maps_ios_client_urls_to_the_ios_user_agent() {
        assert_eq!(
            user_agent_for_url("https://rr1---sn.googlevideo.com/videoplayback?c=IOS&itag=140"),
            IOS_USER_AGENT
        );
    }

    #[test]
    fn maps_tvhtml5_client_urls_to_the_playstation_user_agent() {
        assert_eq!(
            user_agent_for_url(
                "https://rr1---sn.googlevideo.com/videoplayback?c=TVHTML5_SIMPLY_EMBEDDED_PLAYER"
            ),
            PLAYSTATION_USER_AGENT
        );
        assert_eq!(
            user_agent_for_url("https://rr1---sn.googlevideo.com/videoplayback?c=TVHTML5&itag=140"),
            PLAYSTATION_USER_AGENT
        );
    }

    #[test]
    fn maps_visionos_client_urls_to_the_visionos_user_agent() {
        assert_eq!(
            user_agent_for_url(
                "https://rr1---sn.googlevideo.com/videoplayback?c=VISIONOS&itag=140"
            ),
            VISIONOS_USER_AGENT
        );
        assert!(VISIONOS_USER_AGENT.starts_with("com.google.visionos.youtube/1.04("));
    }

    #[test]
    fn keeps_the_chrome_user_agent_for_everything_else() {
        assert_eq!(
            user_agent_for_url("https://rr1---sn.googlevideo.com/videoplayback?c=WEB&itag=140"),
            USER_AGENT
        );
        assert_eq!(
            user_agent_for_url("https://example.com/audio.mp3?c=IOS"),
            USER_AGENT
        );
    }

    #[test]
    fn blocks_ssrf_targets_before_proxying() {
        let url = |value: &str| reqwest::Url::parse(value).unwrap();
        let _guard = crate::offline::OFFLINE_TEST_LOCK.lock().unwrap();
        crate::offline::set_strict_offline_enabled(false);

        assert!(validate_stream_target(&url("https://example.com/audio.flac")).is_ok());
        for target in [
            "file:///etc/passwd",
            "ftp://example.com/audio.flac",
            "http://example.com/audio.flac",
            "http://127.0.0.1:9100/stream/x",
            "https://127.0.0.1/audio",
            "https://192.168.1.1/audio",
            "https://[::1]/audio",
            "https://[::ffff:127.0.0.1]/audio",
            "https://[64:ff9b::192.168.1.1]/audio",
        ] {
            assert!(
                validate_stream_target(&url(target)).is_err(),
                "{target} must be rejected by the stream proxy"
            );
        }

        crate::offline::set_strict_offline_enabled(true);
        let error = validate_stream_target(&url("https://example.com/audio.flac")).unwrap_err();
        assert!(error.contains("strict offline mode"), "{error}");
        crate::offline::set_strict_offline_enabled(false);
    }

    #[test]
    fn restricts_cors_to_tauri_and_loopback_origins() {
        assert!(is_allowed_origin("tauri://localhost"));
        assert!(is_allowed_origin("http://tauri.localhost"));
        assert!(is_allowed_origin("http://127.0.0.1:9100"));
        assert!(is_allowed_origin("http://localhost:1420"));
        assert!(!is_allowed_origin("https://127.0.0.1:9100"));
        assert!(!is_allowed_origin("https://evil.example"));
        assert!(!is_allowed_origin("http://127.0.0.1.evil.example"));
    }

    #[test]
    fn generates_distinct_128_bit_tokens() {
        let first = generate_stream_token();
        let second = generate_stream_token();
        assert_eq!(first.len(), 32);
        assert_eq!(second.len(), 32);
        assert_ne!(first, second);
        assert!(first.chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn requires_exact_token_match() {
        assert!(token_matches("secret", Some("secret")));
        assert!(!token_matches("secret", None));
        assert!(!token_matches("secret", Some("")));
        assert!(!token_matches("secret", Some("secre")));
        assert!(!token_matches("secret", Some("secreu")));
        assert!(!token_matches("", Some("")));
    }

    #[tokio::test]
    async fn rejects_requests_without_valid_token_on_every_data_route() {
        let temp = tempdir().unwrap();
        let ctx = ServerContext {
            client: Arc::new(reqwest::Client::new()),
            downloads_dir: temp.path().to_path_buf(),
            karaoke_dir: temp.path().join("karaoke_cache"),
            token: Arc::new("test-token".to_string()),
        };
        let headers = HeaderMap::new();
        let bad_queries = [None, Some("wrong".to_string())];
        for token in bad_queries {
            let local = serve_local_file(
                State(ctx.clone()),
                Path("track.mp3".to_string()),
                Query(AuthQuery { token: token.clone() }),
                headers.clone(),
            )
            .await;
            assert_eq!(local.status(), StatusCode::FORBIDDEN);

            let media = serve_media_file(
                State(ctx.clone()),
                Path("L3N0b3JhZ2UvdHJhY2subXAz".to_string()),
                Query(AuthQuery { token: token.clone() }),
                headers.clone(),
            )
            .await;
            assert_eq!(media.status(), StatusCode::FORBIDDEN);

            let proxy = proxy_stream(
                State(ctx.clone()),
                Path("aHR0cHM6Ly9leGFtcGxlLmNvbS9hdWRpby5tcDM".to_string()),
                Query(AuthQuery { token }),
                headers.clone(),
            )
            .await;
            assert_eq!(proxy.status(), StatusCode::FORBIDDEN);
        }

        let local = serve_local_file(
            State(ctx.clone()),
            Path("track.mp3".to_string()),
            Query(AuthQuery {
                token: Some("test-token".to_string()),
            }),
            headers,
        )
        .await;
        assert_eq!(local.status(), StatusCode::NOT_FOUND);
    }

    #[test]
    fn parses_full_range_requests() {
        assert_eq!(parse_byte_range("bytes=0-0", 100), ByteRange::Partial(0, 0));
        assert_eq!(parse_byte_range("bytes=0-", 100), ByteRange::Partial(0, 99));
        // "bytes=-" is malformed (neither first-byte-pos nor suffix-length);
        // a full 200 response is a valid reply to a malformed range.
        assert_eq!(parse_byte_range("bytes=-", 100), ByteRange::All);
        // End past EOF is clamped to the last byte.
        assert_eq!(
            parse_byte_range("bytes=50-500", 100),
            ByteRange::Partial(50, 99)
        );
        assert_eq!(
            parse_byte_range("bytes=10-20", 100),
            ByteRange::Partial(10, 20)
        );
    }

    #[test]
    fn parses_suffix_range_requests() {
        assert_eq!(
            parse_byte_range("bytes=-500", 1000),
            ByteRange::Partial(500, 999)
        );
        // Suffix longer than the file covers the whole file.
        assert_eq!(
            parse_byte_range("bytes=-5000", 1000),
            ByteRange::Partial(0, 999)
        );
        assert_eq!(parse_byte_range("bytes=-0", 1000), ByteRange::Unsatisfiable);
    }

    #[test]
    fn rejects_unsatisfiable_ranges() {
        assert_eq!(
            parse_byte_range("bytes=100-", 100),
            ByteRange::Unsatisfiable
        );
        assert_eq!(
            parse_byte_range("bytes=100-200", 100),
            ByteRange::Unsatisfiable
        );
        assert_eq!(
            parse_byte_range("bytes=50-10", 100),
            ByteRange::Unsatisfiable
        );
    }

    #[test]
    fn ignores_unsupported_or_malformed_ranges() {
        assert_eq!(parse_byte_range("bytes=0-1,3-4", 100), ByteRange::All);
        assert_eq!(parse_byte_range("items=0-5", 100), ByteRange::All);
        assert_eq!(parse_byte_range("bytes=abc", 100), ByteRange::All);
        assert_eq!(parse_byte_range("bytes=abc-def", 100), ByteRange::All);
    }

    mod serve_dir_file {
        use super::*;
        use tempfile::tempdir;

        async fn body_bytes(resp: Response<Body>) -> Vec<u8> {
            axum::body::to_bytes(resp.into_body(), usize::MAX)
                .await
                .unwrap()
                .to_vec()
        }

        #[tokio::test]
        async fn serves_partial_ranges_without_loading_whole_file() {
            let temp = tempdir().unwrap();
            let path = temp.path().join("test.mp3");
            let contents: Vec<u8> = (0..1_048_576u32).map(|i| (i % 251) as u8).collect();
            std::fs::write(&path, &contents).unwrap();

            let mut headers = HeaderMap::new();
            headers.insert(header::RANGE, "bytes=0-".parse().unwrap());
            let resp = serve_dir_file(temp.path(), "test.mp3", &headers).await;

            assert_eq!(resp.status(), StatusCode::PARTIAL_CONTENT);
            assert_eq!(
                resp.headers()
                    .get(header::CONTENT_RANGE)
                    .and_then(|v| v.to_str().ok()),
                Some("bytes 0-1048575/1048576")
            );
            assert_eq!(
                resp.headers()
                    .get(header::CONTENT_LENGTH)
                    .and_then(|v| v.to_str().ok()),
                Some("1048576")
            );
            assert_eq!(body_bytes(resp).await, contents);
        }

        #[tokio::test]
        async fn serves_small_range_and_suffix_range() {
            let temp = tempdir().unwrap();
            let path = temp.path().join("test.mp3");
            let contents: Vec<u8> = (0..100_000u32).map(|i| (i % 251) as u8).collect();
            std::fs::write(&path, &contents).unwrap();

            let mut headers = HeaderMap::new();
            headers.insert(header::RANGE, "bytes=10-14".parse().unwrap());
            let resp = serve_dir_file(temp.path(), "test.mp3", &headers).await;
            assert_eq!(resp.status(), StatusCode::PARTIAL_CONTENT);
            assert_eq!(
                resp.headers()
                    .get(header::CONTENT_RANGE)
                    .and_then(|v| v.to_str().ok()),
                Some("bytes 10-14/100000")
            );
            assert_eq!(body_bytes(resp).await, contents[10..15]);

            let mut headers = HeaderMap::new();
            headers.insert(header::RANGE, "bytes=-5".parse().unwrap());
            let resp = serve_dir_file(temp.path(), "test.mp3", &headers).await;
            assert_eq!(resp.status(), StatusCode::PARTIAL_CONTENT);
            assert_eq!(
                resp.headers()
                    .get(header::CONTENT_RANGE)
                    .and_then(|v| v.to_str().ok()),
                Some("bytes 99995-99999/100000")
            );
            assert_eq!(body_bytes(resp).await, contents[99_995..]);
        }

        #[tokio::test]
        async fn serves_full_file_and_rejects_bad_ranges() {
            let temp = tempdir().unwrap();
            let path = temp.path().join("test.mp3");
            let contents = vec![7u8; 4096];
            std::fs::write(&path, &contents).unwrap();

            let headers = HeaderMap::new();
            let resp = serve_dir_file(temp.path(), "test.mp3", &headers).await;
            assert_eq!(resp.status(), StatusCode::OK);
            assert_eq!(
                resp.headers()
                    .get(header::CONTENT_LENGTH)
                    .and_then(|v| v.to_str().ok()),
                Some("4096")
            );
            assert_eq!(body_bytes(resp).await, contents);

            let mut headers = HeaderMap::new();
            headers.insert(header::RANGE, "bytes=5000-".parse().unwrap());
            let resp = serve_dir_file(temp.path(), "test.mp3", &headers).await;
            assert_eq!(resp.status(), StatusCode::RANGE_NOT_SATISFIABLE);
            assert_eq!(
                resp.headers()
                    .get(header::CONTENT_RANGE)
                    .and_then(|v| v.to_str().ok()),
                Some("bytes */4096")
            );
        }

        #[tokio::test]
        async fn rejects_directories_named_like_audio_files() {
            let temp = tempdir().unwrap();
            std::fs::create_dir(temp.path().join("folder.mp3")).unwrap();

            let resp = serve_dir_file(temp.path(), "folder.mp3", &HeaderMap::new()).await;
            assert_eq!(resp.status(), StatusCode::NOT_FOUND);
        }
    }
}

#[cfg(test)]
mod media_path_tests {
    use super::*;
    use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};

    #[test]
    fn decodes_absolute_media_paths() {
        let encoded = URL_SAFE_NO_PAD.encode("/storage/emulated/0/Music/a.flac");
        assert_eq!(
            decode_local_path(&encoded).unwrap(),
            "/storage/emulated/0/Music/a.flac"
        );
    }

    #[test]
    fn rejects_relative_media_paths() {
        let encoded = URL_SAFE_NO_PAD.encode("Music/a.flac");
        assert!(decode_local_path(&encoded).is_err());
    }

    #[test]
    fn allows_audio_under_shared_storage_only() {
        assert!(is_allowed_media_path(std::path::Path::new(
            "/storage/emulated/0/Music/a.flac"
        )));
        assert!(is_allowed_media_path(std::path::Path::new(
            "/storage/1234-5678/Music/a.MP3"
        )));
        assert!(!is_allowed_media_path(std::path::Path::new(
            "/data/user/0/com.sonarium.app/a.flac"
        )));
        assert!(!is_allowed_media_path(std::path::Path::new(
            "/storage/emulated/0/Music/cover.jpg"
        )));
    }
}

#[cfg(test)]
mod karaoke_tests {
    use super::*;

    #[tokio::test]
    async fn serves_karaoke_wav_with_range_headers() {
        let dir = tempfile::tempdir().unwrap();
        let file_path = dir.path().join("track_inst.wav");
        let payload = b"RIFF0123456789WAVEfmt ";
        std::fs::write(&file_path, payload).unwrap();

        let mut headers = HeaderMap::new();
        headers.insert(header::RANGE, "bytes=4-11".parse().unwrap());
        let resp = serve_dir_file(dir.path(), "track_inst.wav", &headers).await;
        assert_eq!(resp.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(resp.headers().get(header::CONTENT_TYPE).unwrap(), "audio/wav");
        assert_eq!(resp.headers().get(header::CONTENT_RANGE).unwrap(), "bytes 4-11/22");
        let body = axum::body::to_bytes(resp.into_body(), usize::MAX).await.unwrap();
        assert_eq!(&body[..], b"01234567");
    }
}
