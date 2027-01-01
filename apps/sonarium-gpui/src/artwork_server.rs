//! Local loopback cover-art server for Discord Rich Presence.
//!
//! Discord accepts external image URLs in presence assets. Local files are not
//! reachable by the Discord client, so serve the current track artwork from a
//! loopback-only HTTP listener for the lifetime of the process.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

const MAX_ARTWORK_BYTES: usize = 8 * 1024 * 1024;

struct ArtworkPayload {
    bytes: Vec<u8>,
    content_type: &'static str,
    version: u64,
}

pub(crate) struct ArtworkServer {
    base_url: String,
    current: Arc<Mutex<Option<ArtworkPayload>>>,
}

impl ArtworkServer {
    pub fn start() -> Self {
        let current = Arc::new(Mutex::new(None));
        let listener = match TcpListener::bind(("127.0.0.1", 0)) {
            Ok(listener) => listener,
            Err(err) => {
                log::debug!("artwork server bind failed: {err}");
                return Self {
                    base_url: String::new(),
                    current,
                };
            }
        };
        let addr = match listener.local_addr() {
            Ok(addr) => addr,
            Err(err) => {
                log::debug!("artwork server addr failed: {err}");
                return Self {
                    base_url: String::new(),
                    current,
                };
            }
        };
        let shared = current.clone();
        let spawn = thread::Builder::new()
            .name("sonarium-artwork".to_string())
            .spawn(move || {
                for stream in listener.incoming() {
                    let Ok(stream) = stream else {
                        continue;
                    };
                    let current = shared.clone();
                    thread::spawn(move || handle_connection(stream, &current));
                }
            });
        if let Err(err) = spawn {
            log::debug!("artwork server thread failed: {err}");
            return Self {
                base_url: String::new(),
                current,
            };
        }
        Self {
            base_url: format!("http://127.0.0.1:{}", addr.port()),
            current,
        }
    }

    /// Publish the track artwork at `path` and return a versioned loopback URL.
    pub fn url_for(&self, path: Option<&Path>) -> Option<String> {
        if self.base_url.is_empty() {
            return None;
        }
        let path = path?;
        let bytes = std::fs::read(path).ok()?;
        if bytes.is_empty() || bytes.len() > MAX_ARTWORK_BYTES {
            return None;
        }
        let content_type = detect_content_type(&bytes, path);
        let mut guard = self.current.lock().ok()?;
        let version = guard
            .as_ref()
            .map(|payload| payload.version.saturating_add(1))
            .unwrap_or(1);
        *guard = Some(ArtworkPayload {
            bytes,
            content_type,
            version,
        });
        Some(format!("{}/art?v={version}", self.base_url))
    }
}

fn detect_content_type(bytes: &[u8], path: &Path) -> &'static str {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        return "image/png";
    }
    if bytes.starts_with(&[0xFF, 0xD8]) {
        return "image/jpeg";
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return "image/webp";
    }
    if bytes.starts_with(b"GIF8") {
        return "image/gif";
    }
    match path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.to_ascii_lowercase())
        .as_deref()
    {
        Some("png") => "image/png",
        Some("webp") => "image/webp",
        Some("gif") => "image/gif",
        _ => "image/jpeg",
    }
}

fn handle_connection(mut stream: TcpStream, current: &Arc<Mutex<Option<ArtworkPayload>>>) {
    let _ = stream.set_read_timeout(Some(Duration::from_millis(750)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(750)));
    let mut request = [0u8; 2048];
    let read = stream.read(&mut request).unwrap_or(0);
    let request = String::from_utf8_lossy(&request[..read]);
    let target = request
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .unwrap_or("");
    if !target.starts_with("/art") {
        let _ = stream.write_all(
            b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        );
        return;
    }
    let payload = current.lock().ok().and_then(|guard| {
        guard.as_ref().map(|payload| {
            (
                payload.bytes.clone(),
                payload.content_type,
                payload.version,
            )
        })
    });
    let Some((bytes, content_type, version)) = payload else {
        let _ = stream.write_all(
            b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        );
        return;
    };
    let headers = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-store, max-age=0\r\nETag: \"{version}\"\r\nConnection: close\r\n\r\n",
        bytes.len()
    );
    let _ = stream.write_all(headers.as_bytes());
    let _ = stream.write_all(&bytes);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    use std::net::TcpStream;

    #[test]
    fn serves_published_artwork_over_loopback() {
        let dir = std::env::temp_dir().join(format!(
            "sonarium-artwork-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("cover.png");
        let png = [0x89u8, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 1, 2, 3];
        std::fs::write(&path, png).unwrap();

        let server = ArtworkServer::start();
        let url = server.url_for(Some(&path)).expect("artwork url");
        assert!(url.starts_with("http://127.0.0.1:"));
        let addr = url
            .strip_prefix("http://")
            .unwrap()
            .split('/')
            .next()
            .unwrap()
            .to_string();
        let mut stream = TcpStream::connect(addr).unwrap();
        stream
            .write_all(b"GET /art HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n")
            .unwrap();
        let mut response = Vec::new();
        stream.read_to_end(&mut response).unwrap();
        let text = String::from_utf8_lossy(&response);
        assert!(text.starts_with("HTTP/1.1 200 OK"));
        assert!(text.contains("Content-Type: image/png"));
        assert!(response.windows(png.len()).any(|window| window == png));

        assert!(server.url_for(None).is_none());
        let _ = std::fs::remove_dir_all(dir);
    }
}
