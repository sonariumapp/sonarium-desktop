use std::time::Duration;

use serde_json::{json, Value};

use crate::bridge::bridge::Bridge;
use crate::mpd::protocol::{
    BinaryResponse, MpdError, ACK_ERROR_ARG, ACK_ERROR_NO_EXIST, ACK_ERROR_SYSTEM,
};

use super::call;
use super::queue::file_uri;

#[derive(Default)]
pub struct AlbumArt {
    cached: Option<(String, Vec<u8>)>,
}

impl AlbumArt {
    pub async fn chunk(
        &mut self,
        bridge: &Bridge,
        uri: &str,
        offset: usize,
    ) -> Result<BinaryResponse, MpdError> {
        let image = self.image(bridge, uri).await?;
        if offset > image.len() {
            return Err(error(ACK_ERROR_ARG, "Offset too large"));
        }
        let end = (offset + 8192).min(image.len());
        Ok(BinaryResponse {
            size: image.len(),
            data: image[offset..end].to_vec(),
        })
    }

    async fn image(&mut self, bridge: &Bridge, uri: &str) -> Result<&[u8], MpdError> {
        let entry = match self.cached.take() {
            Some((cached_uri, image)) if cached_uri == uri => (cached_uri, image),
            _ => (uri.to_string(), fetch_image(bridge, uri).await?),
        };
        let (_, image) = self.cached.insert(entry);
        Ok(image)
    }
}

fn check_artwork_url(url: &str, strict_offline: bool) -> Result<reqwest::Url, MpdError> {
    let parsed = reqwest::Url::parse(url).map_err(|err| error(ACK_ERROR_ARG, &err.to_string()))?;
    crate::offline::check_url_with(&parsed, strict_offline)
        .map_err(|err| error(ACK_ERROR_SYSTEM, &err))?;
    crate::net::validate_http_url(&parsed, true).map_err(|err| error(ACK_ERROR_SYSTEM, &err))?;
    Ok(parsed)
}

const MAX_ARTWORK_BYTES: usize = 16 * 1024 * 1024;

async fn read_limited_body(response: reqwest::Response) -> Result<Vec<u8>, MpdError> {
    use futures::StreamExt;
    if let Some(length) = response.content_length() {
        if length > MAX_ARTWORK_BYTES as u64 {
            return Err(error(ACK_ERROR_SYSTEM, "Artwork is too large"));
        }
    }
    let mut stream = response.bytes_stream();
    let mut bytes = Vec::new();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|err| error(ACK_ERROR_SYSTEM, &err.without_url().to_string()))?;
        if bytes.len().saturating_add(chunk.len()) > MAX_ARTWORK_BYTES {
            return Err(error(ACK_ERROR_SYSTEM, "Artwork is too large"));
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

async fn fetch_image(bridge: &Bridge, uri: &str) -> Result<Vec<u8>, MpdError> {
    let queue = call(bridge, "albumart", "Queue.getQueue", json!({})).await?;
    let url =
        artwork_url(&queue, uri).ok_or_else(|| error(ACK_ERROR_NO_EXIST, "No file exists"))?;
    let artwork_url = check_artwork_url(url, crate::offline::is_strict_offline())?;
    let client = crate::net::http_client_builder()
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|err| error(ACK_ERROR_SYSTEM, &err.without_url().to_string()))?;
    let response = client
        .get(artwork_url)
        .send()
        .await
        .and_then(|response| response.error_for_status())
        .map_err(|err| error(ACK_ERROR_SYSTEM, &err.without_url().to_string()))?;
    read_limited_body(response).await
}

fn artwork_url<'a>(queue: &'a Value, uri: &str) -> Option<&'a str> {
    let item = queue["items"]
        .as_array()?
        .iter()
        .find(|item| file_uri(&item["track"]) == uri)?;
    let artworks = item["track"]["artwork"]["items"].as_array()?;
    let with_url = || artworks.iter().filter(|artwork| artwork["url"].is_string());
    let cover = with_url()
        .find(|artwork| matches!(artwork["purpose"].as_str(), None | Some("cover")))
        .or_else(|| with_url().next())?;
    cover["url"].as_str()
}

fn error(code: u32, message: &str) -> MpdError {
    MpdError {
        code,
        command: "albumart".to_string(),
        list_index: 0,
        message: message.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_remote_artwork_when_strict_offline() {
        let err = check_artwork_url("https://i.scdn.co/image/cover", true)
            .expect_err("remote artwork must be blocked");
        assert_eq!(err.code, ACK_ERROR_SYSTEM);
        assert!(err.message.contains("strict offline mode"));
        assert!(err.message.contains("i.scdn.co"));
    }

    #[test]
    fn allows_loopback_artwork_when_strict_offline() {
        assert!(check_artwork_url("http://127.0.0.1:9100/local/cover.jpg", true).is_ok());
        assert!(check_artwork_url("http://localhost:6600/cover", true).is_ok());
    }

    #[test]
    fn allows_remote_artwork_when_offline_mode_is_off() {
        assert!(check_artwork_url("https://i.scdn.co/image/cover", false).is_ok());
    }

    #[test]
    fn rejects_invalid_artwork_urls() {
        let err = check_artwork_url("not a url", true).expect_err("invalid URL must fail");
        assert_eq!(err.code, ACK_ERROR_ARG);
    }

    #[test]
    fn rejects_private_and_cleartext_remote_artwork() {
        for target in [
            "file:///etc/passwd",
            "http://example.com/cover.jpg",
            "https://192.168.1.1/cover.jpg",
            "https://[::ffff:127.0.0.1]/cover.jpg",
            "https://[64:ff9b::10.0.0.1]/cover.jpg",
        ] {
            assert!(
                check_artwork_url(target, false).is_err(),
                "{target} must be rejected"
            );
        }
        assert!(check_artwork_url("https://i.scdn.co/image/cover", false).is_ok());
    }
}
