
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

use lofty::prelude::AudioFile;
use serde_json::Value;
use sonarium_plugin_ui::{ActionKind, Tone, UiListItem, UiRowAction};

use crate::library::{desktop_data_dir, ArtworkCache};
use crate::lyrics::{
    load_cached_lyrics, load_local_lyrics, parse_lrc, save_cached_lyrics, LyricsDocument,
    LyricsKind,
};
use crate::metadata::MetadataOverride;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OnlineTrack {
    pub provider: String,
    pub id: String,
    pub title: String,
    pub artist: String,
    pub duration_ms: u64,
}

#[derive(Debug)]
pub enum PluginHostEvent {
    Status {
        plugin_id: String,
        message: String,
        tone: Tone,
    },
    ArchiveResults {
        items: Vec<UiListItem>,
        summary: String,
    },
    OnlineResults {
        provider: String,
        items: Vec<OnlineTrack>,
    },
    StreamReady {
        title: String,
        artist: String,
        album: String,
        bytes: Vec<u8>,
    },
    StreamFileReady {
        title: String,
        artist: String,
        album: String,
        path: PathBuf,
        duration_ms: u64,
    },
    SpotifyPlaylist {
        name: String,
        tracks: Vec<(String, String)>,
    },
    LyricsLoaded {
        key: String,
        document: Option<LyricsDocument>,
        error: Option<String>,
    },
    MetadataEnriched {
        path: PathBuf,
        override_data: MetadataOverride,
    },
}

struct WorkItem {
    plugin_id: String,
    method: String,
    params: Value,
}

pub struct PluginHost {
    tx: Sender<WorkItem>,
    rx: Receiver<PluginHostEvent>,
}

impl PluginHost {
    pub fn new() -> Self {
        let (work_tx, work_rx) = mpsc::channel::<WorkItem>();
        let (event_tx, event_rx) = mpsc::channel::<PluginHostEvent>();

        thread::Builder::new()
            .name("sonarium-plugin-host".to_string())
            .spawn(move || {
                let rt = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .expect("tokio runtime");
                let client = sonarium_core::net::http_client_builder()
                    .connect_timeout(Duration::from_secs(12))
                    .timeout(Duration::from_secs(30))
                    .user_agent("Sonarium-GPUI/0.1")
                    .build()
                    .expect("http client");

                while let Ok(item) = work_rx.recv() {
                    let event_tx = event_tx.clone();
                    let client = client.clone();
                    rt.block_on(async move {
                        handle_command(&client, &item, &event_tx).await;
                    });
                }
            })
            .expect("spawn plugin host thread");

        Self {
            tx: work_tx,
            rx: event_rx,
        }
    }

    pub fn enqueue(&self, plugin_id: String, method: String, params: Value) {
        let _ = self.tx.send(WorkItem {
            plugin_id,
            method,
            params,
        });
    }

    pub fn poll(&self) -> Vec<PluginHostEvent> {
        let mut out = Vec::new();
        while let Ok(ev) = self.rx.try_recv() {
            out.push(ev);
        }
        out
    }
}

async fn handle_command(
    client: &reqwest::Client,
    item: &WorkItem,
    tx: &Sender<PluginHostEvent>,
) {
    // offline check before hitting net
    let requires_network = matches!(
        item.method.as_str(),
        "archive.search"
            | "archive.resolve"
            | "online.youtube.search"
            | "online.youtube.play_query"
            | "online.youtube.prefetch"
            | "online.archive.search"
            | "metadata.enrich"
            | "spotify.import"
            | "monochrome.test"
            | "sync.connect"
            | "sync.run"
    );
    if requires_network {
        if let Err(err) = sonarium_core::offline::check_network() {
            let _ = tx.send(PluginHostEvent::Status {
                plugin_id: item.plugin_id.clone(),
                message: err,
                tone: Tone::Warning,
            });
            if matches!(
                item.method.as_str(),
                "online.youtube.search" | "online.archive.search"
            ) {
                let _ = tx.send(PluginHostEvent::OnlineResults {
                    provider: item.plugin_id.clone(),
                    items: Vec::new(),
                });
            }
            return;
        }
    }

    match item.method.as_str() {
        "archive.search" => run_archive_search(client, &item.params, tx).await,
        "archive.resolve" => run_archive_resolve(client, &item.params, tx).await,
        "online.youtube.search" => run_online_youtube_search(&item.params, tx),
        "online.youtube.play_query" => run_online_youtube_play_query(client, &item.params, tx).await,
        "online.youtube.prefetch" => run_online_youtube_prefetch(&item.params),
        "online.archive.search" => run_online_archive_search(client, &item.params, tx).await,
        "online.play" => run_online_play(client, &item.params, tx).await,
        "backup.export" => run_backup_export(&item.params, tx),
        "lyrics.fetch" => run_lyrics_fetch(client, &item.params, tx).await,
        "metadata.enrich" => run_metadata_enrich(client, &item.params, tx).await,
        "spotify.import" => run_spotify_import(client, &item.params, tx).await,
        "youtube.test" => run_youtube_test(&item.params, tx),
        "monochrome.test" => run_endpoint_probe(
            client,
            &item.plugin_id,
            item.params.get("endpoint").and_then(Value::as_str).unwrap_or(""),
            tx,
        )
        .await,
        "sync.connect" | "sync.run" => {
            let server = item
                .params
                .get("server")
                .and_then(Value::as_str)
                .unwrap_or("");
            if server.is_empty() {
                let _ = tx.send(PluginHostEvent::Status {
                    plugin_id: item.plugin_id.clone(),
                    message: "Configure a sync server URL first".to_string(),
                    tone: Tone::Warning,
                });
                return;
            }
            let health = format!("{}/health", server.trim_end_matches('/'));
            run_endpoint_probe(client, &item.plugin_id, &health, tx).await;
        }
        _ => {}
    }
}

async fn run_endpoint_probe(
    client: &reqwest::Client,
    plugin_id: &str,
    raw_url: &str,
    tx: &Sender<PluginHostEvent>,
) {
    let Ok(parsed) = url::Url::parse(raw_url) else {
        let _ = tx.send(PluginHostEvent::Status {
            plugin_id: plugin_id.to_string(),
            message: format!("Invalid URL: {raw_url}"),
            tone: Tone::Error,
        });
        return;
    };
    if let Err(err) = sonarium_core::net::validate_http_url(&parsed, true) {
        let _ = tx.send(PluginHostEvent::Status {
            plugin_id: plugin_id.to_string(),
            message: err,
            tone: Tone::Error,
        });
        return;
    }
    let started = Instant::now();
    match client.get(parsed).send().await {
        Ok(resp) => {
            let ms = started.elapsed().as_millis();
            let status = resp.status();
            let tone = if status.is_success() || status.as_u16() == 404 {
                Tone::Success
            } else {
                Tone::Warning
            };
            let _ = tx.send(PluginHostEvent::Status {
                plugin_id: plugin_id.to_string(),
                message: format!("Reachable: HTTP {} ({ms} ms)", status.as_u16()),
                tone,
            });
        }
        Err(err) => {
            let _ = tx.send(PluginHostEvent::Status {
                plugin_id: plugin_id.to_string(),
                message: format!("Connection failed: {}", err.without_url()),
                tone: Tone::Error,
            });
        }
    }
}

fn resolve_ytdlp_binary(configured: &str) -> String {
    let trimmed = configured.trim();
    if !trimmed.is_empty() {
        return trimmed.to_string();
    }
    if let Some(desktop) = desktop_data_dir() {
        let bundled = desktop.join("ytdlp/yt-dlp_linux");
        if bundled.is_file() {
            return bundled.to_string_lossy().to_string();
        }
    }
    "yt-dlp".to_string()
}

fn run_youtube_test(params: &Value, tx: &Sender<PluginHostEvent>) {
    let configured = params
        .get("binary")
        .and_then(Value::as_str)
        .unwrap_or("");
    let candidate = resolve_ytdlp_binary(configured);

    match Command::new(&candidate).arg("--version").output() {
        Ok(out) if out.status.success() => {
            let version = String::from_utf8_lossy(&out.stdout).trim().to_string();
            let _ = tx.send(PluginHostEvent::Status {
                plugin_id: "youtube".to_string(),
                message: format!("yt-dlp ready ({version}) at {candidate}"),
                tone: Tone::Success,
            });
        }
        Ok(out) => {
            let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
            let _ = tx.send(PluginHostEvent::Status {
                plugin_id: "youtube".to_string(),
                message: format!("yt-dlp failed: {stderr}"),
                tone: Tone::Error,
            });
        }
        Err(err) => {
            let _ = tx.send(PluginHostEvent::Status {
                plugin_id: "youtube".to_string(),
                message: format!("Could not run `{candidate}`: {err}"),
                tone: Tone::Error,
            });
        }
    }
}

async fn run_archive_search(
    client: &reqwest::Client,
    params: &Value,
    tx: &Sender<PluginHostEvent>,
) {
    let query = params
        .get("query")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    if query.is_empty() {
        return;
    }
    let collection = params
        .get("collection")
        .and_then(Value::as_str)
        .unwrap_or("all");
    let clean = query.replace(['"', '\\'], " ");
    let q = match collection {
        "etree" => format!("(title:(\"{clean}\") OR creator:(\"{clean}\")) AND mediatype:etree"),
        "audio" => format!("(title:(\"{clean}\") OR creator:(\"{clean}\")) AND mediatype:audio"),
        _ => format!(
            "(title:(\"{clean}\") OR creator:(\"{clean}\")) AND (mediatype:audio OR mediatype:etree)"
        ),
    };
    let Ok(mut url) = url::Url::parse("https://archive.org/advancedsearch.php") else {
        return;
    };
    url.query_pairs_mut()
        .append_pair("q", &q)
        .append_pair("fl[]", "identifier")
        .append_pair("fl[]", "title")
        .append_pair("fl[]", "creator")
        .append_pair("fl[]", "year")
        .append_pair("rows", "20")
        .append_pair("page", "1")
        .append_pair("output", "json");

    let resp = match client.get(url).send().await {
        Ok(r) => r,
        Err(err) => {
            let _ = tx.send(PluginHostEvent::Status {
                plugin_id: "archive.org".to_string(),
                message: format!("archive.org search failed: {}", err.without_url()),
                tone: Tone::Error,
            });
            return;
        }
    };
    let json: Value = match resp.json().await {
        Ok(v) => v,
        Err(err) => {
            let _ = tx.send(PluginHostEvent::Status {
                plugin_id: "archive.org".to_string(),
                message: format!("Invalid archive.org response: {err}"),
                tone: Tone::Error,
            });
            return;
        }
    };
    let docs = json
        .pointer("/response/docs")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();

    let items: Vec<UiListItem> = docs
        .into_iter()
        .filter_map(|doc| {
            let id = doc.get("identifier")?.as_str()?.trim().to_string();
            if id.is_empty() {
                return None;
            }
            let title = doc
                .get("title")
                .and_then(Value::as_str)
                .unwrap_or(&id)
                .trim()
                .to_string();
            let creator = match doc.get("creator") {
                Some(Value::String(s)) => s.trim().to_string(),
                Some(Value::Array(arr)) => arr
                    .first()
                    .and_then(Value::as_str)
                    .unwrap_or("Internet Archive")
                    .trim()
                    .to_string(),
                _ => "Internet Archive".to_string(),
            };
            let year = doc
                .get("year")
                .and_then(|v| v.as_str().map(str::to_string).or_else(|| v.as_i64().map(|n| n.to_string())));
            Some(UiListItem {
                id,
                title,
                subtitle: Some(creator),
                meta: None,
                badge: year,
                tone: Tone::Neutral,
                selected: false,
                actions: vec![UiRowAction {
                    id: Some("play".to_string()),
                    label: "Play".to_string(),
                    action: "archive.play".to_string(),
                    kind: ActionKind::Primary,
                    disabled: false,
                    busy: false,
                }],
            })
        })
        .collect();

    let summary = format!("Found {} archive.org item(s) for \"{query}\"", items.len());
    let _ = tx.send(PluginHostEvent::ArchiveResults { items, summary });
}

async fn run_archive_resolve(
    client: &reqwest::Client,
    params: &Value,
    tx: &Sender<PluginHostEvent>,
) {
    let item_id = params
        .get("item_id")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    if item_id.is_empty() {
        return;
    }
    let meta_url = format!("https://archive.org/metadata/{item_id}");
    let json: Value = match client.get(&meta_url).send().await {
        Ok(r) => match r.json().await {
            Ok(v) => v,
            Err(err) => {
                let _ = tx.send(PluginHostEvent::Status {
                    plugin_id: "archive.org".to_string(),
                    message: format!("Metadata parse error: {err}"),
                    tone: Tone::Error,
                });
                return;
            }
        },
        Err(err) => {
            let _ = tx.send(PluginHostEvent::Status {
                plugin_id: "archive.org".to_string(),
                message: format!("Metadata fetch failed: {}", err.without_url()),
                tone: Tone::Error,
            });
            return;
        }
    };

    let title = json
        .pointer("/metadata/title")
        .and_then(Value::as_str)
        .unwrap_or(item_id)
        .to_string();
    let artist = json
        .pointer("/metadata/creator")
        .and_then(Value::as_str)
        .unwrap_or("Internet Archive")
        .to_string();

    let files = json
        .get("files")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();

    let mut best: Option<(u8, String)> = None;
    for f in files {
        let Some(name) = f.get("name").and_then(Value::as_str) else {
            continue;
        };
        let lower = name.to_ascii_lowercase();
        let rank = if lower.ends_with(".mp3") {
            1
        } else if lower.ends_with(".ogg") {
            2
        } else if lower.ends_with(".flac") {
            3
        } else if lower.ends_with(".m4a") {
            4
        } else if lower.ends_with(".wav") {
            5
        } else {
            continue;
        };
        let size_bytes = f
            .get("size")
            .and_then(|v| v.as_str().and_then(|s| s.parse::<u64>().ok()).or_else(|| v.as_u64()))
            .unwrap_or(0);
        if size_bytes > 50 * 1024 * 1024 {
            continue;
        }
        if best.as_ref().is_none_or(|(best_rank, _)| rank < *best_rank) {
            best = Some((rank, name.to_string()));
        }
    }

    let Some((_, filename)) = best else {
        let _ = tx.send(PluginHostEvent::Status {
            plugin_id: "archive.org".to_string(),
            message: format!("No playable audio file found in {item_id}"),
            tone: Tone::Error,
        });
        return;
    };

    let Ok(mut download_url) = url::Url::parse(&format!("https://archive.org/download/{item_id}/")) else {
        return;
    };
    if let Ok(mut segs) = download_url.path_segments_mut() {
        segs.pop_if_empty();
        for part in filename.split('/') {
            segs.push(part);
        }
    }

    let _ = tx.send(PluginHostEvent::Status {
        plugin_id: "archive.org".to_string(),
        message: format!("Downloading stream: {filename}…"),
        tone: Tone::Info,
    });

    match client.get(download_url).send().await {
        Ok(resp) if resp.status().is_success() => match resp.bytes().await {
            Ok(bytes) => {
                let _ = tx.send(PluginHostEvent::StreamReady {
                    title,
                    artist,
                    album: "archive.org".to_string(),
                    bytes: bytes.to_vec(),
                });
            }
            Err(err) => {
                let _ = tx.send(PluginHostEvent::Status {
                    plugin_id: "archive.org".to_string(),
                    message: format!("Stream read failed: {}", err.without_url()),
                    tone: Tone::Error,
                });
            }
        },
        Ok(resp) => {
            let _ = tx.send(PluginHostEvent::Status {
                plugin_id: "archive.org".to_string(),
                message: format!("archive.org returned HTTP {}", resp.status().as_u16()),
                tone: Tone::Error,
            });
        }
        Err(err) => {
            let _ = tx.send(PluginHostEvent::Status {
                plugin_id: "archive.org".to_string(),
                message: format!("Stream download failed: {}", err.without_url()),
                tone: Tone::Error,
            });
        }
    }
}

async fn run_spotify_import(
    client: &reqwest::Client,
    params: &Value,
    tx: &Sender<PluginHostEvent>,
) {
    let resource = params
        .get("resource")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    if resource.is_empty() {
        return;
    }
    let embed_url = format!("https://open.spotify.com/embed/{resource}");
    let html = match client
        .get(&embed_url)
        .header(
            "User-Agent",
            "Mozilla/5.0 (Linux; Android 14) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Mobile Safari/537.36",
        )
        .send()
        .await
    {
        Ok(resp) if resp.status().is_success() => match resp.text().await {
            Ok(t) => t,
            Err(err) => {
                let _ = tx.send(PluginHostEvent::Status {
                    plugin_id: "spotify-public".to_string(),
                    message: format!("Failed to read Spotify page: {err}"),
                    tone: Tone::Error,
                });
                return;
            }
        },
        Ok(resp) => {
            let _ = tx.send(PluginHostEvent::Status {
                plugin_id: "spotify-public".to_string(),
                message: format!("Spotify returned HTTP {} for {resource}", resp.status().as_u16()),
                tone: Tone::Error,
            });
            return;
        }
        Err(err) => {
            let _ = tx.send(PluginHostEvent::Status {
                plugin_id: "spotify-public".to_string(),
                message: format!("Spotify request failed: {}", err.without_url()),
                tone: Tone::Error,
            });
            return;
        }
    };

    let marker = "id=\"__NEXT_DATA__\"";
    let Some(pos) = html.find(marker) else {
        let _ = tx.send(PluginHostEvent::Status {
            plugin_id: "spotify-public".to_string(),
            message: "Could not find __NEXT_DATA__ in Spotify embed page".to_string(),
            tone: Tone::Error,
        });
        return;
    };
    let rest = &html[pos..];
    let Some(gt) = rest.find('>') else { return };
    let after_gt = &rest[gt + 1..];
    let Some(end) = after_gt.find("</script>") else { return };
    let Ok(next_data) = serde_json::from_str::<Value>(&after_gt[..end]) else {
        let _ = tx.send(PluginHostEvent::Status {
            plugin_id: "spotify-public".to_string(),
            message: "Failed to parse Spotify embed JSON".to_string(),
            tone: Tone::Error,
        });
        return;
    };
    let entity = next_data.pointer("/props/pageProps/state/data/entity");
    let name = entity
        .and_then(|e| e.get("name"))
        .and_then(Value::as_str)
        .unwrap_or("Spotify Import")
        .to_string();
    let tracks: Vec<(String, String)> = entity
        .and_then(|e| e.get("trackList"))
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|t| {
                    let title = t.get("title")?.as_str()?.trim().to_string();
                    let artist = t
                        .get("subtitle")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .trim()
                        .to_string();
                    Some((title, artist))
                })
                .collect()
        })
        .unwrap_or_default();

    let _ = tx.send(PluginHostEvent::SpotifyPlaylist { name, tracks });
}

fn sanitize_cache_id(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() {
        "track".to_string()
    } else {
        cleaned.chars().take(80).collect()
    }
}

fn probe_duration_ms(path: &Path) -> u64 {
    lofty::read_from_path(path)
        .ok()
        .map(|tagged| tagged.properties().duration().as_millis().min(u64::MAX as u128) as u64)
        .unwrap_or(0)
}

fn find_cached_file(cache_dir: &Path, prefix: &str) -> Option<PathBuf> {
    let exts = ["m4a", "mp3", "ogg", "flac", "wav", "opus", "mp4"];
    for ext in exts {
        let candidate = cache_dir.join(format!("{prefix}.{ext}"));
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

pub fn parse_ytdlp_search_json(json: &Value) -> Vec<OnlineTrack> {
    json.get("entries")
        .and_then(Value::as_array)
        .map(|entries| {
            entries
                .iter()
                .filter_map(|e| {
                    let id = e.get("id")?.as_str()?.trim().to_string();
                    if id.is_empty() {
                        return None;
                    }
                    let title = e
                        .get("title")
                        .and_then(Value::as_str)
                        .unwrap_or(&id)
                        .trim()
                        .to_string();
                    let artist = e
                        .get("channel")
                        .or_else(|| e.get("uploader"))
                        .and_then(Value::as_str)
                        .unwrap_or("YouTube")
                        .trim()
                        .to_string();
                    let duration_ms = e
                        .get("duration")
                        .and_then(Value::as_f64)
                        .filter(|d| *d > 0.0 && d.is_finite())
                        .map(|d| (d * 1000.0) as u64)
                        .unwrap_or(0);
                    Some(OnlineTrack {
                        provider: "YouTube".to_string(),
                        id,
                        title,
                        artist,
                        duration_ms,
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

fn run_online_youtube_search(params: &Value, tx: &Sender<PluginHostEvent>) {
    let query = params
        .get("query")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    if query.is_empty() {
        return;
    }
    let configured = params.get("binary").and_then(Value::as_str).unwrap_or("");
    let binary = resolve_ytdlp_binary(configured);
    let search_arg = format!("ytsearch10:{query}");

    let out = match Command::new(&binary)
        .args(["--flat-playlist", "--dump-single-json", "--no-warnings", &search_arg])
        .output()
    {
        Ok(o) => o,
        Err(err) => {
            let _ = tx.send(PluginHostEvent::Status {
                plugin_id: "youtube".to_string(),
                message: format!("Could not run yt-dlp (`{binary}`): {err}"),
                tone: Tone::Error,
            });
            let _ = tx.send(PluginHostEvent::OnlineResults {
                provider: "YouTube".to_string(),
                items: Vec::new(),
            });
            return;
        }
    };

    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        let _ = tx.send(PluginHostEvent::Status {
            plugin_id: "youtube".to_string(),
            message: format!("YouTube search failed: {stderr}"),
            tone: Tone::Error,
        });
        let _ = tx.send(PluginHostEvent::OnlineResults {
            provider: "YouTube".to_string(),
            items: Vec::new(),
        });
        return;
    }

    let json: Value = match serde_json::from_slice(&out.stdout) {
        Ok(v) => v,
        Err(err) => {
            let _ = tx.send(PluginHostEvent::Status {
                plugin_id: "youtube".to_string(),
                message: format!("Invalid yt-dlp output: {err}"),
                tone: Tone::Error,
            });
            let _ = tx.send(PluginHostEvent::OnlineResults {
                provider: "YouTube".to_string(),
                items: Vec::new(),
            });
            return;
        }
    };

    let items = parse_ytdlp_search_json(&json);
    let _ = tx.send(PluginHostEvent::OnlineResults {
        provider: "YouTube".to_string(),
        items,
    });
}

async fn run_online_youtube_play_query(
    client: &reqwest::Client,
    params: &Value,
    tx: &Sender<PluginHostEvent>,
) {
    let title = params.get("title").and_then(Value::as_str).unwrap_or("").trim();
    let artist = params.get("artist").and_then(Value::as_str).unwrap_or("").trim();
    let query = if artist.is_empty() {
        title.to_string()
    } else {
        format!("{artist} - {title}")
    };
    if query.is_empty() {
        return;
    }
    let configured = params.get("binary").and_then(Value::as_str).unwrap_or("");
    let binary = resolve_ytdlp_binary(configured);
    let search_arg = format!("ytsearch1:{query}");
    let out = match Command::new(&binary)
        .args(["--flat-playlist", "--dump-single-json", "--no-warnings", &search_arg])
        .output()
    {
        Ok(o) if o.status.success() => o,
        _ => {
            let _ = tx.send(PluginHostEvent::Status {
                plugin_id: "youtube".to_string(),
                message: format!("Could not resolve stream for {query}"),
                tone: Tone::Error,
            });
            return;
        }
    };
    let Ok(json) = serde_json::from_slice::<Value>(&out.stdout) else {
        return;
    };
    let items = parse_ytdlp_search_json(&json);
    let Some(first) = items.into_iter().next() else {
        let _ = tx.send(PluginHostEvent::Status {
            plugin_id: "youtube".to_string(),
            message: format!("No YouTube match found for {query}"),
            tone: Tone::Warning,
        });
        return;
    };
    let play_params = serde_json::json!({
        "provider": "YouTube",
        "id": first.id,
        "title": if title.is_empty() { first.title } else { title.to_string() },
        "artist": if artist.is_empty() { first.artist } else { artist.to_string() },
        "duration_ms": first.duration_ms,
        "binary": configured,
        "cache_dir": params.get("cache_dir").and_then(Value::as_str).unwrap_or(""),
    });
    run_online_play(client, &play_params, tx).await;
}

fn run_online_youtube_prefetch(params: &Value) {
    let title = params.get("title").and_then(Value::as_str).unwrap_or("").trim();
    let artist = params.get("artist").and_then(Value::as_str).unwrap_or("").trim();
    let query = if artist.is_empty() {
        title.to_string()
    } else {
        format!("{artist} - {title}")
    };
    if query.is_empty() {
        return;
    }
    let configured = params.get("binary").and_then(Value::as_str).unwrap_or("");
    let binary = resolve_ytdlp_binary(configured);
    let cache_dir = params
        .get("cache_dir")
        .and_then(Value::as_str)
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("sonarium-stream-cache"));
    let _ = fs::create_dir_all(&cache_dir);
    let search_arg = format!("ytsearch1:{query}");
    let Ok(out) = Command::new(&binary)
        .args(["--flat-playlist", "--dump-single-json", "--no-warnings", &search_arg])
        .output()
    else {
        return;
    };
    if !out.status.success() {
        return;
    }
    let Ok(json) = serde_json::from_slice::<Value>(&out.stdout) else {
        return;
    };
    let Some(first) = parse_ytdlp_search_json(&json).into_iter().next() else {
        return;
    };
    let safe_id = sanitize_cache_id(&first.id);
    let prefix = format!("yt_{safe_id}");
    if find_cached_file(&cache_dir, &prefix).is_some() {
        return;
    }
    let out_template = cache_dir
        .join(format!("{prefix}.%(ext)s"))
        .to_string_lossy()
        .to_string();
    let watch_url = format!("https://www.youtube.com/watch?v={}", first.id);
    let _ = Command::new(&binary)
        .args([
            "-f",
            "bestaudio[ext=m4a]/bestaudio[ext=mp3]/bestaudio[ext=ogg]/bestaudio",
            "-o",
            &out_template,
            "--no-playlist",
            "--no-warnings",
            &watch_url,
        ])
        .output();
}

fn run_backup_export(params: &Value, tx: &Sender<PluginHostEvent>) {
    let data_dir = params
        .get("data_dir")
        .and_then(Value::as_str)
        .map(PathBuf::from);
    let passphrase = params
        .get("passphrase")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    let Some(data_dir) = data_dir else {
        return;
    };
    if passphrase.len() < 4 {
        let _ = tx.send(PluginHostEvent::Status {
            plugin_id: "backup".to_string(),
            message: "Enter a passphrase (at least 4 characters) to encrypt the backup".to_string(),
            tone: Tone::Warning,
        });
        return;
    }
    let (zip_bytes, info) = match sonarium_core::backup::create_archive(&data_dir) {
        Ok(res) => res,
        Err(err) => {
            let _ = tx.send(PluginHostEvent::Status {
                plugin_id: "backup".to_string(),
                message: format!("Backup failed: {err}"),
                tone: Tone::Error,
            });
            return;
        }
    };
    let encrypted = match sonarium_core::backup::encrypt(passphrase, &zip_bytes) {
        Ok(b) => b,
        Err(err) => {
            let _ = tx.send(PluginHostEvent::Status {
                plugin_id: "backup".to_string(),
                message: format!("Encryption failed: {err}"),
                tone: Tone::Error,
            });
            return;
        }
    };
    let dest_dir = std::env::var_os("HOME")
        .map(|h| PathBuf::from(h).join("Downloads"))
        .unwrap_or_else(|| data_dir.clone());
    let _ = fs::create_dir_all(&dest_dir);
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let dest = dest_dir.join(format!("sonarium-backup-{stamp}.snrb"));
    match fs::write(&dest, &encrypted) {
        Ok(()) => {
            let _ = tx.send(PluginHostEvent::Status {
                plugin_id: "backup".to_string(),
                message: format!(
                    "Encrypted backup saved ({} files, {} KB) → {}",
                    info.files,
                    encrypted.len() / 1024,
                    dest.display()
                ),
                tone: Tone::Success,
            });
        }
        Err(err) => {
            let _ = tx.send(PluginHostEvent::Status {
                plugin_id: "backup".to_string(),
                message: format!("Could not write backup: {err}"),
                tone: Tone::Error,
            });
        }
    }
}

async fn run_online_archive_search(
    client: &reqwest::Client,
    params: &Value,
    tx: &Sender<PluginHostEvent>,
) {
    let query = params
        .get("query")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    if query.is_empty() {
        return;
    }
    let clean = query.replace(['"', '\\'], " ");
    let q = format!(
        "(title:(\"{clean}\") OR creator:(\"{clean}\")) AND (mediatype:audio OR mediatype:etree)"
    );
    let Ok(mut url) = url::Url::parse("https://archive.org/advancedsearch.php") else {
        return;
    };
    url.query_pairs_mut()
        .append_pair("q", &q)
        .append_pair("fl[]", "identifier")
        .append_pair("fl[]", "title")
        .append_pair("fl[]", "creator")
        .append_pair("rows", "12")
        .append_pair("page", "1")
        .append_pair("output", "json");

    let json: Value = match client.get(url).send().await {
        Ok(r) => match r.json().await {
            Ok(v) => v,
            Err(err) => {
                let _ = tx.send(PluginHostEvent::Status {
                    plugin_id: "archive.org".to_string(),
                    message: format!("Invalid archive.org response: {err}"),
                    tone: Tone::Error,
                });
                let _ = tx.send(PluginHostEvent::OnlineResults {
                    provider: "archive.org".to_string(),
                    items: Vec::new(),
                });
                return;
            }
        },
        Err(err) => {
            let _ = tx.send(PluginHostEvent::Status {
                plugin_id: "archive.org".to_string(),
                message: format!("archive.org search failed: {}", err.without_url()),
                tone: Tone::Error,
            });
            let _ = tx.send(PluginHostEvent::OnlineResults {
                provider: "archive.org".to_string(),
                items: Vec::new(),
            });
            return;
        }
    };

    let items: Vec<OnlineTrack> = json
        .pointer("/response/docs")
        .and_then(Value::as_array)
        .map(|docs| {
            docs.iter()
                .filter_map(|doc| {
                    let id = doc.get("identifier")?.as_str()?.trim().to_string();
                    if id.is_empty() {
                        return None;
                    }
                    let title = doc
                        .get("title")
                        .and_then(Value::as_str)
                        .unwrap_or(&id)
                        .trim()
                        .to_string();
                    let artist = match doc.get("creator") {
                        Some(Value::String(s)) => s.trim().to_string(),
                        Some(Value::Array(arr)) => arr
                            .first()
                            .and_then(Value::as_str)
                            .unwrap_or("Internet Archive")
                            .trim()
                            .to_string(),
                        _ => "Internet Archive".to_string(),
                    };
                    Some(OnlineTrack {
                        provider: "archive.org".to_string(),
                        id,
                        title,
                        artist,
                        duration_ms: 0,
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    let _ = tx.send(PluginHostEvent::OnlineResults {
        provider: "archive.org".to_string(),
        items,
    });
}

async fn run_online_play(
    client: &reqwest::Client,
    params: &Value,
    tx: &Sender<PluginHostEvent>,
) {
    let provider = params
        .get("provider")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    let id = params.get("id").and_then(Value::as_str).unwrap_or("").trim();
    let title = params
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or(id)
        .to_string();
    let artist = params
        .get("artist")
        .and_then(Value::as_str)
        .unwrap_or(provider)
        .to_string();
    let hint_duration_ms = params
        .get("duration_ms")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let cache_dir = params
        .get("cache_dir")
        .and_then(Value::as_str)
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("sonarium-stream-cache"));

    if id.is_empty() {
        return;
    }
    if let Err(err) = fs::create_dir_all(&cache_dir) {
        let _ = tx.send(PluginHostEvent::Status {
            plugin_id: provider.to_string(),
            message: format!("Failed to create stream cache dir: {err}"),
            tone: Tone::Error,
        });
        return;
    }

    let safe_id = sanitize_cache_id(id);

    if provider == "YouTube" {
        let prefix = format!("yt_{safe_id}");
        if let Some(cached) = find_cached_file(&cache_dir, &prefix) {
            let duration_ms = if hint_duration_ms > 0 {
                hint_duration_ms
            } else {
                probe_duration_ms(&cached)
            };
            let _ = tx.send(PluginHostEvent::StreamFileReady {
                title,
                artist,
                album: "YouTube".to_string(),
                path: cached,
                duration_ms,
            });
            return;
        }

        if let Err(err) = sonarium_core::offline::check_network() {
            let _ = tx.send(PluginHostEvent::Status {
                plugin_id: "youtube".to_string(),
                message: err,
                tone: Tone::Warning,
            });
            return;
        }

        let configured = params.get("binary").and_then(Value::as_str).unwrap_or("");
        let binary = resolve_ytdlp_binary(configured);
        let out_template = cache_dir
            .join(format!("{prefix}.%(ext)s"))
            .to_string_lossy()
            .to_string();
        let watch_url = format!("https://www.youtube.com/watch?v={id}");

        let _ = tx.send(PluginHostEvent::Status {
            plugin_id: "youtube".to_string(),
            message: format!("Buffering YouTube audio: {title}…"),
            tone: Tone::Info,
        });

        let out = match Command::new(&binary)
            .args([
                "-f",
                "bestaudio[ext=m4a]/bestaudio[ext=mp3]/bestaudio[ext=ogg]/bestaudio",
                "-o",
                &out_template,
                "--no-playlist",
                "--no-warnings",
                &watch_url,
            ])
            .output()
        {
            Ok(o) => o,
            Err(err) => {
                let _ = tx.send(PluginHostEvent::Status {
                    plugin_id: "youtube".to_string(),
                    message: format!("Could not run yt-dlp: {err}"),
                    tone: Tone::Error,
                });
                return;
            }
        };

        if !out.status.success() {
            let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
            let _ = tx.send(PluginHostEvent::Status {
                plugin_id: "youtube".to_string(),
                message: format!("YouTube stream failed: {stderr}"),
                tone: Tone::Error,
            });
            return;
        }

        let Some(path) = find_cached_file(&cache_dir, &prefix) else {
            let _ = tx.send(PluginHostEvent::Status {
                plugin_id: "youtube".to_string(),
                message: "yt-dlp finished but no playable audio file was found (m4a/mp3/ogg/opus)"
                    .to_string(),
                tone: Tone::Error,
            });
            return;
        };

        let duration_ms = if hint_duration_ms > 0 {
            hint_duration_ms
        } else {
            probe_duration_ms(&path)
        };
        let _ = tx.send(PluginHostEvent::StreamFileReady {
            title,
            artist,
            album: "YouTube".to_string(),
            path,
            duration_ms,
        });
        return;
    }

    if provider == "archive.org" {
        let prefix = format!("archive_{safe_id}");
        if let Some(cached) = find_cached_file(&cache_dir, &prefix) {
            let duration_ms = probe_duration_ms(&cached);
            let _ = tx.send(PluginHostEvent::StreamFileReady {
                title,
                artist,
                album: "archive.org".to_string(),
                path: cached,
                duration_ms,
            });
            return;
        }

        if let Err(err) = sonarium_core::offline::check_network() {
            let _ = tx.send(PluginHostEvent::Status {
                plugin_id: "archive.org".to_string(),
                message: err,
                tone: Tone::Warning,
            });
            return;
        }

        let meta_url = format!("https://archive.org/metadata/{id}");
        let json: Value = match client.get(&meta_url).send().await {
            Ok(r) => match r.json().await {
                Ok(v) => v,
                Err(err) => {
                    let _ = tx.send(PluginHostEvent::Status {
                        plugin_id: "archive.org".to_string(),
                        message: format!("Metadata parse error: {err}"),
                        tone: Tone::Error,
                    });
                    return;
                }
            },
            Err(err) => {
                let _ = tx.send(PluginHostEvent::Status {
                    plugin_id: "archive.org".to_string(),
                    message: format!("Metadata fetch failed: {}", err.without_url()),
                    tone: Tone::Error,
                });
                return;
            }
        };

        let files = json
            .get("files")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();

        let mut best: Option<(u8, String, &'static str)> = None;
        for f in files {
            let Some(name) = f.get("name").and_then(Value::as_str) else {
                continue;
            };
            let lower = name.to_ascii_lowercase();
            let (rank, ext) = if lower.ends_with(".mp3") {
                (1, "mp3")
            } else if lower.ends_with(".ogg") {
                (2, "ogg")
            } else if lower.ends_with(".flac") {
                (3, "flac")
            } else if lower.ends_with(".m4a") {
                (4, "m4a")
            } else if lower.ends_with(".wav") {
                (5, "wav")
            } else {
                continue;
            };
            let size_bytes = f
                .get("size")
                .and_then(|v| {
                    v.as_str()
                        .and_then(|s| s.parse::<u64>().ok())
                        .or_else(|| v.as_u64())
                })
                .unwrap_or(0);
            if size_bytes > 50 * 1024 * 1024 {
                continue;
            }
            if best.as_ref().is_none_or(|(best_rank, _, _)| rank < *best_rank) {
                best = Some((rank, name.to_string(), ext));
            }
        }

        let Some((_, filename, ext)) = best else {
            let _ = tx.send(PluginHostEvent::Status {
                plugin_id: "archive.org".to_string(),
                message: format!("No playable audio file found in {id}"),
                tone: Tone::Error,
            });
            return;
        };

        let Ok(mut download_url) =
            url::Url::parse(&format!("https://archive.org/download/{id}/"))
        else {
            return;
        };
        if let Ok(mut segs) = download_url.path_segments_mut() {
            segs.pop_if_empty();
            for part in filename.split('/') {
                segs.push(part);
            }
        }

        let _ = tx.send(PluginHostEvent::Status {
            plugin_id: "archive.org".to_string(),
            message: format!("Buffering archive.org audio: {filename}…"),
            tone: Tone::Info,
        });

        let bytes = match client.get(download_url).send().await {
            Ok(resp) if resp.status().is_success() => match resp.bytes().await {
                Ok(b) => b,
                Err(err) => {
                    let _ = tx.send(PluginHostEvent::Status {
                        plugin_id: "archive.org".to_string(),
                        message: format!("Stream read failed: {}", err.without_url()),
                        tone: Tone::Error,
                    });
                    return;
                }
            },
            Ok(resp) => {
                let _ = tx.send(PluginHostEvent::Status {
                    plugin_id: "archive.org".to_string(),
                    message: format!("archive.org returned HTTP {}", resp.status().as_u16()),
                    tone: Tone::Error,
                });
                return;
            }
            Err(err) => {
                let _ = tx.send(PluginHostEvent::Status {
                    plugin_id: "archive.org".to_string(),
                    message: format!("Stream download failed: {}", err.without_url()),
                    tone: Tone::Error,
                });
                return;
            }
        };

        let final_path = cache_dir.join(format!("{prefix}.{ext}"));
        let part_path = cache_dir.join(format!("{prefix}.{ext}.part"));
        if let Err(err) = fs::write(&part_path, &bytes).and_then(|_| fs::rename(&part_path, &final_path)) {
            let _ = tx.send(PluginHostEvent::Status {
                plugin_id: "archive.org".to_string(),
                message: format!("Failed to cache stream: {err}"),
                tone: Tone::Error,
            });
            return;
        }
        let duration_ms = probe_duration_ms(&final_path);
        let _ = tx.send(PluginHostEvent::StreamFileReady {
            title,
            artist,
            album: "archive.org".to_string(),
            path: final_path,
            duration_ms,
        });
    }
}

fn parse_lrclib_entry(entry: &Value, key: &str, fallback_title: &str, fallback_artist: &str) -> Option<LyricsDocument> {
    let title = entry
        .get("trackName")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(fallback_title)
        .to_string();
    let artist = entry
        .get("artistName")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(fallback_artist)
        .to_string();

    if entry.get("instrumental").and_then(Value::as_bool) == Some(true) {
        return Some(LyricsDocument {
            key: key.to_string(),
            title,
            artist,
            source: "LRCLIB".to_string(),
            kind: LyricsKind::Instrumental,
            lines: Vec::new(),
        });
    }

    if let Some(synced) = entry.get("syncedLyrics").and_then(Value::as_str) {
        if !synced.trim().is_empty() {
            let (kind, lines) = parse_lrc(synced);
            if !lines.is_empty() {
                return Some(LyricsDocument {
                    key: key.to_string(),
                    title,
                    artist,
                    source: "LRCLIB (synced)".to_string(),
                    kind,
                    lines,
                });
            }
        }
    }

    if let Some(plain) = entry.get("plainLyrics").and_then(Value::as_str) {
        if !plain.trim().is_empty() {
            let (_, lines) = parse_lrc(plain);
            if !lines.is_empty() {
                return Some(LyricsDocument {
                    key: key.to_string(),
                    title,
                    artist,
                    source: "LRCLIB (plain)".to_string(),
                    kind: LyricsKind::Plain,
                    lines,
                });
            }
        }
    }

    None
}

async fn run_lyrics_fetch(
    client: &reqwest::Client,
    params: &Value,
    tx: &Sender<PluginHostEvent>,
) {
    let key = params.get("key").and_then(Value::as_str).unwrap_or("").to_string();
    let title = params.get("title").and_then(Value::as_str).unwrap_or("").trim().to_string();
    let artist = params.get("artist").and_then(Value::as_str).unwrap_or("").trim().to_string();
    let album = params.get("album").and_then(Value::as_str).unwrap_or("").trim().to_string();
    let duration_s = params.get("duration_ms").and_then(Value::as_u64).unwrap_or(0) / 1000;
    let force_refresh = params.get("force").and_then(Value::as_bool).unwrap_or(false);
    let track_path = params.get("track_path").and_then(Value::as_str).map(PathBuf::from);
    let data_dir = params
        .get("data_dir")
        .and_then(Value::as_str)
        .map(PathBuf::from);

    if title.is_empty() {
        let _ = tx.send(PluginHostEvent::LyricsLoaded {
            key,
            document: None,
            error: Some("No track title to look up".to_string()),
        });
        return;
    }

    // check local first
    if !force_refresh {
        if let Some(ref path) = track_path {
            if let Some(doc) = load_local_lyrics(path, &artist, &title) {
                let _ = tx.send(PluginHostEvent::LyricsLoaded {
                    key,
                    document: Some(doc),
                    error: None,
                });
                return;
            }
        }
        if let Some(ref dir) = data_dir {
            if let Some(doc) = load_cached_lyrics(dir, &key) {
                let _ = tx.send(PluginHostEvent::LyricsLoaded {
                    key,
                    document: Some(doc),
                    error: None,
                });
                return;
            }
        }
    }

    if sonarium_core::offline::is_strict_offline() {
        let _ = tx.send(PluginHostEvent::LyricsLoaded {
            key,
            document: None,
            error: Some("Offline mode: no local or cached lyrics found".to_string()),
        });
        return;
    }

    // lrclib exact
    let clean_artist = if artist.eq_ignore_ascii_case("unknown artist") {
        ""
    } else {
        artist.as_str()
    };
    let mut found: Option<LyricsDocument> = None;

    if !clean_artist.is_empty() {
        if let Ok(mut url) = url::Url::parse("https://lrclib.net/api/get") {
            {
                let mut pairs = url.query_pairs_mut();
                pairs.append_pair("track_name", &title);
                pairs.append_pair("artist_name", clean_artist);
                if !album.is_empty()
                    && !album.eq_ignore_ascii_case("unknown album")
                    && !album.eq_ignore_ascii_case("youtube")
                    && !album.eq_ignore_ascii_case("archive.org")
                {
                    pairs.append_pair("album_name", &album);
                }
                if duration_s > 0 {
                    pairs.append_pair("duration", &duration_s.to_string());
                }
            }
            if let Ok(resp) = client.get(url).send().await {
                if resp.status().is_success() {
                    if let Ok(json) = resp.json::<Value>().await {
                        found = parse_lrclib_entry(&json, &key, &title, &artist);
                    }
                }
            }
        }
    }

    // lrclib search fallback if
    if found.is_none() {
        let query = if clean_artist.is_empty() {
            title.clone()
        } else {
            format!("{clean_artist} {title}")
        };
        if let Ok(mut url) = url::Url::parse("https://lrclib.net/api/search") {
            url.query_pairs_mut().append_pair("q", &query);
            match client.get(url).send().await {
                Ok(resp) if resp.status().is_success() => {
                    if let Ok(Value::Array(arr)) = resp.json::<Value>().await {
                        let mut best_plain: Option<LyricsDocument> = None;
                        for entry in &arr {
                            if let Some(doc) = parse_lrclib_entry(entry, &key, &title, &artist) {
                                if doc.kind == LyricsKind::Synced {
                                    found = Some(doc);
                                    break;
                                }
                                if best_plain.is_none() {
                                    best_plain = Some(doc);
                                }
                            }
                        }
                        if found.is_none() {
                            found = best_plain;
                        }
                    }
                }
                Ok(_) => {}
                Err(err) => {
                    let _ = tx.send(PluginHostEvent::LyricsLoaded {
                        key,
                        document: None,
                        error: Some(format!("LRCLIB lookup failed: {}", err.without_url())),
                    });
                    return;
                }
            }
        }
    }

    // netease backup (sometimes returns pureMusic)
    if found.is_none() {
        found = fetch_netease_lyrics(client, &key, &title, clean_artist).await;
    }

    // last resort lyrics.ovh
    if found.is_none() && !clean_artist.is_empty() {
        found = fetch_lyrics_ovh(client, &key, &title, clean_artist).await;
    }

    if let Some(ref doc) = found {
        if let Some(ref dir) = data_dir {
            save_cached_lyrics(dir, doc);
        }
    }

    let _ = tx.send(PluginHostEvent::LyricsLoaded {
        key,
        document: found,
        error: None,
    });
}

async fn fetch_netease_lyrics(
    client: &reqwest::Client,
    key: &str,
    title: &str,
    artist: &str,
) -> Option<LyricsDocument> {
    let query = if artist.is_empty() {
        title.to_string()
    } else {
        format!("{artist} {title}")
    };
    let mut search_url = url::Url::parse("https://music.163.com/api/search/get").ok()?;
    search_url
        .query_pairs_mut()
        .append_pair("s", &query)
        .append_pair("type", "1")
        .append_pair("limit", "3");
    let search_resp = client
        .get(search_url)
        .header("Referer", "https://music.163.com/")
        .timeout(Duration::from_secs(8))
        .send()
        .await
        .ok()?;
    if !search_resp.status().is_success() {
        return None;
    }
    let search_json: Value = search_resp.json().await.ok()?;
    let song_id = search_json
        .pointer("/result/songs/0/id")
        .and_then(Value::as_i64)?;

    let mut lyr_url = url::Url::parse("https://music.163.com/api/song/lyric").ok()?;
    lyr_url
        .query_pairs_mut()
        .append_pair("id", &song_id.to_string())
        .append_pair("lv", "1")
        .append_pair("tv", "-1");
    let lyr_resp = client
        .get(lyr_url)
        .header("Referer", "https://music.163.com/")
        .timeout(Duration::from_secs(8))
        .send()
        .await
        .ok()?;
    if !lyr_resp.status().is_success() {
        return None;
    }
    let lyr_json: Value = lyr_resp.json().await.ok()?;
    if lyr_json.get("nolyric").and_then(Value::as_bool) == Some(true)
        || lyr_json.get("pureMusic").and_then(Value::as_bool) == Some(true)
    {
        return Some(LyricsDocument {
            key: key.to_string(),
            title: title.to_string(),
            artist: artist.to_string(),
            source: "NetEase".to_string(),
            kind: LyricsKind::Instrumental,
            lines: Vec::new(),
        });
    }
    let lrc = lyr_json.pointer("/lrc/lyric").and_then(Value::as_str)?;
    let (kind, lines) = parse_lrc(lrc);
    if lines.is_empty() {
        return None;
    }
    Some(LyricsDocument {
        key: key.to_string(),
        title: title.to_string(),
        artist: artist.to_string(),
        source: if kind == LyricsKind::Synced {
            "NetEase (synced)".to_string()
        } else {
            "NetEase (plain)".to_string()
        },
        kind,
        lines,
    })
}

async fn fetch_lyrics_ovh(
    client: &reqwest::Client,
    key: &str,
    title: &str,
    artist: &str,
) -> Option<LyricsDocument> {
    let mut url = url::Url::parse("https://api.lyrics.ovh/v1/").ok()?;
    {
        let mut segs = url.path_segments_mut().ok()?;
        segs.pop_if_empty();
        segs.push(artist);
        segs.push(title);
    }
    let resp = client
        .get(url)
        .timeout(Duration::from_secs(8))
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let json: Value = resp.json().await.ok()?;
    let raw = json.get("lyrics").and_then(Value::as_str)?;
    let cleaned = raw
        .strip_prefix("Paroles de la chanson")
        .and_then(|rest| rest.split_once('\n').map(|(_, tail)| tail))
        .unwrap_or(raw)
        .trim();
    if cleaned.is_empty() {
        return None;
    }
    let (_, lines) = parse_lrc(cleaned);
    if lines.is_empty() {
        return None;
    }
    Some(LyricsDocument {
        key: key.to_string(),
        title: title.to_string(),
        artist: artist.to_string(),
        source: "lyrics.ovh (plain)".to_string(),
        kind: LyricsKind::Plain,
        lines,
    })
}

async fn run_metadata_enrich(
    client: &reqwest::Client,
    params: &Value,
    tx: &Sender<PluginHostEvent>,
) {
    let Some(path_str) = params.get("path").and_then(Value::as_str) else {
        return;
    };
    let path = PathBuf::from(path_str);
    let title = params.get("title").and_then(Value::as_str).unwrap_or("").trim();
    let artist = params.get("artist").and_then(Value::as_str).unwrap_or("").trim();
    let data_dir = params
        .get("data_dir")
        .and_then(Value::as_str)
        .map(PathBuf::from);
    if title.is_empty() {
        return;
    }

    let clean_artist = if artist.eq_ignore_ascii_case("unknown artist") {
        ""
    } else {
        artist
    };
    let term = if clean_artist.is_empty() {
        title.to_string()
    } else {
        format!("{clean_artist} {title}")
    };

    let Ok(mut url) = url::Url::parse("https://itunes.apple.com/search") else {
        return;
    };
    url.query_pairs_mut()
        .append_pair("media", "music")
        .append_pair("entity", "song")
        .append_pair("limit", "1")
        .append_pair("term", &term);

    let json: Value = match client.get(url).send().await {
        Ok(resp) if resp.status().is_success() => match resp.json().await {
            Ok(v) => v,
            Err(_) => return,
        },
        _ => return,
    };

    let Some(entry) = json
        .get("results")
        .and_then(Value::as_array)
        .and_then(|arr| arr.first())
    else {
        return;
    };

    let mut ov = MetadataOverride {
        title: entry
            .get("trackName")
            .and_then(Value::as_str)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty()),
        artist: entry
            .get("artistName")
            .and_then(Value::as_str)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty()),
        album: entry
            .get("collectionName")
            .and_then(Value::as_str)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty()),
        genre: entry
            .get("primaryGenreName")
            .and_then(Value::as_str)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty()),
        year: entry
            .get("releaseDate")
            .and_then(Value::as_str)
            .and_then(|s| s.get(..4))
            .and_then(|y| y.parse::<u32>().ok()),
        artwork_path: None,
    };

    if let (Some(dir), Some(art_url)) = (
        data_dir,
        entry.get("artworkUrl100").and_then(Value::as_str),
    ) {
        let hi_res = art_url.replace("100x100bb", "600x600bb");
        if let Ok(resp) = client.get(&hi_res).send().await {
            if resp.status().is_success() {
                if let Ok(bytes) = resp.bytes().await {
                    let cache = ArtworkCache::new(dir.join("artwork"));
                    ov.artwork_path = cache.store(&bytes);
                }
            }
        }
    }

    let _ = tx.send(PluginHostEvent::MetadataEnriched {
        path,
        override_data: ov,
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_ytdlp_search_json_extracts_entries() {
        let sample = serde_json::json!({
            "entries": [
                {
                    "id": "K0HSD_i2DvA",
                    "title": "Daft Punk - Around The World",
                    "channel": "Daft Punk",
                    "duration": 241.0
                },
                {
                    "id": "abc123",
                    "title": "Live Session",
                    "uploader": "Indie Channel",
                    "duration": 185.5
                },
                {
                    "id": "",
                    "title": "Empty ID should be skipped"
                }
            ]
        });
        let tracks = parse_ytdlp_search_json(&sample);
        assert_eq!(tracks.len(), 2);
        assert_eq!(tracks[0].provider, "YouTube");
        assert_eq!(tracks[0].id, "K0HSD_i2DvA");
        assert_eq!(tracks[0].artist, "Daft Punk");
        assert_eq!(tracks[0].duration_ms, 241_000);
        assert_eq!(tracks[1].artist, "Indie Channel");
        assert_eq!(tracks[1].duration_ms, 185_500);
    }

    #[test]
    fn sanitize_cache_id_strips_unsafe_chars() {
        assert_eq!(sanitize_cache_id("../../etc/passwd"), "______etc_passwd");
        assert_eq!(sanitize_cache_id("K0HSD_i2DvA"), "K0HSD_i2DvA");
        assert_eq!(sanitize_cache_id(""), "track");
    }
}
