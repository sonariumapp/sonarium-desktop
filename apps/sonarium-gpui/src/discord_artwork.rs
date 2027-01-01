//! Public artwork matching for Discord Rich Presence.
//!
//! Discord's desktop client never fetches artwork or files from the local
//! machine. External image URLs are resolved into a Discord media-proxy asset
//! and fetched by Discord's servers, so loopback URLs fail with 502 and local
//! embedded artwork cannot be sent over IPC. This module matches the current
//! track's metadata against public catalogues (Apple's iTunes Search API, then
//! Deezer) and caches the resulting public artwork URL. Callers fall back to
//! the Sonarium logo when no public match exists.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Duration;

use serde_json::Value;
use url::Url;

pub const CACHE_FILE: &str = "discord-artwork.json";
const MAX_ARTWORK_URL_LENGTH: usize = 256;
const ITUNES_SEARCH_URL: &str = "https://itunes.apple.com/search";
const DEEZER_SEARCH_URL: &str = "https://api.deezer.com/search";

#[derive(Clone, Debug, PartialEq, Eq)]
struct ArtworkQuery {
    title: String,
    artist: String,
    album: String,
}

impl ArtworkQuery {
    fn new(title: &str, artist: &str, album: &str) -> Self {
        Self {
            title: clean_field(title, "unknown track"),
            artist: clean_field(artist, "unknown artist"),
            album: clean_field(album, "unknown album"),
        }
    }

    fn key(&self) -> String {
        format!(
            "{}|{}|{}",
            normalize(&self.title),
            normalize(&self.artist),
            normalize(&self.album)
        )
    }

    fn is_searchable(&self) -> bool {
        let title = normalize(&self.title);
        !title.is_empty() && title != "unknown track"
    }

    fn search_term(&self) -> String {
        let mut term = String::new();
        for part in [self.artist.as_str(), self.title.as_str()] {
            if !part.is_empty() {
                if !term.is_empty() {
                    term.push(' ');
                }
                term.push_str(part);
            }
        }
        term
    }
}

pub fn artwork_key(title: &str, artist: &str, album: &str) -> String {
    ArtworkQuery::new(title, artist, album).key()
}

fn clean_field(value: &str, unknown: &str) -> String {
    let compact = value.split_whitespace().collect::<Vec<_>>().join(" ");
    if compact.eq_ignore_ascii_case(unknown) {
        return String::new();
    }
    compact
}

fn normalize(value: &str) -> String {
    let mut out = String::new();
    let mut pending_space = false;
    for ch in value.chars() {
        if ch.is_alphanumeric() {
            if pending_space && !out.is_empty() {
                out.push(' ');
            }
            pending_space = false;
            for lower in ch.to_lowercase() {
                out.push(lower);
            }
        } else {
            pending_space = true;
        }
    }
    out
}

/// Reject local, private, malformed and overlong image URLs. Discord's media
/// proxy only fetches public HTTP(S) resources.
pub fn public_artwork_url(value: &str) -> Option<String> {
    let text = value.trim();
    if text.is_empty() || text.chars().count() > MAX_ARTWORK_URL_LENGTH {
        return None;
    }
    if text.chars().any(|ch| ch.is_whitespace() || ch.is_control()) {
        return None;
    }
    let parsed = Url::parse(text).ok()?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return None;
    }
    let host = parsed.host_str()?.trim_end_matches('.').to_ascii_lowercase();
    if host.is_empty()
        || host == "localhost"
        || host.ends_with(".localhost")
        || host.ends_with(".local")
        || sonarium_core::net::is_private_target(&host)
    {
        return None;
    }
    Some(text.to_string())
}

fn title_score(query: &str, candidate: &str) -> i32 {
    if query.is_empty() || candidate.is_empty() {
        return 0;
    }
    if candidate == query {
        return 100;
    }
    if candidate.starts_with(&format!("{query} ")) || query.starts_with(&format!("{candidate} ")) {
        return 55;
    }
    0
}

fn artist_score(query: &str, candidate: &str) -> i32 {
    if query.is_empty() || candidate.is_empty() {
        return 0;
    }
    if candidate == query {
        return 80;
    }
    if candidate.starts_with(&format!("{query} ")) || query.starts_with(&format!("{candidate} ")) {
        return 40;
    }
    0
}

fn album_score(query: &str, candidate: &str) -> i32 {
    if query.is_empty() || candidate.is_empty() {
        return 0;
    }
    if candidate == query {
        return 30;
    }
    if candidate.starts_with(&format!("{query} ")) || query.starts_with(&format!("{candidate} ")) {
        return 15;
    }
    0
}

fn score_candidate(query: &ArtworkQuery, title: &str, artist: &str, album: &str) -> Option<i32> {
    let query_title = normalize(&query.title);
    let query_artist = normalize(&query.artist);
    let query_album = normalize(&query.album);

    let title_score = title_score(&query_title, &normalize(title));
    if title_score == 0 {
        return None;
    }
    let artist_score = artist_score(&query_artist, &normalize(artist));
    let album_score = album_score(&query_album, &normalize(album));
    let artist_match = !query_artist.is_empty() && artist_score > 0;
    let album_match = !query_album.is_empty() && album_score > 0;

    let confident = if title_score >= 100 {
        artist_match || album_match
    } else {
        artist_score >= 80 || (artist_match && album_match)
    };
    if !confident {
        return None;
    }
    Some(title_score + artist_score + album_score)
}

fn itunes_artwork_url(raw: &str) -> Option<String> {
    let upgraded = raw.trim().replace("100x100bb", "600x600bb");
    let parsed = Url::parse(&upgraded).ok()?;
    if parsed.scheme() != "https" {
        return None;
    }
    let host = parsed.host_str()?.to_ascii_lowercase();
    if host != "mzstatic.com" && !host.ends_with(".mzstatic.com") {
        return None;
    }
    public_artwork_url(&upgraded)
}

fn parse_itunes_artwork(body: &Value, query: &ArtworkQuery) -> Option<String> {
    let results = body.get("results")?.as_array()?;
    let mut best: Option<(i32, String)> = None;
    for entry in results {
        let Some(title) = entry.get("trackName").and_then(Value::as_str) else {
            continue;
        };
        let artist = entry
            .get("artistName")
            .and_then(Value::as_str)
            .unwrap_or("");
        let album = entry
            .get("collectionName")
            .and_then(Value::as_str)
            .unwrap_or("");
        let Some(raw_url) = entry.get("artworkUrl100").and_then(Value::as_str) else {
            continue;
        };
        let Some(url) = itunes_artwork_url(raw_url) else {
            continue;
        };
        let Some(score) = score_candidate(query, title, artist, album) else {
            continue;
        };
        if best
            .as_ref()
            .map_or(true, |(best_score, _)| score > *best_score)
        {
            best = Some((score, url));
        }
    }
    best.map(|(_, url)| url)
}

fn deezer_artwork_url(raw: &str) -> Option<String> {
    let parsed = Url::parse(raw.trim()).ok()?;
    if parsed.scheme() != "https" {
        return None;
    }
    let host = parsed.host_str()?.to_ascii_lowercase();
    if host != "dzcdn.net" && !host.ends_with(".dzcdn.net") {
        return None;
    }
    public_artwork_url(raw)
}

fn parse_deezer_artwork(body: &Value, query: &ArtworkQuery) -> Option<String> {
    let data = body.get("data")?.as_array()?;
    let mut best: Option<(i32, String)> = None;
    for entry in data {
        let Some(title) = entry.get("title").and_then(Value::as_str) else {
            continue;
        };
        let artist = entry
            .pointer("/artist/name")
            .and_then(Value::as_str)
            .unwrap_or("");
        let album = entry
            .pointer("/album/title")
            .and_then(Value::as_str)
            .unwrap_or("");
        let cover = entry
            .pointer("/album/cover_xl")
            .and_then(Value::as_str)
            .or_else(|| entry.pointer("/album/cover_big").and_then(Value::as_str))
            .or_else(|| entry.pointer("/album/cover_medium").and_then(Value::as_str));
        let Some(raw_url) = cover else {
            continue;
        };
        let Some(url) = deezer_artwork_url(raw_url) else {
            continue;
        };
        let Some(score) = score_candidate(query, title, artist, album) else {
            continue;
        };
        if best
            .as_ref()
            .map_or(true, |(best_score, _)| score > *best_score)
        {
            best = Some((score, url));
        }
    }
    best.map(|(_, url)| url)
}

fn itunes_search_url(base: &str, query: &ArtworkQuery) -> Option<Url> {
    let term = query.search_term();
    if term.is_empty() {
        return None;
    }
    let mut url = Url::parse(base).ok()?;
    url.query_pairs_mut()
        .append_pair("media", "music")
        .append_pair("entity", "song")
        .append_pair("limit", "10")
        .append_pair("term", &term);
    Some(url)
}

fn deezer_search_url(base: &str, query: &ArtworkQuery) -> Option<Url> {
    let term = query.search_term();
    if term.is_empty() {
        return None;
    }
    let mut url = Url::parse(base).ok()?;
    url.query_pairs_mut()
        .append_pair("q", &term)
        .append_pair("limit", "10");
    Some(url)
}

async fn resolve_artwork_url(client: &reqwest::Client, query: &ArtworkQuery) -> Option<String> {
    resolve_artwork_url_with(client, query, ITUNES_SEARCH_URL, DEEZER_SEARCH_URL).await
}

async fn resolve_artwork_url_with(
    client: &reqwest::Client,
    query: &ArtworkQuery,
    itunes_base: &str,
    deezer_base: &str,
) -> Option<String> {
    if !query.is_searchable() {
        return None;
    }
    if let Some(url) = itunes_search_url(itunes_base, query) {
        if let Ok(response) = client.get(url).timeout(Duration::from_secs(8)).send().await {
            if response.status().is_success() {
                if let Ok(body) = response.json::<Value>().await {
                    if let Some(found) = parse_itunes_artwork(&body, query) {
                        return Some(found);
                    }
                }
            }
        }
    }
    if let Some(url) = deezer_search_url(deezer_base, query) {
        if let Ok(response) = client.get(url).timeout(Duration::from_secs(8)).send().await {
            if response.status().is_success() {
                if let Ok(body) = response.json::<Value>().await {
                    return parse_deezer_artwork(&body, query);
                }
            }
        }
    }
    None
}

struct LookupRequest {
    key: String,
    query: ArtworkQuery,
}

struct LookupResult {
    key: String,
    url: Option<String>,
}

pub struct DiscordArtwork {
    path: PathBuf,
    urls: BTreeMap<String, String>,
    pending: BTreeSet<String>,
    missing: BTreeSet<String>,
    requests: Sender<LookupRequest>,
    results: Receiver<LookupResult>,
}

impl DiscordArtwork {
    pub fn start(data_dir: &Path) -> Self {
        let path = data_dir.join(CACHE_FILE);
        let mut urls: BTreeMap<String, String> = fs::read_to_string(&path)
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default();
        urls.retain(|_, url| public_artwork_url(url).is_some());
        let (requests, request_rx) = mpsc::channel::<LookupRequest>();
        let (result_tx, results) = mpsc::channel::<LookupResult>();
        if let Err(error) = thread::Builder::new()
            .name("sonarium-discord-artwork".to_string())
            .spawn(move || artwork_worker(request_rx, result_tx))
        {
            log::debug!("discord artwork worker failed to start: {error}");
        }
        Self {
            path,
            urls,
            pending: BTreeSet::new(),
            missing: BTreeSet::new(),
            requests,
            results,
        }
    }

    /// Return a cached public artwork URL, or queue a background lookup for
    /// the current track. Never returns a loopback or local URL.
    pub fn url_for(
        &mut self,
        title: &str,
        artist: &str,
        album: &str,
        allow_lookup: bool,
    ) -> Option<String> {
        let query = ArtworkQuery::new(title, artist, album);
        let key = query.key();
        if let Some(url) = self.urls.get(&key) {
            return Some(url.clone());
        }
        if allow_lookup
            && query.is_searchable()
            && !self.pending.contains(&key)
            && !self.missing.contains(&key)
        {
            self.pending.insert(key.clone());
            if self
                .requests
                .send(LookupRequest {
                    key: key.clone(),
                    query,
                })
                .is_err()
            {
                self.pending.remove(&key);
            }
        }
        None
    }

    /// Drain finished lookups and return the keys that got a public URL.
    pub fn poll(&mut self) -> Vec<String> {
        let mut resolved = Vec::new();
        while let Ok(result) = self.results.try_recv() {
            self.pending.remove(&result.key);
            match result.url.and_then(|url| public_artwork_url(&url)) {
                Some(url) => {
                    self.urls.insert(result.key.clone(), url);
                    resolved.push(result.key);
                }
                None => {
                    self.missing.insert(result.key);
                }
            }
        }
        if !resolved.is_empty() {
            self.save();
        }
        resolved
    }

    fn save(&self) {
        let Ok(json) = serde_json::to_string_pretty(&self.urls) else {
            return;
        };
        let tmp = self.path.with_extension("json.tmp");
        if fs::write(&tmp, json).is_ok() {
            let _ = fs::rename(&tmp, &self.path);
        }
    }
}

fn artwork_worker(requests: Receiver<LookupRequest>, results: Sender<LookupResult>) {
    let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    else {
        return;
    };
    let client = match sonarium_core::net::http_client_builder()
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(10))
        .user_agent("Sonarium-GPUI/0.1")
        .build()
    {
        Ok(client) => client,
        Err(error) => {
            log::debug!("discord artwork http client failed: {error}");
            return;
        }
    };
    while let Ok(request) = requests.recv() {
        let url = runtime.block_on(resolve_artwork_url(&client, &request.query));
        log::debug!(
            "discord artwork lookup {}: {}",
            request.key,
            if url.is_some() { "matched" } else { "no match" }
        );
        if results
            .send(LookupResult {
                key: request.key,
                url,
            })
            .is_err()
        {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    use axum::extract::Query;
    use axum::routing::get;
    use axum::{Json, Router};
    use serde_json::json;

    use super::*;

    fn query(title: &str, artist: &str, album: &str) -> ArtworkQuery {
        ArtworkQuery::new(title, artist, album)
    }

    #[test]
    fn normalizes_queries_into_stable_cache_keys() {
        assert_eq!(
            artwork_key("  The Abyss, II ", "death palace", "The Abyss"),
            "the abyss ii|death palace|the abyss"
        );
        assert_eq!(
            artwork_key("Song", "Unknown Artist", "Unknown Album"),
            "song||"
        );
    }

    #[test]
    fn rejects_local_private_and_invalid_artwork_urls() {
        assert!(public_artwork_url(
            "https://is1-ssl.mzstatic.com/image/thumb/Music/x/600x600bb.jpg"
        )
        .is_some());
        assert!(public_artwork_url(
            "https://cdn-images.dzcdn.net/images/cover/abc/1000x1000-000000-80-0-0.jpg"
        )
        .is_some());
        assert!(public_artwork_url(
            "https://raw.githubusercontent.com/sonariumapp/sonarium/dev/assets/sonarium-logo-512.png"
        )
        .is_some());
        for bad in [
            "http://127.0.0.1:9000/art.jpg",
            "http://localhost/art.jpg",
            "http://192.168.1.5/art.jpg",
            "http://[::1]/art.jpg",
            "asset://localhost/cover.jpg",
            "data:image/png;base64,AAAA",
            "file:///tmp/cover.jpg",
            "javascript:alert(1)",
            "https://example.com/a b.jpg",
            "https://example.com/\u{0}.jpg",
        ] {
            assert!(public_artwork_url(bad).is_none(), "{bad} must be rejected");
        }
        let long = format!("https://example.com/{}.jpg", "a".repeat(300));
        assert!(public_artwork_url(&long).is_none());
    }

    #[test]
    fn picks_the_confident_itunes_match_and_requests_600px_art() {
        let body = json!({
            "resultCount": 4,
            "results": [
                {
                    "trackName": "Creep (Acoustic)",
                    "artistName": "Radiohead",
                    "collectionName": "Creep - EP",
                    "artworkUrl100": "https://is1-ssl.mzstatic.com/image/thumb/Music/a/100x100bb.jpg"
                },
                {
                    "trackName": "Creep",
                    "artistName": "Radiohead",
                    "collectionName": "Pablo Honey",
                    "artworkUrl100": "https://is1-ssl.mzstatic.com/image/thumb/Music/b/100x100bb.jpg"
                },
                {
                    "trackName": "Creep",
                    "artistName": "Daniel Chuer",
                    "collectionName": "Creep (Radiohead Cover) - Single",
                    "artworkUrl100": "https://is1-ssl.mzstatic.com/image/thumb/Music/c/100x100bb.jpg"
                }
            ]
        });
        let found = parse_itunes_artwork(&body, &query("Creep", "Radiohead", "Pablo Honey"));
        assert_eq!(
            found.as_deref(),
            Some("https://is1-ssl.mzstatic.com/image/thumb/Music/b/600x600bb.jpg")
        );
    }

    #[test]
    fn accepts_album_matches_for_renamed_artists_and_rejects_wrong_ones() {
        let renamed = json!({
            "results": [{
                "trackName": "Pitch Blease",
                "artistName": "Electric Callboy",
                "collectionName": "Crystals",
                "artworkUrl100": "https://is1-ssl.mzstatic.com/image/thumb/Music/a/100x100bb.jpg"
            }]
        });
        assert!(parse_itunes_artwork(
            &renamed,
            &query("Pitch Blease", "Eskimo Callboy", "Crystals")
        )
        .is_some());

        let wrong_artist = json!({
            "results": [{
                "trackName": "Alien Autopsy",
                "artistName": "Jim Campilongo",
                "collectionName": "Loose",
                "artworkUrl100": "https://is1-ssl.mzstatic.com/image/thumb/Music/a/100x100bb.jpg"
            }]
        });
        assert!(parse_itunes_artwork(
            &wrong_artist,
            &query("Alien Autopsy", "Alien Autopsy", "Paranormal EP")
        )
        .is_none());

        let right_artist = json!({
            "results": [{
                "trackName": "Alien Autopsy",
                "artistName": "Alien Autopsy",
                "collectionName": "Alien Autopsy - EP",
                "artworkUrl100": "https://is1-ssl.mzstatic.com/image/thumb/Music/b/100x100bb.jpg"
            }]
        });
        assert!(parse_itunes_artwork(
            &right_artist,
            &query("Alien Autopsy", "Alien Autopsy", "Paranormal EP")
        )
        .is_some());
    }

    #[test]
    fn parses_deezer_matches_and_rejects_foreign_hosts() {
        let body = json!({
            "data": [
                {
                    "title": "The Abyss, II",
                    "artist": { "name": "death palace" },
                    "album": {
                        "title": "The Abyss, II",
                        "cover_xl": "https://cdn-images.dzcdn.net/images/cover/abc/1000x1000-000000-80-0-0.jpg"
                    }
                },
                {
                    "title": "Unrelated",
                    "artist": { "name": "Other" },
                    "album": {
                        "title": "Other",
                        "cover_xl": "https://example.com/cover.jpg"
                    }
                }
            ]
        });
        assert_eq!(
            parse_deezer_artwork(&body, &query("The Abyss, II", "death palace", "The Abyss"))
                .as_deref(),
            Some("https://cdn-images.dzcdn.net/images/cover/abc/1000x1000-000000-80-0-0.jpg")
        );
        assert!(parse_deezer_artwork(&body, &query("Unrelated", "Other", "Other")).is_none());
    }

    #[tokio::test]
    async fn resolves_itunes_first_and_falls_back_to_deezer() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let deezer_hits = Arc::new(AtomicUsize::new(0));
        let hits = deezer_hits.clone();
        let app = Router::new()
            .route(
                "/itunes-hit",
                get(|| async {
                    Json(json!({
                        "results": [{
                            "trackName": "Pitch Blease",
                            "artistName": "Electric Callboy",
                            "collectionName": "Crystals",
                            "artworkUrl100": "https://is1-ssl.mzstatic.com/image/thumb/Music/b/100x100bb.jpg"
                        }]
                    }))
                }),
            )
            .route(
                "/itunes-miss",
                get(|| async { Json(json!({ "resultCount": 0, "results": [] })) }),
            )
            .route(
                "/deezer",
                get(move |Query(params): Query<HashMap<String, String>>| {
                    let hits = hits.clone();
                    async move {
                        hits.fetch_add(1, Ordering::SeqCst);
                        let q = params.get("q").cloned().unwrap_or_default();
                        assert!(q.contains("death palace"), "unexpected query: {q}");
                        Json(json!({
                            "data": [{
                                "title": "The Abyss, II",
                                "artist": { "name": "death palace" },
                                "album": {
                                    "title": "The Abyss, II",
                                    "cover_xl": "https://cdn-images.dzcdn.net/images/cover/abc/1000x1000-000000-80-0-0.jpg"
                                }
                            }]
                        }))
                    }
                }),
            );
        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(2))
            .build()
            .unwrap();

        let hit = resolve_artwork_url_with(
            &client,
            &query("Pitch Blease", "Eskimo Callboy", "Crystals"),
            &format!("http://{addr}/itunes-hit"),
            &format!("http://{addr}/deezer"),
        )
        .await;
        assert_eq!(
            hit.as_deref(),
            Some("https://is1-ssl.mzstatic.com/image/thumb/Music/b/600x600bb.jpg")
        );
        assert_eq!(deezer_hits.load(Ordering::SeqCst), 0);

        let fallback = resolve_artwork_url_with(
            &client,
            &query("The Abyss, II", "death palace", "The Abyss"),
            &format!("http://{addr}/itunes-miss"),
            &format!("http://{addr}/deezer"),
        )
        .await;
        assert_eq!(
            fallback.as_deref(),
            Some("https://cdn-images.dzcdn.net/images/cover/abc/1000x1000-000000-80-0-0.jpg")
        );
        assert_eq!(deezer_hits.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn caches_positive_lookups_and_remembers_misses_for_the_session() {
        let dir = tempfile::tempdir().unwrap();
        let cache_path = dir.path().join(CACHE_FILE);
        let hit_key = artwork_key("Pitch Blease", "Eskimo Callboy", "Crystals");
        let miss_key = artwork_key("Unknown Song", "Unknown Band", "Unknown Album");
        fs::write(
            &cache_path,
            serde_json::to_string_pretty(&json!({
                (&hit_key): "https://is1-ssl.mzstatic.com/image/thumb/Music/b/600x600bb.jpg"
            }))
            .unwrap(),
        )
        .unwrap();

        let (requests, _request_rx) = mpsc::channel::<LookupRequest>();
        let (result_tx, results) = mpsc::channel::<LookupResult>();
        let mut service = DiscordArtwork {
            path: cache_path.clone(),
            urls: BTreeMap::from([(
                hit_key.clone(),
                "https://is1-ssl.mzstatic.com/image/thumb/Music/b/600x600bb.jpg".to_string(),
            )]),
            pending: BTreeSet::new(),
            missing: BTreeSet::new(),
            requests,
            results,
        };
        assert_eq!(
            service
                .url_for("Pitch Blease", "Eskimo Callboy", "Crystals", true)
                .as_deref(),
            Some("https://is1-ssl.mzstatic.com/image/thumb/Music/b/600x600bb.jpg")
        );
        assert!(service.pending.is_empty());

        service.pending.insert(miss_key.clone());
        result_tx
            .send(LookupResult {
                key: miss_key.clone(),
                url: None,
            })
            .unwrap();
        assert!(service.poll().is_empty());
        assert!(service.pending.is_empty());
        assert!(service.missing.contains(&miss_key));
        assert!(service
            .url_for("Unknown Song", "Unknown Band", "Unknown Album", true)
            .is_none());
        assert!(service.pending.is_empty());

        let fresh_key = artwork_key("Alien Autopsy", "Alien Autopsy", "Paranormal EP");
        service.pending.insert(fresh_key.clone());
        result_tx
            .send(LookupResult {
                key: fresh_key.clone(),
                url: Some(
                    "https://is1-ssl.mzstatic.com/image/thumb/Music/a/600x600bb.jpg".to_string(),
                ),
            })
            .unwrap();
        assert_eq!(service.poll(), vec![fresh_key.clone()]);
        assert_eq!(
            service
                .url_for("Alien Autopsy", "Alien Autopsy", "Paranormal EP", false)
                .as_deref(),
            Some("https://is1-ssl.mzstatic.com/image/thumb/Music/a/600x600bb.jpg")
        );
        let saved: BTreeMap<String, String> =
            serde_json::from_str(&fs::read_to_string(&cache_path).unwrap()).unwrap();
        assert_eq!(saved.len(), 2);
        assert!(saved.contains_key(&fresh_key));
        assert!(!saved.contains_key(&miss_key));
    }
}
