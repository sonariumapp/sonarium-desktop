use log::{debug, error, warn};
use percent_encoding::percent_decode_str;
use reqwest::{header::HeaderMap, header::HeaderName, header::HeaderValue, Client, Method};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::str::FromStr;
use std::sync::OnceLock;
use std::time::Duration;
use tauri::command;

const REDACTED_HEADERS: &[&str] = &[
    "authorization",
    "proxy-authorization",
    "cookie",
    "set-cookie",
    "x-api-key",
    "x-auth-token",
];

const REDACTED_QUERY_PARAMS: &[&str] = &[
    "api_key",
    "api-key",
    "apikey",
    "api_sig",
    "api-sig",
    "apisig",
    "token",
    "access_token",
    "refresh_token",
    "auth_token",
    "id_token",
    "secret",
    "client_secret",
    "password",
    "passwd",
    "sig",
    "signature",
    "lsig",
    "pot",
    "key",
    "session",
    "sessionid",
];

const MAX_RESPONSE_BYTES: usize = 16 * 1024 * 1024;

async fn read_body_limited(response: reqwest::Response) -> Result<String, String> {
    use futures::StreamExt;

    if let Some(length) = response.content_length() {
        if length > MAX_RESPONSE_BYTES as u64 {
            return Err(format!(
                "Response body too large (limit {MAX_RESPONSE_BYTES} bytes)"
            ));
        }
    }
    let mut stream = response.bytes_stream();
    let mut body = Vec::new();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|e| {
            format!("Failed to read response body: {}", e.without_url())
        })?;
        if body.len().saturating_add(chunk.len()) > MAX_RESPONSE_BYTES {
            return Err(format!(
                "Response body too large (limit {MAX_RESPONSE_BYTES} bytes)"
            ));
        }
        body.extend_from_slice(&chunk);
    }
    Ok(String::from_utf8_lossy(&body).into_owned())
}

fn is_sensitive_param(name: &str) -> bool {
    let decoded = percent_decode_str(name).decode_utf8_lossy();
    let lower = decoded.to_lowercase();
    REDACTED_QUERY_PARAMS.contains(&lower.as_str())
}

fn redact_userinfo(url: &str) -> String {
    let Some(scheme_end) = url.find("://") else {
        return url.to_string();
    };
    let rest = &url[scheme_end + 3..];
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    let Some(at) = authority.rfind('@') else {
        return url.to_string();
    };
    let mut out = String::with_capacity(url.len());
    out.push_str(&url[..scheme_end + 3]);
    out.push_str("[REDACTED]@");
    out.push_str(&authority[at + 1..]);
    out.push_str(&rest[authority_end..]);
    out
}

fn redact_url(url: &str) -> String {
    let url = redact_userinfo(url);
    let Some(query_start) = url.find('?') else {
        return url;
    };

    let (base, query_with_marker) = url.split_at(query_start);
    let query = &query_with_marker[1..];

    if query.is_empty() {
        return url;
    }

    let redacted_params: Vec<String> = query
        .split('&')
        .map(|param| {
            if let Some(eq_pos) = param.find('=') {
                let (name, _) = param.split_at(eq_pos);
                if is_sensitive_param(name) {
                    format!("{}=[REDACTED]", name)
                } else {
                    param.to_string()
                }
            } else {
                param.to_string()
            }
        })
        .collect();

    format!("{}?{}", base, redacted_params.join("&"))
}

fn format_body_for_log(body: Option<&str>) -> String {
    match body {
        Some(b) => format!("[BODY length={}]", b.len()),
        None => "[NO BODY]".to_string(),
    }
}

fn redact_headers(headers: &HashMap<String, String>) -> HashMap<String, String> {
    headers
        .iter()
        .map(|(key, value)| {
            let redacted_value = if REDACTED_HEADERS.contains(&key.to_lowercase().as_str()) {
                "[REDACTED]".to_string()
            } else {
                value.clone()
            };
            (key.clone(), redacted_value)
        })
        .collect()
}

#[derive(Debug, Deserialize, specta::Type)]
pub struct HttpRequest {
    url: String,
    method: Option<String>,
    headers: Option<HashMap<String, String>>,
    body: Option<String>,
}

#[derive(Debug, Serialize, specta::Type)]
pub struct HttpResponse {
    status: u16,
    headers: HashMap<String, String>,
    body: String,
}

static SHARED_HTTP_CLIENT: OnceLock<Result<Client, String>> = OnceLock::new();

fn shared_http_client() -> Result<&'static Client, String> {
    SHARED_HTTP_CLIENT
        .get_or_init(|| {
            crate::net::http_client_builder()
                .connect_timeout(Duration::from_secs(15))
                .timeout(Duration::from_secs(45))
                .pool_idle_timeout(Duration::from_secs(30))
                .build()
                .map_err(|e| format!("Failed to create HTTP client: {}", e))
        })
        .as_ref()
        .map_err(|e| e.clone())
}

#[command]
#[specta::specta]
pub async fn http_fetch(request: HttpRequest) -> Result<HttpResponse, String> {
    let parsed_url = reqwest::Url::parse(&request.url)
        .map_err(|e| format!("Invalid URL: {}", e))?;
    match parsed_url.scheme() {
        "http" | "https" => {}
        scheme => return Err(format!("Blocked URL scheme: {}", scheme)),
    }

    crate::offline::check_url(&parsed_url)?;
    crate::net::validate_http_url(&parsed_url, true)?;

    if crate::adblock::is_blocked_host(&parsed_url) {
        let host = parsed_url.host_str().unwrap_or_default();
        return Err(format!("Blocked by built-in adblocker: {host}"));
    }

    let client = shared_http_client()?;

    let method = request
        .method
        .as_ref()
        .and_then(|m| Method::from_str(m).ok())
        .unwrap_or(Method::GET);

    let method_str = method.to_string();

    let mut req_builder = client.request(method, &request.url);

    if let Some(ref headers) = request.headers {
        let mut header_map = HeaderMap::new();
        for (key, value) in headers {
            if let (Ok(name), Ok(val)) = (HeaderName::from_str(key), HeaderValue::from_str(value)) {
                header_map.insert(name, val);
            }
        }
        req_builder = req_builder.headers(header_map);
    }

    if let Some(ref body) = request.body {
        req_builder = req_builder.body(body.clone());
    }

    let redacted_url = redact_url(&request.url);
    let redacted_hdrs = redact_headers(&request.headers.clone().unwrap_or_default());
    let body_log = format_body_for_log(request.body.as_deref());
    debug!(
        target: "http",
        "{} {} headers={:?} {}",
        method_str,
        redacted_url,
        redacted_hdrs,
        body_log
    );

    let response = req_builder.send().await.map_err(|e| {
        let message = e.without_url();
        error!(target: "http", "{} {} failed: {}", method_str, redacted_url, message);
        format!("HTTP request failed: {}", message)
    })?;

    let status = response.status().as_u16();

    let headers: HashMap<String, String> = response
        .headers()
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_str().unwrap_or("").to_string()))
        .collect();

    let body = read_body_limited(response).await.map_err(|message| {
        error!(target: "http", "{} {} failed to read body: {}", method_str, redacted_url, message);
        message
    })?;

    let response_hdrs = redact_headers(&headers);
    let response_body_log = format_body_for_log(Some(&body));
    match status {
        500..=599 => {
            error!(
                target: "http",
                "{} {} -> {} headers={:?} {}",
                method_str, redacted_url, status, response_hdrs, response_body_log
            );
        }
        400..=499 => {
            warn!(
                target: "http",
                "{} {} -> {} headers={:?} {}",
                method_str, redacted_url, status, response_hdrs, response_body_log
            );
        }
        _ => {
            debug!(
                target: "http",
                "{} {} -> {} headers={:?} {}",
                method_str, redacted_url, status, response_hdrs, response_body_log
            );
        }
    }

    Ok(HttpResponse {
        status,
        headers,
        body,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    mod redact_headers {
        use super::*;

        #[test]
        fn redacts_authorization_header() {
            let mut headers = HashMap::new();
            headers.insert(
                "authorization".to_string(),
                "Bearer secret-token".to_string(),
            );
            headers.insert("content-type".to_string(), "application/json".to_string());

            let redacted = redact_headers(&headers);

            assert_eq!(redacted.get("authorization").unwrap(), "[REDACTED]");
            assert_eq!(redacted.get("content-type").unwrap(), "application/json");
        }

        #[test]
        fn redacts_x_api_key_header() {
            let mut headers = HashMap::new();
            headers.insert("x-api-key".to_string(), "my-secret-api-key".to_string());

            let redacted = redact_headers(&headers);

            assert_eq!(redacted.get("x-api-key").unwrap(), "[REDACTED]");
        }

        #[test]
        fn is_case_insensitive() {
            let mut headers = HashMap::new();
            headers.insert("Authorization".to_string(), "Bearer secret".to_string());
            headers.insert("COOKIE".to_string(), "session=xyz".to_string());
            headers.insert("X-Api-Key".to_string(), "key123".to_string());

            let redacted = redact_headers(&headers);

            assert_eq!(redacted.get("Authorization").unwrap(), "[REDACTED]");
            assert_eq!(redacted.get("COOKIE").unwrap(), "[REDACTED]");
            assert_eq!(redacted.get("X-Api-Key").unwrap(), "[REDACTED]");
        }

        #[test]
        fn preserves_safe_headers() {
            let mut headers = HashMap::new();
            headers.insert("content-type".to_string(), "application/json".to_string());
            headers.insert("user-agent".to_string(), "Sonarium/1.0".to_string());
            headers.insert("accept".to_string(), "*/*".to_string());

            let redacted = redact_headers(&headers);

            assert_eq!(redacted.get("content-type").unwrap(), "application/json");
            assert_eq!(redacted.get("user-agent").unwrap(), "Sonarium/1.0");
            assert_eq!(redacted.get("accept").unwrap(), "*/*");
        }
    }

    mod redact_url {
        use super::*;

        #[test]
        fn redacts_api_key_param() {
            let url = "https://ws.audioscrobbler.com/2.0/?method=artist.search&artist=cher&api_key=abc123&format=json";
            let redacted = redact_url(url);
            assert_eq!(
                redacted,
                "https://ws.audioscrobbler.com/2.0/?method=artist.search&artist=cher&api_key=[REDACTED]&format=json"
            );
        }

        #[test]
        fn redacts_multiple_sensitive_params() {
            let url = "https://api.example.com?api_key=key123&secret=shhh&query=music&token=tok456";
            let redacted = redact_url(url);
            assert_eq!(
                redacted,
                "https://api.example.com?api_key=[REDACTED]&secret=[REDACTED]&query=music&token=[REDACTED]"
            );
        }

        #[test]
        fn is_case_insensitive() {
            let url = "https://api.example.com?API_KEY=key123&Token=tok&SECRET=shh";
            let redacted = redact_url(url);
            assert_eq!(
                redacted,
                "https://api.example.com?API_KEY=[REDACTED]&Token=[REDACTED]&SECRET=[REDACTED]"
            );
        }

        #[test]
        fn preserves_safe_params() {
            let url = "https://api.example.com/search?query=hello&limit=10&offset=0";
            let redacted = redact_url(url);
            assert_eq!(
                redacted,
                "https://api.example.com/search?query=hello&limit=10&offset=0"
            );
        }

        #[test]
        fn handles_url_without_query_params() {
            let url = "https://api.example.com/users/123";
            let redacted = redact_url(url);
            assert_eq!(redacted, "https://api.example.com/users/123");
        }

        #[test]
        fn handles_malformed_url_gracefully() {
            let url = "not a valid url";
            let redacted = redact_url(url);
            assert_eq!(redacted, "not a valid url");
        }

        #[test]
        fn redacts_url_encoded_param_names() {
            // api%5Fkey is URL-encoded api_key
            let url = "https://api.example.com?api%5Fkey=secret123&query=test";
            let redacted = redact_url(url);
            assert_eq!(
                redacted,
                "https://api.example.com?api%5Fkey=[REDACTED]&query=test"
            );
        }
    }

    mod format_body_for_log {
        use super::*;

        #[test]
        fn formats_body_with_length() {
            let body = "some request body content";
            let formatted = format_body_for_log(Some(body));
            assert_eq!(formatted, "[BODY length=25]");
        }

        #[test]
        fn formats_empty_body() {
            let formatted = format_body_for_log(Some(""));
            assert_eq!(formatted, "[BODY length=0]");
        }

        #[test]
        fn formats_none_as_no_body() {
            let formatted = format_body_for_log(None);
            assert_eq!(formatted, "[NO BODY]");
        }

        #[test]
        fn never_includes_body_content() {
            let body = r#"{"password": "super_secret", "api_key": "abc123"}"#;
            let formatted = format_body_for_log(Some(body));
            assert!(!formatted.contains("password"));
            assert!(!formatted.contains("super_secret"));
            assert!(!formatted.contains("api_key"));
            assert!(!formatted.contains("abc123"));
            assert_eq!(formatted, "[BODY length=49]");
        }
    }
}
