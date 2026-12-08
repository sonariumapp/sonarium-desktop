use std::sync::Arc;

use axum::body::Body;
use axum::extract::{Path, State};
use axum::http::{header, HeaderMap, Response, StatusCode};
use axum::routing::get;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use reqwest::Client;
use std::time::Duration;
use tauri::{AppHandle, Manager};
use tokio::sync::oneshot;
use tokio_util::sync::CancellationToken;

const PORT_START: u16 = 9100;
const PORT_END: u16 = 9109;

const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/138.0.0.0 Safari/537.36";
const IOS_USER_AGENT: &str =
    "com.google.ios.youtube/20.03.02 (iPhone16,2; U; CPU iOS 18_2_1 like Mac OS X;)";
const SAFARI_USER_AGENT: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.0 Safari/605.1.15";

pub(crate) fn user_agent_for_url(url: &str) -> &'static str {
    if url.contains("googlevideo.com") {
        if url.contains("c=IOS") {
            return IOS_USER_AGENT;
        }
        if url.contains("c=VISIONOS") || url.contains("c=TVHTML5") {
            return SAFARI_USER_AGENT;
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

/// The stream proxy is reachable by any local app. Never let it become an
/// SSRF bridge into loopback or private-network services.
fn is_private_target(host: &str) -> bool {
    if host.eq_ignore_ascii_case("localhost") {
        return true;
    }
    match host.parse::<std::net::IpAddr>() {
        Ok(std::net::IpAddr::V4(ip)) => {
            ip.is_loopback() || ip.is_private() || ip.is_link_local() || ip.is_unspecified()
        }
        Ok(std::net::IpAddr::V6(ip)) => {
            ip.is_loopback()
                || ip.is_unspecified()
                || ip.is_unique_local()
                || ip.is_unicast_link_local()
        }
        Err(_) => false,
    }
}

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
}

async fn proxy_stream(
    State(ctx): State<ServerContext>,
    Path(encoded_url): Path<String>,
    headers: HeaderMap,
) -> Response<Body> {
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
        Err(err) => {
            log::error!("[StreamServer] Invalid target URL: {err}");
            return error_response(
                StatusCode::BAD_REQUEST,
                format!("Invalid URL: {err}"),
                &headers,
            );
        }
    };

    if target_url.scheme() == "http"
        && !crate::net::is_allowed_cleartext_host(target_url.host_str())
    {
        let host = target_url.host_str().unwrap_or("<unknown>");
        log::warn!("[StreamServer] Blocked cleartext HTTP outside loopback: {host}");
        return error_response(
            StatusCode::FORBIDDEN,
            format!("Blocked cleartext HTTP outside loopback: {host}"),
            &headers,
        );
    }

    if target_url
        .host_str()
        .is_some_and(is_private_target)
    {
        log::warn!("[StreamServer] Blocked private network target");
        return error_response(
            StatusCode::FORBIDDEN,
            "Blocked private network target".to_string(),
            &headers,
        );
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
            log::error!("[StreamServer] Request failed: {err:?}");
            return error_response(
                StatusCode::BAD_GATEWAY,
                format!("Failed to fetch: {err}"),
                &headers,
            );
        }
    };

    let upstream_status = upstream_response.status();
    if !upstream_status.is_success() && upstream_status != StatusCode::PARTIAL_CONTENT {
        log::error!("[StreamServer] Streaming service returned: {upstream_status}");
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
    Path(encoded_path): Path<String>,
    headers: HeaderMap,
) -> Response<Body> {
    let decoded = match decode_local_path(&encoded_path) {
        Ok(value) => value,
        Err(message) => {
            return error_response(StatusCode::BAD_REQUEST, message, &headers);
        }
    };
    let canonical = match tokio::fs::canonicalize(&decoded).await {
        Ok(path) => path,
        Err(_) => {
            return error_response(StatusCode::NOT_FOUND, "File not found".to_string(), &headers);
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
        Err(_) => error_response(StatusCode::NOT_FOUND, "File not found".to_string(), &headers),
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
    headers: HeaderMap,
) -> Response<Body> {
    serve_dir_file(&ctx.downloads_dir, &filename, &headers).await
}

async fn serve_karaoke_file(
    State(ctx): State<ServerContext>,
    Path(filename): Path<String>,
    headers: HeaderMap,
) -> Response<Body> {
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
            "/media/{encoded_path}",
            get(serve_media_file).options(options_handler),
        )
        .route(
            "/karaoke/{filename}",
            get(serve_karaoke_file).options(options_handler),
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

    let (ready_tx, ready_rx) = oneshot::channel();
    tauri::async_runtime::spawn(start_server(
        ServerContext {
            client,
            downloads_dir,
            karaoke_dir,
        },
        ready_tx,
    ));

    let handle = app_handle.clone();
    tauri::async_runtime::spawn(async move {
        match ready_rx.await {
            Ok(Ok(port)) => {
                log::info!("Stream server ready on port {port}");
                handle.manage(StreamServerState { port });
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_matching_user_agent_for_youtube_client_urls() {
        assert_eq!(
            user_agent_for_url("https://rr1---sn.googlevideo.com/videoplayback?c=IOS&itag=140"),
            IOS_USER_AGENT
        );
        assert_eq!(
            user_agent_for_url(
                "https://rr1---sn.googlevideo.com/videoplayback?c=VISIONOS&itag=140"
            ),
            SAFARI_USER_AGENT
        );
        assert_eq!(
            user_agent_for_url(
                "https://rr1---sn.googlevideo.com/videoplayback?c=TVHTML5_SIMPLY_EMBEDDED_PLAYER"
            ),
            SAFARI_USER_AGENT
        );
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
    }
}

#[cfg(test)]
mod media_path_tests {
    use super::*;
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;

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
