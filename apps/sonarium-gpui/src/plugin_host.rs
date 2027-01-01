
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use lofty::prelude::AudioFile;
use serde_json::{json, Value};
use sonarium_plugin_ui::{ActionKind, Tone, UiListItem, UiRowAction};
use sonarium_plugins::monochrome;

use crate::library::{desktop_data_dir, ArtworkCache};
use crate::lyrics::{
    build_lyrics_target, clean_artist_for_lookup, clean_title_for_ovh, load_cached_lyrics,
    load_local_lyrics, matches_target, parse_lrc, parse_plain_lyrics, pick_best_match,
    rank_matches, save_cached_lyrics, LyricsDocument, LyricsKind, MatchCandidate,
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OnlineAlbum {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub year: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RegistryThemeEntry {
    pub id: String,
    pub name: String,
    pub author: String,
    pub description: String,
    pub path: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RegistryPluginEntry {
    pub id: String,
    pub name: String,
    pub author: String,
    pub description: String,
    pub version: String,
    pub categories: Vec<String>,
    pub download_url: Option<String>,
    pub sha256: Option<String>,
}

const REGISTRY_PUBLIC_KEY: &str =
    "623c15afe670df834582954ee7e3f670b022fa6d22ccaa6dc0f7bc20490172a8";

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
        generation: u64,
    },
    StreamCandidates {
        key: String,
        title: String,
        artist: String,
        items: Vec<OnlineTrack>,
    },
    OnlineArtistLoaded {
        artist: String,
        albums: Vec<OnlineAlbum>,
        top_tracks: Vec<OnlineTrack>,
    },
    OnlineAlbumLoaded {
        album: String,
        artist: String,
        tracks: Vec<OnlineTrack>,
    },
    StreamReady {
        title: String,
        artist: String,
        album: String,
        bytes: Vec<u8>,
    },
    StreamFileReady {
        gen: u64,
        provider: String,
        title: String,
        artist: String,
        album: String,
        path: PathBuf,
        duration_ms: u64,
        artwork_path: Option<PathBuf>,
    },
    StreamFailed {
        gen: u64,
        provider: String,
        title: String,
        artist: String,
        error: String,
    },
    SpotifyPlaylist {
        name: String,
        tracks: Vec<(String, String)>,
    },
    LyricsLoaded {
        key: String,
        request_id: u64,
        document: Option<LyricsDocument>,
        error: Option<String>,
    },
    MetadataEnriched {
        path: PathBuf,
        override_data: MetadataOverride,
    },
    TrackDownloaded {
        title: String,
        artist: String,
        path: PathBuf,
    },
    PlaylistTrackDownloaded {
        playlist_id: String,
        title: String,
        artist: String,
        path: PathBuf,
    },
    BackupRestored {
        summary: String,
    },
    ThemeRegistryLoaded {
        items: Vec<RegistryThemeEntry>,
    },
    ThemeInstalled {
        name: String,
    },
    PluginRegistryLoaded {
        verified: bool,
        items: Vec<RegistryPluginEntry>,
    },
    PluginInstalled {
        name: String,
    },
    PluginUninstalled {
        id: String,
    },
    DialogPicked {
        purpose: String,
        path: PathBuf,
    },
}

struct WorkItem {
    plugin_id: String,
    method: String,
    params: Value,
}

pub struct PluginHost {
    tx: Sender<WorkItem>,
    lyrics_tx: Sender<WorkItem>,
    rx: Receiver<PluginHostEvent>,
}

impl PluginHost {
    pub fn new() -> Self {
        let (work_tx, work_rx) = mpsc::channel::<WorkItem>();
        let (lyrics_tx, lyrics_rx) = mpsc::channel::<WorkItem>();
        let (event_tx, event_rx) = mpsc::channel::<PluginHostEvent>();
        let lyrics_event_tx = event_tx.clone();
        spawn_connectivity_monitor();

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

        thread::Builder::new()
            .name("sonarium-lyrics-host".to_string())
            .spawn(move || {
                let rt = tokio::runtime::Builder::new_multi_thread()
                    .worker_threads(2)
                    .enable_all()
                    .build()
                    .expect("tokio lyrics runtime");
                let client = sonarium_core::net::http_client_builder()
                    .connect_timeout(Duration::from_secs(12))
                    .timeout(Duration::from_secs(30))
                    .user_agent("Sonarium-GPUI/0.1")
                    .build()
                    .expect("http client");

                while let Ok(item) = lyrics_rx.recv() {
                    let event_tx = lyrics_event_tx.clone();
                    let client = client.clone();
                    rt.spawn(async move {
                        handle_command(&client, &item, &event_tx).await;
                    });
                }
            })
            .expect("spawn lyrics host thread");

        Self {
            tx: work_tx,
            lyrics_tx,
            rx: event_rx,
        }
    }

    pub fn enqueue(&self, plugin_id: String, method: String, params: Value) {
        let item = WorkItem {
            plugin_id,
            method: method.clone(),
            params,
        };
        if method == "lyrics.fetch" {
            let _ = self.lyrics_tx.send(item);
        } else {
            let _ = self.tx.send(item);
        }
    }

    pub fn poll(&self) -> Vec<PluginHostEvent> {
        let mut out = Vec::new();
        while let Ok(ev) = self.rx.try_recv() {
            out.push(ev);
        }
        out
    }
}

fn spawn_connectivity_monitor() {
    let _ = thread::Builder::new()
        .name("sonarium-connectivity".to_string())
        .spawn(|| {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("connectivity runtime");
            loop {
                let online = rt.block_on(sonarium_core::offline::probe_online());
                if sonarium_core::offline::set_online(online) {
                    log::info!(
                        "[offline] connectivity {}",
                        if online { "restored" } else { "lost" }
                    );
                }
                thread::sleep(Duration::from_secs(if online { 20 } else { 5 }));
            }
        });
}

fn params_generation(params: &Value) -> u64 {
    params
        .get("generation")
        .and_then(Value::as_u64)
        .unwrap_or(0)
}

fn requires_network(method: &str) -> bool {
    matches!(
        method,
        "archive.search"
            | "archive.resolve"
            | "online.search"
            | "online.youtube.search"
            | "online.youtube.play_query"
            | "stream.play_query"
            | "online.youtube.prefetch"
            | "online.archive.search"
            | "online.download"
            | "stream.candidates"
            | "monochrome.search"
            | "monochrome.play"
            | "monochrome.play_query"
            | "monochrome.report"
            | "online.artist.browse"
            | "online.album.browse"
            | "playlist.import_url"
            | "playlist.download_all"
            | "metadata.enrich"
            | "spotify.import"
            | "ytdlp.install"
            | "monochrome.test"
            | "registry.fetch_themes"
            | "registry.install_theme"
            | "registry.fetch_plugins"
            | "registry.install_plugin"
            | "sync.connect"
            | "sync.run"
    )
}

/// Events that clear UI spinners/loading flags and show an honest warning when
/// a network command is rejected before any request is attempted.
fn offline_failure_events(item: &WorkItem, message: String) -> Vec<PluginHostEvent> {
    let mut events = vec![PluginHostEvent::Status {
        plugin_id: item.plugin_id.clone(),
        message,
        tone: Tone::Warning,
    }];
    let params = &item.params;
    let title = params.get("title").and_then(Value::as_str).unwrap_or("").trim();
    let artist = params.get("artist").and_then(Value::as_str).unwrap_or("").trim();
    match item.method.as_str() {
        "online.search" | "online.youtube.search" | "online.archive.search" => {
            events.push(PluginHostEvent::OnlineResults {
                provider: item.plugin_id.clone(),
                items: Vec::new(),
                generation: params_generation(params),
            });
        }
        "online.artist.browse" => {
            events.push(PluginHostEvent::OnlineArtistLoaded {
                artist: artist.to_string(),
                albums: Vec::new(),
                top_tracks: Vec::new(),
            });
        }
        "online.album.browse" => {
            let album = params.get("album").and_then(Value::as_str).unwrap_or("").trim();
            events.push(PluginHostEvent::OnlineAlbumLoaded {
                album: album.to_string(),
                artist: artist.to_string(),
                tracks: Vec::new(),
            });
        }
        "stream.candidates" => {
            events.push(PluginHostEvent::StreamCandidates {
                key: crate::stream_overrides::track_key(artist, title),
                title: title.to_string(),
                artist: artist.to_string(),
                items: Vec::new(),
            });
        }
        "registry.fetch_themes" => {
            events.push(PluginHostEvent::ThemeRegistryLoaded { items: Vec::new() });
        }
        "registry.fetch_plugins" => {
            events.push(PluginHostEvent::PluginRegistryLoaded {
                verified: false,
                items: Vec::new(),
            });
        }
        _ => {}
    }
    events
}

async fn handle_command(
    client: &reqwest::Client,
    item: &WorkItem,
    tx: &Sender<PluginHostEvent>,
) {
    // offline check before hitting net
    if requires_network(&item.method) {
        if let Err(err) = sonarium_core::offline::check_network() {
            for event in offline_failure_events(item, err.clone()) {
                let _ = tx.send(event);
            }
            if item.method.as_str() == "stream.play_query" {
                send_stream_failed(
                    tx,
                    item.params.get("gen").and_then(Value::as_u64).unwrap_or(0),
                    item.params
                        .get("provider")
                        .and_then(Value::as_str)
                        .unwrap_or("YouTube"),
                    item.params
                        .get("title")
                        .and_then(Value::as_str)
                        .unwrap_or(""),
                    item.params
                        .get("artist")
                        .and_then(Value::as_str)
                        .unwrap_or(""),
                    err,
                );
            }
            if item.method.as_str() == "stream.candidates" {
                let key = crate::stream_overrides::track_key(
                    item.params.get("artist").and_then(Value::as_str).unwrap_or(""),
                    item.params.get("title").and_then(Value::as_str).unwrap_or(""),
                );
                let _ = tx.send(PluginHostEvent::StreamCandidates {
                    key,
                    title: item.params.get("title").and_then(Value::as_str).unwrap_or("").to_string(),
                    artist: item.params.get("artist").and_then(Value::as_str).unwrap_or("").to_string(),
                    items: Vec::new(),
                });
            }
            return;
        }
    }

    match item.method.as_str() {
        "archive.search" => run_archive_search(client, &item.params, tx).await,
        "archive.resolve" => run_archive_resolve(client, &item.params, tx).await,
        "online.search" => run_online_unified_search(client, &item.params, tx).await,
        "online.youtube.search" => run_online_youtube_search(&item.params, tx),
        "online.youtube.play_query" | "stream.play_query" => {
            run_stream_play_query(client, &item.params, tx).await
        }
        "online.youtube.prefetch" => run_online_youtube_prefetch(&item.params),
        "online.archive.search" => run_online_archive_search(client, &item.params, tx).await,
        "online.play" => run_online_play(client, &item.params, tx).await,
        "online.download" => run_online_download(client, &item.params, tx).await,
        "stream.candidates" => run_stream_candidates(client, &item.params, tx).await,
        "monochrome.search" | "monochrome.play_query" => {
            run_monochrome_search(client, &item.params, tx).await
        }
        "monochrome.play" => run_monochrome_play(client, &item.params, tx).await,
        "monochrome.report" => run_monochrome_report(client, &item.params, tx).await,
        "online.artist.browse" => run_online_artist_browse(client, &item.params, tx).await,
        "online.album.browse" => run_online_album_browse(client, &item.params, tx).await,
        "playlist.import_url" => run_playlist_import_url(client, &item.params, tx).await,
        "playlist.download_all" => run_playlist_download_all(&item.params, tx),
        "backup.export" => run_backup_export(&item.params, tx),
        "backup.restore" => run_backup_restore(&item.params, tx).await,
        "registry.fetch_themes" => run_registry_fetch_themes(client, tx).await,
        "registry.install_theme" => run_registry_install_theme(client, &item.params, tx).await,
        "registry.fetch_plugins" => run_registry_fetch_plugins(client, tx).await,
        "registry.install_plugin" => run_registry_install_plugin(client, &item.params, tx).await,
        "registry.uninstall_plugin" => run_registry_uninstall_plugin(&item.params, tx),
        "dialog.pick_folder" => run_dialog_pick_folder(&item.params, tx),
        "dialog.pick_file" => run_dialog_pick_file(&item.params, tx),
        "lyrics.fetch" => run_lyrics_fetch(client, &item.params, tx).await,
        "metadata.enrich" => run_metadata_enrich(client, &item.params, tx).await,
        "spotify.import" => run_spotify_import(client, &item.params, tx).await,
        "ytdlp.install" => run_ytdlp_install(&item.params, tx).await,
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
    if !trimmed.is_empty() && trimmed != "yt-dlp" {
        return trimmed.to_string();
    }
    let gpui_managed = crate::ytdlp_setup::managed_binary_path(&crate::library::data_dir());
    if gpui_managed.is_file() {
        return gpui_managed.to_string_lossy().to_string();
    }
    if let Some(desktop) = desktop_data_dir() {
        let bundled = desktop.join("ytdlp/yt-dlp_linux");
        if bundled.is_file() {
            return bundled.to_string_lossy().to_string();
        }
    }
    "yt-dlp".to_string()
}

async fn run_ytdlp_install(params: &Value, tx: &Sender<PluginHostEvent>) {
    let data_dir = params
        .get("data_dir")
        .and_then(Value::as_str)
        .map(std::path::PathBuf::from)
        .unwrap_or_else(crate::library::data_dir);

    let _ = tx.send(PluginHostEvent::Status {
        plugin_id: "youtube".to_string(),
        message: "Downloading & PGP-verifying latest yt-dlp...".to_string(),
        tone: Tone::Info,
    });

    match crate::ytdlp_setup::install_or_update_ytdlp(&data_dir, |pct| {
        if let Some(p) = pct {
            if p % 25 == 0 {
                let _ = tx.send(PluginHostEvent::Status {
                    plugin_id: "youtube".to_string(),
                    message: format!("Downloading yt-dlp... {p}%"),
                    tone: Tone::Info,
                });
            }
        }
    })
    .await
    {
        Ok(path) => {
            let _ = tx.send(PluginHostEvent::Status {
                plugin_id: "youtube".to_string(),
                message: format!("yt-dlp installed & verified at {}", path.display()),
                tone: Tone::Success,
            });
        }
        Err(err) => {
            let _ = tx.send(PluginHostEvent::Status {
                plugin_id: "youtube".to_string(),
                message: format!("yt-dlp install failed: {err}"),
                tone: Tone::Error,
            });
        }
    }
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
    let generation = params_generation(params);
    if let Err(err) = sonarium_core::offline::check_network() {
        let _ = tx.send(PluginHostEvent::Status {
            plugin_id: "youtube".to_string(),
            message: err,
            tone: Tone::Warning,
        });
        let _ = tx.send(PluginHostEvent::OnlineResults {
            provider: "YouTube".to_string(),
            items: Vec::new(),
            generation,
        });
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
                generation,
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
            generation,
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
                generation,
            });
            return;
        }
    };

    let items = parse_ytdlp_search_json(&json);
    let _ = tx.send(PluginHostEvent::OnlineResults {
        provider: "YouTube".to_string(),
        items,
        generation,
    });
}

fn provider_plugin_id(provider: &str) -> String {
    match crate::stream_overrides::canonical_provider(provider).as_str() {
        crate::stream_overrides::MONOCHROME_PROVIDER => "monochrome".to_string(),
        crate::stream_overrides::YOUTUBE_PROVIDER => "youtube".to_string(),
        crate::stream_overrides::ARCHIVE_PROVIDER => "archive.org".to_string(),
        other => other.to_ascii_lowercase(),
    }
}

fn send_stream_failed(
    tx: &Sender<PluginHostEvent>,
    gen: u64,
    provider: &str,
    title: &str,
    artist: &str,
    message: impl Into<String>,
) {
    let provider = crate::stream_overrides::canonical_provider(provider);
    let error = message.into();
    let _ = tx.send(PluginHostEvent::Status {
        plugin_id: provider_plugin_id(&provider),
        message: error.clone(),
        tone: Tone::Error,
    });
    let _ = tx.send(PluginHostEvent::StreamFailed {
        gen,
        provider,
        title: title.to_string(),
        artist: artist.to_string(),
        error,
    });
}

fn monochrome_endpoint_and_session(params: &Value) -> (String, String) {
    let endpoint = params
        .get("endpoint")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(monochrome::API_ROOT)
        .to_string();
    let session = params
        .get("session")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    (endpoint, session)
}

fn monochrome_artists(item: &Value) -> Vec<String> {
    let mut names = Vec::new();
    if let Some(artists) = item.get("artists").and_then(Value::as_array) {
        for artist in artists {
            let name = artist
                .get("name")
                .or_else(|| artist.get("displayName"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            if !name.is_empty() && !names.iter().any(|existing| existing == name) {
                names.push(name.to_string());
            }
        }
    }
    if names.is_empty() {
        if let Some(artist_names) = item.get("artistNames").and_then(Value::as_array) {
            for name in artist_names {
                let name = name.as_str().unwrap_or("").trim();
                if !name.is_empty() && !names.iter().any(|existing| existing == name) {
                    names.push(name.to_string());
                }
            }
        }
    }
    names
}

pub fn parse_monochrome_search_json(json: &Value, limit: usize) -> Vec<OnlineTrack> {
    let Some(tracks) = json.get("tracks").and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in tracks {
        if out.len() >= limit {
            break;
        }
        let id = item
            .get("trackId")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .or_else(|| {
                item.get("id")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
            });
        let Some(id) = id else {
            continue;
        };
        let title = item
            .get("title")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or("Unknown Title")
            .to_string();
        let artists = monochrome_artists(item);
        let artist = if artists.is_empty() {
            "Monochrome".to_string()
        } else {
            artists.join(", ")
        };
        let duration_ms = item
            .get("duration")
            .and_then(|value| {
                value
                    .as_u64()
                    .or_else(|| value.as_f64().filter(|value| *value > 0.0).map(|value| value as u64))
                    .or_else(|| value.as_str().and_then(|value| value.trim().parse::<u64>().ok()))
            })
            .filter(|value| *value > 0)
            .unwrap_or(0);
        out.push(OnlineTrack {
            provider: crate::stream_overrides::MONOCHROME_PROVIDER.to_string(),
            id: id.to_string(),
            title,
            artist,
            duration_ms,
        });
    }
    out
}

async fn monochrome_search(
    client: &reqwest::Client,
    endpoint: &str,
    query: &str,
    limit: usize,
) -> Result<Vec<OnlineTrack>, String> {
    if query.trim().is_empty() {
        return Ok(Vec::new());
    }
    let url = monochrome::search_url(endpoint, query, limit)?;
    let response = client
        .get(url)
        .timeout(Duration::from_secs(15))
        .send()
        .await
        .map_err(|err| format!("Monochrome search failed: {}", err.without_url()))?;
    let status = response.status();
    let code = status.as_u16();
    if monochrome::is_null_body_status(code) {
        return Ok(Vec::new());
    }
    if !status.is_success() {
        return Err(format!("Monochrome search failed (HTTP {code})"));
    }
    let body = response
        .text()
        .await
        .map_err(|err| format!("Monochrome search failed: {}", err.without_url()))?;
    if body.trim().is_empty() {
        return Ok(Vec::new());
    }
    let json: Value = serde_json::from_str(&body)
        .map_err(|err| format!("Monochrome returned an invalid search response: {err}"))?;
    Ok(parse_monochrome_search_json(&json, limit.clamp(1, 50)))
}

async fn run_monochrome_search(
    client: &reqwest::Client,
    params: &Value,
    tx: &Sender<PluginHostEvent>,
) {
    let title = params.get("title").and_then(Value::as_str).unwrap_or("").trim();
    let artist = params.get("artist").and_then(Value::as_str).unwrap_or("").trim();
    let query = params
        .get("query")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| {
            if artist.is_empty() {
                title.to_string()
            } else if title.is_empty() {
                artist.to_string()
            } else {
                format!("{artist} {title}")
            }
        });
    let limit = params
        .get("limit")
        .and_then(Value::as_u64)
        .map(|value| value as usize)
        .unwrap_or(10);
    let (endpoint, _) = monochrome_endpoint_and_session(params);
    let generation = params_generation(params);
    match monochrome_search(client, &endpoint, &query, limit).await {
        Ok(items) => {
            let _ = tx.send(PluginHostEvent::OnlineResults {
                provider: "Monochrome".to_string(),
                items,
                generation,
            });
        }
        Err(err) => {
            let _ = tx.send(PluginHostEvent::Status {
                plugin_id: "monochrome".to_string(),
                message: err,
                tone: Tone::Error,
            });
            let _ = tx.send(PluginHostEvent::OnlineResults {
                provider: "Monochrome".to_string(),
                items: Vec::new(),
                generation,
            });
        }
    }
}

#[derive(Clone, Debug)]
struct MonochromeReportContext {
    rid: String,
    lossless: bool,
}

fn monochrome_report_contexts() -> &'static Mutex<HashMap<String, MonochromeReportContext>> {
    static CONTEXTS: OnceLock<Mutex<HashMap<String, MonochromeReportContext>>> = OnceLock::new();
    CONTEXTS.get_or_init(|| Mutex::new(HashMap::new()))
}

async fn resolve_monochrome_stream(
    client: &reqwest::Client,
    endpoint: &str,
    session: &str,
    track_id: &str,
) -> Result<(monochrome::PlayDescriptor, monochrome::StreamFormat), String> {
    let id = monochrome::normalize_track_id(Some(track_id), None)?;
    let mut failed: Option<String> = None;
    for attempt in 0..4 {
        let url = monochrome::play_url(&id, session, failed.as_deref(), endpoint)?;
        let response = client
            .get(url)
            .timeout(Duration::from_secs(25))
            .send()
            .await
            .map_err(|err| format!("Monochrome stream request failed: {}", err.without_url()))?;
        let status = response.status();
        let code = status.as_u16();
        if code == 401 {
            return Err("Monochrome requires a playback session (SESSION_REQUIRED)".to_string());
        }
        if code == 404 {
            return Err("Monochrome has no stream for this track".to_string());
        }
        if monochrome::is_null_body_status(code) {
            return Err(format!("Monochrome source picker returned HTTP {code}"));
        }
        if !status.is_success() {
            return Err(format!("Monochrome source picker returned HTTP {code}"));
        }
        let body = response
            .text()
            .await
            .map_err(|err| format!("Monochrome stream response failed: {}", err.without_url()))?;
        let Some(pick) = monochrome::parse_play_response(&body, endpoint) else {
            return Err("Monochrome returned an invalid stream response".to_string());
        };
        if monochrome::is_track_page_url(&pick.stream_url) {
            failed = Some(pick.rid.clone().unwrap_or_else(|| pick.source.clone()));
            if attempt == 3 {
                return Err(format!("Monochrome source {} did not serve audio", pick.source));
            }
            continue;
        }
        let playable = monochrome::with_session(&pick.stream_url, session);
        let format = monochrome::stream_format(pick.format.as_deref(), pick.lossless);
        let descriptor = monochrome::PlayDescriptor {
            stream_url: playable,
            ..pick
        };
        return Ok((descriptor, format));
    }
    Err("Monochrome could not resolve a playable stream".to_string())
}

async fn run_monochrome_report(
    client: &reqwest::Client,
    params: &Value,
    tx: &Sender<PluginHostEvent>,
) {
    let raw_id = params.get("id").and_then(Value::as_str).unwrap_or("");
    let Ok(id) = monochrome::normalize_track_id(Some(raw_id), None) else {
        return;
    };
    let context = monochrome_report_contexts()
        .lock()
        .ok()
        .and_then(|map| map.get(&id).cloned());
    let (rid, lossless) = match context {
        Some(context) => (context.rid, context.lossless),
        None => {
            let Some(rid) = params
                .get("rid")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty())
            else {
                return;
            };
            (
                rid.to_string(),
                params.get("lossless").and_then(Value::as_bool).unwrap_or(true),
            )
        }
    };
    let (endpoint, _) = monochrome_endpoint_and_session(params);
    let Ok(url) = monochrome::report_url(&rid, &endpoint) else {
        return;
    };
    let ok = params.get("ok").and_then(Value::as_bool).unwrap_or(true);
    let body = json!({
        "ok": ok,
        "ms": params.get("ms").and_then(Value::as_u64).unwrap_or(0),
        "lossless": lossless,
    })
    .to_string();
    match client
        .post(url)
        .header(reqwest::header::CONTENT_TYPE, "text/plain")
        .body(body)
        .timeout(Duration::from_secs(15))
        .send()
        .await
    {
        Ok(response) if response.status().is_success() => {}
        Ok(response) => {
            let _ = tx.send(PluginHostEvent::Status {
                plugin_id: "monochrome".to_string(),
                message: format!("Monochrome playback report rejected (HTTP {})", response.status().as_u16()),
                tone: Tone::Warning,
            });
        }
        Err(err) => {
            let _ = tx.send(PluginHostEvent::Status {
                plugin_id: "monochrome".to_string(),
                message: format!("Monochrome playback report failed: {}", err.without_url()),
                tone: Tone::Warning,
            });
        }
    }
}

fn send_stream_file_ready(
    tx: &Sender<PluginHostEvent>,
    gen: u64,
    provider: &str,
    title: String,
    artist: String,
    album: String,
    path: PathBuf,
    duration_ms: u64,
    artwork_path: Option<PathBuf>,
) {
    let _ = tx.send(PluginHostEvent::StreamFileReady {
        gen,
        provider: provider.to_string(),
        title,
        artist,
        album,
        path,
        duration_ms,
        artwork_path,
    });
}

async fn run_monochrome_play(
    client: &reqwest::Client,
    params: &Value,
    tx: &Sender<PluginHostEvent>,
) {
    let gen = params.get("gen").and_then(Value::as_u64).unwrap_or(0);
    let raw_id = params.get("id").and_then(Value::as_str).unwrap_or("").trim();
    let title = params
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or(raw_id)
        .to_string();
    let artist = params
        .get("artist")
        .and_then(Value::as_str)
        .unwrap_or("Monochrome")
        .to_string();
    let hint_duration_ms = params.get("duration_ms").and_then(Value::as_u64).unwrap_or(0);
    let cache_dir = params
        .get("cache_dir")
        .and_then(Value::as_str)
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("sonarium-stream-cache"));
    let (endpoint, session) = monochrome_endpoint_and_session(params);
    if raw_id.is_empty() {
        send_stream_failed(tx, gen, "Monochrome", &title, &artist, "Monochrome track id is missing");
        return;
    }
    if let Err(err) = fs::create_dir_all(&cache_dir) {
        send_stream_failed(tx, gen, "Monochrome", &title, &artist, format!("Failed to create stream cache dir: {err}"));
        return;
    }
    let id = match monochrome::normalize_track_id(Some(raw_id), None) {
        Ok(id) => id,
        Err(err) => {
            send_stream_failed(tx, gen, "Monochrome", &title, &artist, err);
            return;
        }
    };
    let safe_id = sanitize_cache_id(&id);
    if let Some(cached) = find_cached_file(&cache_dir, &format!("mono_{safe_id}")) {
        let duration_ms = if hint_duration_ms > 0 {
            hint_duration_ms
        } else {
            probe_duration_ms(&cached)
        };
        send_stream_file_ready(
            tx,
            gen,
            "Monochrome",
            title,
            artist,
            "Monochrome".to_string(),
            cached,
            duration_ms,
            None,
        );
        return;
    }
    if let Err(err) = sonarium_core::offline::check_network() {
        send_stream_failed(tx, gen, "Monochrome", &title, &artist, err);
        return;
    }
    let _ = tx.send(PluginHostEvent::Status {
        plugin_id: "monochrome".to_string(),
        message: format!("Buffering Monochrome audio: {title}…"),
        tone: Tone::Info,
    });
    let (descriptor, format) = match resolve_monochrome_stream(client, &endpoint, &session, &id).await {
        Ok(result) => result,
        Err(err) => {
            send_stream_failed(tx, gen, "Monochrome", &title, &artist, err);
            return;
        }
    };
    if let Some(rid) = &descriptor.rid {
        if let Ok(mut contexts) = monochrome_report_contexts().lock() {
            contexts.insert(
                id.clone(),
                MonochromeReportContext {
                    rid: rid.clone(),
                    lossless: descriptor.lossless,
                },
            );
        }
    }
    let response = match client
        .get(&descriptor.stream_url)
        .timeout(Duration::from_secs(60))
        .send()
        .await
    {
        Ok(response) => response,
        Err(err) => {
            send_stream_failed(
                tx,
                gen,
                "Monochrome",
                &title,
                &artist,
                format!("Monochrome stream download failed: {}", err.without_url()),
            );
            return;
        }
    };
    let status = response.status();
    let code = status.as_u16();
    if monochrome::is_null_body_status(code) || !status.is_success() {
        send_stream_failed(
            tx,
            gen,
            "Monochrome",
            &title,
            &artist,
            format!("Monochrome stream returned HTTP {code}"),
        );
        return;
    }
    let bytes = match response.bytes().await {
        Ok(bytes) if !bytes.is_empty() => bytes,
        Ok(_) => {
            send_stream_failed(tx, gen, "Monochrome", &title, &artist, "Monochrome stream was empty");
            return;
        }
        Err(err) => {
            send_stream_failed(
                tx,
                gen,
                "Monochrome",
                &title,
                &artist,
                format!("Monochrome stream read failed: {}", err.without_url()),
            );
            return;
        }
    };
    let ext = if format.container.is_empty() {
        "flac".to_string()
    } else {
        format.container.clone()
    };
    let prefix = format!("mono_{safe_id}");
    let final_path = cache_dir.join(format!("{prefix}.{ext}"));
    let part_path = cache_dir.join(format!("{prefix}.{ext}.part"));
    if let Err(err) = fs::write(&part_path, &bytes).and_then(|_| fs::rename(&part_path, &final_path)) {
        send_stream_failed(
            tx,
            gen,
            "Monochrome",
            &title,
            &artist,
            format!("Failed to cache Monochrome stream: {err}"),
        );
        return;
    }
    let duration_ms = if hint_duration_ms > 0 {
        hint_duration_ms
    } else {
        probe_duration_ms(&final_path)
    };
    send_stream_file_ready(
        tx,
        gen,
        "Monochrome",
        title,
        artist,
        "Monochrome".to_string(),
        final_path,
        duration_ms,
        None,
    );
}

const VERSION_WORDS: &[&str] = &[
    "remix",
    "remixed",
    "cover",
    "live",
    "karaoke",
    "instrumental",
    "acoustic",
    "demo",
    "sped up",
    "speed up",
    "slowed",
    "nightcore",
    "8d",
    "reverb",
    "bass boost",
    "mashup",
    "medley",
    "reaction",
    "tutorial",
    "lesson",
    "piano",
    "orchestral",
    "8 bit",
    "ai cover",
    "ai generated",
    "music video",
    "official video",
    "video clip",
    "visualizer",
    "visualiser",
];

fn normalize_words(value: &str) -> String {
    value
        .chars()
        .map(|ch| if ch.is_alphanumeric() { ch.to_ascii_lowercase() } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn contains_version_word(title: &str) -> bool {
    let normalized = normalize_words(title);
    if normalized.is_empty() {
        return false;
    }
    let padded = format!(" {normalized} ");
    VERSION_WORDS
        .iter()
        .any(|word| padded.contains(&format!(" {word} ")))
}

pub fn is_unwanted_version_candidate(track_title: &str, candidate_title: &str) -> bool {
    if candidate_title.trim().is_empty() {
        return false;
    }
    !contains_version_word(track_title) && contains_version_word(candidate_title)
}

pub fn prefer_studio_candidates(track_title: &str, candidates: Vec<OnlineTrack>) -> Vec<OnlineTrack> {
    if contains_version_word(track_title) {
        return candidates;
    }
    let (preferred, other): (Vec<_>, Vec<_>) = candidates
        .into_iter()
        .partition(|candidate| !is_unwanted_version_candidate(track_title, &candidate.title));
    preferred.into_iter().chain(other).collect()
}

fn track_tokens(title: &str) -> Vec<String> {
    const NOISE: &[&str] = &[
        "the", "a", "an", "and", "of", "feat", "ft", "official", "video", "audio",
        "lyrics", "lyric", "remaster", "remastered", "anniversary", "edition", "live",
        "hd", "hq",
    ];
    normalize_words(title)
        .split_whitespace()
        .filter(|token| !token.is_empty() && !NOISE.contains(token))
        .map(str::to_string)
        .collect()
}

fn candidate_matches_track_title(track_title: &str, candidate_title: &str) -> bool {
    let wanted = track_tokens(track_title);
    if wanted.is_empty() {
        return true;
    }
    let got = track_tokens(candidate_title);
    let significant: Vec<&String> = wanted.iter().filter(|token| token.len() >= 4).collect();
    if !significant.is_empty() {
        significant
            .iter()
            .any(|token| got.iter().any(|candidate| candidate == *token))
    } else {
        wanted
            .iter()
            .all(|token| got.iter().any(|candidate| candidate == token))
    }
}

pub fn select_best_candidate(
    track_title: &str,
    candidates: &[OnlineTrack],
    strict: bool,
) -> Option<OnlineTrack> {
    let ordered = prefer_studio_candidates(track_title, candidates.to_vec());
    let matching = ordered
        .iter()
        .find(|candidate| candidate_matches_track_title(track_title, &candidate.title))
        .cloned();
    if matching.is_some() {
        return matching;
    }
    if strict {
        None
    } else {
        ordered.into_iter().next()
    }
}

fn parse_archive_docs(json: &Value, limit: usize) -> Vec<OnlineTrack> {
    let Some(docs) = json.pointer("/response/docs").and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut items = Vec::new();
    for doc in docs {
        if items.len() >= limit {
            break;
        }
        let Some(id) = doc.get("identifier").and_then(Value::as_str).map(str::trim) else {
            continue;
        };
        if id.is_empty() {
            continue;
        }
        let title = doc
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or(id)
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
        items.push(OnlineTrack {
            provider: crate::stream_overrides::ARCHIVE_PROVIDER.to_string(),
            id: id.to_string(),
            title,
            artist,
            duration_ms: 0,
        });
    }
    items
}

async fn search_archive_items(
    client: &reqwest::Client,
    query: &str,
    rows: usize,
) -> Result<Vec<OnlineTrack>, String> {
    let clean = query.replace(['"', '\\'], " ");
    let q = format!(
        "(title:(\"{clean}\") OR creator:(\"{clean}\")) AND (mediatype:audio OR mediatype:etree)"
    );
    let mut url = url::Url::parse("https://archive.org/advancedsearch.php")
        .map_err(|err| format!("Invalid archive.org URL: {err}"))?;
    url.query_pairs_mut()
        .append_pair("q", &q)
        .append_pair("fl[]", "identifier")
        .append_pair("fl[]", "title")
        .append_pair("fl[]", "creator")
        .append_pair("rows", &rows.to_string())
        .append_pair("page", "1")
        .append_pair("output", "json");
    let response = client
        .get(url)
        .timeout(Duration::from_secs(10))
        .send()
        .await
        .map_err(|err| format!("archive.org search failed: {}", err.without_url()))?;
    if !response.status().is_success() {
        return Err(format!("archive.org search failed (HTTP {})", response.status().as_u16()));
    }
    let json: Value = response
        .json()
        .await
        .map_err(|err| format!("Invalid archive.org response: {err}"))?;
    Ok(parse_archive_docs(&json, rows))
}

async fn run_stream_play_query(
    client: &reqwest::Client,
    params: &Value,
    tx: &Sender<PluginHostEvent>,
) {
    let title = params.get("title").and_then(Value::as_str).unwrap_or("").trim();
    let artist = params.get("artist").and_then(Value::as_str).unwrap_or("").trim();
    let configured = params.get("binary").and_then(Value::as_str).unwrap_or("");
    let cache_dir = params.get("cache_dir").and_then(Value::as_str).unwrap_or("");
    let gen = params.get("gen").and_then(Value::as_u64).unwrap_or(0);
    let provider = crate::stream_overrides::canonical_provider(
        params
            .get("provider")
            .and_then(Value::as_str)
            .filter(|value| !value.trim().is_empty())
            .unwrap_or(crate::stream_overrides::YOUTUBE_PROVIDER),
    );
    let skip_override = params
        .get("skip_override")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let (endpoint, session) = monochrome_endpoint_and_session(params);

    // Check pinned stream override first, preserving its provider instead of
    // rewriting unknown providers to YouTube.
    if !title.is_empty() && !skip_override {
        let overrides = crate::stream_overrides::load_overrides(&crate::library::data_dir());
        let key = crate::stream_overrides::track_key(artist, title);
        if let Some(ov) = overrides.get(&key) {
            let prov = crate::stream_overrides::canonical_provider(&ov.provider);
            let play_params = json!({
                "gen": gen,
                "provider": prov,
                "id": ov.id,
                "title": title,
                "artist": if artist.is_empty() { ov.channel.clone() } else { artist.to_string() },
                "duration_ms": ov.duration_ms,
                "binary": configured,
                "cache_dir": cache_dir,
                "endpoint": endpoint,
                "session": session,
            });
            run_online_play(client, &play_params, tx).await;
            return;
        }
    }

    let query = if artist.is_empty() {
        title.to_string()
    } else if title.is_empty() {
        artist.to_string()
    } else {
        format!("{artist} - {title}")
    };
    if query.is_empty() {
        return;
    }

    if provider == crate::stream_overrides::MONOCHROME_PROVIDER {
        match monochrome_search(client, &endpoint, &query, 8).await {
            Ok(items) => {
                let Some(selected) = select_best_candidate(title, &items, true) else {
                    send_stream_failed(
                        tx,
                        gen,
                        &provider,
                        title,
                        artist,
                        format!("No Monochrome match found for “{title}”"),
                    );
                    return;
                };
                let play_params = json!({
                    "gen": gen,
                    "provider": provider,
                    "id": selected.id,
                    "title": title,
                    "artist": artist,
                    "duration_ms": selected.duration_ms,
                    "cache_dir": cache_dir,
                    "endpoint": endpoint,
                    "session": session,
                });
                run_online_play(client, &play_params, tx).await;
            }
            Err(err) => send_stream_failed(tx, gen, &provider, title, artist, err),
        }
        return;
    }

    if provider == crate::stream_overrides::ARCHIVE_PROVIDER {
        match search_archive_items(client, &query, 5).await {
            Ok(items) => {
                let Some(selected) = select_best_candidate(title, &items, false) else {
                    send_stream_failed(
                        tx,
                        gen,
                        &provider,
                        title,
                        artist,
                        format!("No archive.org match found for “{title}”"),
                    );
                    return;
                };
                let play_params = json!({
                    "gen": gen,
                    "provider": provider,
                    "id": selected.id,
                    "title": title,
                    "artist": artist,
                    "duration_ms": selected.duration_ms,
                    "cache_dir": cache_dir,
                    "endpoint": endpoint,
                    "session": session,
                });
                run_online_play(client, &play_params, tx).await;
            }
            Err(err) => send_stream_failed(tx, gen, &provider, title, artist, err),
        }
        return;
    }

    if provider != crate::stream_overrides::YOUTUBE_PROVIDER {
        send_stream_failed(
            tx,
            gen,
            &provider,
            title,
            artist,
            format!("Unsupported streaming provider: {provider}"),
        );
        return;
    }

    let binary = resolve_ytdlp_binary(configured);
    let search_arg = format!("ytsearch1:{query}");
    let out = match Command::new(&binary)
        .args(["--flat-playlist", "--dump-single-json", "--no-warnings", &search_arg])
        .output()
    {
        Ok(o) if o.status.success() => o,
        _ => {
            send_stream_failed(
                tx,
                gen,
                &provider,
                title,
                artist,
                format!("Could not resolve stream for {query}"),
            );
            return;
        }
    };
    let Ok(json) = serde_json::from_slice::<Value>(&out.stdout) else {
        send_stream_failed(
            tx,
            gen,
            &provider,
            title,
            artist,
            format!("Invalid yt-dlp output for {query}"),
        );
        return;
    };
    let items = parse_ytdlp_search_json(&json);
    let Some(first) = select_best_candidate(title, &items, false) else {
        send_stream_failed(
            tx,
            gen,
            &provider,
            title,
            artist,
            format!("No YouTube match found for {query}"),
        );
        return;
    };
    let play_params = json!({
        "gen": gen,
        "provider": provider,
        "id": first.id,
        "title": if title.is_empty() { first.title } else { title.to_string() },
        "artist": if artist.is_empty() { first.artist } else { artist.to_string() },
        "duration_ms": first.duration_ms,
        "binary": configured,
        "cache_dir": cache_dir,
        "endpoint": endpoint,
        "session": session,
    });
    run_online_play(client, &play_params, tx).await;
}

async fn run_online_unified_search(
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
    let generation = params_generation(params);
    if let Err(err) = sonarium_core::offline::check_network() {
        let _ = tx.send(PluginHostEvent::Status {
            plugin_id: "online".to_string(),
            message: err,
            tone: Tone::Warning,
        });
        let _ = tx.send(PluginHostEvent::OnlineResults {
            provider: "Online".to_string(),
            items: Vec::new(),
            generation,
        });
        return;
    }
    let configured = params.get("binary").and_then(Value::as_str).unwrap_or("");
    let binary = resolve_ytdlp_binary(configured);
    let search_arg = format!("ytsearch8:{query}");

    let mut combined: Vec<OnlineTrack> = Vec::new();

    if let Ok(out) = Command::new(&binary)
        .args(["--flat-playlist", "--dump-single-json", "--no-warnings", &search_arg])
        .output()
    {
        if out.status.success() {
            if let Ok(json) = serde_json::from_slice::<Value>(&out.stdout) {
                combined.extend(parse_ytdlp_search_json(&json));
            }
        }
    }

    if let Ok(items) = search_archive_items(client, query, 5).await {
        combined.extend(items);
    }

    let (endpoint, _) = monochrome_endpoint_and_session(params);
    if let Ok(items) = monochrome_search(client, &endpoint, query, 8).await {
        combined.extend(items);
    }

    let _ = tx.send(PluginHostEvent::OnlineResults {
        provider: "Online".to_string(),
        items: combined,
        generation,
    });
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

    let override_yt_id = if !title.is_empty() {
        let overrides = crate::stream_overrides::load_overrides(&crate::library::data_dir());
        let key = crate::stream_overrides::track_key(artist, title);
        overrides
            .get(&key)
            .filter(|ov| ov.provider.eq_ignore_ascii_case("youtube"))
            .map(|ov| ov.id.clone())
    } else {
        None
    };

    let video_id = if let Some(pinned) = override_yt_id {
        pinned
    } else {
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
        first.id
    };
    let safe_id = sanitize_cache_id(&video_id);
    let prefix = format!("yt_{safe_id}");
    if find_cached_file(&cache_dir, &prefix).is_some() {
        return;
    }
    let out_template = cache_dir
        .join(format!("{prefix}.%(ext)s"))
        .to_string_lossy()
        .to_string();
    let watch_url = format!("https://www.youtube.com/watch?v={video_id}");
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
    let generation = params_generation(params);
    if let Err(err) = sonarium_core::offline::check_network() {
        let _ = tx.send(PluginHostEvent::Status {
            plugin_id: "archive.org".to_string(),
            message: err,
            tone: Tone::Warning,
        });
        let _ = tx.send(PluginHostEvent::OnlineResults {
            provider: "archive.org".to_string(),
            items: Vec::new(),
            generation,
        });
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
                    generation,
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
                generation,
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
        generation,
    });
}

fn run_playlist_download_all(params: &Value, tx: &Sender<PluginHostEvent>) {
    let playlist_id = params
        .get("playlist_id")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let playlist_name = params
        .get("playlist_name")
        .and_then(Value::as_str)
        .unwrap_or("Playlist")
        .to_string();
    let dest_dir = params
        .get("dest_dir")
        .and_then(Value::as_str)
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            std::env::var_os("HOME")
                .map(PathBuf::from)
                .unwrap_or_else(std::env::temp_dir)
                .join("Downloads/Sonarium")
        });
    let Some(items) = params.get("tracks").and_then(Value::as_array) else {
        return;
    };
    if items.is_empty() {
        return;
    }
    if let Err(err) = fs::create_dir_all(&dest_dir) {
        let _ = tx.send(PluginHostEvent::Status {
            plugin_id: "youtube".to_string(),
            message: format!("Could not create download folder: {err}"),
            tone: Tone::Error,
        });
        return;
    }

    let safe = |s: &str| -> String {
        s.chars()
            .map(|c| match c {
                '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
                _ => c,
            })
            .collect::<String>()
            .trim()
            .to_string()
    };
    let configured = params.get("binary").and_then(Value::as_str).unwrap_or("");
    let binary = resolve_ytdlp_binary(configured);
    let total = items.len();
    let mut succeeded = 0usize;

    for (idx, item) in items.iter().enumerate() {
        if sonarium_core::offline::check_network().is_err() {
            let _ = tx.send(PluginHostEvent::Status {
                plugin_id: "youtube".to_string(),
                message: "Playlist download paused: Strict Offline Mode is enabled".to_string(),
                tone: Tone::Warning,
            });
            return;
        }
        let title = item
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        let artist = item
            .get("artist")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        if title.is_empty() {
            continue;
        }
        let stem = format!("{} - {}", safe(&artist), safe(&title));
        if let Some(existing) = find_cached_file(&dest_dir, &stem) {
            succeeded += 1;
            let _ = tx.send(PluginHostEvent::PlaylistTrackDownloaded {
                playlist_id: playlist_id.clone(),
                title,
                artist,
                path: existing,
            });
            continue;
        }

        let _ = tx.send(PluginHostEvent::Status {
            plugin_id: "youtube".to_string(),
            message: format!(
                "Downloading “{playlist_name}” ({}/{total}): {title}…",
                idx + 1
            ),
            tone: Tone::Info,
        });

        let target_url = format!("ytsearch1:{artist} - {title}");
        let out_template = dest_dir
            .join(format!("{stem}.%(ext)s"))
            .to_string_lossy()
            .to_string();

        let Ok(out) = Command::new(&binary)
            .args([
                "-f",
                "bestaudio[ext=m4a]/bestaudio[ext=mp3]/bestaudio[ext=ogg]/bestaudio",
                "--add-metadata",
                "--embed-thumbnail",
                "-o",
                &out_template,
                "--no-playlist",
                "--no-warnings",
                "--print",
                "after_move:filepath",
                &target_url,
            ])
            .output()
        else {
            continue;
        };

        if !out.status.success() {
            continue;
        }

        let printed = String::from_utf8_lossy(&out.stdout)
            .lines()
            .last()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from);
        if let Some(path) = printed
            .filter(|p| p.is_file())
            .or_else(|| find_cached_file(&dest_dir, &stem))
        {
            succeeded += 1;
            let _ = tx.send(PluginHostEvent::PlaylistTrackDownloaded {
                playlist_id: playlist_id.clone(),
                title,
                artist,
                path,
            });
        }
    }

    let _ = tx.send(PluginHostEvent::Status {
        plugin_id: "youtube".to_string(),
        message: format!(
            "Downloaded {succeeded}/{total} tracks from “{playlist_name}” to {}",
            dest_dir.display()
        ),
        tone: Tone::Success,
    });
}

async fn run_online_download(
    client: &reqwest::Client,
    params: &Value,
    tx: &Sender<PluginHostEvent>,
) {
    if let Err(err) = sonarium_core::offline::check_network() {
        let plugin_id = params
            .get("provider")
            .and_then(Value::as_str)
            .unwrap_or("youtube")
            .to_string();
        let _ = tx.send(PluginHostEvent::Status {
            plugin_id,
            message: err,
            tone: Tone::Warning,
        });
        return;
    }
    let provider = crate::stream_overrides::canonical_provider(
        params
            .get("provider")
            .and_then(Value::as_str)
            .unwrap_or("Query")
            .trim(),
    );
    let mut id = params
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let query = params
        .get("query")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    let title = params
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or(if !id.is_empty() { id.as_str() } else { query })
        .to_string();
    let artist = params
        .get("artist")
        .and_then(Value::as_str)
        .unwrap_or(provider.as_str())
        .to_string();
    let dest_dir = params
        .get("dest_dir")
        .and_then(Value::as_str)
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            std::env::var_os("HOME")
                .map(PathBuf::from)
                .unwrap_or_else(std::env::temp_dir)
                .join("Downloads/Sonarium")
        });

    if let Err(err) = fs::create_dir_all(&dest_dir) {
        let _ = tx.send(PluginHostEvent::Status {
            plugin_id: provider.to_string(),
            message: format!("Could not create download folder: {err}"),
            tone: Tone::Error,
        });
        return;
    }

    let safe = |s: &str| -> String {
        s.chars()
            .map(|c| match c {
                '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
                _ => c,
            })
            .collect::<String>()
            .trim()
            .to_string()
    };
    let stem = format!("{} - {}", safe(&artist), safe(&title));

    let _ = tx.send(PluginHostEvent::Status {
        plugin_id: provider.to_string(),
        message: format!("Downloading “{title}”…"),
        tone: Tone::Info,
    });

    if provider == crate::stream_overrides::MONOCHROME_PROVIDER {
        let (endpoint, session) = monochrome_endpoint_and_session(params);
        if id.is_empty() && !query.is_empty() {
            if let Ok(items) = monochrome_search(client, &endpoint, query, 8).await {
                if let Some(selected) = select_best_candidate(&title, &items, true) {
                    id = selected.id;
                }
            }
        }
        if id.is_empty() {
            let _ = tx.send(PluginHostEvent::Status {
                plugin_id: "monochrome".to_string(),
                message: format!("No Monochrome match found for “{title}”"),
                tone: Tone::Error,
            });
            return;
        }
        let (descriptor, format) = match resolve_monochrome_stream(client, &endpoint, &session, &id).await {
            Ok(result) => result,
            Err(err) => {
                let _ = tx.send(PluginHostEvent::Status {
                    plugin_id: "monochrome".to_string(),
                    message: format!("Monochrome download failed: {err}"),
                    tone: Tone::Error,
                });
                return;
            }
        };
        if let Some(rid) = &descriptor.rid {
            if let Ok(mut contexts) = monochrome_report_contexts().lock() {
                contexts.insert(
                    id.clone(),
                    MonochromeReportContext {
                        rid: rid.clone(),
                        lossless: descriptor.lossless,
                    },
                );
            }
        }
        let response = match client
            .get(&descriptor.stream_url)
            .timeout(Duration::from_secs(60))
            .send()
            .await
        {
            Ok(response) => response,
            Err(err) => {
                let _ = tx.send(PluginHostEvent::Status {
                    plugin_id: "monochrome".to_string(),
                    message: format!("Monochrome download failed: {}", err.without_url()),
                    tone: Tone::Error,
                });
                return;
            }
        };
        let status = response.status();
        let code = status.as_u16();
        if monochrome::is_null_body_status(code) || !status.is_success() {
            let _ = tx.send(PluginHostEvent::Status {
                plugin_id: "monochrome".to_string(),
                message: format!("Monochrome download failed (HTTP {code})"),
                tone: Tone::Error,
            });
            return;
        }
        match response.bytes().await {
            Ok(bytes) if !bytes.is_empty() => {
                let ext = if format.container.is_empty() {
                    "flac".to_string()
                } else {
                    format.container.clone()
                };
                let out_path = dest_dir.join(format!("{stem}.{ext}"));
                if let Err(err) = fs::write(&out_path, &bytes) {
                    let _ = tx.send(PluginHostEvent::Status {
                        plugin_id: "monochrome".to_string(),
                        message: format!("Failed to save file: {err}"),
                        tone: Tone::Error,
                    });
                    return;
                }
                let _ = tx.send(PluginHostEvent::TrackDownloaded {
                    title,
                    artist,
                    path: out_path,
                });
            }
            Ok(_) => {
                let _ = tx.send(PluginHostEvent::Status {
                    plugin_id: "monochrome".to_string(),
                    message: "Monochrome download was empty".to_string(),
                    tone: Tone::Error,
                });
            }
            Err(err) => {
                let _ = tx.send(PluginHostEvent::Status {
                    plugin_id: "monochrome".to_string(),
                    message: format!("Monochrome download failed: {}", err.without_url()),
                    tone: Tone::Error,
                });
            }
        }
        return;
    }

    if provider == crate::stream_overrides::ARCHIVE_PROVIDER && id.is_empty() && !query.is_empty() {
        if let Ok(items) = search_archive_items(client, query, 3).await {
            if let Some(selected) = select_best_candidate(&title, &items, false) {
                id = selected.id;
            }
        }
    }

    if provider == crate::stream_overrides::ARCHIVE_PROVIDER && !id.is_empty() {
        let meta_url = format!("https://archive.org/metadata/{id}");
        let Ok(resp) = client.get(&meta_url).send().await else {
            let _ = tx.send(PluginHostEvent::Status {
                plugin_id: "archive".to_string(),
                message: format!("Could not reach Archive.org for “{title}”"),
                tone: Tone::Error,
            });
            return;
        };
        let Ok(json) = resp.json::<Value>().await else {
            return;
        };
        let audio_name = json
            .get("files")
            .and_then(Value::as_array)
            .and_then(|files| {
                files.iter().find_map(|f| {
                    let name = f.get("name")?.as_str()?;
                    let lower = name.to_ascii_lowercase();
                    if lower.ends_with(".mp3")
                        || lower.ends_with(".flac")
                        || lower.ends_with(".ogg")
                        || lower.ends_with(".m4a")
                    {
                        Some(name.to_string())
                    } else {
                        None
                    }
                })
            });
        let Some(fname) = audio_name else {
            let _ = tx.send(PluginHostEvent::Status {
                plugin_id: "archive".to_string(),
                message: format!("No downloadable audio file found for “{title}”"),
                tone: Tone::Warning,
            });
            return;
        };
        let ext = Path::new(&fname)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("mp3");
        let dl_url = format!("https://archive.org/download/{id}/{fname}");
        match client.get(&dl_url).send().await {
            Ok(r) if r.status().is_success() => match r.bytes().await {
                Ok(bytes) => {
                    let out_path = dest_dir.join(format!("{stem}.{ext}"));
                    if let Err(err) = fs::write(&out_path, &bytes) {
                        let _ = tx.send(PluginHostEvent::Status {
                            plugin_id: "archive".to_string(),
                            message: format!("Failed to save file: {err}"),
                            tone: Tone::Error,
                        });
                        return;
                    }
                    let _ = tx.send(PluginHostEvent::TrackDownloaded {
                        title,
                        artist,
                        path: out_path,
                    });
                }
                Err(err) => {
                    let _ = tx.send(PluginHostEvent::Status {
                        plugin_id: "archive".to_string(),
                        message: format!("Archive download failed: {err}"),
                        tone: Tone::Error,
                    });
                }
            },
            _ => {
                let _ = tx.send(PluginHostEvent::Status {
                    plugin_id: "archive".to_string(),
                    message: format!("Archive.org download failed for “{title}”"),
                    tone: Tone::Error,
                });
            }
        }
        return;
    }

    let configured = params.get("binary").and_then(Value::as_str).unwrap_or("");
    let binary = resolve_ytdlp_binary(configured);
    let target_url = if provider == crate::stream_overrides::YOUTUBE_PROVIDER && !id.is_empty() {
        format!("https://www.youtube.com/watch?v={id}")
    } else if !query.is_empty() {
        format!("ytsearch1:{query}")
    } else {
        format!("ytsearch1:{artist} - {title}")
    };
    let out_template = dest_dir
        .join(format!("{stem}.%(ext)s"))
        .to_string_lossy()
        .to_string();

    let out = match Command::new(&binary)
        .args([
            "-f",
            "bestaudio[ext=m4a]/bestaudio[ext=mp3]/bestaudio[ext=ogg]/bestaudio",
            "--add-metadata",
            "--embed-thumbnail",
            "-o",
            &out_template,
            "--no-playlist",
            "--no-warnings",
            "--print",
            "after_move:filepath",
            &target_url,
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
            message: format!("Download failed: {stderr}"),
            tone: Tone::Error,
        });
        return;
    }

    let printed = String::from_utf8_lossy(&out.stdout)
        .lines()
        .last()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from);
    let saved_path = printed
        .filter(|p| p.is_file())
        .or_else(|| find_cached_file(&dest_dir, &stem));

    if let Some(path) = saved_path {
        let _ = tx.send(PluginHostEvent::TrackDownloaded {
            title,
            artist,
            path,
        });
    } else {
        let _ = tx.send(PluginHostEvent::Status {
            plugin_id: "youtube".to_string(),
            message: format!("Downloaded “{title}” to {}", dest_dir.display()),
            tone: Tone::Success,
        });
    }
}

async fn run_online_play(
    client: &reqwest::Client,
    params: &Value,
    tx: &Sender<PluginHostEvent>,
) {
    let gen = params.get("gen").and_then(Value::as_u64).unwrap_or(0);
    let provider = crate::stream_overrides::canonical_provider(
        params
            .get("provider")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim(),
    );
    let id = params.get("id").and_then(Value::as_str).unwrap_or("").trim();
    let title = params
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or(id)
        .to_string();
    let artist = params
        .get("artist")
        .and_then(Value::as_str)
        .unwrap_or(&provider)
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

    if provider == crate::stream_overrides::MONOCHROME_PROVIDER {
        run_monochrome_play(client, params, tx).await;
        return;
    }

    if id.is_empty() {
        send_stream_failed(tx, gen, &provider, &title, &artist, "Track id is missing");
        return;
    }
    if let Err(err) = fs::create_dir_all(&cache_dir) {
        send_stream_failed(
            tx,
            gen,
            &provider,
            &title,
            &artist,
            format!("Failed to create stream cache dir: {err}"),
        );
        return;
    }

    let safe_id = sanitize_cache_id(id);

    if provider == crate::stream_overrides::YOUTUBE_PROVIDER {
        let prefix = format!("yt_{safe_id}");
        if let Some(cached) = find_cached_file(&cache_dir, &prefix) {
            let duration_ms = if hint_duration_ms > 0 {
                hint_duration_ms
            } else {
                probe_duration_ms(&cached)
            };
            let artwork_path = fetch_youtube_thumbnail(client, id, &cache_dir, &safe_id).await;
            send_stream_file_ready(
                tx,
                gen,
                &provider,
                title,
                artist,
                "YouTube".to_string(),
                cached,
                duration_ms,
                artwork_path,
            );
            return;
        }

        if let Err(err) = sonarium_core::offline::check_network() {
            send_stream_failed(tx, gen, &provider, &title, &artist, err);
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
                send_stream_failed(
                    tx,
                    gen,
                    &provider,
                    &title,
                    &artist,
                    format!("Could not run yt-dlp: {err}"),
                );
                return;
            }
        };

        if !out.status.success() {
            let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
            send_stream_failed(
                tx,
                gen,
                &provider,
                &title,
                &artist,
                format!("YouTube stream failed: {stderr}"),
            );
            return;
        }

        let Some(path) = find_cached_file(&cache_dir, &prefix) else {
            send_stream_failed(
                tx,
                gen,
                &provider,
                &title,
                &artist,
                "yt-dlp finished but no playable audio file was found (m4a/mp3/ogg/opus)",
            );
            return;
        };

        let duration_ms = if hint_duration_ms > 0 {
            hint_duration_ms
        } else {
            probe_duration_ms(&path)
        };
        let artwork_path = fetch_youtube_thumbnail(client, id, &cache_dir, &safe_id).await;
        send_stream_file_ready(
            tx,
            gen,
            &provider,
            title,
            artist,
            "YouTube".to_string(),
            path,
            duration_ms,
            artwork_path,
        );
        return;
    }

    if provider == crate::stream_overrides::ARCHIVE_PROVIDER {
        let prefix = format!("archive_{safe_id}");
        if let Some(cached) = find_cached_file(&cache_dir, &prefix) {
            let duration_ms = probe_duration_ms(&cached);
            send_stream_file_ready(
                tx,
                gen,
                &provider,
                title,
                artist,
                "archive.org".to_string(),
                cached,
                duration_ms,
                None,
            );
            return;
        }

        if let Err(err) = sonarium_core::offline::check_network() {
            send_stream_failed(tx, gen, &provider, &title, &artist, err);
            return;
        }

        let meta_url = format!("https://archive.org/metadata/{id}");
        let json: Value = match client.get(&meta_url).send().await {
            Ok(r) => match r.json().await {
                Ok(v) => v,
                Err(err) => {
                    send_stream_failed(
                        tx,
                        gen,
                        &provider,
                        &title,
                        &artist,
                        format!("Metadata parse error: {err}"),
                    );
                    return;
                }
            },
            Err(err) => {
                send_stream_failed(
                    tx,
                    gen,
                    &provider,
                    &title,
                    &artist,
                    format!("Metadata fetch failed: {}", err.without_url()),
                );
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
            send_stream_failed(
                tx,
                gen,
                &provider,
                &title,
                &artist,
                format!("No playable audio file found in {id}"),
            );
            return;
        };

        let Ok(mut download_url) =
            url::Url::parse(&format!("https://archive.org/download/{id}/"))
        else {
            send_stream_failed(
                tx,
                gen,
                &provider,
                &title,
                &artist,
                "Invalid archive.org download URL",
            );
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
                    send_stream_failed(
                        tx,
                        gen,
                        &provider,
                        &title,
                        &artist,
                        format!("Stream read failed: {}", err.without_url()),
                    );
                    return;
                }
            },
            Ok(resp) => {
                let code = resp.status().as_u16();
                send_stream_failed(
                    tx,
                    gen,
                    &provider,
                    &title,
                    &artist,
                    format!("archive.org returned HTTP {code}"),
                );
                return;
            }
            Err(err) => {
                send_stream_failed(
                    tx,
                    gen,
                    &provider,
                    &title,
                    &artist,
                    format!("Stream download failed: {}", err.without_url()),
                );
                return;
            }
        };

        let final_path = cache_dir.join(format!("{prefix}.{ext}"));
        let part_path = cache_dir.join(format!("{prefix}.{ext}.part"));
        if let Err(err) = fs::write(&part_path, &bytes).and_then(|_| fs::rename(&part_path, &final_path)) {
            send_stream_failed(
                tx,
                gen,
                &provider,
                &title,
                &artist,
                format!("Failed to cache stream: {err}"),
            );
            return;
        }
        let duration_ms = probe_duration_ms(&final_path);
        send_stream_file_ready(
            tx,
            gen,
            &provider,
            title,
            artist,
            "archive.org".to_string(),
            final_path,
            duration_ms,
            None,
        );
        return;
    }

    send_stream_failed(
        tx,
        gen,
        &provider,
        &title,
        &artist,
        format!("Unsupported streaming provider: {provider}"),
    );
}

fn lrclib_duration_fits(target: &crate::lyrics::LyricsTarget, duration_sec: f64) -> bool {
    if target.duration_sec <= 0.0 || !duration_sec.is_finite() || duration_sec <= 0.0 {
        return true;
    }
    (duration_sec - target.duration_sec).abs() <= 15.0
}

fn lyrics_http_timeout() -> Duration {
    Duration::from_secs(8)
}

async fn lyrics_get_json(
    client: &reqwest::Client,
    url: url::Url,
) -> Result<Option<Value>, String> {
    for attempt in 0..2 {
        let resp = match client
            .get(url.clone())
            .timeout(lyrics_http_timeout())
            .send()
            .await
        {
            Ok(resp) => resp,
            Err(err) => return Err(err.without_url().to_string()),
        };
        let status = resp.status();
        if (status.as_u16() == 429 || status.is_server_error()) && attempt == 0 {
            tokio::time::sleep(Duration::from_millis(250)).await;
            continue;
        }
        if !status.is_success() {
            return Ok(None);
        }
        return match resp.json::<Value>().await {
            Ok(value) => Ok(Some(value)),
            Err(err) => Err(err.without_url().to_string()),
        };
    }
    Ok(None)
}

fn parse_lrclib_entry(
    entry: &Value,
    key: &str,
    fallback_title: &str,
    fallback_artist: &str,
    allow_synced: bool,
) -> Option<LyricsDocument> {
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

    let synced = entry
        .get("syncedLyrics")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty());
    let plain = entry
        .get("plainLyrics")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty());

    if allow_synced {
        if let Some(synced) = synced {
            let (kind, lines) = parse_lrc(synced);
            if kind == LyricsKind::Synced && !lines.is_empty() {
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

    if let Some(plain) = plain {
        let lines = parse_plain_lyrics(plain);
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

    if let Some(synced) = synced {
        let lines = parse_plain_lyrics(synced);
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

    None
}

async fn run_lyrics_fetch(
    client: &reqwest::Client,
    params: &Value,
    tx: &Sender<PluginHostEvent>,
) {
    let key = params.get("key").and_then(Value::as_str).unwrap_or("").to_string();
    let request_id = params
        .get("request_id")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let title = params.get("title").and_then(Value::as_str).unwrap_or("").trim().to_string();
    let artist = params.get("artist").and_then(Value::as_str).unwrap_or("").trim().to_string();
    let album = params.get("album").and_then(Value::as_str).unwrap_or("").trim().to_string();
    let duration_ms = params.get("duration_ms").and_then(Value::as_u64).unwrap_or(0);
    let duration_s = duration_ms / 1000;
    let force_refresh = params.get("force").and_then(Value::as_bool).unwrap_or(false);
    let track_path = params.get("track_path").and_then(Value::as_str).map(PathBuf::from);
    let data_dir = params
        .get("data_dir")
        .and_then(Value::as_str)
        .map(PathBuf::from);

    let send_loaded = |document: Option<LyricsDocument>, error: Option<String>| {
        let _ = tx.send(PluginHostEvent::LyricsLoaded {
            key: key.clone(),
            request_id,
            document,
            error,
        });
    };

    if title.is_empty() {
        send_loaded(None, Some("No track title to look up".to_string()));
        return;
    }

    // local sidecars and embedded tags are always authoritative, even on refresh
    if let Some(ref path) = track_path {
        if let Some(doc) = load_local_lyrics(path, &key, &artist, &title) {
            send_loaded(Some(doc), None);
            return;
        }
    }
    if !force_refresh {
        if let Some(ref dir) = data_dir {
            if let Some(doc) = load_cached_lyrics(dir, &key) {
                send_loaded(Some(doc), None);
                return;
            }
        }
    }

    if let Err(err) = sonarium_core::offline::check_network() {
        if force_refresh {
            if let Some(ref dir) = data_dir {
                if let Some(doc) = load_cached_lyrics(dir, &key) {
                    send_loaded(Some(doc), None);
                    return;
                }
            }
        }
        let message = if sonarium_core::offline::is_strict_offline() {
            "Offline mode: no local or cached lyrics found".to_string()
        } else {
            format!("Offline: no local or cached lyrics found ({err})")
        };
        send_loaded(None, Some(message));
        return;
    }

    let target = build_lyrics_target(&artist, &title, duration_ms);
    let clean_artist = if artist.eq_ignore_ascii_case("unknown artist") {
        String::new()
    } else {
        target.artist.clone()
    };
    let mut found: Option<LyricsDocument> = None;
    let mut lrclib_error: Option<String> = None;

    // lrclib exact
    if !clean_artist.is_empty() && !target.title.is_empty() {
        if let Ok(mut url) = url::Url::parse("https://lrclib.net/api/get") {
            {
                let mut pairs = url.query_pairs_mut();
                pairs.append_pair("track_name", &target.title);
                pairs.append_pair("artist_name", &clean_artist);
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
            match lyrics_get_json(client, url).await {
                Ok(Some(json)) => {
                    let entry_title = json
                        .get("trackName")
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    let entry_artist = json
                        .get("artistName")
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    if matches_target(&target, entry_title, entry_artist) {
                        let entry_duration = json
                            .get("duration")
                            .and_then(Value::as_f64)
                            .unwrap_or(0.0);
                        let allow_synced = lrclib_duration_fits(&target, entry_duration);
                        found = parse_lrclib_entry(
                            &json,
                            &key,
                            &title,
                            &artist,
                            allow_synced,
                        );
                    }
                }
                Ok(None) => {}
                Err(err) => {
                    lrclib_error = Some(format!("LRCLIB lookup failed: {err}"));
                }
            }
        }
    }

    // lrclib search fallback if exact lookup missed
    if found.is_none() && lrclib_error.is_none() {
        let query = if clean_artist.is_empty() {
            target.title.clone()
        } else {
            format!("{clean_artist} {}", target.title)
        };
        if !query.trim().is_empty() {
            if let Ok(mut url) = url::Url::parse("https://lrclib.net/api/search") {
                url.query_pairs_mut().append_pair("q", query.trim());
                match lyrics_get_json(client, url).await {
                    Ok(Some(Value::Array(arr))) => {
                        let mut candidates: Vec<MatchCandidate<&Value>> = Vec::new();
                        for entry in &arr {
                            let entry_title = entry
                                .get("trackName")
                                .and_then(Value::as_str)
                                .unwrap_or("");
                            let entry_artist = entry
                                .get("artistName")
                                .and_then(Value::as_str)
                                .unwrap_or("");
                            let synced = entry
                                .get("syncedLyrics")
                                .and_then(Value::as_str)
                                .is_some_and(|s| !s.trim().is_empty());
                            let plain = entry
                                .get("plainLyrics")
                                .and_then(Value::as_str)
                                .is_some_and(|s| !s.trim().is_empty());
                            let instrumental = entry
                                .get("instrumental")
                                .and_then(Value::as_bool)
                                == Some(true);
                            if !synced && !plain && !instrumental {
                                continue;
                            }
                            let duration_sec = entry
                                .get("duration")
                                .and_then(Value::as_f64)
                                .unwrap_or(0.0);
                            candidates.push(MatchCandidate {
                                title: entry_title.to_string(),
                                artist: entry_artist.to_string(),
                                duration_sec,
                                has_synced: synced,
                                value: entry,
                            });
                        }
                        if let Some((best, sync_fits)) = pick_best_match(&candidates, &target) {
                            found = parse_lrclib_entry(
                                best.value,
                                &key,
                                &title,
                                &artist,
                                sync_fits,
                            );
                        }
                    }
                    Ok(_) => {}
                    Err(err) => {
                        lrclib_error = Some(format!("LRCLIB lookup failed: {err}"));
                    }
                }
            }
        }
    }

    // netease backup (sometimes returns pureMusic)
    if found.is_none() {
        found = fetch_netease_lyrics(client, &key, &target, &title, &artist).await;
    }

    // last resort lyrics.ovh
    if found.is_none() && !clean_artist.is_empty() {
        found = fetch_lyrics_ovh(client, &key, &target, &title, &artist).await;
    }

    if let Some(ref doc) = found {
        if let Some(ref dir) = data_dir {
            save_cached_lyrics(dir, doc);
        }
    }

    send_loaded(found, lrclib_error);
}

async fn fetch_netease_lyrics(
    client: &reqwest::Client,
    key: &str,
    target: &crate::lyrics::LyricsTarget,
    fallback_title: &str,
    fallback_artist: &str,
) -> Option<LyricsDocument> {
    let query = if target.artist.trim().is_empty() {
        target.title.trim().to_string()
    } else {
        format!("{} {}", target.artist.trim(), target.title.trim())
    };
    if query.trim().is_empty() {
        return None;
    }
    let mut search_url = url::Url::parse("https://music.163.com/api/search/get").ok()?;
    search_url
        .query_pairs_mut()
        .append_pair("s", query.trim())
        .append_pair("type", "1")
        .append_pair("limit", "8");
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
    let songs = search_json
        .pointer("/result/songs")
        .and_then(Value::as_array)?;
    let candidates: Vec<MatchCandidate<&Value>> = songs
        .iter()
        .map(|song| {
            let title = song
                .get("name")
                .or_else(|| song.get("song"))
                .and_then(Value::as_str)
                .unwrap_or("");
            let artist = song
                .get("artists")
                .or_else(|| song.get("ar"))
                .and_then(Value::as_array)
                .map(|artists| {
                    artists
                        .iter()
                        .filter_map(|entry| entry.get("name").and_then(Value::as_str))
                        .collect::<Vec<_>>()
                        .join(" ")
                })
                .unwrap_or_default();
            let duration_sec = song
                .get("duration")
                .or_else(|| song.get("dt"))
                .and_then(Value::as_f64)
                .unwrap_or(0.0)
                / 1000.0;
            MatchCandidate {
                title: title.to_string(),
                artist,
                duration_sec,
                has_synced: true,
                value: song,
            }
        })
        .collect();
    for (best, sync_fits) in rank_matches(&candidates, target).into_iter().take(3) {
        let Some(song_id) = best.value.get("id").and_then(|v| {
            v.as_i64()
                .or_else(|| v.as_str().and_then(|s| s.parse::<i64>().ok()))
        }) else {
            continue;
        };

        let mut lyr_url = url::Url::parse("https://music.163.com/api/song/lyric").ok()?;
        lyr_url
            .query_pairs_mut()
            .append_pair("id", &song_id.to_string())
            .append_pair("lv", "1")
            .append_pair("tv", "-1");
        let Ok(lyr_resp) = client
            .get(lyr_url)
            .header("Referer", "https://music.163.com/")
            .timeout(Duration::from_secs(8))
            .send()
            .await
        else {
            continue;
        };
        if !lyr_resp.status().is_success() {
            continue;
        }
        let Ok(lyr_json) = lyr_resp.json::<Value>().await else {
            continue;
        };
        if lyr_json.get("pureMusic").and_then(Value::as_bool) == Some(true) {
            return Some(LyricsDocument {
                key: key.to_string(),
                title: fallback_title.to_string(),
                artist: fallback_artist.to_string(),
                source: "NetEase".to_string(),
                kind: LyricsKind::Instrumental,
                lines: Vec::new(),
            });
        }
        if lyr_json.get("nolyric").and_then(Value::as_bool) == Some(true) {
            continue;
        }
        let Some(lrc) = lyr_json.pointer("/lrc/lyric").and_then(Value::as_str) else {
            continue;
        };
        let (parsed_kind, parsed_lines) = parse_lrc(lrc);
        if parsed_lines.is_empty() {
            continue;
        }
        let (kind, lines) = if parsed_kind == LyricsKind::Synced && sync_fits {
            (LyricsKind::Synced, parsed_lines)
        } else {
            let plain = parse_plain_lyrics(lrc);
            if plain.is_empty() {
                continue;
            }
            (LyricsKind::Plain, plain)
        };
        return Some(LyricsDocument {
            key: key.to_string(),
            title: fallback_title.to_string(),
            artist: fallback_artist.to_string(),
            source: if kind == LyricsKind::Synced {
                "NetEase (synced)".to_string()
            } else {
                "NetEase (plain)".to_string()
            },
            kind,
            lines,
        });
    }
    None
}

fn clean_ovh_lyrics(raw: &str) -> String {
    let normalized = raw.replace("\r\n", "\n").replace('\r', "\n");
    let text = normalized.trim_start_matches('\u{feff}');
    if let Some((first, rest)) = text.split_once('\n') {
        if first
            .trim_start()
            .to_ascii_lowercase()
            .starts_with("paroles de la chanson")
        {
            return rest.trim().to_string();
        }
    }
    text.trim().to_string()
}

async fn fetch_lyrics_ovh(
    client: &reqwest::Client,
    key: &str,
    target: &crate::lyrics::LyricsTarget,
    fallback_title: &str,
    fallback_artist: &str,
) -> Option<LyricsDocument> {
    let lookup_artist = clean_artist_for_lookup(&target.artist);
    let lookup_title = clean_title_for_ovh(&target.title);
    if lookup_artist.is_empty() || lookup_title.is_empty() {
        return None;
    }
    let mut url = url::Url::parse("https://api.lyrics.ovh/v1/").ok()?;
    {
        let mut segs = url.path_segments_mut().ok()?;
        segs.pop_if_empty();
        segs.push(&lookup_artist);
        segs.push(&lookup_title);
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
    let cleaned = clean_ovh_lyrics(raw);
    if cleaned.is_empty() {
        return None;
    }
    let lines = parse_plain_lyrics(&cleaned);
    if lines.is_empty() {
        return None;
    }
    Some(LyricsDocument {
        key: key.to_string(),
        title: fallback_title.to_string(),
        artist: fallback_artist.to_string(),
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

    let artwork_url = entry
        .get("artworkUrl100")
        .and_then(Value::as_str)
        .map(|url| url.replace("100x100bb", "600x600bb"))
        .and_then(|url| crate::discord_artwork::public_artwork_url(&url));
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
        artwork_url,
    };

    if let (Some(dir), Some(art_url)) = (data_dir, ov.artwork_url.clone()) {
        if let Ok(resp) = client.get(&art_url).send().await {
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

async fn run_stream_candidates(
    client: &reqwest::Client,
    params: &Value,
    tx: &Sender<PluginHostEvent>,
) {
    let title = params.get("title").and_then(Value::as_str).unwrap_or("").trim();
    let artist = params.get("artist").and_then(Value::as_str).unwrap_or("").trim();
    let key = crate::stream_overrides::track_key(artist, title);
    let query = if artist.is_empty() {
        title.to_string()
    } else {
        format!("{artist} {title}")
    };
    if query.is_empty() {
        let _ = tx.send(PluginHostEvent::StreamCandidates {
            key,
            title: title.to_string(),
            artist: artist.to_string(),
            items: Vec::new(),
        });
        return;
    }
    if let Err(err) = sonarium_core::offline::check_network() {
        let _ = tx.send(PluginHostEvent::Status {
            plugin_id: "youtube".to_string(),
            message: err,
            tone: Tone::Warning,
        });
        let _ = tx.send(PluginHostEvent::StreamCandidates {
            key,
            title: title.to_string(),
            artist: artist.to_string(),
            items: Vec::new(),
        });
        return;
    }

    let configured = params.get("binary").and_then(Value::as_str).unwrap_or("");
    let binary = resolve_ytdlp_binary(configured);
    let search_arg = format!("ytsearch8:{query}");
    let mut items = Vec::new();
    if let Ok(out) = Command::new(&binary)
        .args(["--flat-playlist", "--dump-single-json", "--no-warnings", &search_arg])
        .output()
    {
        if out.status.success() {
            if let Ok(json) = serde_json::from_slice::<Value>(&out.stdout) {
                items.extend(parse_ytdlp_search_json(&json));
            }
        }
    }

    if let Ok(archive_items) = search_archive_items(client, &query, 3).await {
        items.extend(archive_items);
    }

    let (endpoint, _) = monochrome_endpoint_and_session(params);
    if let Ok(monochrome_items) = monochrome_search(client, &endpoint, &query, 8).await {
        items.extend(monochrome_items);
    }

    let items = prefer_studio_candidates(title, items);

    let _ = tx.send(PluginHostEvent::StreamCandidates {
        key,
        title: title.to_string(),
        artist: artist.to_string(),
        items,
    });
}

async fn run_online_artist_browse(
    client: &reqwest::Client,
    params: &Value,
    tx: &Sender<PluginHostEvent>,
) {
    let artist = params.get("artist").and_then(Value::as_str).unwrap_or("").trim();
    if artist.is_empty() {
        return;
    }
    let configured = params.get("binary").and_then(Value::as_str).unwrap_or("");
    let binary = resolve_ytdlp_binary(configured);
    let ua = "Sonarium-GPUI/0.1 (https://github.com/sonariumapp)";

    let mut albums = Vec::new();
    if let Ok(mut search_url) = url::Url::parse("https://musicbrainz.org/ws/2/artist/") {
        search_url
            .query_pairs_mut()
            .append_pair("query", artist)
            .append_pair("fmt", "json")
            .append_pair("limit", "1");
        if let Ok(resp) = client
            .get(search_url)
            .header("User-Agent", ua)
            .timeout(Duration::from_secs(10))
            .send()
            .await
        {
            if let Ok(json) = resp.json::<Value>().await {
                if let Some(mbid) = json
                    .pointer("/artists/0/id")
                    .and_then(Value::as_str)
                    .map(str::to_string)
                {
                    if let Ok(mut rg_url) =
                        url::Url::parse("https://musicbrainz.org/ws/2/release-group")
                    {
                        rg_url
                            .query_pairs_mut()
                            .append_pair("artist", &mbid)
                            .append_pair("type", "album|ep")
                            .append_pair("limit", "18")
                            .append_pair("fmt", "json");
                        if let Ok(rg_resp) = client
                            .get(rg_url)
                            .header("User-Agent", ua)
                            .timeout(Duration::from_secs(10))
                            .send()
                            .await
                        {
                            if let Ok(rg_json) = rg_resp.json::<Value>().await {
                                if let Some(groups) =
                                    rg_json.get("release-groups").and_then(Value::as_array)
                                {
                                    for g in groups {
                                        let Some(id) = g.get("id").and_then(Value::as_str) else {
                                            continue;
                                        };
                                        let title = g
                                            .get("title")
                                            .and_then(Value::as_str)
                                            .unwrap_or("Untitled")
                                            .to_string();
                                        let year = g
                                            .get("first-release-date")
                                            .and_then(Value::as_str)
                                            .and_then(|d| d.get(..4))
                                            .map(str::to_string);
                                        albums.push(OnlineAlbum {
                                            id: id.to_string(),
                                            title,
                                            artist: artist.to_string(),
                                            year,
                                        });
                                    }
                                    albums.sort_by(|a, b| b.year.cmp(&a.year));
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    let mut top_tracks = Vec::new();
    let search_arg = format!("ytsearch8:{artist}");
    if let Ok(out) = Command::new(&binary)
        .args(["--flat-playlist", "--dump-single-json", "--no-warnings", &search_arg])
        .output()
    {
        if out.status.success() {
            if let Ok(json) = serde_json::from_slice::<Value>(&out.stdout) {
                top_tracks.extend(parse_ytdlp_search_json(&json));
            }
        }
    }

    let _ = tx.send(PluginHostEvent::OnlineArtistLoaded {
        artist: artist.to_string(),
        albums,
        top_tracks,
    });
}

async fn run_online_album_browse(
    client: &reqwest::Client,
    params: &Value,
    tx: &Sender<PluginHostEvent>,
) {
    let rg_id = params.get("id").and_then(Value::as_str).unwrap_or("").trim();
    let album = params.get("album").and_then(Value::as_str).unwrap_or("").trim();
    let artist = params.get("artist").and_then(Value::as_str).unwrap_or("").trim();
    if rg_id.is_empty() {
        return;
    }
    let ua = "Sonarium-GPUI/0.1 (https://github.com/sonariumapp)";
    let mut tracks = Vec::new();

    if let Ok(mut url) = url::Url::parse("https://musicbrainz.org/ws/2/release") {
        url.query_pairs_mut()
            .append_pair("release-group", rg_id)
            .append_pair("inc", "recordings")
            .append_pair("limit", "1")
            .append_pair("fmt", "json");
        if let Ok(resp) = client
            .get(url)
            .header("User-Agent", ua)
            .timeout(Duration::from_secs(10))
            .send()
            .await
        {
            if let Ok(json) = resp.json::<Value>().await {
                if let Some(media) = json
                    .pointer("/releases/0/media")
                    .and_then(Value::as_array)
                {
                    for m in media {
                        if let Some(list) = m.get("tracks").and_then(Value::as_array) {
                            for tr in list {
                                let title = tr
                                    .get("title")
                                    .and_then(Value::as_str)
                                    .unwrap_or("Track")
                                    .trim()
                                    .to_string();
                                let duration_ms = tr
                                    .get("length")
                                    .and_then(Value::as_u64)
                                    .unwrap_or(0);
                                let id = tr
                                    .get("id")
                                    .and_then(Value::as_str)
                                    .unwrap_or(&title)
                                    .to_string();
                                tracks.push(OnlineTrack {
                                    provider: "query".to_string(),
                                    id,
                                    title,
                                    artist: artist.to_string(),
                                    duration_ms,
                                });
                            }
                        }
                    }
                }
            }
        }
    }

    let _ = tx.send(PluginHostEvent::OnlineAlbumLoaded {
        album: album.to_string(),
        artist: artist.to_string(),
        tracks,
    });
}

async fn run_playlist_import_url(
    client: &reqwest::Client,
    params: &Value,
    tx: &Sender<PluginHostEvent>,
) {
    let raw_url = params.get("url").and_then(Value::as_str).unwrap_or("").trim();
    if raw_url.is_empty() {
        let _ = tx.send(PluginHostEvent::Status {
            plugin_id: "playlist".to_string(),
            message: "Paste a YouTube or Spotify playlist URL first".to_string(),
            tone: Tone::Warning,
        });
        return;
    }
    if raw_url.contains("spotify.com") {
        let spotify_params = serde_json::json!({ "url": raw_url });
        run_spotify_import(client, &spotify_params, tx).await;
        return;
    }
    if raw_url.contains("youtube.com") || raw_url.contains("youtu.be") {
        let configured = params.get("binary").and_then(Value::as_str).unwrap_or("");
        let binary = resolve_ytdlp_binary(configured);
        let _ = tx.send(PluginHostEvent::Status {
            plugin_id: "playlist".to_string(),
            message: "Importing YouTube playlist…".to_string(),
            tone: Tone::Info,
        });
        let out = match Command::new(&binary)
            .args(["--flat-playlist", "--dump-single-json", "--no-warnings", raw_url])
            .output()
        {
            Ok(o) if o.status.success() => o,
            Ok(o) => {
                let stderr = String::from_utf8_lossy(&o.stderr).trim().to_string();
                let _ = tx.send(PluginHostEvent::Status {
                    plugin_id: "playlist".to_string(),
                    message: format!("YouTube playlist import failed: {stderr}"),
                    tone: Tone::Error,
                });
                return;
            }
            Err(err) => {
                let _ = tx.send(PluginHostEvent::Status {
                    plugin_id: "playlist".to_string(),
                    message: format!("Could not run yt-dlp: {err}"),
                    tone: Tone::Error,
                });
                return;
            }
        };
        let Ok(json) = serde_json::from_slice::<Value>(&out.stdout) else {
            let _ = tx.send(PluginHostEvent::Status {
                plugin_id: "playlist".to_string(),
                message: "Could not parse yt-dlp playlist output".to_string(),
                tone: Tone::Error,
            });
            return;
        };
        let name = json
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or("YouTube Playlist")
            .trim()
            .to_string();
        let tracks: Vec<(String, String)> = parse_ytdlp_search_json(&json)
            .into_iter()
            .map(|t| (t.title, t.artist))
            .collect();
        if tracks.is_empty() {
            let _ = tx.send(PluginHostEvent::Status {
                plugin_id: "playlist".to_string(),
                message: "No tracks found in YouTube playlist URL".to_string(),
                tone: Tone::Warning,
            });
            return;
        }
        let _ = tx.send(PluginHostEvent::SpotifyPlaylist { name, tracks });
        return;
    }
    let _ = tx.send(PluginHostEvent::Status {
        plugin_id: "playlist".to_string(),
        message: "Unsupported URL — paste a YouTube or Spotify playlist link".to_string(),
        tone: Tone::Warning,
    });
}

async fn run_backup_restore(params: &Value, tx: &Sender<PluginHostEvent>) {
    let Some(data_dir) = params.get("data_dir").and_then(Value::as_str).map(PathBuf::from) else {
        return;
    };
    let path_str = params.get("path").and_then(Value::as_str).unwrap_or("").trim();
    let passphrase = params.get("passphrase").and_then(Value::as_str).unwrap_or("").trim();
    if path_str.is_empty() || passphrase.is_empty() {
        let _ = tx.send(PluginHostEvent::Status {
            plugin_id: "backup".to_string(),
            message: "Provide both backup file path and passphrase".to_string(),
            tone: Tone::Warning,
        });
        return;
    }
    let path = PathBuf::from(path_str);
    let bytes = match fs::read(&path) {
        Ok(b) => b,
        Err(err) => {
            let _ = tx.send(PluginHostEvent::Status {
                plugin_id: "backup".to_string(),
                message: format!("Could not read backup file: {err}"),
                tone: Tone::Error,
            });
            return;
        }
    };
    let res = match sonarium_core::backup::decrypt(passphrase, &bytes) {
        Ok(zip_bytes) => sonarium_core::backup::restore_archive(&data_dir, &zip_bytes).await,
        Err(raw_err) => {
            if let Ok(text) = std::str::from_utf8(&bytes) {
                sonarium_core::backup::restore_encrypted_backup(
                    &data_dir,
                    passphrase,
                    text.trim(),
                    None,
                )
                .await
            } else {
                Err(raw_err)
            }
        }
    };
    match res {
        Ok(info) => {
            let _ = tx.send(PluginHostEvent::BackupRestored {
                summary: format!("Restored {} file(s) from backup", info.files),
            });
        }
        Err(err) => {
            let _ = tx.send(PluginHostEvent::Status {
                plugin_id: "backup".to_string(),
                message: format!("Backup restore failed: {err}"),
                tone: Tone::Error,
            });
        }
    }
}

async fn fetch_with_forge_fallback(
    client: &reqwest::Client,
    repo: &str,
    path: &str,
) -> Result<String, String> {
    sonarium_core::offline::check_network()?;
    let clean = path.trim_start_matches('/');
    let primary = format!(
        "https://git.cafe/api/repos/sonariumapp/{repo}/raw?ref=master&path={clean}"
    );
    let fallback = format!(
        "https://raw.githubusercontent.com/sonariumapp/{repo}/master/{clean}"
    );
    if let Ok(resp) = client.get(&primary).timeout(Duration::from_secs(10)).send().await {
        if resp.status().is_success() {
            if let Ok(text) = resp.text().await {
                return Ok(text);
            }
        }
    }
    let resp = client
        .get(&fallback)
        .timeout(Duration::from_secs(12))
        .send()
        .await
        .map_err(|e| e.without_url().to_string())?;
    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status().as_u16()));
    }
    resp.text().await.map_err(|e| e.to_string())
}

async fn run_registry_fetch_themes(client: &reqwest::Client, tx: &Sender<PluginHostEvent>) {
    let text = match fetch_with_forge_fallback(client, "sonarium-themes", "v2/themes.json").await {
        Ok(t) => t,
        Err(err) => {
            let _ = tx.send(PluginHostEvent::Status {
                plugin_id: "registry".to_string(),
                message: format!("Theme registry fetch failed: {err}"),
                tone: Tone::Error,
            });
            let _ = tx.send(PluginHostEvent::ThemeRegistryLoaded { items: Vec::new() });
            return;
        }
    };
    let json: Value = match serde_json::from_str(&text) {
        Ok(v) => v,
        Err(err) => {
            let _ = tx.send(PluginHostEvent::Status {
                plugin_id: "registry".to_string(),
                message: format!("Invalid theme registry JSON: {err}"),
                tone: Tone::Error,
            });
            let _ = tx.send(PluginHostEvent::ThemeRegistryLoaded { items: Vec::new() });
            return;
        }
    };
    let mut items = Vec::new();
    if let Some(arr) = json.get("themes").and_then(Value::as_array) {
        for entry in arr {
            let id = entry
                .get("id")
                .or_else(|| entry.get("name"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            let path = entry
                .get("path")
                .or_else(|| entry.get("file"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            if id.is_empty() || path.is_empty() {
                continue;
            }
            let name = entry
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or(&id)
                .trim()
                .to_string();
            let author = entry
                .get("author")
                .and_then(Value::as_str)
                .unwrap_or("community")
                .trim()
                .to_string();
            let description = entry
                .get("description")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            items.push(RegistryThemeEntry {
                id,
                name,
                author,
                description,
                path,
            });
        }
    }
    let _ = tx.send(PluginHostEvent::ThemeRegistryLoaded { items });
}

async fn run_registry_install_theme(
    client: &reqwest::Client,
    params: &Value,
    tx: &Sender<PluginHostEvent>,
) {
    let id = params.get("id").and_then(Value::as_str).unwrap_or("theme").trim();
    let theme_path = params.get("path").and_then(Value::as_str).unwrap_or("").trim();
    let Some(data_dir) = params.get("data_dir").and_then(Value::as_str).map(PathBuf::from) else {
        return;
    };
    if theme_path.is_empty() {
        return;
    }
    let raw = match fetch_with_forge_fallback(client, "sonarium-themes", theme_path).await {
        Ok(t) => t,
        Err(err) => {
            let _ = tx.send(PluginHostEvent::Status {
                plugin_id: "registry".to_string(),
                message: format!("Theme download failed: {err}"),
                tone: Tone::Error,
            });
            return;
        }
    };
    let parsed = match sonarium_themes::ThemeFile::parse(&raw) {
        Ok(tf) => tf,
        Err(err) => {
            let _ = tx.send(PluginHostEvent::Status {
                plugin_id: "registry".to_string(),
                message: format!("Theme validation failed: {err}"),
                tone: Tone::Error,
            });
            return;
        }
    };
    let themes_dir = data_dir.join("themes");
    let _ = fs::create_dir_all(&themes_dir);
    let out_path = themes_dir.join(format!("{}.json", sanitize_cache_id(id)));
    if let Err(err) = fs::write(&out_path, &raw) {
        let _ = tx.send(PluginHostEvent::Status {
            plugin_id: "registry".to_string(),
            message: format!("Failed to save theme: {err}"),
            tone: Tone::Error,
        });
        return;
    }
    let _ = tx.send(PluginHostEvent::ThemeInstalled {
        name: parsed.name,
    });
}

async fn run_registry_fetch_plugins(client: &reqwest::Client, tx: &Sender<PluginHostEvent>) {
    let payload = match fetch_with_forge_fallback(client, "sonarium-plugins", "plugins.json").await {
        Ok(t) => t,
        Err(err) => {
            let _ = tx.send(PluginHostEvent::Status {
                plugin_id: "registry".to_string(),
                message: format!("Plugin registry fetch failed: {err}"),
                tone: Tone::Error,
            });
            let _ = tx.send(PluginHostEvent::PluginRegistryLoaded {
                verified: false,
                items: Vec::new(),
            });
            return;
        }
    };
    let sig_text =
        match fetch_with_forge_fallback(client, "sonarium-plugins", "plugins.json.sig").await {
            Ok(t) => t,
            Err(err) => {
                let _ = tx.send(PluginHostEvent::Status {
                    plugin_id: "registry".to_string(),
                    message: format!("Registry signature missing: {err}"),
                    tone: Tone::Error,
                });
                let _ = tx.send(PluginHostEvent::PluginRegistryLoaded {
                    verified: false,
                    items: Vec::new(),
                });
                return;
            }
        };
    let sig_json: Value = match serde_json::from_str(&sig_text) {
        Ok(v) => v,
        Err(_) => {
            let _ = tx.send(PluginHostEvent::Status {
                plugin_id: "registry".to_string(),
                message: "Plugin registry signature is malformed".to_string(),
                tone: Tone::Error,
            });
            let _ = tx.send(PluginHostEvent::PluginRegistryLoaded {
                verified: false,
                items: Vec::new(),
            });
            return;
        }
    };
    let pubkey = sig_json
        .get("publicKey")
        .and_then(Value::as_str)
        .unwrap_or("");
    let sig_hex = sig_json
        .get("signature")
        .and_then(Value::as_str)
        .unwrap_or("");
    if pubkey != REGISTRY_PUBLIC_KEY {
        let _ = tx.send(PluginHostEvent::Status {
            plugin_id: "registry".to_string(),
            message: "Refused plugin registry: unknown signing key".to_string(),
            tone: Tone::Error,
        });
        let _ = tx.send(PluginHostEvent::PluginRegistryLoaded {
            verified: false,
            items: Vec::new(),
        });
        return;
    }
    match sonarium_plugins::verify_registry_signature(&payload, sig_hex, REGISTRY_PUBLIC_KEY) {
        Ok(true) => {}
        _ => {
            let _ = tx.send(PluginHostEvent::Status {
                plugin_id: "registry".to_string(),
                message: "Refused plugin registry: Ed25519 signature did not verify".to_string(),
                tone: Tone::Error,
            });
            let _ = tx.send(PluginHostEvent::PluginRegistryLoaded {
                verified: false,
                items: Vec::new(),
            });
            return;
        }
    }
    let json: Value = match serde_json::from_str(&payload) {
        Ok(v) => v,
        Err(err) => {
            let _ = tx.send(PluginHostEvent::Status {
                plugin_id: "registry".to_string(),
                message: format!("Invalid plugin registry JSON: {err}"),
                tone: Tone::Error,
            });
            return;
        }
    };
    let mut items = Vec::new();
    if let Some(arr) = json.get("plugins").and_then(Value::as_array) {
        for entry in arr {
            let id = entry
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            if id.is_empty() {
                continue;
            }
            let name = entry
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or(&id)
                .trim()
                .to_string();
            let author = entry
                .get("author")
                .and_then(Value::as_str)
                .unwrap_or("community")
                .trim()
                .to_string();
            let description = entry
                .get("description")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            let version = entry
                .get("version")
                .and_then(Value::as_str)
                .unwrap_or("—")
                .trim()
                .to_string();
            let categories = entry
                .get("categories")
                .and_then(Value::as_array)
                .map(|cs| {
                    cs.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_else(|| {
                    entry
                        .get("category")
                        .and_then(Value::as_str)
                        .map(|c| vec![c.to_string()])
                        .unwrap_or_default()
                });
            let download_url = entry
                .get("downloadUrl")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            let sha256 = entry
                .get("sha256")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            items.push(RegistryPluginEntry {
                id,
                name,
                author,
                description,
                version,
                categories,
                download_url,
                sha256,
            });
        }
    }
    let _ = tx.send(PluginHostEvent::PluginRegistryLoaded {
        verified: true,
        items,
    });
}

async fn fetch_youtube_thumbnail(
    client: &reqwest::Client,
    id: &str,
    cache_dir: &Path,
    safe_id: &str,
) -> Option<PathBuf> {
    let thumb_path = cache_dir.join(format!("thumb_{safe_id}.jpg"));
    if thumb_path.is_file() {
        return Some(thumb_path);
    }
    if sonarium_core::offline::check_network().is_err() {
        return None;
    }
    let url = format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg");
    let resp = client
        .get(&url)
        .timeout(Duration::from_secs(6))
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let bytes = resp.bytes().await.ok()?;
    if bytes.is_empty() {
        return None;
    }
    let art_cache = ArtworkCache::new(crate::library::data_dir().join("artwork"));
    let stored = art_cache.store(&bytes);
    let _ = fs::write(&thumb_path, &bytes);
    stored.or(Some(thumb_path))
}

fn verify_sha256_hex(bytes: &[u8], expected_hex: &str) -> Result<(), String> {
    use sha2::{Digest, Sha256};
    let expected = expected_hex.trim().to_ascii_lowercase();
    if expected.is_empty() {
        return Ok(());
    }
    let digest = Sha256::digest(bytes);
    let actual: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    if actual != expected {
        return Err(format!("SHA-256 mismatch (expected {expected}, got {actual})"));
    }
    Ok(())
}

fn extract_plugin_zip_safely(bytes: &[u8], target_dir: &Path) -> Result<usize, String> {
    let reader = std::io::Cursor::new(bytes);
    let mut archive = zip::ZipArchive::new(reader).map_err(|e| format!("Invalid zip: {e}"))?;
    let mut entries_to_write: Vec<(PathBuf, Vec<u8>)> = Vec::new();
    for i in 0..archive.len() {
        let mut file = archive
            .by_index(i)
            .map_err(|e| format!("Zip read error: {e}"))?;
        let Some(rel) = file.enclosed_name().map(PathBuf::from) else {
            return Err("Refused plugin archive containing unsafe path traversal".to_string());
        };
        if file.is_dir() {
            continue;
        }
        let mut buf = Vec::new();
        std::io::Read::read_to_end(&mut file, &mut buf)
            .map_err(|e| format!("Zip entry read error: {e}"))?;
        entries_to_write.push((rel, buf));
    }
    if entries_to_write.is_empty() {
        return Err("Plugin archive contains no files".to_string());
    }
    let _ = fs::remove_dir_all(target_dir);
    fs::create_dir_all(target_dir).map_err(|e| format!("Failed to create plugin dir: {e}"))?;
    let mut count = 0usize;
    for (rel, buf) in entries_to_write {
        let dest = target_dir.join(rel);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("mkdir failed: {e}"))?;
        }
        fs::write(&dest, buf).map_err(|e| format!("write failed: {e}"))?;
        count += 1;
    }
    Ok(count)
}

async fn run_registry_install_plugin(
    client: &reqwest::Client,
    params: &Value,
    tx: &Sender<PluginHostEvent>,
) {
    let id = params.get("id").and_then(Value::as_str).unwrap_or("").trim();
    let name = params
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or(id)
        .trim();
    let download_url = params
        .get("download_url")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    let expected_sha = params
        .get("sha256")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    let Some(data_dir) = params
        .get("data_dir")
        .and_then(Value::as_str)
        .map(PathBuf::from)
    else {
        return;
    };
    if id.is_empty() || download_url.is_empty() {
        let _ = tx.send(PluginHostEvent::Status {
            plugin_id: "registry".to_string(),
            message: "Plugin has no download URL in registry".to_string(),
            tone: Tone::Warning,
        });
        return;
    }
    let Ok(parsed) = url::Url::parse(download_url) else {
        let _ = tx.send(PluginHostEvent::Status {
            plugin_id: "registry".to_string(),
            message: format!("Invalid plugin download URL: {download_url}"),
            tone: Tone::Error,
        });
        return;
    };
    if let Err(err) = sonarium_core::net::validate_http_url(&parsed, true) {
        let _ = tx.send(PluginHostEvent::Status {
            plugin_id: "registry".to_string(),
            message: err,
            tone: Tone::Error,
        });
        return;
    }
    let resp = match client
        .get(parsed)
        .timeout(Duration::from_secs(30))
        .send()
        .await
    {
        Ok(r) if r.status().is_success() => r,
        Ok(r) => {
            let _ = tx.send(PluginHostEvent::Status {
                plugin_id: "registry".to_string(),
                message: format!("Plugin download failed: HTTP {}", r.status().as_u16()),
                tone: Tone::Error,
            });
            return;
        }
        Err(err) => {
            let _ = tx.send(PluginHostEvent::Status {
                plugin_id: "registry".to_string(),
                message: format!("Plugin download failed: {}", err.without_url()),
                tone: Tone::Error,
            });
            return;
        }
    };
    let bytes = match resp.bytes().await {
        Ok(b) => b,
        Err(err) => {
            let _ = tx.send(PluginHostEvent::Status {
                plugin_id: "registry".to_string(),
                message: format!("Failed reading plugin bytes: {}", err.without_url()),
                tone: Tone::Error,
            });
            return;
        }
    };
    if let Err(err) = verify_sha256_hex(&bytes, expected_sha) {
        let _ = tx.send(PluginHostEvent::Status {
            plugin_id: "registry".to_string(),
            message: format!("Plugin verification failed: {err}"),
            tone: Tone::Error,
        });
        return;
    }
    let target_dir = data_dir.join("plugins").join(sanitize_cache_id(id));
    if let Err(err) = extract_plugin_zip_safely(&bytes, &target_dir) {
        let _ = tx.send(PluginHostEvent::Status {
            plugin_id: "registry".to_string(),
            message: format!("Plugin install failed: {err}"),
            tone: Tone::Error,
        });
        return;
    }
    let _ = tx.send(PluginHostEvent::PluginInstalled {
        name: name.to_string(),
    });
}

fn run_registry_uninstall_plugin(params: &Value, tx: &Sender<PluginHostEvent>) {
    let id = params.get("id").and_then(Value::as_str).unwrap_or("").trim();
    let Some(data_dir) = params
        .get("data_dir")
        .and_then(Value::as_str)
        .map(PathBuf::from)
    else {
        return;
    };
    if id.is_empty() {
        return;
    }
    let target_dir = data_dir.join("plugins").join(sanitize_cache_id(id));
    if target_dir.is_dir() {
        if let Err(err) = fs::remove_dir_all(&target_dir) {
            let _ = tx.send(PluginHostEvent::Status {
                plugin_id: "registry".to_string(),
                message: format!("Failed to uninstall plugin: {err}"),
                tone: Tone::Error,
            });
            return;
        }
    }
    let _ = tx.send(PluginHostEvent::PluginUninstalled { id: id.to_string() });
}

fn run_dialog_pick_folder(params: &Value, tx: &Sender<PluginHostEvent>) {
    let purpose = params
        .get("purpose")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let title = params
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or("Select Folder");
    match crate::file_dialog::pick_folder(title) {
        Ok(Some(path)) => {
            let _ = tx.send(PluginHostEvent::DialogPicked { purpose, path });
        }
        Ok(None) => {}
        Err(err) => {
            let _ = tx.send(PluginHostEvent::Status {
                plugin_id: "dialog".to_string(),
                message: err,
                tone: Tone::Warning,
            });
        }
    }
}

fn run_dialog_pick_file(params: &Value, tx: &Sender<PluginHostEvent>) {
    let purpose = params
        .get("purpose")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let title = params
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or("Select File");
    let filter_label = params
        .get("filter_label")
        .and_then(Value::as_str)
        .unwrap_or("All Files");
    let ext_glob = params
        .get("ext_glob")
        .and_then(Value::as_str)
        .unwrap_or("*");
    match crate::file_dialog::pick_file(title, filter_label, ext_glob) {
        Ok(Some(path)) => {
            let _ = tx.send(PluginHostEvent::DialogPicked { purpose, path });
        }
        Ok(None) => {}
        Err(err) => {
            let _ = tx.send(PluginHostEvent::Status {
                plugin_id: "dialog".to_string(),
                message: err,
                tone: Tone::Warning,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verify_sha256_hex_checks_digest() {
        let data = b"sonarium";
        use sha2::{Digest, Sha256};
        let hex: String = Sha256::digest(data)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert!(verify_sha256_hex(data, &hex).is_ok());
        assert!(verify_sha256_hex(data, "").is_ok());
        assert!(verify_sha256_hex(data, &"0".repeat(64)).is_err());
    }

    #[test]
    fn extract_plugin_zip_safely_accepts_valid_and_rejects_traversal() {
        use std::io::Write;
        let dir = tempfile::tempdir().unwrap();
        let mut buf = Vec::new();
        {
            let mut zw = zip::ZipWriter::new(std::io::Cursor::new(&mut buf));
            zw.start_file("manifest.json", zip::write::SimpleFileOptions::default())
                .unwrap();
            zw.write_all(b"{}").unwrap();
            zw.finish().unwrap();
        }
        let target = dir.path().join("ok");
        assert_eq!(extract_plugin_zip_safely(&buf, &target).unwrap(), 1);
        assert!(target.join("manifest.json").is_file());

        let mut bad_buf = Vec::new();
        {
            let mut zw = zip::ZipWriter::new(std::io::Cursor::new(&mut bad_buf));
            zw.start_file("../evil.js", zip::write::SimpleFileOptions::default())
                .unwrap();
            zw.write_all(b"evil").unwrap();
            zw.finish().unwrap();
        }
        assert!(extract_plugin_zip_safely(&bad_buf, &dir.path().join("bad")).is_err());
    }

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

    #[test]
    fn network_commands_are_classified_and_lyrics_stays_local_first() {
        for method in [
            "online.search",
            "online.youtube.search",
            "online.archive.search",
            "online.download",
            "stream.candidates",
            "online.artist.browse",
            "online.album.browse",
            "metadata.enrich",
            "registry.fetch_themes",
            "registry.fetch_plugins",
            "registry.install_plugin",
            "playlist.import_url",
            "playlist.download_all",
            "spotify.import",
            "ytdlp.install",
        ] {
            assert!(requires_network(method), "{method} must fail fast offline");
        }
        assert!(!requires_network("lyrics.fetch"));
        assert!(!requires_network("online.play"));
        assert!(!requires_network("dialog.pick_file"));
    }

    #[test]
    fn offline_failure_events_clear_loading_states() {
        let item = |method: &str, params: Value| WorkItem {
            plugin_id: "test".to_string(),
            method: method.to_string(),
            params,
        };

        let events = offline_failure_events(
            &item("online.search", serde_json::json!({"query": "x"})),
            "no internet connection: offline".to_string(),
        );
        assert!(matches!(&events[0], PluginHostEvent::Status { tone: Tone::Warning, .. }));
        assert!(events.iter().any(|e| matches!(e, PluginHostEvent::OnlineResults { items, .. } if items.is_empty())));

        let events = offline_failure_events(
            &item("registry.fetch_themes", serde_json::json!({})),
            "offline".to_string(),
        );
        assert!(events.iter().any(|e| matches!(e, PluginHostEvent::ThemeRegistryLoaded { items } if items.is_empty())));

        let events = offline_failure_events(
            &item("registry.fetch_plugins", serde_json::json!({})),
            "offline".to_string(),
        );
        assert!(events.iter().any(|e| matches!(e, PluginHostEvent::PluginRegistryLoaded { verified, items } if !verified && items.is_empty())));

        let events = offline_failure_events(
            &item("online.album.browse", serde_json::json!({"album":"A","artist":"B"})),
            "offline".to_string(),
        );
        assert!(events.iter().any(|e| matches!(e, PluginHostEvent::OnlineAlbumLoaded { album, artist, tracks } if album == "A" && artist == "B" && tracks.is_empty())));

        let events = offline_failure_events(
            &item("stream.candidates", serde_json::json!({"title":"T","artist":"A"})),
            "offline".to_string(),
        );
        assert!(events.iter().any(|e| matches!(e, PluginHostEvent::StreamCandidates { items, .. } if items.is_empty())));
    }

    #[tokio::test]
    async fn lyrics_fetch_returns_offline_error_without_cached_lyrics() {
        static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _guard = LOCK.lock().unwrap();
        let (tx, rx) = mpsc::channel();
        sonarium_core::offline::set_strict_offline_enabled(false);
        sonarium_core::offline::set_online(false);
        let client = reqwest::Client::builder().timeout(Duration::from_secs(1)).build().unwrap();
        run_lyrics_fetch(
            &client,
            &serde_json::json!({"key": "k", "title": "T", "artist": "A"}),
            &tx,
        )
        .await;
        sonarium_core::offline::set_online(true);
        match rx.try_recv().unwrap() {
            PluginHostEvent::LyricsLoaded { error, document, .. } => {
                assert!(document.is_none());
                assert!(error.unwrap_or_default().to_ascii_lowercase().contains("offline"));
            }
            other => panic!("unexpected event: {other:?}"),
        }
    }

    #[test]
    fn parse_lrclib_respects_duration_fit_and_falls_back_to_plain() {
        let entry = json!({
            "trackName": "Tipping Point",
            "artistName": "Megadeth",
            "duration": 268.828,
            "instrumental": false,
            "syncedLyrics": "[00:01.00]Line one\n[00:02.00]Line two",
            "plainLyrics": "Line one\nLine two"
        });
        let fits = build_lyrics_target("Megadeth", "Tipping Point", 268_500);
        assert!(lrclib_duration_fits(&fits, 268.828));
        let synced = parse_lrclib_entry(
            &entry,
            "k",
            "Tipping Point",
            "Megadeth",
            lrclib_duration_fits(&fits, 268.828),
        )
        .unwrap();
        assert_eq!(synced.kind, LyricsKind::Synced);
        assert_eq!(synced.source, "LRCLIB (synced)");
        assert_eq!(synced.lines[0].time_ms, Some(1_000));

        let mismatched = build_lyrics_target("Megadeth", "Tipping Point", 189_000);
        assert!(!lrclib_duration_fits(&mismatched, 268.828));
        let plain = parse_lrclib_entry(
            &entry,
            "k",
            "Tipping Point",
            "Megadeth",
            lrclib_duration_fits(&mismatched, 268.828),
        )
        .unwrap();
        assert_eq!(plain.kind, LyricsKind::Plain);
        assert_eq!(plain.source, "LRCLIB (plain)");
        assert!(plain.lines.iter().all(|line| line.time_ms.is_none()));
        assert_eq!(plain.lines[0].text, "Line one");

        let synced_only = json!({
            "trackName": "Tipping Point",
            "artistName": "Megadeth",
            "duration": 268.828,
            "syncedLyrics": "[00:01.00]Line one\n[00:02.00]\n[00:03.00]Line two"
        });
        let stripped =
            parse_lrclib_entry(&synced_only, "k", "Tipping Point", "Megadeth", false).unwrap();
        assert_eq!(stripped.kind, LyricsKind::Plain);
        assert_eq!(stripped.lines.len(), 2);
        assert_eq!(stripped.lines[1].text, "Line two");

        let instrumental = json!({
            "trackName": "Ritual",
            "artistName": "Eskimo Callboy",
            "duration": 34.0,
            "instrumental": true
        });
        let doc = parse_lrclib_entry(&instrumental, "k", "Ritual", "Eskimo Callboy", true).unwrap();
        assert_eq!(doc.kind, LyricsKind::Instrumental);
        assert!(doc.lines.is_empty());

        let empty = json!({
            "trackName": "Nothing",
            "artistName": "Nobody",
            "duration": 100.0
        });
        assert!(parse_lrclib_entry(&empty, "k", "Nothing", "Nobody", true).is_none());
        assert!(lrclib_duration_fits(&build_lyrics_target("A", "B", 0), 999.0));
    }

    #[test]
    fn clean_ovh_lyrics_strips_prefix_line_and_normalizes_bom() {
        assert_eq!(
            clean_ovh_lyrics("\u{feff}Paroles de la chanson Test par Artist\r\nLine one\r\nLine two\r\n"),
            "Line one\nLine two"
        );
        assert_eq!(clean_ovh_lyrics("Line one\nLine two"), "Line one\nLine two");
    }

    #[tokio::test]
    async fn lyrics_fetch_force_refresh_still_uses_local_sidecar() {
        let dir = tempfile::tempdir().unwrap();
        let audio = dir.path().join("song.flac");
        std::fs::write(&audio, b"not audio").unwrap();
        std::fs::write(dir.path().join("song.lrc"), "[00:01.00]Local line\n").unwrap();
        let key = "local:test-force::artist::song".to_string();
        let (tx, rx) = mpsc::channel();
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(1))
            .build()
            .unwrap();
        run_lyrics_fetch(
            &client,
            &json!({
                "key": key,
                "request_id": 7,
                "title": "Song",
                "artist": "Artist",
                "track_path": audio.to_string_lossy(),
                "data_dir": dir.path().to_string_lossy(),
                "force": true
            }),
            &tx,
        )
        .await;
        match rx.try_recv().unwrap() {
            PluginHostEvent::LyricsLoaded {
                request_id,
                document,
                error,
                ..
            } => {
                assert_eq!(request_id, 7);
                assert!(error.is_none());
                let doc = document.unwrap();
                assert_eq!(doc.kind, LyricsKind::Synced);
                assert_eq!(doc.lines[0].text, "Local line");
                assert!(doc.source.starts_with("Local sidecar"));
            }
            other => panic!("unexpected event: {other:?}"),
        }
    }

    #[tokio::test]
    async fn lyrics_fetch_uses_cached_document_before_network() {
        let dir = tempfile::tempdir().unwrap();
        let key = "local:test-cache::artist::song".to_string();
        let cached = LyricsDocument {
            key: key.clone(),
            title: "Song".into(),
            artist: "Artist".into(),
            source: "LRCLIB (synced)".into(),
            kind: LyricsKind::Synced,
            lines: vec![crate::lyrics::LyricLine {
                time_ms: Some(1_000),
                text: "Cached line".into(),
            }],
        };
        save_cached_lyrics(dir.path(), &cached);
        let (tx, rx) = mpsc::channel();
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(1))
            .build()
            .unwrap();
        run_lyrics_fetch(
            &client,
            &json!({
                "key": key,
                "request_id": 3,
                "title": "Song",
                "artist": "Artist",
                "data_dir": dir.path().to_string_lossy(),
                "force": false
            }),
            &tx,
        )
        .await;
        match rx.try_recv().unwrap() {
            PluginHostEvent::LyricsLoaded {
                request_id,
                document,
                error,
                ..
            } => {
                assert_eq!(request_id, 3);
                assert!(error.is_none());
                assert_eq!(document.unwrap().lines[0].text, "Cached line");
            }
            other => panic!("unexpected event: {other:?}"),
        }
    }

    #[test]
    fn parses_monochrome_search_results() {
        let sample = json!({
            "tracks": [
                {
                    "trackId": "155142491052445696",
                    "title": "Around The World",
                    "duration": 429000,
                    "artists": [
                        { "name": "Daft Punk" },
                        { "displayName": "Daft Punk" }
                    ]
                },
                {
                    "id": "fallback:x-1",
                    "title": "  ",
                    "duration": "185000",
                    "artistNames": ["Indie Artist"]
                },
                { "title": "Missing id should be skipped" }
            ]
        });
        let tracks = parse_monochrome_search_json(&sample, 10);
        assert_eq!(tracks.len(), 2);
        assert_eq!(tracks[0].provider, "Monochrome");
        assert_eq!(tracks[0].id, "155142491052445696");
        assert_eq!(tracks[0].title, "Around The World");
        assert_eq!(tracks[0].artist, "Daft Punk");
        assert_eq!(tracks[0].duration_ms, 429_000);
        assert_eq!(tracks[1].id, "fallback:x-1");
        assert_eq!(tracks[1].title, "Unknown Title");
        assert_eq!(tracks[1].artist, "Indie Artist");
        assert_eq!(tracks[1].duration_ms, 185_000);
        assert_eq!(parse_monochrome_search_json(&sample, 1).len(), 1);
    }

    #[test]
    fn selects_studio_version_candidates_over_live_and_remix() {
        let candidates = vec![
            OnlineTrack {
                provider: "YouTube".into(),
                id: "live".into(),
                title: "Test Track (Live)".into(),
                artist: "Test Artist".into(),
                duration_ms: 240_000,
            },
            OnlineTrack {
                provider: "Monochrome".into(),
                id: "remix".into(),
                title: "Test Track (Remix)".into(),
                artist: "Test Artist".into(),
                duration_ms: 240_000,
            },
            OnlineTrack {
                provider: "Monochrome".into(),
                id: "studio".into(),
                title: "Test Track".into(),
                artist: "Test Artist".into(),
                duration_ms: 240_000,
            },
        ];
        let selected = select_best_candidate("Test Track", &candidates, true).unwrap();
        assert_eq!(selected.id, "studio");
        assert!(is_unwanted_version_candidate("Test Track", "Test Track (Live)"));
        assert!(!is_unwanted_version_candidate("Test Track (Live)", "Test Track (Live)"));
    }

    #[test]
    fn keeps_matching_live_candidate_when_no_studio_version_exists() {
        let candidates = vec![OnlineTrack {
            provider: "Monochrome".into(),
            id: "live-only".into(),
            title: "Test Track (Live)".into(),
            artist: "Test Artist".into(),
            duration_ms: 240_000,
        }];
        let selected = select_best_candidate("Test Track", &candidates, true).unwrap();
        assert_eq!(selected.id, "live-only");
    }

    #[test]
    fn studio_preference_orders_candidates_without_dropping_alternates() {
        let candidates = vec![
            OnlineTrack {
                provider: "YouTube".into(),
                id: "live".into(),
                title: "Test Track (Live)".into(),
                artist: "Test Artist".into(),
                duration_ms: 240_000,
            },
            OnlineTrack {
                provider: "Monochrome".into(),
                id: "studio".into(),
                title: "Test Track".into(),
                artist: "Test Artist".into(),
                duration_ms: 240_000,
            },
        ];
        let ordered = prefer_studio_candidates("Test Track", candidates);
        assert_eq!(ordered.len(), 2);
        assert_eq!(ordered[0].id, "studio");
        assert_eq!(ordered[1].id, "live");
    }

    #[test]
    fn rejects_wrong_monochrome_sibling_track() {
        let candidates = vec![OnlineTrack {
            provider: "Monochrome".into(),
            id: "wrong".into(),
            title: "Bleed".into(),
            artist: "Artist".into(),
            duration_ms: 442_000,
        }];
        assert!(select_best_candidate("Demiurge", &candidates, true).is_none());
    }
}
