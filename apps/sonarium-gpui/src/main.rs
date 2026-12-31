
mod discord;
mod dsp;
mod history_store;
mod jam;
mod library;
mod lyrics;
mod metadata;
mod mpris;
mod player;
mod plugin_host;
mod slider;
mod text_input;

use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use gpui::{
    div, img, linear_color_stop, linear_gradient, prelude::*, px, rgba, svg, App, Bounds, Context,
    FocusHandle, FontWeight, KeyDownEvent, MouseButton, ObjectFit, SharedString, Window,
    WindowBounds, WindowOptions,
};
use gpui_platform::application;
use library::{AlbumGroup, Playlist, Track};
use player::AudioEngine;
use plugin_host::{OnlineTrack, PluginHost, PluginHostEvent};
use sonarium_plugin_ui::{
    ActionKind, InputKind, TextEmphasis, Tone, UiActionEvent, UiDocument, UiListItem, UiNode,
};
use sonarium_plugins::{core_plugins, set_archive_results, NativePlugin, PluginEffect};
use sonarium_themes::{Color, Theme, ThemeFile, ThemeMode};

const THEME_JSON: &str = include_str!("../assets/sonarium-void.json");

#[derive(Clone, Copy, PartialEq, Eq)]
enum View {
    Home,
    Search,
    Library,
    Albums,
    Favorites,
    Playlists,
    History,
    Lyrics,
    Plugins,
    Settings,
}

impl View {
    fn label(self) -> &'static str {
        match self {
            View::Home => "Home",
            View::Search => "Search",
            View::Library => "Library",
            View::Albums => "Albums",
            View::Favorites => "Favorites",
            View::Playlists => "Playlists",
            View::History => "History",
            View::Lyrics => "Lyrics",
            View::Plugins => "Plugins",
            View::Settings => "Settings",
        }
    }

    fn icon_svg(self) -> &'static str {
        match self {
            View::Home => ICON_HOME,
            View::Search => ICON_SEARCH,
            View::Library => ICON_LIBRARY,
            View::Albums => ICON_ALBUMS,
            View::Favorites => ICON_HEART,
            View::Playlists => ICON_PLAYLISTS,
            View::History => ICON_HISTORY,
            View::Lyrics => ICON_LYRICS,
            View::Plugins => ICON_PLUGINS,
            View::Settings => ICON_SETTINGS,
        }
    }
}

const ICON_HOME: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M3 11l9-8 9 8M5 10v10h14V10"/></svg>"##;
const ICON_SEARCH: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><circle cx="11" cy="11" r="7"/><path d="M20 20l-4-4"/></svg>"##;
const ICON_LIBRARY: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M9 18V5l11-2v13"/><circle cx="6" cy="18" r="3"/><circle cx="17" cy="16" r="3"/></svg>"##;
const ICON_ALBUMS: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="9"/><circle cx="12" cy="12" r="2.5"/></svg>"##;
const ICON_HEART: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M12 20s-8-4.9-8-11a4.5 4.5 0 0 1 8-2.8A4.5 4.5 0 0 1 20 9c0 6.1-8 11-8 11z"/></svg>"##;
const ICON_HEART_FILLED: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="black" stroke="none"><path d="M12 20s-8-4.9-8-11a4.5 4.5 0 0 1 8-2.8A4.5 4.5 0 0 1 20 9c0 6.1-8 11-8 11z"/></svg>"##;
const ICON_PLAYLISTS: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M9 6h11M9 12h11M9 18h11M4 6h.01M4 12h.01M4 18h.01"/></svg>"##;
const ICON_PLUGINS: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M12 3l9 5-9 5-9-5zM3 13l9 5 9-5"/></svg>"##;
const ICON_SETTINGS: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M4 7h10M18 7h2M4 17h2M10 17h10"/><circle cx="16" cy="7" r="2"/><circle cx="8" cy="17" r="2"/></svg>"##;
const ICON_PLAY: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="14" height="14" viewBox="0 0 14 14"><path d="M3 1.5 L12.5 7 L3 12.5 Z" fill="black"/></svg>"##;
const ICON_PAUSE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="14" height="14" viewBox="0 0 14 14"><path d="M3 2h3v10H3zM8 2h3v10H8z" fill="black"/></svg>"##;
const ICON_PREV: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="14" height="14" viewBox="0 0 14 14"><path d="M2 2h2v10H2zM12.5 2 5 7l7.5 5z" fill="black"/></svg>"##;
const ICON_NEXT: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="14" height="14" viewBox="0 0 14 14"><path d="M10 2h2v10h-2zM1.5 2 9 7l-7.5 5z" fill="black"/></svg>"##;
const ICON_VOLUME: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M4 9v6h4l5 4V5L8 9zM16.5 9a4 4 0 0 1 0 6"/></svg>"##;
const ICON_VOLUME_MUTE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M4 9v6h4l5 4V5L8 9zM16 9l5 6M21 9l-5 6"/></svg>"##;
const ICON_SHUFFLE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M16 3h5v5M4 20L21 3M21 16v5h-5M15 15l6 6M4 4l5 5"/></svg>"##;
const ICON_REPEAT: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M17 2l4 4-4 4"/><path d="M3 11V9a4 4 0 0 1 4-4h14"/><path d="M7 22l-4-4 4-4"/><path d="M21 13v2a4 4 0 0 1-4 4H3"/></svg>"##;
const ICON_LYRICS: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M4 6h16M4 12h11M4 18h7"/><circle cx="18" cy="16" r="2.5"/><path d="M20.5 16V9l2.5-1"/></svg>"##;
const ICON_QUEUE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M4 6h16M4 12h12M4 18h8M17 15l4 3-4 3z"/></svg>"##;
const ICON_HISTORY: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="9"/><path d="M12 7v5l3.5 2"/></svg>"##;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum LoopMode {
    Off,
    All,
    One,
}

impl LoopMode {
    fn cycle(self) -> Self {
        match self {
            LoopMode::Off => LoopMode::All,
            LoopMode::All => LoopMode::One,
            LoopMode::One => LoopMode::Off,
        }
    }
}

struct StreamTrack {
    title: String,
    artist: String,
    album: String,
    duration_ms: u64,
    path: Option<PathBuf>,
}

struct SonariumApp {
    plugins: Vec<Box<dyn NativePlugin>>,
    selected_plugin: usize,
    plugin_inputs: BTreeMap<String, BTreeMap<String, serde_json::Value>>,
    plugin_host: PluginHost,
    plugin_focus: FocusHandle,
    active_plugin_input: Option<(String, String)>,
    archive_results_override: Option<Vec<UiListItem>>,
    plugin_status_override: BTreeMap<String, (String, Tone)>,
    stream_now_playing: Option<StreamTrack>,
    online_results: Vec<OnlineTrack>,
    online_searching: bool,
    shuffle_enabled: bool,
    unshuffled_queue: Vec<usize>,
    loop_mode: LoopMode,
    queue_open: bool,
    muted_volume: Option<f32>,
    lyrics_doc: Option<lyrics::LyricsDocument>,
    lyrics_loading_key: Option<String>,
    lyrics_error: Option<String>,
    lyrics_offsets: BTreeMap<String, i64>,
    seek_bounds: slider::SliderBounds,
    volume_bounds: slider::SliderBounds,
    dsp_preamp_bounds: slider::SliderBounds,
    dsp_band_bounds: [slider::SliderBounds; 5],
    selected_album: Option<(String, String)>,
    selected_playlist: Option<String>,
    confirm_delete_playlist: Option<String>,
    root_focus: FocusHandle,
    mpris: mpris::MprisHandle,
    history: history_store::HistoryStore,
    history_snapshot: history_store::HistorySnapshot,
    history_artwork: BTreeMap<String, PathBuf>,
    dsp_config: dsp::DspConfig,
    strict_offline: bool,
    available_themes: Vec<ThemeFile>,
    selected_theme: usize,
    theme: Theme,
    theme_mode: ThemeMode,
    effect_log: Vec<String>,
    view: View,
    library: Vec<Track>,
    favorites: HashSet<PathBuf>,
    playlists: Vec<Playlist>,
    queue: Vec<usize>,
    queue_pos: usize,
    current_track: Option<usize>,
    playing: bool,
    engine: AudioEngine,
    volume: f32,
    search_query: String,
    search_input: text_input::TextState,
    search_focus: FocusHandle,
    playlist_name_input: text_input::TextState,
    playlist_name_focus: FocusHandle,
    backup_pass_input: text_input::TextState,
    backup_pass_focus: FocusHandle,
    remote_queue: Vec<library::RemoteTrackRef>,
    remote_queue_pos: usize,
    jam: jam::JamServer,
    quickjs_plugins_count: usize,
    data_dir: PathBuf,
    music_dirs: Vec<PathBuf>,
    status_message: String,
    discord: discord::DiscordPresence,
    last_discord_refresh: Instant,
}

impl SonariumApp {
    fn new(cx: &mut Context<Self>) -> Self {
        let embedded_theme = ThemeFile::parse(THEME_JSON).expect("embedded theme is valid");
        let data_dir = library::data_dir();
        let mut available_themes = vec![embedded_theme];
        for path in library::discover_theme_files(&data_dir) {
            if let Ok(raw) = std::fs::read_to_string(&path) {
                if let Ok(tf) = ThemeFile::parse(&raw) {
                    if !available_themes.iter().any(|t| t.name == tf.name) {
                        available_themes.push(tf);
                    }
                }
            }
        }
        let saved_theme_name = library::load_theme_name(&data_dir);
        let selected_theme = saved_theme_name
            .as_deref()
            .and_then(|name| available_themes.iter().position(|t| t.name == name))
            .unwrap_or(0);
        let theme_mode = ThemeMode::Dark;
        let theme = available_themes[selected_theme]
            .resolve(theme_mode)
            .or_else(|_| available_themes[0].resolve(theme_mode))
            .expect("embedded dark theme resolves");

        let music_dirs = library::music_dirs();
        let library = library::scan_library(&music_dirs);
        let mut favorites = library::load_favorites(&data_dir);
        let mut playlists = library::load_playlists(&data_dir);

        let mut import_note = String::new();
        if favorites.is_empty() && playlists.is_empty() {
            if let Some(desktop) = library::desktop_data_dir() {
                let summary =
                    library::import_from_desktop(&desktop, &library, &mut favorites, &mut playlists);
                if summary.favorites_added > 0 || summary.playlists_imported > 0 {
                    library::save_favorites(&data_dir, &favorites);
                    library::save_playlists(&data_dir, &playlists);
                    import_note = format!(
                        " · imported {} favs, {} playlists from Sonarium Desktop",
                        summary.favorites_added, summary.playlists_imported
                    );
                }
            }
        }

        let plugins = core_plugins();
        let mut plugin_inputs: BTreeMap<String, BTreeMap<String, serde_json::Value>> =
            BTreeMap::new();
        for plugin in &plugins {
            let pid = plugin.info().id.to_string();
            let mut merged = plugin.document().input_values();
            let saved = library::load_plugin_settings(&data_dir, &pid);
            for (k, v) in saved {
                merged.insert(k, v);
            }
            plugin_inputs.insert(pid, merged);
        }

        let volume = library::load_volume(&data_dir);
        let status_message = if music_dirs.is_empty() {
            "No ~/Music folder found — add audio files to ~/Music and rescan".to_string()
        } else {
            format!(
                "Library ready · {} tracks from {}{}",
                library.len(),
                music_dirs
                    .iter()
                    .map(|path| path.display().to_string())
                    .collect::<Vec<_>>()
                    .join(", "),
                import_note
            )
        };
        let discord_enabled = library::load_discord_enabled(&data_dir);
        let lyrics_offsets = lyrics::load_offsets(&data_dir);
        let dsp_config = dsp::load_dsp_config(&data_dir);
        let strict_offline = std::fs::read_to_string(data_dir.join("offline.txt"))
            .ok()
            .is_some_and(|s| s.trim() == "1");
        sonarium_core::offline::set_strict_offline(strict_offline);
        let history_artwork: BTreeMap<String, PathBuf> =
            std::fs::read_to_string(data_dir.join("history-artwork.json"))
                .ok()
                .and_then(|raw| serde_json::from_str(&raw).ok())
                .unwrap_or_default();
        let history = history_store::HistoryStore::new(data_dir.clone());
        let mut app = Self {
            plugins,
            selected_plugin: 0,
            plugin_inputs,
            plugin_host: PluginHost::new(),
            plugin_focus: cx.focus_handle(),
            active_plugin_input: None,
            archive_results_override: None,
            plugin_status_override: BTreeMap::new(),
            stream_now_playing: None,
            online_results: Vec::new(),
            online_searching: false,
            shuffle_enabled: false,
            unshuffled_queue: Vec::new(),
            loop_mode: LoopMode::Off,
            queue_open: false,
            muted_volume: None,
            lyrics_doc: None,
            lyrics_loading_key: None,
            lyrics_error: None,
            lyrics_offsets,
            seek_bounds: slider::new_slider_bounds(),
            volume_bounds: slider::new_slider_bounds(),
            dsp_preamp_bounds: slider::new_slider_bounds(),
            dsp_band_bounds: [
                slider::new_slider_bounds(),
                slider::new_slider_bounds(),
                slider::new_slider_bounds(),
                slider::new_slider_bounds(),
                slider::new_slider_bounds(),
            ],
            selected_album: None,
            selected_playlist: None,
            confirm_delete_playlist: None,
            root_focus: cx.focus_handle(),
            mpris: mpris::MprisHandle::new(),
            history,
            history_snapshot: history_store::HistorySnapshot::default(),
            history_artwork,
            dsp_config: dsp_config.clone(),
            strict_offline,
            available_themes,
            selected_theme,
            theme,
            theme_mode,
            effect_log: Vec::new(),
            view: View::Home,
            library,
            favorites,
            playlists,
            queue: Vec::new(),
            queue_pos: 0,
            current_track: None,
            playing: false,
            engine: AudioEngine::new(&dsp_config),
            volume,
            search_query: String::new(),
            search_input: text_input::TextState::default(),
            search_focus: cx.focus_handle(),
            playlist_name_input: text_input::TextState::default(),
            playlist_name_focus: cx.focus_handle(),
            backup_pass_input: text_input::TextState::default(),
            backup_pass_focus: cx.focus_handle(),
            remote_queue: Vec::new(),
            remote_queue_pos: 0,
            jam: jam::JamServer::new(),
            quickjs_plugins_count: count_quickjs_plugins(&data_dir),
            data_dir,
            music_dirs,
            status_message,
            discord: discord::DiscordPresence::new(discord_enabled),
            last_discord_refresh: Instant::now(),
        };
        app.engine.set_volume(volume);
        app.start_ticker(cx);
        app
    }

    fn start_ticker(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| loop {
            cx.background_executor()
                .timer(Duration::from_millis(250))
                .await;
            let Ok(keep_going) = this.update(cx, |this, cx| {
                let mut changed = this.poll_plugin_host();
                if this.poll_mpris() {
                    changed = true;
                }
                if this.poll_jam() {
                    changed = true;
                }
                if this.poll_history() {
                    changed = true;
                }
                if this.playing {
                    if this.engine.is_finished() {
                        if let Some(stream) = this.stream_now_playing.as_ref() {
                            if this.loop_mode == LoopMode::One {
                                if let Some(path) = stream.path.clone() {
                                    if this.engine.play(&path).is_err() {
                                        this.playing = false;
                                    }
                                } else {
                                    this.playing = false;
                                }
                            } else if !this.remote_queue.is_empty() {
                                this.advance_remote_queue(this.loop_mode == LoopMode::All);
                            } else {
                                this.playing = false;
                                this.stream_now_playing = None;
                            }
                        } else if this.loop_mode == LoopMode::One {
                            this.play_queue_pos(this.queue_pos);
                        } else {
                            this.advance_internal(this.loop_mode == LoopMode::All);
                        }
                    }
                    changed = true;
                }
                this.sync_mpris();
                this.sync_jam();
                if this.discord.enabled
                    && this.last_discord_refresh.elapsed() >= Duration::from_secs(5)
                {
                    this.last_discord_refresh = Instant::now();
                    if this.current_track.is_some() {
                        this.refresh_discord_presence();
                    }
                }
                if changed {
                    cx.notify();
                }
                true
            }) else {
                break;
            };
            if !keep_going {
                break;
            }
        })
        .detach();
    }

    fn poll_plugin_host(&mut self) -> bool {
        let events = self.plugin_host.poll();
        if events.is_empty() {
            return false;
        }
        for ev in events {
            match ev {
                PluginHostEvent::Status {
                    plugin_id,
                    message,
                    tone,
                } => {
                    self.plugin_status_override
                        .insert(plugin_id.clone(), (message.clone(), tone));
                    self.effect_log.push(format!("{plugin_id}: {message}"));
                    self.status_message = format!("{plugin_id}: {message}");
                }
                PluginHostEvent::ArchiveResults { items, summary } => {
                    self.archive_results_override = Some(items);
                    self.plugin_status_override
                        .insert("archive.org".to_string(), (summary.clone(), Tone::Success));
                    self.effect_log.push(summary.clone());
                    self.status_message = summary;
                }
                PluginHostEvent::OnlineResults { provider, items } => {
                    self.online_searching = false;
                    let count = items.len();
                    self.online_results = items;
                    self.status_message = format!("Found {count} {provider} stream(s)");
                }
                PluginHostEvent::StreamReady {
                    title,
                    artist,
                    album,
                    bytes,
                } => match self.engine.play_bytes(bytes) {
                    Ok(()) => {
                        self.current_track = None;
                        self.stream_now_playing = Some(StreamTrack {
                            title: title.clone(),
                            artist: artist.clone(),
                            album,
                            duration_ms: 0,
                            path: None,
                        });
                        self.playing = true;
                        self.status_message = format!("Streaming {title} — {artist}");
                        self.effect_log.push(format!("streaming: {title}"));
                        self.history.record_play(
                            title.clone(),
                            artist.clone(),
                            Some("archive.org".to_string()),
                            0,
                            "archive.org",
                            title,
                        );
                        self.request_lyrics_for_current(false);
                    }
                    Err(err) => {
                        self.playing = false;
                        self.status_message = err.clone();
                        self.effect_log.push(format!("stream error: {err}"));
                    }
                },
                PluginHostEvent::StreamFileReady {
                    title,
                    artist,
                    album,
                    path,
                    duration_ms,
                } => match self.engine.play(&path) {
                    Ok(()) => {
                        self.current_track = None;
                        self.stream_now_playing = Some(StreamTrack {
                            title: title.clone(),
                            artist: artist.clone(),
                            album,
                            duration_ms,
                            path: Some(path),
                        });
                        self.playing = true;
                        self.status_message = format!("Streaming {title} — {artist}");
                        self.effect_log.push(format!("streaming: {title}"));
                        self.history.record_play(
                            title.clone(),
                            artist.clone(),
                            Some("YouTube / Online".to_string()),
                            duration_ms,
                            "stream",
                            title,
                        );
                        self.request_lyrics_for_current(false);
                    }
                    Err(err) => {
                        self.playing = false;
                        self.status_message = err.clone();
                        self.effect_log.push(format!("stream error: {err}"));
                    }
                },
                PluginHostEvent::LyricsLoaded {
                    key,
                    document,
                    error,
                } => {
                    if self.lyrics_loading_key.as_deref() == Some(key.as_str()) {
                        self.lyrics_loading_key = None;
                    }
                    if self.current_lyrics_key().as_deref() == Some(key.as_str()) {
                        self.lyrics_doc = document;
                        self.lyrics_error = error;
                    }
                }
                PluginHostEvent::MetadataEnriched {
                    path,
                    override_data,
                } => {
                    let mut overrides = metadata::load_overrides(&self.data_dir);
                    overrides.insert(metadata::path_key(&path), override_data.clone());
                    metadata::save_overrides(&self.data_dir, &overrides);
                    if let Some(track) = self.library.iter_mut().find(|t| t.path == path) {
                        if let Some(t) = override_data.title {
                            track.title = t;
                        }
                        if let Some(a) = override_data.artist {
                            track.artist = a;
                        }
                        if let Some(al) = override_data.album {
                            track.album = al;
                        }
                        if override_data.genre.is_some() {
                            track.genre = override_data.genre;
                        }
                        if override_data.year.is_some() {
                            track.year = override_data.year;
                        }
                        if let Some(art) = override_data.artwork_path {
                            track.artwork_path = Some(art);
                        }
                        self.status_message = format!(
                            "Enriched metadata: {} — {}",
                            track.title, track.artist
                        );
                    }
                }
                PluginHostEvent::SpotifyPlaylist { name, tracks } => {
                    let total = tracks.len();
                    let mut matched = Vec::new();
                    let mut seen = HashSet::new();
                    for (t_title, t_artist) in &tracks {
                        if let Some(path) =
                            library::find_matching_track(&self.library, t_title, t_artist)
                        {
                            if seen.insert(path.clone()) {
                                matched.push(path);
                            }
                        }
                    }
                    let msg = if matched.is_empty() {
                        format!(
                            "Spotify \"{name}\": fetched {total} tracks (0 matched local library)"
                        )
                    } else {
                        let matched_count = matched.len();
                        let id = format!(
                            "spotify-{}",
                            SystemTime::now()
                                .duration_since(UNIX_EPOCH)
                                .map(|d| d.as_secs())
                                .unwrap_or(0)
                        );
                        if let Some(existing) = self
                            .playlists
                            .iter_mut()
                            .find(|p| p.name.eq_ignore_ascii_case(&name))
                        {
                            for path in matched {
                                if !existing.tracks.contains(&path) {
                                    existing.tracks.push(path);
                                }
                            }
                        } else {
                            self.playlists.push(Playlist {
                                id,
                                name: name.clone(),
                                tracks: matched,
                                remote_tracks: Vec::new(),
                                artwork_path: None,
                            });
                        }
                        library::save_playlists(&self.data_dir, &self.playlists);
                        format!(
                            "Imported Spotify \"{name}\": {matched_count}/{total} tracks matched local library"
                        )
                    };
                    self.plugin_status_override
                        .insert("spotify-public".to_string(), (msg.clone(), Tone::Success));
                    self.effect_log.push(msg.clone());
                    self.status_message = msg;
                }
            }
        }
        if self.effect_log.len() > 8 {
            let excess = self.effect_log.len() - 8;
            self.effect_log.drain(..excess);
        }
        true
    }

    fn handle_plugin_input_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let Some((plugin_id, input_id)) = self.active_plugin_input.clone() else {
            return;
        };
        let key = event.keystroke.key.as_str();
        let modifiers = &event.keystroke.modifiers;
        let entry = self
            .plugin_inputs
            .entry(plugin_id.clone())
            .or_default()
            .entry(input_id.clone())
            .or_insert_with(|| serde_json::Value::String(String::new()));
        let mut text = entry.as_str().unwrap_or("").to_string();

        match key {
            "escape" => {
                self.active_plugin_input = None;
                return;
            }
            "backspace" => {
                text.pop();
            }
            "space" => {
                text.push(' ');
            }
            "v" if modifiers.control || modifiers.platform => {
                if let Some(clip) = cx.read_from_clipboard() {
                    if let Some(pasted) = clip.text() {
                        text.push_str(pasted.trim());
                    }
                }
            }
            _ => {
                if modifiers.control || modifiers.alt || modifiers.platform {
                    return;
                }
                if let Some(ch) = &event.keystroke.key_char {
                    if !ch.is_empty() && !ch.chars().any(char::is_control) {
                        text.push_str(ch);
                    }
                }
            }
        }
        *entry = serde_json::Value::String(text);
    }

    fn toggle_plugin_bool_input(&mut self, plugin_id: &str, input_id: &str) {
        let entry = self
            .plugin_inputs
            .entry(plugin_id.to_string())
            .or_default()
            .entry(input_id.to_string())
            .or_insert(serde_json::Value::Bool(false));
        let next = !entry.as_bool().unwrap_or(false);
        *entry = serde_json::Value::Bool(next);
    }

    fn cycle_plugin_select_input(&mut self, plugin_id: &str, input_id: &str, options: &[String]) {
        if options.is_empty() {
            return;
        }
        let entry = self
            .plugin_inputs
            .entry(plugin_id.to_string())
            .or_default()
            .entry(input_id.to_string())
            .or_insert_with(|| serde_json::Value::String(options[0].clone()));
        let current = entry.as_str().unwrap_or("");
        let next_idx = options
            .iter()
            .position(|v| v == current)
            .map(|i| (i + 1) % options.len())
            .unwrap_or(0);
        *entry = serde_json::Value::String(options[next_idx].clone());
    }

    fn seek_to(&mut self, target_ms: u64) {
        if let Err(err) = self.engine.seek(Duration::from_millis(target_ms)) {
            self.status_message = err;
        } else {
            self.sync_discord_presence();
        }
    }

    fn import_from_desktop_now(&mut self) {
        let Some(desktop) = library::desktop_data_dir() else {
            self.status_message = "No Sonarium Desktop data directory found".to_string();
            return;
        };
        let summary = library::import_from_desktop(
            &desktop,
            &self.library,
            &mut self.favorites,
            &mut self.playlists,
        );
        library::save_favorites(&self.data_dir, &self.favorites);
        library::save_playlists(&self.data_dir, &self.playlists);
        self.status_message = format!(
            "Desktop import: +{} favorites, +{} playlists ({} tracks matched)",
            summary.favorites_added, summary.playlists_imported, summary.playlist_tracks_matched
        );
    }

    fn select_theme(&mut self, index: usize) {
        let Some(file) = self.available_themes.get(index) else {
            return;
        };
        if let Ok(resolved) = file.resolve(self.theme_mode) {
            self.selected_theme = index;
            self.theme = resolved;
            library::save_theme_name(&self.data_dir, &file.name);
            self.status_message = format!("Theme switched to {}", file.name);
        }
    }

    fn set_volume(&mut self, volume: f32) {
        self.volume = library::clamp_volume(volume);
        self.engine.set_volume(self.volume);
        library::save_volume(&self.data_dir, self.volume);
    }

    fn sync_discord_presence(&self) {
        let track = self.current_track.and_then(|index| self.library.get(index));
        let pos_ms = self.engine.position().as_millis().min(u64::MAX as u128) as u64;
        self.discord.update(track, self.playing, pos_ms);
    }

    fn refresh_discord_presence(&self) {
        let track = self.current_track.and_then(|index| self.library.get(index));
        let pos_ms = self.engine.position().as_millis().min(u64::MAX as u128) as u64;
        self.discord
            .refresh_if_disconnected(track, self.playing, pos_ms);
    }

    fn toggle_discord_rpc(&mut self) {
        let enabled = !self.discord.enabled;
        self.discord.set_enabled(enabled);
        library::save_discord_enabled(&self.data_dir, enabled);
        if enabled {
            self.sync_discord_presence();
            self.status_message = "Discord Rich Presence enabled".to_string();
        } else {
            self.status_message = "Discord Rich Presence disabled".to_string();
        }
    }

    fn set_view(&mut self, view: View) {
        self.view = view;
    }

    fn handle_search_key(&mut self, event: &KeyDownEvent) {
        let key = event.keystroke.key.as_str();
        let modifiers = &event.keystroke.modifiers;
        match key {
            "escape" => {
                self.search_query.clear();
            }
            "backspace" => {
                self.search_query.pop();
                self.view = View::Search;
            }
            "space" => {
                self.search_query.push(' ');
                self.view = View::Search;
            }
            "enter" => {
                if self.view == View::Search {
                    let results = self.filtered_indices();
                    if let Some((start, _)) = results.iter().enumerate().next() {
                        self.play_list(results, start);
                    } else if !self.search_query.trim().is_empty() {
                        self.search_online_youtube();
                    }
                }
            }
            _ => {
                if modifiers.control || modifiers.alt || modifiers.platform {
                    return;
                }
                if let Some(text) = &event.keystroke.key_char {
                    if !text.is_empty() && !text.chars().any(char::is_control) {
                        self.search_query.push_str(text);
                        self.view = View::Search;
                    }
                }
            }
        }
    }

    fn dispatch(&mut self, action: String, node_id: Option<String>, item_id: Option<String>) {
        let Some(plugin) = self.plugins.get_mut(self.selected_plugin) else {
            return;
        };
        let plugin_id = plugin.info().id.to_string();
        let mut values: BTreeMap<String, serde_json::Value> = plugin.document().input_values();
        if let Some(overrides) = self.plugin_inputs.get(&plugin_id) {
            for (k, v) in overrides {
                values.insert(k.clone(), v.clone());
            }
        }
        let event = UiActionEvent {
            view_id: "settings".into(),
            node_id,
            item_id,
            action: action.clone(),
            values,
        };
        match plugin.handle(&event) {
            Ok(update) => {
                if action == "archive.clear" {
                    self.archive_results_override = None;
                }
                self.plugin_status_override.remove(&plugin_id);
                self.plugin_inputs
                    .insert(plugin_id.clone(), plugin.document().input_values());
                for effect in update.effects {
                    match effect {
                        PluginEffect::SaveSettings { plugin_id, values } => {
                            library::save_plugin_settings(&self.data_dir, &plugin_id, &values);
                            self.effect_log.push(format!("saved settings: {plugin_id}"));
                        }
                        PluginEffect::Command {
                            plugin_id,
                            method,
                            params,
                        } => {
                            self.effect_log
                                .push(format!("running: {plugin_id}/{method}"));
                            self.plugin_host.enqueue(plugin_id, method, params);
                        }
                    }
                }
                if self.effect_log.len() > 8 {
                    let excess = self.effect_log.len() - 8;
                    self.effect_log.drain(..excess);
                }
                self.status_message =
                    format!("{} plugin action: {action}", plugin.info().display_name);
            }
            Err(error) => {
                self.effect_log.push(format!("error: {error}"));
                self.status_message = format!("Plugin error: {error}");
            }
        }
    }

    fn configured_ytdlp_binary(&self) -> String {
        self.plugin_inputs
            .get("youtube")
            .and_then(|m| m.get("ytdlp"))
            .and_then(serde_json::Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string()
    }

    fn search_online_youtube(&mut self) {
        let query = self.search_query.trim().to_string();
        if query.is_empty() {
            return;
        }
        self.online_searching = true;
        self.status_message = format!("Searching YouTube for “{query}”…");
        self.plugin_host.enqueue(
            "youtube".to_string(),
            "online.youtube.search".to_string(),
            serde_json::json!({
                "query": query,
                "binary": self.configured_ytdlp_binary(),
            }),
        );
    }

    fn search_online_archive(&mut self) {
        let query = self.search_query.trim().to_string();
        if query.is_empty() {
            return;
        }
        self.online_searching = true;
        self.status_message = format!("Searching archive.org for “{query}”…");
        self.plugin_host.enqueue(
            "archive.org".to_string(),
            "online.archive.search".to_string(),
            serde_json::json!({
                "query": query,
            }),
        );
    }

    fn play_online_track(&mut self, idx: usize) {
        let Some(track) = self.online_results.get(idx).cloned() else {
            return;
        };
        let cache_dir = self.data_dir.join("stream-cache");
        self.status_message = format!("Loading {} stream: {}…", track.provider, track.title);
        self.plugin_host.enqueue(
            track.provider.clone(),
            "online.play".to_string(),
            serde_json::json!({
                "provider": track.provider,
                "id": track.id,
                "title": track.title,
                "artist": track.artist,
                "duration_ms": track.duration_ms,
                "binary": self.configured_ytdlp_binary(),
                "cache_dir": cache_dir.to_string_lossy().to_string(),
            }),
        );
    }

    fn play_list(&mut self, indices: Vec<usize>, start: usize) {
        if indices.is_empty() {
            return;
        }
        let start = start.min(indices.len() - 1);
        if self.shuffle_enabled {
            self.unshuffled_queue = indices.clone();
            let chosen = indices[start];
            let mut rest: Vec<usize> = indices
                .into_iter()
                .enumerate()
                .filter(|(i, _)| *i != start)
                .map(|(_, idx)| idx)
                .collect();
            shuffle(&mut rest);
            let mut shuffled = Vec::with_capacity(rest.len() + 1);
            shuffled.push(chosen);
            shuffled.extend(rest);
            self.queue = shuffled;
            self.play_queue_pos(0);
        } else {
            self.unshuffled_queue.clear();
            self.queue = indices;
            self.play_queue_pos(start);
        }
    }

    fn toggle_shuffle(&mut self) {
        self.shuffle_enabled = !self.shuffle_enabled;
        if self.shuffle_enabled {
            if self.queue.len() > 1 {
                self.unshuffled_queue = self.queue.clone();
                let current_idx = self.queue.get(self.queue_pos).copied();
                let mut rest: Vec<usize> = self
                    .queue
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| *i != self.queue_pos)
                    .map(|(_, &idx)| idx)
                    .collect();
                shuffle(&mut rest);
                self.queue.clear();
                if let Some(cur) = current_idx {
                    self.queue.push(cur);
                }
                self.queue.extend(rest);
                self.queue_pos = 0;
            }
            self.status_message = "Shuffle: On".to_string();
        } else {
            if !self.unshuffled_queue.is_empty() {
                let current_idx = self.current_track.or_else(|| self.queue.get(self.queue_pos).copied());
                self.queue = std::mem::take(&mut self.unshuffled_queue);
                if let Some(cur) = current_idx {
                    if let Some(pos) = self.queue.iter().position(|&i| i == cur) {
                        self.queue_pos = pos;
                    }
                }
            }
            self.status_message = "Shuffle: Off".to_string();
        }
    }

    fn cycle_loop_mode(&mut self) {
        self.loop_mode = self.loop_mode.cycle();
        self.status_message = match self.loop_mode {
            LoopMode::Off => "Loop: Off".to_string(),
            LoopMode::All => "Loop: Queue".to_string(),
            LoopMode::One => "Loop: Repeat One (1)".to_string(),
        };
    }

    fn toggle_queue_sidebar(&mut self) {
        self.queue_open = !self.queue_open;
    }

    fn remove_from_queue(&mut self, pos: usize) {
        if pos >= self.queue.len() {
            return;
        }
        let removed_track = self.queue.remove(pos);
        self.unshuffled_queue.retain(|&idx| idx != removed_track);
        if self.queue.is_empty() {
            self.queue_pos = 0;
            return;
        }
        if pos < self.queue_pos {
            self.queue_pos = self.queue_pos.saturating_sub(1);
        } else if self.queue_pos >= self.queue.len() {
            self.queue_pos = self.queue.len() - 1;
        }
    }

    fn clear_queue(&mut self) {
        self.queue.clear();
        self.unshuffled_queue.clear();
        self.queue_pos = 0;
        self.status_message = "Queue cleared".to_string();
    }

    fn toggle_mute(&mut self) {
        if self.volume > 0.001 {
            self.muted_volume = Some(self.volume);
            self.set_volume(0.0);
        } else {
            let restore = self.muted_volume.take().unwrap_or(0.75);
            self.set_volume(restore);
        }
    }

    fn current_lyrics_key(&self) -> Option<String> {
        if let Some(track) = self.current_track.and_then(|i| self.library.get(i)) {
            return Some(lyrics::track_key(&track.artist, &track.title));
        }
        if let Some(stream) = self.stream_now_playing.as_ref() {
            return Some(lyrics::track_key(&stream.artist, &stream.title));
        }
        None
    }

    fn request_lyrics_for_current(&mut self, force: bool) {
        let (title, artist, album, duration_ms, track_path) =
            if let Some(track) = self.current_track.and_then(|i| self.library.get(i)) {
                (
                    track.title.clone(),
                    track.artist.clone(),
                    track.album.clone(),
                    track.duration_ms,
                    Some(track.path.to_string_lossy().to_string()),
                )
            } else if let Some(stream) = self.stream_now_playing.as_ref() {
                (
                    stream.title.clone(),
                    stream.artist.clone(),
                    stream.album.clone(),
                    stream.duration_ms,
                    None,
                )
            } else {
                self.lyrics_doc = None;
                self.lyrics_loading_key = None;
                self.lyrics_error = None;
                return;
            };

        let key = lyrics::track_key(&artist, &title);
        if !force
            && (self.lyrics_doc.as_ref().is_some_and(|d| d.key == key)
                || self.lyrics_loading_key.as_deref() == Some(key.as_str()))
        {
            return;
        }
        self.lyrics_doc = None;
        self.lyrics_error = None;
        self.lyrics_loading_key = Some(key.clone());
        self.plugin_host.enqueue(
            "lyrics".to_string(),
            "lyrics.fetch".to_string(),
            serde_json::json!({
                "key": key,
                "title": title,
                "artist": artist,
                "album": album,
                "duration_ms": duration_ms,
                "track_path": track_path,
                "data_dir": self.data_dir.to_string_lossy().to_string(),
                "force": force,
            }),
        );
    }

    fn adjust_lyrics_offset(&mut self, delta_ms: i64) {
        let Some(key) = self.current_lyrics_key() else {
            return;
        };
        let next = self
            .lyrics_offsets
            .get(&key)
            .copied()
            .unwrap_or(0)
            .saturating_add(delta_ms)
            .clamp(-10_000, 10_000);
        self.lyrics_offsets.insert(key, next);
        lyrics::save_offsets(&self.data_dir, &self.lyrics_offsets);
    }

    fn reset_lyrics_offset(&mut self) {
        let Some(key) = self.current_lyrics_key() else {
            return;
        };
        self.lyrics_offsets.remove(&key);
        lyrics::save_offsets(&self.data_dir, &self.lyrics_offsets);
    }

    fn poll_history(&mut self) -> bool {
        if let Some(snap) = self.history.poll() {
            self.history_snapshot = snap;
            true
        } else {
            false
        }
    }

    fn poll_mpris(&mut self) -> bool {
        let cmds = self.mpris.poll_commands();
        if cmds.is_empty() {
            return false;
        }
        for cmd in cmds {
            match cmd {
                mpris::MprisCommand::Play => {
                    if !self.playing {
                        self.toggle_playback();
                    }
                }
                mpris::MprisCommand::Pause => {
                    if self.playing {
                        self.toggle_playback();
                    }
                }
                mpris::MprisCommand::PlayPause => self.toggle_playback(),
                mpris::MprisCommand::Stop => {
                    self.engine.stop();
                    self.playing = false;
                    self.stream_now_playing = None;
                    self.discord.clear();
                }
                mpris::MprisCommand::Next => self.next_track(),
                mpris::MprisCommand::Previous => self.previous_track(),
                mpris::MprisCommand::SeekRelativeUs(delta_us) => {
                    let cur_ms = self.engine.position().as_millis() as i64;
                    let target = (cur_ms + delta_us / 1000).max(0) as u64;
                    self.seek_to(target);
                }
                mpris::MprisCommand::SetPositionUs(pos_us) => {
                    let target = (pos_us / 1000).max(0) as u64;
                    self.seek_to(target);
                }
                mpris::MprisCommand::SetVolume(vol) => {
                    self.muted_volume = None;
                    self.set_volume(vol);
                }
                mpris::MprisCommand::SetShuffle(enabled) => {
                    if self.shuffle_enabled != enabled {
                        self.toggle_shuffle();
                    }
                }
                mpris::MprisCommand::SetLoopStatus(status) => {
                    self.loop_mode = match status.as_str() {
                        "Track" => LoopMode::One,
                        "Playlist" => LoopMode::All,
                        _ => LoopMode::Off,
                    };
                }
            }
        }
        true
    }

    fn sync_mpris(&mut self) {
        let current = self.current_track.and_then(|i| self.library.get(i));
        let stream = self.stream_now_playing.as_ref();
        let (has_track, track_id, title, artist, album, duration_ms, artwork_path) =
            if let Some(t) = current {
                (
                    true,
                    format!("/org/sonarium/track/local_{}", self.current_track.unwrap_or(0)),
                    t.title.clone(),
                    t.artist.clone(),
                    t.album.clone(),
                    t.duration_ms,
                    t.artwork_path.clone(),
                )
            } else if let Some(s) = stream {
                (
                    true,
                    "/org/sonarium/track/stream".to_string(),
                    s.title.clone(),
                    s.artist.clone(),
                    s.album.clone(),
                    s.duration_ms,
                    None,
                )
            } else {
                (
                    false,
                    "/org/sonarium/track/none".to_string(),
                    String::new(),
                    String::new(),
                    String::new(),
                    0,
                    None,
                )
            };
        let loop_status = match self.loop_mode {
            LoopMode::Off => "None",
            LoopMode::All => "Playlist",
            LoopMode::One => "Track",
        };
        let pos_ms = self.engine.position().as_millis().min(u64::MAX as u128) as u64;
        self.mpris.update(mpris::MprisSnapshot {
            playing: self.playing,
            has_track,
            track_id,
            title,
            artist,
            album,
            duration_ms,
            position_ms: pos_ms,
            artwork_path,
            volume: self.volume,
            shuffle: self.shuffle_enabled,
            loop_status,
            can_go_next: !self.queue.is_empty(),
            can_go_prev: !self.queue.is_empty(),
        });
    }

    fn handle_global_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.search_focus.is_focused(window)
            || self.plugin_focus.is_focused(window)
            || self.playlist_name_focus.is_focused(window)
            || self.backup_pass_focus.is_focused(window)
        {
            return;
        }
        let key = event.keystroke.key.as_str();
        let mods = event.keystroke.modifiers;
        if (mods.control || mods.platform) && key == "f" {
            window.focus(&self.search_focus, cx);
            return;
        }
        if mods.control || mods.alt || mods.platform {
            return;
        }
        match key {
            "space" => self.toggle_playback(),
            "left" => {
                if mods.shift {
                    self.previous_track();
                } else {
                    let cur = self.engine.position().as_millis() as u64;
                    self.seek_to(cur.saturating_sub(5_000));
                }
            }
            "right" => {
                if mods.shift {
                    self.next_track();
                } else {
                    let cur = self.engine.position().as_millis() as u64;
                    self.seek_to(cur.saturating_add(5_000));
                }
            }
            "up" => {
                self.muted_volume = None;
                self.set_volume(self.volume + 0.05);
            }
            "down" => {
                self.muted_volume = None;
                self.set_volume(self.volume - 0.05);
            }
            "m" => self.toggle_mute(),
            "s" => self.toggle_shuffle(),
            "r" => self.cycle_loop_mode(),
            "q" => self.toggle_queue_sidebar(),
            "l" => {
                self.selected_album = None;
                self.selected_playlist = None;
                if self.view == View::Lyrics {
                    self.set_view(View::Home);
                } else {
                    self.set_view(View::Lyrics);
                    self.request_lyrics_for_current(false);
                }
            }
            "/" => {
                window.focus(&self.search_focus, cx);
            }
            _ => {}
        }
    }

    fn enqueue_track(&mut self, track_index: usize) {
        let Some(track) = self.library.get(track_index) else {
            return;
        };
        let title = track.title.clone();
        self.queue.push(track_index);
        if self.shuffle_enabled {
            self.unshuffled_queue.push(track_index);
        }
        self.status_message = format!("Added “{title}” to queue");
    }

    fn move_queue_item(&mut self, pos: usize, delta: isize) {
        let target = pos as isize + delta;
        if pos >= self.queue.len() || target < 0 || (target as usize) >= self.queue.len() {
            return;
        }
        let target = target as usize;
        self.queue.swap(pos, target);
        if self.queue_pos == pos {
            self.queue_pos = target;
        } else if self.queue_pos == target {
            self.queue_pos = pos;
        }
    }

    fn add_track_to_playlist(&mut self, track_index: usize) {
        let Some(track) = self.library.get(track_index) else {
            return;
        };
        let path = track.path.clone();
        let title = track.title.clone();
        if self.playlists.is_empty() {
            let stamp = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            self.playlists.push(Playlist {
                id: format!("playlist-{stamp}"),
                name: "My Playlist".to_string(),
                tracks: vec![path],
                remote_tracks: Vec::new(),
                artwork_path: None,
            });
            library::save_playlists(&self.data_dir, &self.playlists);
            self.status_message = format!("Added “{title}” to My Playlist");
            return;
        }
        let target_idx = self
            .selected_playlist
            .as_deref()
            .and_then(|id| self.playlists.iter().position(|p| p.id == id))
            .unwrap_or(0);
        let pl = &mut self.playlists[target_idx];
        if !pl.tracks.contains(&path) {
            pl.tracks.push(path);
            let pl_name = pl.name.clone();
            library::save_playlists(&self.data_dir, &self.playlists);
            self.status_message = format!("Added “{title}” to {pl_name}");
        } else {
            self.status_message = format!("Already in {}", pl.name);
        }
    }

    fn remove_track_from_playlist(&mut self, playlist_id: &str, track_path: &std::path::Path) {
        if let Some(pl) = self.playlists.iter_mut().find(|p| p.id == playlist_id) {
            pl.tracks.retain(|p| p != track_path);
            library::save_playlists(&self.data_dir, &self.playlists);
        }
    }

    fn stream_remote_track(&mut self, title: String, artist: String) {
        let cache_dir = self.data_dir.join("stream-cache");
        self.status_message = format!("Streaming {title} — {artist}…");
        self.plugin_host.enqueue(
            "youtube".to_string(),
            "online.youtube.play_query".to_string(),
            serde_json::json!({
                "title": title,
                "artist": artist,
                "binary": self.configured_ytdlp_binary(),
                "cache_dir": cache_dir.to_string_lossy().to_string(),
            }),
        );
    }

    fn play_remote_queue(&mut self, tracks: Vec<library::RemoteTrackRef>, start: usize) {
        if tracks.is_empty() {
            return;
        }
        self.remote_queue = tracks;
        let pos = start.min(self.remote_queue.len() - 1);
        self.play_remote_queue_pos(pos);
    }

    fn play_remote_queue_pos(&mut self, pos: usize) {
        let Some(track) = self.remote_queue.get(pos).cloned() else {
            self.playing = false;
            return;
        };
        self.remote_queue_pos = pos;
        self.stream_remote_track(track.title, track.artist);
        self.prefetch_next_remote();
    }

    fn advance_remote_queue(&mut self, wrap: bool) {
        if self.remote_queue.is_empty() {
            self.playing = false;
            self.stream_now_playing = None;
            return;
        }
        let next = self.remote_queue_pos + 1;
        if next < self.remote_queue.len() {
            self.play_remote_queue_pos(next);
        } else if wrap {
            self.play_remote_queue_pos(0);
        } else {
            self.playing = false;
            self.stream_now_playing = None;
            self.status_message = "Playlist finished".to_string();
        }
    }

    fn prefetch_next_remote(&self) {
        if self.strict_offline {
            return;
        }
        let next = self.remote_queue_pos + 1;
        let Some(track) = self.remote_queue.get(next) else {
            return;
        };
        let cache_dir = self.data_dir.join("stream-cache");
        self.plugin_host.enqueue(
            "youtube".to_string(),
            "online.youtube.prefetch".to_string(),
            serde_json::json!({
                "title": track.title,
                "artist": track.artist,
                "binary": self.configured_ytdlp_binary(),
                "cache_dir": cache_dir.to_string_lossy().to_string(),
            }),
        );
    }

    fn create_named_playlist(&mut self) {
        let name = self.playlist_name_input.as_str().trim().to_string();
        if name.is_empty() {
            self.status_message = "Enter a playlist name first".to_string();
            return;
        }
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let id = format!("playlist-{stamp}");
        self.playlists.push(Playlist {
            id: id.clone(),
            name: name.clone(),
            tracks: Vec::new(),
            remote_tracks: Vec::new(),
            artwork_path: None,
        });
        library::save_playlists(&self.data_dir, &self.playlists);
        self.playlist_name_input.clear();
        self.selected_playlist = Some(id);
        self.status_message = format!("Created playlist “{name}”");
    }

    fn export_encrypted_backup(&mut self) {
        let pass = self.backup_pass_input.as_str().trim().to_string();
        self.status_message = "Creating encrypted backup…".to_string();
        self.plugin_host.enqueue(
            "backup".to_string(),
            "backup.export".to_string(),
            serde_json::json!({
                "data_dir": self.data_dir.to_string_lossy().to_string(),
                "passphrase": pass,
            }),
        );
        self.backup_pass_input.clear();
    }

    fn toggle_jam(&mut self) {
        if self.jam.is_enabled() {
            self.jam.stop();
            self.status_message = "Sonarium Jam stopped".to_string();
        } else {
            self.jam.start();
            self.status_message = format!(
                "Sonarium Jam listening on {} · code {}",
                self.jam.bind_addr, self.jam.pairing_code
            );
        }
    }

    fn poll_jam(&mut self) -> bool {
        let cmds = self.jam.poll_commands();
        if cmds.is_empty() {
            return false;
        }
        for cmd in cmds {
            match cmd {
                jam::JamCommand::Play => {
                    if !self.playing {
                        self.toggle_playback();
                    }
                }
                jam::JamCommand::Pause => {
                    if self.playing {
                        self.toggle_playback();
                    }
                }
                jam::JamCommand::Toggle => self.toggle_playback(),
                jam::JamCommand::Next => self.next_track(),
                jam::JamCommand::Previous => self.previous_track(),
                jam::JamCommand::Volume(v) => {
                    self.muted_volume = None;
                    self.set_volume(v);
                }
                jam::JamCommand::SeekMs(ms) => self.seek_to(ms),
            }
        }
        true
    }

    fn sync_jam(&self) {
        if !self.jam.is_enabled() {
            return;
        }
        let current = self.current_track.and_then(|i| self.library.get(i));
        let stream = self.stream_now_playing.as_ref();
        let (title, artist, album, duration_ms) = if let Some(t) = current {
            (t.title.clone(), t.artist.clone(), t.album.clone(), t.duration_ms)
        } else if let Some(s) = stream {
            (s.title.clone(), s.artist.clone(), s.album.clone(), s.duration_ms)
        } else {
            (String::new(), String::new(), String::new(), 0)
        };
        self.jam.update(jam::JamStateSnapshot {
            playing: self.playing,
            title,
            artist,
            album,
            position_ms: self.engine.position().as_millis().min(u64::MAX as u128) as u64,
            duration_ms,
            volume: self.volume,
            shuffle: self.shuffle_enabled,
            loop_mode: match self.loop_mode {
                LoopMode::Off => "off".to_string(),
                LoopMode::All => "all".to_string(),
                LoopMode::One => "one".to_string(),
            },
            queue_len: self.queue.len() + self.remote_queue.len(),
        });
    }

    fn toggle_strict_offline(&mut self) {
        self.strict_offline = !self.strict_offline;
        sonarium_core::offline::set_strict_offline(self.strict_offline);
        let _ = std::fs::create_dir_all(&self.data_dir);
        let _ = std::fs::write(
            self.data_dir.join("offline.txt"),
            if self.strict_offline { "1" } else { "0" },
        );
        self.status_message = if self.strict_offline {
            "Strict offline mode enabled — all network requests blocked".to_string()
        } else {
            "Strict offline mode disabled".to_string()
        };
    }

    fn toggle_dsp_enabled(&mut self) {
        self.dsp_config.enabled = !self.dsp_config.enabled;
        self.engine.dsp().set_enabled(self.dsp_config.enabled);
        dsp::save_dsp_config(&self.data_dir, &self.dsp_config);
        self.status_message = if self.dsp_config.enabled {
            "Equalizer & DSP enabled".to_string()
        } else {
            "Equalizer bypassed".to_string()
        };
    }

    fn set_dsp_preamp_db(&mut self, db: f32) {
        let snapped = (db.clamp(-12.0, 12.0) * 2.0).round() / 2.0;
        self.dsp_config.enabled = true;
        self.dsp_config.preamp_db = snapped;
        self.engine.dsp().set_enabled(true);
        self.engine.dsp().set_preamp_db(snapped);
        dsp::save_dsp_config(&self.data_dir, &self.dsp_config);
    }

    fn set_dsp_band_db(&mut self, band: usize, db: f32) {
        if band < 5 {
            let snapped = (db.clamp(-12.0, 12.0) * 2.0).round() / 2.0;
            self.dsp_config.enabled = true;
            self.dsp_config.bands_db[band] = snapped;
            self.engine.dsp().set_enabled(true);
            self.engine.dsp().set_band_db(band, snapped);
            dsp::save_dsp_config(&self.data_dir, &self.dsp_config);
        }
    }

    fn apply_dsp_preset(&mut self, name: &str, preamp: f32, bands: [f32; 5], enabled: bool) {
        self.dsp_config.enabled = enabled;
        self.dsp_config.preamp_db = preamp;
        self.dsp_config.bands_db = bands;
        self.engine.dsp().apply_preset(preamp, bands, enabled);
        dsp::save_dsp_config(&self.data_dir, &self.dsp_config);
        self.status_message = format!("EQ preset: {name}");
    }

    fn enrich_track_metadata(&self, track: &Track) {
        self.plugin_host.enqueue(
            "metadata".to_string(),
            "metadata.enrich".to_string(),
            serde_json::json!({
                "path": track.path.to_string_lossy().to_string(),
                "title": track.title,
                "artist": track.artist,
                "data_dir": self.data_dir.to_string_lossy().to_string(),
            }),
        );
    }

    fn enrich_missing_metadata(&mut self) {
        let targets: Vec<Track> = self
            .library
            .iter()
            .filter(|t| {
                t.artwork_path.is_none()
                    || t.album == "Singles"
                    || t.artist == "Unknown Artist"
            })
            .take(25)
            .cloned()
            .collect();
        if targets.is_empty() {
            self.status_message = "All tracks already have metadata & cover art".to_string();
            return;
        }
        let count = targets.len();
        for track in targets {
            self.enrich_track_metadata(&track);
        }
        self.status_message = format!("Enriching metadata & cover art for {count} tracks…");
    }

    fn save_current_stream_to_library(&mut self) {
        let Some(stream) = self.stream_now_playing.as_ref() else {
            return;
        };
        let Some(src_path) = stream.path.as_ref() else {
            self.status_message = "Stream is not cached on disk yet".to_string();
            return;
        };
        let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
            return;
        };
        let dest_dir = home.join("Downloads/Sonarium");
        if let Err(err) = std::fs::create_dir_all(&dest_dir) {
            self.status_message = format!("Could not create Downloads/Sonarium: {err}");
            return;
        }
        let ext = src_path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("m4a");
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
        let filename = format!("{} - {}.{}", safe(&stream.artist), safe(&stream.title), ext);
        let dest_path = dest_dir.join(filename);
        match std::fs::copy(src_path, &dest_path) {
            Ok(_) => {
                self.rescan();
                self.status_message = format!("Saved to {}", dest_path.display());
            }
            Err(err) => {
                self.status_message = format!("Save failed: {err}");
            }
        }
    }

    fn play_queue_pos(&mut self, pos: usize) -> bool {
        let Some(&track_index) = self.queue.get(pos) else {
            self.playing = false;
            return false;
        };
        self.queue_pos = pos;
        self.load_track(track_index)
    }

    fn load_track(&mut self, track_index: usize) -> bool {
        self.stream_now_playing = None;
        let Some(track) = self.library.get(track_index).cloned() else {
            self.playing = false;
            return false;
        };
        self.current_track = Some(track_index);
        match self.engine.play(&track.path) {
            Ok(()) => {
                self.playing = true;
                self.status_message = format!("Playing {} — {}", track.title, track.artist);
                self.sync_discord_presence();
                self.history.record_play(
                    track.title.clone(),
                    track.artist.clone(),
                    Some(track.album.clone()),
                    track.duration_ms,
                    "local",
                    track.path.to_string_lossy().to_string(),
                );
                self.request_lyrics_for_current(false);
                if !self.strict_offline
                    && (track.artwork_path.is_none()
                        || track.album == "Singles"
                        || track.artist == "Unknown Artist")
                {
                    self.enrich_track_metadata(&track);
                }
                true
            }
            Err(error) => {
                self.playing = false;
                self.status_message = error;
                false
            }
        }
    }

    fn play_album(&mut self, album: &str, artist: &str) {
        let indices: Vec<usize> = self
            .library
            .iter()
            .enumerate()
            .filter(|(_, track)| track.album == album && track.artist == artist)
            .map(|(index, _)| index)
            .collect();
        self.play_list(indices, 0);
    }

    fn shuffle_album(&mut self, album: &str, artist: &str) {
        let mut indices: Vec<usize> = self
            .library
            .iter()
            .enumerate()
            .filter(|(_, track)| track.album == album && track.artist == artist)
            .map(|(index, _)| index)
            .collect();
        shuffle(&mut indices);
        self.play_list(indices, 0);
    }

    fn advance_internal(&mut self, wrap: bool) -> bool {
        if self.queue.is_empty() {
            self.playing = false;
            return false;
        }
        let next = self.queue_pos + 1;
        if next < self.queue.len() {
            self.play_queue_pos(next)
        } else if wrap {
            self.play_queue_pos(0)
        } else {
            self.playing = false;
            self.engine.stop();
            self.status_message = "Queue finished".to_string();
            self.discord.clear();
            false
        }
    }

    fn next_track(&mut self) {
        if self.stream_now_playing.is_some() && !self.remote_queue.is_empty() {
            self.advance_remote_queue(true);
            return;
        }
        if !self.queue.is_empty() {
            let next = (self.queue_pos + 1) % self.queue.len();
            self.play_queue_pos(next);
        }
    }

    fn previous_track(&mut self) {
        if self.stream_now_playing.is_some() && !self.remote_queue.is_empty() {
            let prev = if self.remote_queue_pos == 0 {
                self.remote_queue.len() - 1
            } else {
                self.remote_queue_pos - 1
            };
            self.play_remote_queue_pos(prev);
            return;
        }
        if self.queue.is_empty() {
            return;
        }
        if self.engine.position() > Duration::from_secs(3) {
            self.play_queue_pos(self.queue_pos);
            return;
        }
        let previous = if self.queue_pos == 0 {
            self.queue.len() - 1
        } else {
            self.queue_pos - 1
        };
        self.play_queue_pos(previous);
    }

    fn toggle_playback(&mut self) {
        if self.playing {
            self.engine.pause();
            self.playing = false;
            self.sync_discord_presence();
            return;
        }
        if self.stream_now_playing.is_some() && self.engine.has_player() {
            self.engine.resume();
            self.playing = true;
            return;
        }
        if let Some(track_index) = self.current_track {
            if let Some(pos) = self.queue.iter().position(|&index| index == track_index) {
                if self.engine.has_player() {
                    self.engine.resume();
                    self.playing = true;
                    self.sync_discord_presence();
                    return;
                }
                self.play_queue_pos(pos);
                return;
            }
        }
        if !self.queue.is_empty() {
            let pos = self.queue_pos.min(self.queue.len() - 1);
            self.play_queue_pos(pos);
        } else if !self.library.is_empty() {
            let all: Vec<usize> = (0..self.library.len()).collect();
            self.play_list(all, 0);
        }
    }

    fn toggle_favorite(&mut self, track_index: usize) {
        let Some(track) = self.library.get(track_index) else {
            return;
        };
        let path = track.path.clone();
        if !self.favorites.remove(&path) {
            self.favorites.insert(path);
            self.status_message = format!("Added {} to favorites", track.title);
        } else {
            self.status_message = format!("Removed {} from favorites", track.title);
        }
        library::save_favorites(&self.data_dir, &self.favorites);
    }

    fn favorites_indices(&self) -> Vec<usize> {
        self.library
            .iter()
            .enumerate()
            .filter(|(_, track)| self.favorites.contains(&track.path))
            .map(|(index, _)| index)
            .collect()
    }

    fn play_favorites(&mut self) {
        let indices = self.favorites_indices();
        if indices.is_empty() {
            self.status_message = "No favorites yet — tap the heart on a track".to_string();
            return;
        }
        self.play_list(indices, 0);
    }

    fn save_queue_as_playlist(&mut self) {
        if self.queue.is_empty() {
            self.status_message = "Queue is empty — play something first".to_string();
            return;
        }
        let tracks: Vec<PathBuf> = self
            .queue
            .iter()
            .filter_map(|&index| self.library.get(index).map(|track| track.path.clone()))
            .collect();
        if tracks.is_empty() {
            return;
        }
        let name = format!("Playlist {}", self.playlists.len() + 1);
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        let playlist = Playlist {
            id: format!("playlist-{stamp}"),
            name: name.clone(),
            tracks,
            remote_tracks: Vec::new(),
            artwork_path: None,
        };
        self.playlists.push(playlist);
        library::save_playlists(&self.data_dir, &self.playlists);
        self.status_message = format!("Saved {} tracks as {name}", self.queue.len());
    }

    fn play_playlist(&mut self, playlist_id: &str) {
        let Some(playlist) = self.playlists.iter().find(|item| item.id == playlist_id) else {
            return;
        };
        let paths = playlist.tracks.clone();
        let indices: Vec<usize> = paths
            .iter()
            .filter_map(|path| self.library.iter().position(|track| &track.path == path))
            .collect();
        if indices.is_empty() {
            self.status_message = "Playlist tracks are not in the current library".to_string();
            return;
        }
        self.play_list(indices, 0);
    }

    fn delete_playlist(&mut self, playlist_id: &str) {
        let before = self.playlists.len();
        self.playlists.retain(|playlist| playlist.id != playlist_id);
        if self.playlists.len() != before {
            library::save_playlists(&self.data_dir, &self.playlists);
            self.status_message = "Playlist deleted".to_string();
        }
    }

    fn play_all(&mut self) {
        let all: Vec<usize> = (0..self.library.len()).collect();
        self.play_list(all, 0);
    }

    fn shuffle_all(&mut self) {
        let mut indices: Vec<usize> = (0..self.library.len()).collect();
        shuffle(&mut indices);
        self.play_list(indices, 0);
    }

    fn toggle_theme(&mut self) {
        self.theme_mode = match self.theme_mode {
            ThemeMode::Dark => ThemeMode::Light,
            ThemeMode::Light => ThemeMode::Dark,
        };
        if let Some(file) = self.available_themes.get(self.selected_theme) {
            if let Ok(theme) = file.resolve(self.theme_mode) {
                self.theme = theme;
            }
        }
    }

    fn rescan(&mut self) {
        let old_queue_paths: Vec<PathBuf> = self
            .queue
            .iter()
            .filter_map(|&index| self.library.get(index).map(|track| track.path.clone()))
            .collect();
        let current_path = self
            .current_track
            .and_then(|index| self.library.get(index))
            .map(|track| track.path.clone());
        self.music_dirs = library::music_dirs();
        self.library = library::scan_library(&self.music_dirs);
        self.queue = old_queue_paths
            .iter()
            .filter_map(|path| self.library.iter().position(|track| &track.path == path))
            .collect();
        self.current_track = current_path
            .and_then(|path| self.library.iter().position(|track| &track.path == &path));
        self.queue_pos = self
            .current_track
            .and_then(|index| self.queue.iter().position(|&item| item == index))
            .unwrap_or(0);
        self.status_message = format!(
            "Rescanned library · {} tracks in {}",
            self.library.len(),
            self.music_dirs
                .iter()
                .map(|path| path.display().to_string())
                .collect::<Vec<_>>()
                .join(", ")
        );
    }

    fn filtered_indices(&self) -> Vec<usize> {
        self.library
            .iter()
            .enumerate()
            .filter(|(_, track)| library::matches_query(track, &self.search_query))
            .map(|(index, _)| index)
            .collect()
    }

    #[allow(dead_code)]
    fn recent_indices(&self) -> Vec<usize> {
        let mut indices: Vec<usize> = (0..self.library.len()).collect();
        indices.sort_by(|&a, &b| {
            self.library[b]
                .modified_s
                .cmp(&self.library[a].modified_s)
                .then_with(|| self.library[a].title.cmp(&self.library[b].title))
        });
        indices
    }
}

fn shuffle(indices: &mut [usize]) {
    if indices.len() < 2 {
        return;
    }
    let mut state = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos() as u64)
        .unwrap_or(0x9e37_79b9_7f4a_7c15)
        | 1;
    for index in (1..indices.len()).rev() {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        let swap = (state as usize) % (index + 1);
        indices.swap(index, swap);
    }
}

fn gpui_color(color: Color) -> gpui::Rgba {
    rgba(color.to_rgba_u32())
}

fn mix(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    Color::new(
        a.r + (b.r - a.r) * t,
        a.g + (b.g - a.g) * t,
        a.b + (b.b - a.b) * t,
        a.a + (b.a - a.a) * t,
    )
}

fn icon(svg_data: &'static str, size: f32, color: Color) -> gpui::AnyElement {
    svg()
        .size(px(size))
        .flex_shrink_0()
        .data(svg_data.as_bytes())
        .text_color(gpui_color(color))
        .into_any_element()
}

fn tone_color(theme: &Theme, tone: Tone) -> Color {
    match tone {
        Tone::Neutral => theme.colors.muted_foreground,
        Tone::Info => theme.colors.accent_blue,
        Tone::Success => theme.colors.accent_green,
        Tone::Warning => theme.colors.accent_yellow,
        Tone::Error => theme.colors.accent_red,
    }
}

fn button_color(theme: &Theme, kind: ActionKind) -> (Color, Color) {
    match kind {
        ActionKind::Primary => (theme.colors.primary, theme.colors.primary_foreground),
        ActionKind::Secondary => (theme.colors.popover, theme.colors.foreground),
        ActionKind::Quiet => (theme.colors.card, theme.colors.muted_foreground),
        ActionKind::Destructive => (theme.colors.accent_red, theme.colors.accent_red_foreground),
    }
}

fn action_button(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    kind: ActionKind,
    theme: &Theme,
    enabled: bool,
    cx: &mut Context<SonariumApp>,
    on_click: impl Fn(&mut SonariumApp, &mut Context<SonariumApp>) + 'static,
) -> gpui::AnyElement {
    let colors = &theme.colors;
    let (background, foreground) = button_color(theme, kind);
    let border = match kind {
        ActionKind::Primary => colors.primary,
        ActionKind::Secondary => colors.primary.with_alpha(0.5),
        ActionKind::Quiet => colors.border,
        ActionKind::Destructive => colors.accent_red,
    };
    let id: SharedString = id.into();
    let label: SharedString = label.into();
    div()
        .id(id)
        .flex()
        .flex_row()
        .items_center()
        .justify_center()
        .gap(px(8.0))
        .h(px(40.0))
        .px(px(18.0))
        .rounded(px(8.0))
        .bg(gpui_color(if enabled { background } else { colors.muted }))
        .border(px(1.0))
        .border_color(gpui_color(if enabled { border } else { colors.border }))
        .text_color(gpui_color(if enabled {
            foreground
        } else {
            colors.muted_foreground
        }))
        .text_size(px(13.0))
        .font_weight(FontWeight::SEMIBOLD)
        .when(enabled, |element| element.cursor_pointer())
        .child(label)
        .on_click(cx.listener(move |this, _, _, cx| {
            if !enabled {
                return;
            }
            on_click(this, cx);
            cx.notify();
        }))
        .into_any_element()
}

#[allow(dead_code, clippy::too_many_arguments)]
fn hero_button(
    id: &'static str,
    label: &'static str,
    icon_data: Option<&'static str>,
    filled: bool,
    theme: &Theme,
    enabled: bool,
    cx: &mut Context<SonariumApp>,
    on_click: impl Fn(&mut SonariumApp, &mut Context<SonariumApp>) + 'static,
) -> gpui::AnyElement {
    let colors = &theme.colors;
    let foreground = if filled {
        colors.primary_foreground
    } else if enabled {
        colors.foreground
    } else {
        colors.muted_foreground
    };
    let mut button = div()
        .id(id)
        .flex()
        .flex_row()
        .items_center()
        .justify_center()
        .gap(px(8.0))
        .h(px(44.0))
        .px(px(22.0))
        .rounded(px(8.0))
        .border(px(1.0))
        .border_color(gpui_color(if enabled {
            colors.primary.with_alpha(0.7)
        } else {
            colors.border
        }))
        .text_size(px(14.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(gpui_color(foreground));
    if filled && enabled {
        button = button.bg(gpui_color(colors.primary));
    }
    if let Some(icon_data) = icon_data {
        button = button.child(icon(icon_data, 14.0, foreground));
    }
    button
        .when(enabled, |element| element.cursor_pointer())
        .child(label)
        .on_click(cx.listener(move |this, _, _, cx| {
            if !enabled {
                return;
            }
            on_click(this, cx);
            cx.notify();
        }))
        .into_any_element()
}

#[allow(dead_code, clippy::too_many_arguments)]
fn square_button(
    id: impl Into<SharedString>,
    child: gpui::AnyElement,
    width: f32,
    height: f32,
    background: Option<Color>,
    border: Color,
    enabled: bool,
    cx: &mut Context<SonariumApp>,
    on_click: impl Fn(&mut SonariumApp, &mut Context<SonariumApp>) + 'static,
) -> gpui::AnyElement {
    let id: SharedString = id.into();
    let mut button = div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .w(px(width))
        .h(px(height))
        .flex_shrink_0()
        .rounded(px(8.0))
        .border(px(1.0))
        .border_color(gpui_color(border));
    if let Some(background) = background {
        button = button.bg(gpui_color(background));
    }
    button
        .when(enabled, |element| element.cursor_pointer())
        .child(child)
        .on_click(cx.listener(move |this, _, _, cx| {
            if !enabled {
                return;
            }
            on_click(this, cx);
            cx.notify();
        }))
        .into_any_element()
}

fn section_title(title: &str, subtitle: Option<&str>, theme: &Theme) -> gpui::AnyElement {
    let colors = &theme.colors;
    let mut column = div().flex().flex_col().gap(px(4.0)).child(
        div()
            .text_size(px(20.0))
            .font_weight(FontWeight::BOLD)
            .text_color(gpui_color(colors.foreground))
            .child(SharedString::from(title.to_string())),
    );
    if let Some(subtitle) = subtitle {
        column = column.child(
            div()
                .text_size(px(13.0))
                .text_color(gpui_color(colors.muted_foreground))
                .child(SharedString::from(subtitle.to_string())),
        );
    }
    column.into_any_element()
}

fn info_card(theme: &Theme) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .p(px(20.0))
        .rounded(px(10.0))
        .bg(gpui_color(theme.colors.card))
        .border(px(theme.border_width))
        .border_color(gpui_color(theme.colors.border))
}

#[allow(dead_code)]
fn stat_card(label: &str, value: String, accent: Color, theme: &Theme) -> gpui::AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .flex_grow(1.0)
        .flex_basis(px(140.0))
        .min_w(px(120.0))
        .p(px(16.0))
        .rounded(px(10.0))
        .bg(gpui_color(theme.colors.card))
        .border(px(theme.border_width))
        .border_color(gpui_color(theme.colors.border))
        .child(
            div()
                .text_size(px(11.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(gpui_color(accent))
                .child(SharedString::from(label.to_ascii_uppercase())),
        )
        .child(
            div()
                .text_size(px(28.0))
                .font_weight(FontWeight::BOLD)
                .text_color(gpui_color(theme.colors.foreground))
                .child(SharedString::from(value)),
        )
        .into_any_element()
}

fn album_accent(theme: &Theme, name: &str) -> Color {
    let palette = [
        theme.colors.primary,
        theme.colors.accent_cyan,
        theme.colors.accent_purple,
        theme.colors.accent_green,
        theme.colors.accent_yellow,
        theme.colors.accent_orange,
        theme.colors.accent_blue,
    ];
    let sum: usize = name.bytes().map(|byte| byte as usize).sum();
    palette[sum % palette.len()]
}

fn cover_initial(title: &str) -> String {
    title
        .chars()
        .find(|character| character.is_alphanumeric())
        .map(|character| character.to_uppercase().to_string())
        .unwrap_or_else(|| "♪".to_string())
}

fn cover_art(theme: &Theme, title: &str, size: f32, accent: Color, artwork: Option<&std::path::Path>) -> gpui::Div {
    let colors = &theme.colors;
    let top = mix(accent, colors.background, 0.18);
    let bottom = mix(accent, colors.background, 0.84);
    let mut frame = div()
        .relative()
        .flex()
        .items_center()
        .justify_center()
        .size(px(size))
        .flex_shrink_0()
        .rounded(px(8.0))
        .overflow_hidden()
        .border(px(2.0))
        .border_color(gpui_color(accent.with_alpha(0.7)))
        .bg(linear_gradient(
            135.0,
            linear_color_stop(gpui_color(top), 0.0),
            linear_color_stop(gpui_color(bottom), 1.0),
        ));

    if let Some(path) = artwork {
        frame = frame.child(
            img(path.to_path_buf())
                .absolute()
                .top_0()
                .left_0()
                .size(px(size))
                .object_fit(ObjectFit::Cover),
        );
    } else {
        frame = frame
            .child(
                div()
                    .absolute()
                    .top(px(-size * 0.2))
                    .right(px(-size * 0.14))
                    .size(px(size * 0.64))
                    .rounded(px(size * 0.32))
                    .bg(gpui_color(colors.background.with_alpha(0.32))),
            )
            .child(
                div()
                    .absolute()
                    .bottom(px(-size * 0.3))
                    .left(px(-size * 0.1))
                    .size(px(size * 0.82))
                    .rounded(px(size * 0.14))
                    .bg(gpui_color(colors.background.with_alpha(0.42))),
            )
            .child(
                div()
                    .text_size(px(size * 0.4))
                    .font_weight(FontWeight::BOLD)
                    .text_color(gpui_color(mix(colors.foreground, accent, 0.25)))
                    .child(SharedString::from(cover_initial(title))),
            );
    }
    frame
}

fn album_artwork<'a>(app: &'a SonariumApp, album: &AlbumGroup) -> Option<&'a std::path::Path> {
    album
        .track_indices
        .iter()
        .filter_map(|&index| app.library.get(index))
        .find_map(|track| track.artwork_path.as_deref())
}

fn track_row(
    theme: &Theme,
    track: &Track,
    track_index: usize,
    number: usize,
    row_key: &str,
    current: bool,
    playing: bool,
    favorite: bool,
    queue: Vec<usize>,
    queue_pos: usize,
    cx: &mut Context<SonariumApp>,
) -> gpui::AnyElement {
    let colors = &theme.colors;
    let row_id = SharedString::from(format!("row-{row_key}-{number}-{track_index}"));
    let fav_id = SharedString::from(format!("fav-{row_key}-{number}-{track_index}"));
    let active = current;
    let show_pause = current && playing;
    let title_color = if active {
        colors.primary
    } else {
        colors.foreground
    };
    let hover_bg = mix(colors.background, colors.foreground, 0.06);
    let active_bg = mix(colors.background, colors.primary, 0.14);
    let heart_color = if favorite {
        colors.primary
    } else {
        colors.muted_foreground.with_alpha(0.6)
    };
    let accent = album_accent(theme, &track.album);

    div()
        .id(row_id)
        .flex()
        .flex_row()
        .items_center()
        .gap(px(12.0))
        .h(px(52.0))
        .px(px(12.0))
        .rounded(px(8.0))
        .bg(gpui_color(if active {
            active_bg
        } else {
            colors.background.with_alpha(0.0)
        }))
        .hover(move |s| {
            s.bg(gpui_color(if active {
                active_bg
            } else {
                hover_bg
            }))
        })
        .cursor_pointer()
        .on_click(cx.listener(move |this, _, _, cx| {
            if this.current_track == Some(track_index) {
                this.toggle_playback();
            } else {
                this.play_list(queue.clone(), queue_pos);
            }
            cx.notify();
        }))
        .child(
            div()
                .w(px(26.0))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .child(if active {
                    icon(
                        if show_pause { ICON_PAUSE } else { ICON_PLAY },
                        12.0,
                        colors.primary,
                    )
                } else {
                    div()
                        .text_size(px(12.0))
                        .text_color(gpui_color(colors.muted_foreground))
                        .child(SharedString::from(number.to_string()))
                        .into_any_element()
                }),
        )
        .child(cover_art(
            theme,
            &track.album,
            36.0,
            accent,
            track.artwork_path.as_deref(),
        ))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .flex_grow(1.0)
                .flex_basis(px(200.0))
                .min_w(px(0.0))
                .overflow_hidden()
                .child(
                    div()
                        .text_size(px(14.0))
                        .font_weight(if active {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::MEDIUM
                        })
                        .text_color(gpui_color(title_color))
                        .overflow_hidden()
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .child(SharedString::from(track.title.clone())),
                )
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(gpui_color(colors.muted_foreground))
                        .overflow_hidden()
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .child(SharedString::from(track.artist.clone())),
                ),
        )
        .child(
            div()
                .flex_grow(1.0)
                .flex_basis(px(140.0))
                .min_w(px(0.0))
                .overflow_hidden()
                .text_size(px(13.0))
                .text_color(gpui_color(colors.muted_foreground))
                .text_ellipsis()
                .whitespace_nowrap()
                .child(SharedString::from(track.album.clone())),
        )
        .child(
            div()
                .w(px(48.0))
                .flex_shrink_0()
                .text_size(px(12.0))
                .text_color(gpui_color(colors.muted_foreground))
                .child(SharedString::from(library::format_duration(
                    track.duration_ms,
                ))),
        )
        // row btns
        .child(
            div()
                .id(SharedString::from(format!("enq-{row_key}-{number}-{track_index}")))
                .flex()
                .items_center()
                .justify_center()
                .h(px(26.0))
                .px(px(6.0))
                .flex_shrink_0()
                .rounded(px(6.0))
                .hover(move |s| s.bg(gpui_color(hover_bg)))
                .text_size(px(11.0))
                .text_color(gpui_color(colors.muted_foreground))
                .cursor_pointer()
                .child("+Q")
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.enqueue_track(track_index);
                    cx.notify();
                })),
        )
        .child(
            div()
                .id(SharedString::from(format!("addpl-{row_key}-{number}-{track_index}")))
                .flex()
                .items_center()
                .justify_center()
                .h(px(26.0))
                .px(px(6.0))
                .flex_shrink_0()
                .rounded(px(6.0))
                .hover(move |s| s.bg(gpui_color(hover_bg)))
                .text_size(px(11.0))
                .text_color(gpui_color(colors.muted_foreground))
                .cursor_pointer()
                .child("+P")
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.add_track_to_playlist(track_index);
                    cx.notify();
                })),
        )
        .child(
            div()
                .id(fav_id)
                .flex()
                .items_center()
                .justify_center()
                .size(px(32.0))
                .flex_shrink_0()
                .rounded(px(16.0))
                .hover(move |s| s.bg(gpui_color(hover_bg)))
                .cursor_pointer()
                .child(icon(
                    if favorite {
                        ICON_HEART_FILLED
                    } else {
                        ICON_HEART
                    },
                    16.0,
                    heart_color,
                ))
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.toggle_favorite(track_index);
                    cx.notify();
                })),
        )
        .into_any_element()
}

fn render_sidebar(
    app: &SonariumApp,
    theme: &Theme,
    cx: &mut Context<SonariumApp>,
) -> gpui::AnyElement {
    let colors = &theme.colors;
    let hover_bg = mix(colors.card, colors.foreground, 0.07);
    let active_bg = mix(colors.card, colors.primary, 0.18);

    let mut sidebar = div()
        .flex()
        .flex_col()
        .w(px(224.0))
        .h_full()
        .flex_shrink_0()
        .px(px(12.0))
        .py(px(16.0))
        .gap(px(4.0))
        .bg(gpui_color(colors.card))
        .border_r(px(1.0))
        .border_color(gpui_color(colors.border));

    sidebar = sidebar.child(
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(10.0))
            .px(px(10.0))
            .pb(px(14.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(28.0))
                    .rounded(px(8.0))
                    .bg(gpui_color(colors.primary))
                    .text_size(px(15.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(gpui_color(colors.primary_foreground))
                    .child("S"),
            )
            .child(
                div()
                    .text_size(px(15.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(gpui_color(colors.foreground))
                    .child("Sonarium"),
            ),
    );

    let section_label = |label: &'static str| -> gpui::AnyElement {
        div()
            .px(px(10.0))
            .pt(px(10.0))
            .pb(px(4.0))
            .text_size(px(11.0))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(gpui_color(colors.muted_foreground.with_alpha(0.7)))
            .child(label)
            .into_any_element()
    };

    let nav_item = |view: View, label_override: Option<&'static str>| -> gpui::AnyElement {
        let selected = app.view == view;
        let foreground = if selected {
            colors.foreground
        } else {
            colors.sidebar_left_foreground
        };
        let icon_color = if selected {
            colors.primary
        } else {
            colors.muted_foreground
        };
        let id = SharedString::from(format!("nav-{}", view.label().to_ascii_lowercase()));
        let text = label_override.unwrap_or_else(|| view.label());
        div()
            .id(id)
            .flex()
            .flex_row()
            .items_center()
            .gap(px(12.0))
            .h(px(36.0))
            .px(px(10.0))
            .rounded(px(8.0))
            .bg(gpui_color(if selected {
                active_bg
            } else {
                colors.card.with_alpha(0.0)
            }))
            .hover(move |s| {
                s.bg(gpui_color(if selected { active_bg } else { hover_bg }))
            })
            .cursor_pointer()
            .child(icon(view.icon_svg(), 18.0, icon_color))
            .child(
                div()
                    .text_size(px(13.0))
                    .font_weight(if selected {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::MEDIUM
                    })
                    .text_color(gpui_color(foreground))
                    .child(SharedString::from(text)),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.selected_album = None;
                this.selected_playlist = None;
                this.confirm_delete_playlist = None;
                this.set_view(view);
                if view == View::Lyrics {
                    this.request_lyrics_for_current(false);
                } else if view == View::History {
                    this.history.refresh();
                }
                cx.notify();
            }))
            .into_any_element()
    };

    sidebar = sidebar.child(section_label("DISCOVER"));
    for view in [View::Home, View::Search, View::Lyrics] {
        sidebar = sidebar.child(nav_item(view, None));
    }

    sidebar = sidebar.child(section_label("LIBRARY"));
    sidebar = sidebar.child(nav_item(View::Library, Some("Songs")));
    sidebar = sidebar.child(nav_item(View::Albums, None));
    sidebar = sidebar.child(nav_item(View::Favorites, None));
    sidebar = sidebar.child(nav_item(View::Playlists, None));
    sidebar = sidebar.child(nav_item(View::History, None));

    // sidebar playlists
    if !app.playlists.is_empty() {
        sidebar = sidebar.child(section_label("YOUR PLAYLISTS"));
        let mut pl_scroll = div()
            .id("sidebar-playlists-scroll")
            .flex()
            .flex_col()
            .flex_grow(1.0)
            .min_h(px(0.0))
            .gap(px(2.0))
            .overflow_y_scroll();
        for pl in &app.playlists {
            let pl_id = pl.id.clone();
            pl_scroll = pl_scroll.child(
                div()
                    .id(SharedString::from(format!("sidebar-pl-{}", pl.id)))
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .h(px(32.0))
                    .px(px(10.0))
                    .rounded(px(6.0))
                    .hover(move |s| s.bg(gpui_color(hover_bg)))
                    .cursor_pointer()
                    .child(
                        div()
                            .flex_grow(1.0)
                            .min_w(px(0.0))
                            .overflow_hidden()
                            .text_ellipsis()
                            .whitespace_nowrap()
                            .text_size(px(13.0))
                            .text_color(gpui_color(colors.muted_foreground))
                            .child(SharedString::from(pl.name.clone())),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(gpui_color(colors.muted_foreground.with_alpha(0.6)))
                            .child(SharedString::from(
                                (pl.tracks.len() + pl.remote_tracks.len()).to_string(),
                            )),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.selected_album = None;
                        this.selected_playlist = Some(pl_id.clone());
                        this.set_view(View::Playlists);
                        cx.notify();
                    })),
            );
        }
        sidebar = sidebar.child(pl_scroll);
    } else {
        sidebar = sidebar.child(div().flex_grow(1.0).min_h(px(6.0)));
    }

    sidebar = sidebar.child(
        div()
            .h(px(1.0))
            .w_full()
            .my(px(6.0))
            .bg(gpui_color(colors.border)),
    );
    for view in [View::Plugins, View::Settings] {
        sidebar = sidebar.child(nav_item(view, None));
    }
    sidebar.into_any_element()
}

fn render_header(
    app: &SonariumApp,
    theme: &Theme,
    cx: &mut Context<SonariumApp>,
) -> gpui::AnyElement {
    let colors = &theme.colors;
    let hover_bg = mix(colors.background, colors.foreground, 0.08);
    let placeholder = app.search_query.is_empty();
    let query_text = if placeholder {
        "Search songs, artists, YouTube…".to_string()
    } else {
        app.search_query.clone()
    };
    let query_color = if placeholder {
        colors.muted_foreground
    } else {
        colors.input_foreground
    };
    let mut search_box = div()
        .id("header-search")
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .w(px(300.0))
        .h(px(36.0))
        .px(px(14.0))
        .flex_shrink_0()
        .rounded(px(18.0))
        .bg(gpui_color(colors.input))
        .border(px(1.0))
        .border_color(gpui_color(colors.border))
        .track_focus(&app.search_focus)
        .cursor_pointer()
        .child(icon(ICON_SEARCH, 15.0, colors.muted_foreground))
        .child(
            div()
                .flex_grow(1.0)
                .min_w(px(0.0))
                .overflow_hidden()
                .text_ellipsis()
                .whitespace_nowrap()
                .text_size(px(13.0))
                .text_color(gpui_color(query_color))
                .child(SharedString::from(query_text)),
        )
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, window, cx| {
                window.focus(&this.search_focus, cx);
                cx.notify();
            }),
        )
        .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
            let enter = this.search_input.handle_key(event, cx);
            this.search_query = this.search_input.value.clone();
            if !this.search_query.is_empty() {
                this.view = View::Search;
            }
            if enter {
                let results = this.filtered_indices();
                if let Some((start, _)) = results.iter().enumerate().next() {
                    this.play_list(results, start);
                } else if !this.search_query.trim().is_empty() {
                    this.search_online_youtube();
                }
            }
            cx.notify();
        }));
    if !app.search_query.is_empty() {
        search_box = search_box.child(
            div()
                .id("header-search-clear")
                .px(px(6.0))
                .py(px(1.0))
                .rounded(px(10.0))
                .hover(move |s| s.bg(gpui_color(hover_bg)))
                .text_color(gpui_color(colors.muted_foreground))
                .text_size(px(13.0))
                .cursor_pointer()
                .child("×")
                .on_click(cx.listener(|this, _, _, cx| {
                    cx.stop_propagation();
                    this.search_query.clear();
                    this.search_input.clear();
                    cx.notify();
                })),
        );
    }

    let heading_text = if let Some((album, _)) = &app.selected_album {
        album.clone()
    } else if let Some(pl_id) = &app.selected_playlist {
        app.playlists
            .iter()
            .find(|p| &p.id == pl_id)
            .map(|p| p.name.clone())
            .unwrap_or_else(|| "Playlist".to_string())
    } else if app.view == View::Library {
        "Songs".to_string()
    } else {
        app.view.label().to_string()
    };
    let can_go_back = app.selected_album.is_some() || app.selected_playlist.is_some();

    div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(16.0))
        .w_full()
        .h(px(58.0))
        .px(px(28.0))
        .flex_shrink_0()
        .border_b(px(1.0))
        .border_color(gpui_color(colors.border.with_alpha(0.6)))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(12.0))
                .min_w(px(0.0))
                .flex_grow(1.0)
                .when(can_go_back, |el| {
                    el.child(
                        div()
                            .id("header-back-btn")
                            .px(px(10.0))
                            .py(px(5.0))
                            .rounded(px(8.0))
                            .bg(gpui_color(colors.card))
                            .hover(move |s| s.bg(gpui_color(hover_bg)))
                            .text_size(px(13.0))
                            .text_color(gpui_color(colors.foreground))
                            .cursor_pointer()
                            .child("← Back")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.selected_album = None;
                                this.selected_playlist = None;
                                cx.notify();
                            })),
                    )
                })
                .child(
                    div()
                        .text_size(px(20.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(gpui_color(colors.foreground))
                        .overflow_hidden()
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .child(SharedString::from(heading_text)),
                ),
        )
        .child(search_box)
        .into_any_element()
}

fn render_track_rows(
    app: &SonariumApp,
    theme: &Theme,
    indices: &[usize],
    row_key: &str,
    cx: &mut Context<SonariumApp>,
) -> gpui::AnyElement {
    let colors = &theme.colors;
    let queue = indices.to_vec();
    let mut list = div().flex().flex_col().gap(px(2.0));
    // table cols
    list = list.child(
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(12.0))
            .px(px(12.0))
            .pb(px(8.0))
            .mb(px(4.0))
            .border_b(px(1.0))
            .border_color(gpui_color(colors.border.with_alpha(0.6)))
            .text_size(px(11.0))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(gpui_color(colors.muted_foreground.with_alpha(0.75)))
            .child(div().w(px(26.0)).flex_shrink_0().text_center().child("#"))
            .child(div().w(px(36.0)).flex_shrink_0())
            .child(div().flex_grow(1.0).flex_basis(px(200.0)).min_w(px(0.0)).child("TITLE"))
            .child(div().flex_grow(1.0).flex_basis(px(140.0)).min_w(px(0.0)).child("ALBUM"))
            .child(div().w(px(48.0)).flex_shrink_0().child("TIME"))
            .child(div().w(px(108.0)).flex_shrink_0()),
    );
    for (pos, &index) in indices.iter().enumerate() {
        let Some(track) = app.library.get(index) else {
            continue;
        };
        list = list.child(track_row(
            theme,
            track,
            index,
            pos + 1,
            row_key,
            app.current_track == Some(index),
            app.playing,
            app.favorites.contains(&track.path),
            queue.clone(),
            pos,
            cx,
        ));
    }
    list.into_any_element()
}

fn album_card(
    theme: &Theme,
    album: &AlbumGroup,
    artwork: Option<&std::path::Path>,
    cx: &mut Context<SonariumApp>,
) -> gpui::AnyElement {
    let colors = &theme.colors;
    let accent = album_accent(theme, &album.album);
    let hover_bg = mix(colors.card, colors.foreground, 0.06);
    let album_open = album.album.clone();
    let artist_open = album.artist.clone();
    let album_play = album.album.clone();
    let artist_play = album.artist.clone();
    div()
        .id(SharedString::from(format!(
            "album-card-{}-{}",
            album.album, album.artist
        )))
        .flex()
        .flex_col()
        .gap(px(8.0))
        .w(px(176.0))
        .p(px(10.0))
        .rounded(px(12.0))
        .bg(gpui_color(colors.card))
        .hover(move |s| s.bg(gpui_color(hover_bg)))
        .cursor_pointer()
        .on_click(cx.listener(move |this, _, _, cx| {
            this.selected_album = Some((album_open.clone(), artist_open.clone()));
            this.set_view(View::Albums);
            cx.notify();
        }))
        .child(
            div()
                .relative()
                .child(cover_art(theme, &album.album, 156.0, accent, artwork))
                .child(
                    div()
                        .id(SharedString::from(format!(
                            "album-play-{}-{}",
                            album.album, album.artist
                        )))
                        .absolute()
                        .right(px(8.0))
                        .bottom(px(8.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(38.0))
                        .rounded(px(19.0))
                        .bg(gpui_color(colors.primary))
                        .cursor_pointer()
                        .child(icon(ICON_PLAY, 14.0, colors.primary_foreground))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.play_album(&album_play, &artist_play);
                            cx.notify();
                        })),
                ),
        )
        .child(
            div()
                .text_size(px(14.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(gpui_color(colors.foreground))
                .overflow_hidden()
                .text_ellipsis()
                .whitespace_nowrap()
                .child(SharedString::from(album.album.clone())),
        )
        .child(
            div()
                .text_size(px(12.0))
                .text_color(gpui_color(colors.muted_foreground))
                .overflow_hidden()
                .text_ellipsis()
                .whitespace_nowrap()
                .child(SharedString::from(format!(
                    "{} · {} tracks",
                    album.artist,
                    album.track_indices.len()
                ))),
        )
        .into_any_element()
}

fn render_album_grid(
    app: &SonariumApp,
    theme: &Theme,
    albums: &[AlbumGroup],
    empty_message: &str,
    cx: &mut Context<SonariumApp>,
) -> gpui::AnyElement {
    if albums.is_empty() {
        return info_card(theme)
            .child(
                div()
                    .text_size(px(13.0))
                    .text_color(gpui_color(theme.colors.muted_foreground))
                    .child(SharedString::from(empty_message.to_string())),
            )
            .into_any_element();
    }
    let mut grid = div().flex().flex_row().flex_wrap().gap(px(16.0));
    for album in albums {
        let artwork = album_artwork(app, album);
        grid = grid.child(album_card(theme, album, artwork, cx));
    }
    grid.into_any_element()
}

fn render_home(
    app: &SonariumApp,
    theme: &Theme,
    cx: &mut Context<SonariumApp>,
) -> gpui::AnyElement {
    let colors = &theme.colors;
    let hover_bg = mix(colors.card, colors.foreground, 0.08);
    let album_groups = library::album_groups(&app.library);
    let mut content = div().flex().flex_col().gap(px(28.0));

    // top greeting row
    let hour = (SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
        / 3600)
        % 24;
    let greeting = if hour < 12 {
        "Good morning"
    } else if hour < 18 {
        "Good afternoon"
    } else {
        "Good evening"
    };

    content = content.child(
        div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(px(12.0))
            .child(
                div()
                    .text_size(px(28.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(gpui_color(colors.foreground))
                    .child(greeting),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .child(action_button(
                        "home-shuffle-all",
                        "Shuffle Library",
                        ActionKind::Primary,
                        theme,
                        !app.library.is_empty(),
                        cx,
                        |this, _| this.shuffle_all(),
                    ))
                    .child(action_button(
                        "home-play-favs",
                        format!("Liked Songs ({})", app.favorites.len()),
                        ActionKind::Secondary,
                        theme,
                        !app.favorites.is_empty(),
                        cx,
                        |this, _| this.play_favorites(),
                    )),
            ),
    );

    // quick grid thing
    let mut quick_grid = div().flex().flex_row().flex_wrap().gap(px(10.0));
    quick_grid = quick_grid.child(
        div()
            .id("home-quick-liked")
            .flex()
            .flex_row()
            .items_center()
            .gap(px(12.0))
            .flex_grow(1.0)
            .flex_basis(px(250.0))
            .min_w(px(220.0))
            .h(px(58.0))
            .pr(px(12.0))
            .rounded(px(10.0))
            .overflow_hidden()
            .bg(gpui_color(colors.card))
            .hover(move |s| s.bg(gpui_color(hover_bg)))
            .cursor_pointer()
            .on_click(cx.listener(|this, _, _, cx| {
                this.set_view(View::Favorites);
                cx.notify();
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(58.0))
                    .flex_shrink_0()
                    .bg(linear_gradient(
                        135.0,
                        linear_color_stop(gpui_color(colors.primary), 0.0),
                        linear_color_stop(gpui_color(colors.accent_purple), 1.0),
                    ))
                    .child(icon(ICON_HEART_FILLED, 22.0, colors.primary_foreground)),
            )
            .child(
                div()
                    .flex_grow(1.0)
                    .min_w(px(0.0))
                    .overflow_hidden()
                    .text_ellipsis()
                    .whitespace_nowrap()
                    .text_size(px(14.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(gpui_color(colors.foreground))
                    .child("Liked Songs"),
            )
            .child(
                div()
                    .id("home-quick-liked-play")
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(34.0))
                    .rounded(px(17.0))
                    .bg(gpui_color(colors.primary))
                    .child(icon(ICON_PLAY, 12.0, colors.primary_foreground))
                    .on_click(cx.listener(|this, _, _, cx| {
                        cx.stop_propagation();
                        this.play_favorites();
                        cx.notify();
                    })),
            ),
    );

    for pl in app.playlists.iter().take(5) {
        let pl_open = pl.id.clone();
        let pl_play = pl.id.clone();
        let accent = album_accent(theme, &pl.name);
        let art = pl
            .artwork_path
            .as_deref()
            .filter(|p| p.is_file())
            .or_else(|| {
                pl.tracks
                    .iter()
                    .find_map(|p| app.library.iter().find(|t| &t.path == p))
                    .and_then(|t| t.artwork_path.as_deref())
            });
        let has_local = !pl.tracks.is_empty();
        let first_remote = pl.remote_tracks.first().cloned();
        quick_grid = quick_grid.child(
            div()
                .id(SharedString::from(format!("home-quick-pl-{}", pl.id)))
                .flex()
                .flex_row()
                .items_center()
                .gap(px(12.0))
                .flex_grow(1.0)
                .flex_basis(px(250.0))
                .min_w(px(220.0))
                .h(px(58.0))
                .pr(px(12.0))
                .rounded(px(10.0))
                .overflow_hidden()
                .bg(gpui_color(colors.card))
                .hover(move |s| s.bg(gpui_color(hover_bg)))
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.selected_album = None;
                    this.selected_playlist = Some(pl_open.clone());
                    this.set_view(View::Playlists);
                    cx.notify();
                }))
                .child(cover_art(theme, &pl.name, 58.0, accent, art))
                .child(
                    div()
                        .flex_grow(1.0)
                        .min_w(px(0.0))
                        .overflow_hidden()
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .text_size(px(14.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(gpui_color(colors.foreground))
                        .child(SharedString::from(pl.name.clone())),
                )
                .child(
                    div()
                        .id(SharedString::from(format!("home-quick-pl-play-{}", pl.id)))
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(34.0))
                        .rounded(px(17.0))
                        .bg(gpui_color(colors.primary))
                        .child(icon(ICON_PLAY, 12.0, colors.primary_foreground))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            if has_local {
                                this.play_playlist(&pl_play);
                            } else if let Some(ref rt) = first_remote {
                                this.stream_remote_track(rt.title.clone(), rt.artist.clone());
                            }
                            cx.notify();
                        })),
                ),
        );
    }
    content = content.child(quick_grid);

    // recent plays from sqlite
    if !app.history_snapshot.recent.is_empty() {
        let mut recent_row = div().flex().flex_row().flex_wrap().gap(px(12.0));
        let mut seen = HashSet::new();
        for (idx, entry) in app.history_snapshot.recent.iter().enumerate() {
            let key = format!("{}::{}", entry.title.to_lowercase(), entry.artists.join(","));
            if !seen.insert(key) {
                continue;
            }
            if seen.len() > 6 {
                break;
            }
            let artist = entry.artists.join(", ");
            let provider_id = entry.provider_id.clone().unwrap_or_default();
            let is_local = entry.provider.as_deref() == Some("local");
            let title_clone = entry.title.clone();
            let artist_clone = artist.clone();
            let accent = album_accent(theme, &entry.title);
            let art = if is_local {
                app.library
                    .iter()
                    .find(|t| t.path.to_string_lossy() == provider_id)
                    .and_then(|t| t.artwork_path.as_deref())
            } else {
                None
            }
            .or_else(|| {
                let nt: String = entry
                    .title
                    .chars()
                    .filter(|c| c.is_alphanumeric())
                    .flat_map(|c| c.to_lowercase())
                    .collect();
                let na: String = artist
                    .chars()
                    .filter(|c| c.is_alphanumeric())
                    .flat_map(|c| c.to_lowercase())
                    .collect();
                app.history_artwork
                    .get(&format!("{nt}::{na}"))
                    .or_else(|| app.history_artwork.get(&nt))
                    .map(PathBuf::as_path)
                    .filter(|p| p.is_file())
            });
            recent_row = recent_row.child(
                div()
                    .id(SharedString::from(format!("home-hist-{idx}")))
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .w(px(156.0))
                    .p(px(10.0))
                    .rounded(px(12.0))
                    .bg(gpui_color(colors.card))
                    .hover(move |s| s.bg(gpui_color(hover_bg)))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if is_local {
                            if let Some(pos) = this
                                .library
                                .iter()
                                .position(|t| t.path.to_string_lossy() == provider_id)
                            {
                                this.play_list(vec![pos], 0);
                                cx.notify();
                                return;
                            }
                        }
                        this.stream_remote_track(title_clone.clone(), artist_clone.clone());
                        cx.notify();
                    }))
                    .child(cover_art(theme, &entry.title, 136.0, accent, art))
                    .child(
                        div()
                            .text_size(px(13.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(gpui_color(colors.foreground))
                            .overflow_hidden()
                            .text_ellipsis()
                            .whitespace_nowrap()
                            .child(SharedString::from(entry.title.clone())),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(gpui_color(colors.muted_foreground))
                            .overflow_hidden()
                            .text_ellipsis()
                            .whitespace_nowrap()
                            .child(SharedString::from(artist)),
                    ),
            );
        }
        content = content.child(
            div()
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(section_title("Recently played", None, theme))
                        .child(
                            div()
                                .id("home-view-history")
                                .cursor_pointer()
                                .text_size(px(12.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(gpui_color(colors.primary))
                                .child("Full history →")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.set_view(View::History);
                                    this.history.refresh();
                                    cx.notify();
                                })),
                        ),
                )
                .child(recent_row),
        );
    }

    if !album_groups.is_empty() {
        let mut header = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .child(section_title("Albums", None, theme));
        if album_groups.len() > 12 {
            header = header.child(
                div()
                    .id("home-view-all-albums")
                    .cursor_pointer()
                    .text_size(px(13.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(gpui_color(mix(colors.primary, colors.foreground, 0.62)))
                    .child("View all →")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.set_view(View::Albums);
                        cx.notify();
                    })),
            );
        }
        let home_albums: Vec<AlbumGroup> = album_groups.iter().take(12).cloned().collect();
        content = content.child(
            div()
                .flex()
                .flex_col()
                .gap(px(14.0))
                .child(header)
                .child(render_album_grid(app, theme, &home_albums, "", cx)),
        );
    }

    content.into_any_element()
}

fn render_search(
    app: &SonariumApp,
    theme: &Theme,
    cx: &mut Context<SonariumApp>,
) -> gpui::AnyElement {
    let colors = &theme.colors;
    let query = app.search_query.trim().to_string();
    let mut content = div().flex().flex_col().gap(px(16.0));
    if query.is_empty() && app.online_results.is_empty() {
        content = content.child(
            info_card(theme)
                .child(
                    div()
                        .text_size(px(15.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(gpui_color(colors.foreground))
                        .child("Search library & online streams"),
                )
                .child(
                    div()
                        .text_size(px(13.0))
                        .text_color(gpui_color(colors.muted_foreground))
                        .child("Start typing in the search box above to filter local tracks or stream from YouTube and archive.org."),
                ),
        );
        return content.into_any_element();
    }

    if !query.is_empty() {
        content = content.child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(10.0))
                .child(action_button(
                    "search-online-youtube",
                    if app.online_searching {
                        "Searching…"
                    } else {
                        "Search YouTube"
                    },
                    ActionKind::Primary,
                    theme,
                    !app.online_searching,
                    cx,
                    |this, _| this.search_online_youtube(),
                ))
                .child(action_button(
                    "search-online-archive",
                    "Search Archive.org",
                    ActionKind::Secondary,
                    theme,
                    !app.online_searching,
                    cx,
                    |this, _| this.search_online_archive(),
                )),
        );

        let results = app.filtered_indices();
        content = content.child(
            div()
                .text_size(px(13.0))
                .text_color(gpui_color(colors.muted_foreground))
                .child(SharedString::from(format!(
                    "{} local result{} for “{}”",
                    results.len(),
                    if results.len() == 1 { "" } else { "s" },
                    query
                ))),
        );
        if results.is_empty() {
            content = content.child(
                info_card(theme).child(
                    div()
                        .text_size(px(13.0))
                        .text_color(gpui_color(colors.muted_foreground))
                        .child("No local tracks matched. Press Enter or click Search YouTube / Search Archive.org above to stream online."),
                ),
            );
        } else {
            content = content.child(render_track_rows(app, theme, &results, "search", cx));
        }
    }

    if !app.online_results.is_empty() {
        content = content.child(
            div()
                .text_size(px(13.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(gpui_color(colors.foreground))
                .child(SharedString::from(format!(
                    "Online streaming ({})",
                    app.online_results.len()
                ))),
        );
        let mut online_list = div().flex().flex_col().gap(px(6.0));
        for (idx, item) in app.online_results.iter().enumerate() {
            let dur = if item.duration_ms > 0 {
                library::format_duration(item.duration_ms)
            } else {
                String::new()
            };
            online_list = online_list.child(
                div()
                    .id(SharedString::from(format!("online-track-{idx}-{}", item.id)))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(12.0))
                    .px(px(12.0))
                    .py(px(8.0))
                    .rounded(px(theme.radii.md))
                    .bg(gpui_color(colors.card))
                    .border(px(1.0))
                    .border_color(gpui_color(colors.border))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.play_online_track(idx);
                        cx.notify();
                    }))
                    .child(
                        div()
                            .px(px(8.0))
                            .py(px(3.0))
                            .rounded(px(theme.radii.sm))
                            .bg(gpui_color(colors.muted))
                            .text_size(px(11.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(gpui_color(colors.primary))
                            .child(SharedString::from(item.provider.clone())),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .flex_grow(1.0)
                            .min_w(px(0.0))
                            .child(
                                div()
                                    .text_size(px(14.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(gpui_color(colors.card_foreground))
                                    .child(SharedString::from(item.title.clone())),
                            )
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(gpui_color(colors.muted_foreground))
                                    .child(SharedString::from(item.artist.clone())),
                            ),
                    )
                    .when(!dur.is_empty(), |el| {
                        el.child(
                            div()
                                .text_size(px(12.0))
                                .text_color(gpui_color(colors.muted_foreground))
                                .child(SharedString::from(dur)),
                        )
                    })
                    .child(
                        div()
                            .px(px(10.0))
                            .py(px(5.0))
                            .rounded(px(theme.radii.sm))
                            .bg(gpui_color(colors.primary))
                            .text_size(px(12.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(gpui_color(colors.primary_foreground))
                            .child("Play"),
                    ),
            );
        }
        content = content.child(online_list);
    }

    content.into_any_element()
}

fn render_library(
    app: &SonariumApp,
    theme: &Theme,
    cx: &mut Context<SonariumApp>,
) -> gpui::AnyElement {
    let colors = &theme.colors;
    let indices: Vec<usize> = (0..app.library.len()).collect();
    let mut content = div().flex().flex_col().gap(px(20.0));
    content = content.child(
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(10.0))
            .child(action_button(
                "library-play-all",
                "Play all",
                ActionKind::Primary,
                theme,
                !indices.is_empty(),
                cx,
                |this, _| this.play_all(),
            ))
            .child(action_button(
                "library-shuffle",
                "Shuffle",
                ActionKind::Secondary,
                theme,
                !indices.is_empty(),
                cx,
                |this, _| this.shuffle_all(),
            ))
            .child(action_button(
                "library-enrich-meta",
                "Fetch Missing Metadata & Art",
                ActionKind::Quiet,
                theme,
                !indices.is_empty(),
                cx,
                |this, _| this.enrich_missing_metadata(),
            )),
    );
    if indices.is_empty() {
        content = content.child(info_card(theme).child(
            div()
                .text_size(px(13.0))
                .text_color(gpui_color(colors.muted_foreground))
                .child("No tracks found. Add FLAC, MP3, WAV, OGG or M4A files to ~/Music, then rescan from Settings."),
        ));
    } else {
        content = content.child(render_track_rows(app, theme, &indices, "library", cx));
    }
    content.into_any_element()
}

fn render_albums(
    app: &SonariumApp,
    theme: &Theme,
    cx: &mut Context<SonariumApp>,
) -> gpui::AnyElement {
    let colors = &theme.colors;
    if let Some((album_name, artist_name)) = &app.selected_album {
        let indices: Vec<usize> = app
            .library
            .iter()
            .enumerate()
            .filter(|(_, t)| &t.album == album_name && &t.artist == artist_name)
            .map(|(i, _)| i)
            .collect();
        let total_ms: u64 = indices
            .iter()
            .filter_map(|&i| app.library.get(i))
            .map(|t| t.duration_ms)
            .sum();
        let artwork = indices
            .iter()
            .filter_map(|&i| app.library.get(i))
            .find_map(|t| t.artwork_path.as_deref());
        let accent = album_accent(theme, album_name);
        let a_play = album_name.clone();
        let ar_play = artist_name.clone();
        let a_shuf = album_name.clone();
        let ar_shuf = artist_name.clone();

        return div()
            .flex()
            .flex_col()
            .gap(px(24.0))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_end()
                    .gap(px(22.0))
                    .child(cover_art(theme, album_name, 152.0, accent, artwork))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(8.0))
                            .flex_grow(1.0)
                            .min_w(px(0.0))
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(gpui_color(colors.muted_foreground))
                                    .child("ALBUM"),
                            )
                            .child(
                                div()
                                    .text_size(px(28.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(gpui_color(colors.foreground))
                                    .child(SharedString::from(album_name.clone())),
                            )
                            .child(
                                div()
                                    .text_size(px(13.0))
                                    .text_color(gpui_color(colors.muted_foreground))
                                    .child(SharedString::from(format!(
                                        "{artist_name} · {} tracks · {}",
                                        indices.len(),
                                        library::format_duration(total_ms)
                                    ))),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .gap(px(10.0))
                                    .pt(px(6.0))
                                    .child(action_button(
                                        "album-detail-play",
                                        "Play",
                                        ActionKind::Primary,
                                        theme,
                                        !indices.is_empty(),
                                        cx,
                                        move |this, _| this.play_album(&a_play, &ar_play),
                                    ))
                                    .child(action_button(
                                        "album-detail-shuffle",
                                        "Shuffle",
                                        ActionKind::Secondary,
                                        theme,
                                        !indices.is_empty(),
                                        cx,
                                        move |this, _| this.shuffle_album(&a_shuf, &ar_shuf),
                                    )),
                            ),
                    ),
            )
            .child(render_track_rows(app, theme, &indices, "album-detail", cx))
            .into_any_element();
    }

    let album_groups = library::album_groups(&app.library);
    div()
        .flex()
        .flex_col()
        .gap(px(14.0))
        .child(render_album_grid(
            app,
            theme,
            &album_groups,
            "No albums yet. Add audio files to ~/Music, then rescan from Settings.",
            cx,
        ))
        .into_any_element()
}

fn render_favorites(
    app: &SonariumApp,
    theme: &Theme,
    cx: &mut Context<SonariumApp>,
) -> gpui::AnyElement {
    let colors = &theme.colors;
    let indices = app.favorites_indices();
    let mut content = div().flex().flex_col().gap(px(20.0));
    content = content.child(div().flex().flex_row().items_center().gap(px(10.0)).child(
        action_button(
            "favorites-play-all",
            "Play favorites",
            ActionKind::Primary,
            theme,
            !indices.is_empty(),
            cx,
            |this, _| this.play_favorites(),
        ),
    ));
    if indices.is_empty() {
        content = content.child(
            info_card(theme)
                .child(
                    div()
                        .text_size(px(15.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(gpui_color(colors.foreground))
                        .child("No favorites yet"),
                )
                .child(
                    div()
                        .text_size(px(13.0))
                        .text_color(gpui_color(colors.muted_foreground))
                        .child("Tap the heart on any track to save it here."),
                ),
        );
    } else {
        content = content.child(render_track_rows(app, theme, &indices, "favorites", cx));
    }
    content.into_any_element()
}

fn render_playlists(
    app: &SonariumApp,
    theme: &Theme,
    cx: &mut Context<SonariumApp>,
) -> gpui::AnyElement {
    let colors = &theme.colors;
    let hover_bg = mix(colors.background, colors.foreground, 0.06);

    if let Some(pl_id) = &app.selected_playlist {
        if let Some(pl) = app.playlists.iter().find(|p| &p.id == pl_id) {
            let pl_id_play = pl.id.clone();
            let pl_id_shuf = pl.id.clone();
            let pl_id_del = pl.id.clone();
            let resolved: Vec<(usize, PathBuf)> = pl
                .tracks
                .iter()
                .filter_map(|path| {
                    app.library
                        .iter()
                        .position(|t| &t.path == path)
                        .map(|idx| (idx, path.clone()))
                })
                .collect();
            let indices: Vec<usize> = resolved.iter().map(|(i, _)| *i).collect();
            let local_count = resolved.len();
            let remote_count = pl.remote_tracks.len();
            let total_count = local_count + remote_count;

            let local_ms: u64 = indices
                .iter()
                .filter_map(|&i| app.library.get(i))
                .map(|t| t.duration_ms)
                .sum();
            let remote_ms: u64 = pl.remote_tracks.iter().map(|r| r.duration_ms).sum();
            let total_secs = (local_ms + remote_ms) / 1000;
            let total_dur_str = if total_secs >= 3600 {
                format!("{} hr {} min", total_secs / 3600, (total_secs % 3600) / 60)
            } else if total_secs >= 60 {
                format!("{} min", total_secs / 60)
            } else {
                String::new()
            };

            let pl_art = pl
                .artwork_path
                .as_deref()
                .filter(|p| p.is_file())
                .or_else(|| {
                    resolved
                        .iter()
                        .filter_map(|(i, _)| app.library.get(*i))
                        .find_map(|t| t.artwork_path.as_deref())
                });
            let accent = album_accent(theme, &pl.name);
            let grad_top = mix(accent, colors.card, 0.58);
            let grad_bot = colors.background;

            let all_remote_play = pl.remote_tracks.clone();
            let all_remote_shuf = pl.remote_tracks.clone();
            let has_local = !indices.is_empty();
            let has_any = total_count > 0;

            let mut meta_parts = vec![format!(
                "{total_count} song{}",
                if total_count == 1 { "" } else { "s" }
            )];
            if local_count > 0 && remote_count > 0 {
                meta_parts.push(format!("{local_count} local · {remote_count} stream"));
            } else if remote_count > 0 {
                meta_parts.push("streamable".to_string());
            }
            if !total_dur_str.is_empty() {
                meta_parts.push(total_dur_str);
            }

            let mut detail = div().flex().flex_col().gap(px(20.0));
            detail = detail.child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_end()
                    .gap(px(24.0))
                    .p(px(24.0))
                    .rounded(px(14.0))
                    .bg(linear_gradient(
                        155.0,
                        linear_color_stop(gpui_color(grad_top), 0.0),
                        linear_color_stop(gpui_color(grad_bot), 1.0),
                    ))
                    .border(px(1.0))
                    .border_color(gpui_color(colors.border.with_alpha(0.5)))
                    .child(cover_art(theme, &pl.name, 160.0, accent, pl_art))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(8.0))
                            .flex_grow(1.0)
                            .min_w(px(240.0))
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(gpui_color(colors.foreground.with_alpha(0.75)))
                                    .child("PLAYLIST"),
                            )
                            .child(
                                div()
                                    .text_size(px(34.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(gpui_color(colors.foreground))
                                    .child(SharedString::from(pl.name.clone())),
                            )
                            .child(
                                div()
                                    .text_size(px(13.0))
                                    .text_color(gpui_color(colors.muted_foreground))
                                    .child(SharedString::from(meta_parts.join(" · "))),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .flex_wrap()
                                    .items_center()
                                    .gap(px(10.0))
                                    .pt(px(8.0))
                                    .child(action_button(
                                        "pl-detail-play",
                                        "Play",
                                        ActionKind::Primary,
                                        theme,
                                        has_any,
                                        cx,
                                        move |this, _| {
                                            if has_local {
                                                this.play_playlist(&pl_id_play);
                                            } else if !all_remote_play.is_empty() {
                                                this.play_remote_queue(all_remote_play.clone(), 0);
                                            }
                                        },
                                    ))
                                    .child(action_button(
                                        "pl-detail-shuffle",
                                        "Shuffle",
                                        ActionKind::Secondary,
                                        theme,
                                        has_any,
                                        cx,
                                        move |this, _| {
                                            if has_local {
                                                if !this.shuffle_enabled {
                                                    this.toggle_shuffle();
                                                }
                                                this.play_playlist(&pl_id_shuf);
                                            } else if !all_remote_shuf.is_empty() {
                                                let mut order: Vec<usize> =
                                                    (0..all_remote_shuf.len()).collect();
                                                shuffle(&mut order);
                                                let shuffled: Vec<library::RemoteTrackRef> = order
                                                    .into_iter()
                                                    .map(|i| all_remote_shuf[i].clone())
                                                    .collect();
                                                this.play_remote_queue(shuffled, 0);
                                            }
                                        },
                                    ))
                                    .when(
                                        app.confirm_delete_playlist.as_deref()
                                            != Some(pl.id.as_str()),
                                        |el| {
                                            let arm_id = pl_id_del.clone();
                                            el.child(action_button(
                                                "pl-detail-delete-arm",
                                                "Delete",
                                                ActionKind::Quiet,
                                                theme,
                                                true,
                                                cx,
                                                move |this, _| {
                                                    this.confirm_delete_playlist =
                                                        Some(arm_id.clone());
                                                    this.status_message =
                                                        "Click “Confirm Delete” to permanently remove this playlist"
                                                            .to_string();
                                                },
                                            ))
                                        },
                                    )
                                    .when(
                                        app.confirm_delete_playlist.as_deref()
                                            == Some(pl.id.as_str()),
                                        |el| {
                                            let del_id = pl_id_del.clone();
                                            el.child(action_button(
                                                "pl-detail-delete-confirm",
                                                "Confirm Delete",
                                                ActionKind::Destructive,
                                                theme,
                                                true,
                                                cx,
                                                move |this, _| {
                                                    this.confirm_delete_playlist = None;
                                                    this.delete_playlist(&del_id);
                                                },
                                            ))
                                            .child(action_button(
                                                "pl-detail-delete-cancel",
                                                "Cancel",
                                                ActionKind::Secondary,
                                                theme,
                                                true,
                                                cx,
                                                |this, _| {
                                                    this.confirm_delete_playlist = None;
                                                    this.status_message.clear();
                                                },
                                            ))
                                        },
                                    ),
                            ),
                    ),
            );

            if resolved.is_empty() && pl.remote_tracks.is_empty() {
                detail = detail.child(info_card(theme).child(
                    div()
                        .text_size(px(13.0))
                        .text_color(gpui_color(colors.muted_foreground))
                        .child("This playlist is empty. Click +P on any track in Songs or Albums to add tracks."),
                ));
            } else {
                let active_bg = mix(colors.background, colors.primary, 0.14);
                let mut rows = div().flex().flex_col().gap(px(2.0));
                rows = rows.child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(12.0))
                        .px(px(12.0))
                        .pb(px(8.0))
                        .mb(px(4.0))
                        .border_b(px(1.0))
                        .border_color(gpui_color(colors.border.with_alpha(0.6)))
                        .text_size(px(11.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(gpui_color(colors.muted_foreground.with_alpha(0.75)))
                        .child(div().w(px(26.0)).flex_shrink_0().text_center().child("#"))
                        .child(div().w(px(36.0)).flex_shrink_0())
                        .child(div().flex_grow(1.0).flex_basis(px(220.0)).min_w(px(0.0)).child("TITLE"))
                        .child(div().flex_grow(1.0).flex_basis(px(140.0)).min_w(px(0.0)).child("ALBUM"))
                        .child(div().w(px(56.0)).flex_shrink_0())
                        .child(div().w(px(44.0)).flex_shrink_0().child("TIME"))
                        .child(div().w(px(28.0)).flex_shrink_0()),
                );
                for (pos, (track_idx, path)) in resolved.into_iter().enumerate() {
                    let Some(track) = app.library.get(track_idx) else {
                        continue;
                    };
                    let is_active = app.current_track == Some(track_idx);
                    let queue_clone = indices.clone();
                    let pl_id_rem = pl.id.clone();
                    let t_accent = album_accent(theme, &track.album);
                    rows = rows.child(
                        div()
                            .id(SharedString::from(format!("pl-track-{pos}-{track_idx}")))
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(12.0))
                            .h(px(52.0))
                            .px(px(12.0))
                            .rounded(px(8.0))
                            .bg(gpui_color(if is_active {
                                active_bg
                            } else {
                                colors.background.with_alpha(0.0)
                            }))
                            .hover(move |s| {
                                s.bg(gpui_color(if is_active { active_bg } else { hover_bg }))
                            })
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.play_list(queue_clone.clone(), pos);
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .w(px(26.0))
                                    .flex_shrink_0()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(if is_active {
                                        icon(
                                            if app.playing { ICON_PAUSE } else { ICON_PLAY },
                                            12.0,
                                            colors.primary,
                                        )
                                    } else {
                                        div()
                                            .text_size(px(12.0))
                                            .text_color(gpui_color(colors.muted_foreground))
                                            .child(SharedString::from((pos + 1).to_string()))
                                            .into_any_element()
                                    }),
                            )
                            .child(cover_art(
                                theme,
                                &track.album,
                                36.0,
                                t_accent,
                                track.artwork_path.as_deref(),
                            ))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .flex_grow(1.0)
                                    .flex_basis(px(220.0))
                                    .min_w(px(0.0))
                                    .overflow_hidden()
                                    .child(
                                        div()
                                            .text_size(px(14.0))
                                            .font_weight(if is_active {
                                                FontWeight::SEMIBOLD
                                            } else {
                                                FontWeight::MEDIUM
                                            })
                                            .text_color(gpui_color(if is_active {
                                                colors.primary
                                            } else {
                                                colors.foreground
                                            }))
                                            .overflow_hidden()
                                            .text_ellipsis()
                                            .whitespace_nowrap()
                                            .child(SharedString::from(track.title.clone())),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(12.0))
                                            .text_color(gpui_color(colors.muted_foreground))
                                            .overflow_hidden()
                                            .text_ellipsis()
                                            .whitespace_nowrap()
                                            .child(SharedString::from(track.artist.clone())),
                                    ),
                            )
                            .child(
                                div()
                                    .flex_grow(1.0)
                                    .flex_basis(px(140.0))
                                    .min_w(px(0.0))
                                    .overflow_hidden()
                                    .text_size(px(12.0))
                                    .text_color(gpui_color(colors.muted_foreground))
                                    .text_ellipsis()
                                    .whitespace_nowrap()
                                    .child(SharedString::from(track.album.clone())),
                            )
                            .child(
                                div()
                                    .w(px(56.0))
                                    .flex_shrink_0()
                                    .px(px(6.0))
                                    .py(px(2.0))
                                    .rounded(px(5.0))
                                    .bg(gpui_color(colors.card))
                                    .text_size(px(10.0))
                                    .text_center()
                                    .text_color(gpui_color(colors.muted_foreground))
                                    .child("Local"),
                            )
                            .child(
                                div()
                                    .w(px(44.0))
                                    .flex_shrink_0()
                                    .text_size(px(12.0))
                                    .text_color(gpui_color(colors.muted_foreground))
                                    .child(SharedString::from(library::format_duration(
                                        track.duration_ms,
                                    ))),
                            )
                            .child(
                                div()
                                    .id(SharedString::from(format!("pl-rem-{pos}")))
                                    .w(px(28.0))
                                    .flex_shrink_0()
                                    .text_center()
                                    .py(px(4.0))
                                    .rounded(px(6.0))
                                    .text_size(px(12.0))
                                    .text_color(gpui_color(colors.muted_foreground))
                                    .cursor_pointer()
                                    .child("×")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.remove_track_from_playlist(&pl_id_rem, &path);
                                        cx.notify();
                                    })),
                            ),
                    );
                }
                for (rpos, rtrack) in pl.remote_tracks.iter().enumerate() {
                    let all_remote = pl.remote_tracks.clone();
                    let is_active = app.stream_now_playing.as_ref().is_some_and(|s| {
                        s.title.eq_ignore_ascii_case(&rtrack.title)
                            && s.artist.eq_ignore_ascii_case(&rtrack.artist)
                    });
                    let dur = if rtrack.duration_ms > 0 {
                        library::format_duration(rtrack.duration_ms)
                    } else {
                        String::new()
                    };
                    let nt: String = rtrack
                        .title
                        .chars()
                        .filter(|c| c.is_alphanumeric())
                        .flat_map(|c| c.to_lowercase())
                        .collect();
                    let na: String = rtrack
                        .artist
                        .chars()
                        .filter(|c| c.is_alphanumeric())
                        .flat_map(|c| c.to_lowercase())
                        .collect();
                    let r_art = app
                        .history_artwork
                        .get(&format!("{nt}::{na}"))
                        .or_else(|| app.history_artwork.get(&nt))
                        .map(PathBuf::as_path)
                        .filter(|p| p.is_file());
                    let r_accent = album_accent(theme, &rtrack.title);
                    rows = rows.child(
                        div()
                            .id(SharedString::from(format!("pl-remote-{rpos}")))
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(12.0))
                            .h(px(52.0))
                            .px(px(12.0))
                            .rounded(px(8.0))
                            .bg(gpui_color(if is_active {
                                active_bg
                            } else {
                                colors.background.with_alpha(0.0)
                            }))
                            .hover(move |s| {
                                s.bg(gpui_color(if is_active { active_bg } else { hover_bg }))
                            })
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.play_remote_queue(all_remote.clone(), rpos);
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .w(px(26.0))
                                    .flex_shrink_0()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(if is_active {
                                        icon(
                                            if app.playing { ICON_PAUSE } else { ICON_PLAY },
                                            12.0,
                                            colors.primary,
                                        )
                                    } else {
                                        div()
                                            .text_size(px(12.0))
                                            .text_color(gpui_color(colors.muted_foreground))
                                            .child(SharedString::from(
                                                (local_count + rpos + 1).to_string(),
                                            ))
                                            .into_any_element()
                                    }),
                            )
                            .child(cover_art(theme, &rtrack.title, 36.0, r_accent, r_art))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .flex_grow(1.0)
                                    .flex_basis(px(220.0))
                                    .min_w(px(0.0))
                                    .overflow_hidden()
                                    .child(
                                        div()
                                            .text_size(px(14.0))
                                            .font_weight(if is_active {
                                                FontWeight::SEMIBOLD
                                            } else {
                                                FontWeight::MEDIUM
                                            })
                                            .text_color(gpui_color(if is_active {
                                                colors.primary
                                            } else {
                                                colors.foreground
                                            }))
                                            .overflow_hidden()
                                            .text_ellipsis()
                                            .whitespace_nowrap()
                                            .child(SharedString::from(rtrack.title.clone())),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(12.0))
                                            .text_color(gpui_color(colors.muted_foreground))
                                            .overflow_hidden()
                                            .text_ellipsis()
                                            .whitespace_nowrap()
                                            .child(SharedString::from(rtrack.artist.clone())),
                                    ),
                            )
                            .child(
                                div()
                                    .flex_grow(1.0)
                                    .flex_basis(px(140.0))
                                    .min_w(px(0.0))
                                    .overflow_hidden()
                                    .text_size(px(12.0))
                                    .text_color(gpui_color(colors.muted_foreground))
                                    .text_ellipsis()
                                    .whitespace_nowrap()
                                    .child(SharedString::from(rtrack.album.clone())),
                            )
                            .child(
                                div()
                                    .w(px(56.0))
                                    .flex_shrink_0()
                                    .px(px(6.0))
                                    .py(px(2.0))
                                    .rounded(px(5.0))
                                    .bg(gpui_color(colors.card))
                                    .border(px(1.0))
                                    .border_color(gpui_color(colors.primary.with_alpha(0.45)))
                                    .text_size(px(10.0))
                                    .text_center()
                                    .text_color(gpui_color(colors.primary))
                                    .child("Stream"),
                            )
                            .child(
                                div()
                                    .w(px(44.0))
                                    .flex_shrink_0()
                                    .text_size(px(12.0))
                                    .text_color(gpui_color(colors.muted_foreground))
                                    .child(SharedString::from(dur)),
                            )
                            .child(div().w(px(28.0)).flex_shrink_0()),
                    );
                }
                detail = detail.child(rows);
            }
            return detail.into_any_element();
        }
    }

    let mut content = div().flex().flex_col().gap(px(28.0));
    content = content.child(
        div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(px(16.0))
            .child(section_title(
                "Saved playlists",
                Some("Save the current queue to keep it around"),
                theme,
            ))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .id("new-playlist-input")
                            .track_focus(&app.playlist_name_focus)
                            .w(px(210.0))
                            .h(px(40.0))
                            .px(px(12.0))
                            .flex()
                            .items_center()
                            .rounded(px(8.0))
                            .bg(gpui_color(colors.input))
                            .border(px(1.0))
                            .border_color(gpui_color(colors.border))
                            .text_size(px(13.0))
                            .text_color(gpui_color(if app.playlist_name_input.is_empty() {
                                colors.muted_foreground
                            } else {
                                colors.input_foreground
                            }))
                            .cursor_pointer()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, window, cx| {
                                    window.focus(&this.playlist_name_focus, cx);
                                    cx.notify();
                                }),
                            )
                            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                                if this.playlist_name_input.handle_key(event, cx) {
                                    this.create_named_playlist();
                                }
                                cx.notify();
                            }))
                            .child(SharedString::from(
                                app.playlist_name_input
                                    .display_text("New playlist name…", false, false),
                            )),
                    )
                    .child(action_button(
                        "playlist-create-named",
                        "Create",
                        ActionKind::Secondary,
                        theme,
                        !app.playlist_name_input.is_empty(),
                        cx,
                        |this, _| this.create_named_playlist(),
                    ))
                    .child(action_button(
                        "playlist-save-queue",
                        format!("Save queue ({})", app.queue.len()),
                        ActionKind::Primary,
                        theme,
                        !app.queue.is_empty(),
                        cx,
                        |this, _| this.save_queue_as_playlist(),
                    )),
            ),
    );

    if app.playlists.is_empty() {
        content = content.child(
            info_card(theme).child(
                div()
                    .text_size(px(13.0))
                    .text_color(gpui_color(colors.muted_foreground))
                    .child("No saved playlists yet. Play some tracks, then use “Save queue as playlist”."),
            ),
        );
    } else {
        let mut grid = div().flex().flex_row().flex_wrap().gap(px(16.0));
        for playlist in &app.playlists {
            let pl_open = playlist.id.clone();
            let pl_play = playlist.id.clone();
            let accent = album_accent(theme, &playlist.name);
            let art = playlist
                .artwork_path
                .as_deref()
                .filter(|p| p.is_file())
                .or_else(|| {
                    playlist
                        .tracks
                        .iter()
                        .find_map(|p| app.library.iter().find(|t| &t.path == p))
                        .and_then(|t| t.artwork_path.as_deref())
                });
            let total = playlist.tracks.len() + playlist.remote_tracks.len();
            let has_local = !playlist.tracks.is_empty();
            let first_remote = playlist.remote_tracks.first().cloned();
            let card_hover = mix(colors.card, colors.foreground, 0.06);
            grid = grid.child(
                div()
                    .id(SharedString::from(format!("playlist-card-{}", playlist.id)))
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .w(px(176.0))
                    .p(px(10.0))
                    .rounded(px(12.0))
                    .bg(gpui_color(colors.card))
                    .hover(move |s| s.bg(gpui_color(card_hover)))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.selected_playlist = Some(pl_open.clone());
                        cx.notify();
                    }))
                    .child(
                        div()
                            .relative()
                            .child(cover_art(theme, &playlist.name, 156.0, accent, art))
                            .child(
                                div()
                                    .id(SharedString::from(format!("play-playlist-{}", playlist.id)))
                                    .absolute()
                                    .right(px(8.0))
                                    .bottom(px(8.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .size(px(38.0))
                                    .rounded(px(19.0))
                                    .bg(gpui_color(colors.primary))
                                    .cursor_pointer()
                                    .child(icon(ICON_PLAY, 14.0, colors.primary_foreground))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        if has_local {
                                            this.play_playlist(&pl_play);
                                        } else if let Some(ref rt) = first_remote {
                                            this.stream_remote_track(
                                                rt.title.clone(),
                                                rt.artist.clone(),
                                            );
                                        }
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(14.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(gpui_color(colors.foreground))
                            .overflow_hidden()
                            .text_ellipsis()
                            .whitespace_nowrap()
                            .child(SharedString::from(playlist.name.clone())),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(gpui_color(colors.muted_foreground))
                            .child(SharedString::from(format!(
                                "{total} track{}",
                                if total == 1 { "" } else { "s" }
                            ))),
                    ),
            );
        }
        content = content.child(grid);
    }

    let mut queue_section =
        div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(section_title("Current queue", None, theme));
    if app.queue.is_empty() {
        queue_section = queue_section.child(
            info_card(theme).child(
                div()
                    .text_size(px(13.0))
                    .text_color(gpui_color(colors.muted_foreground))
                    .child("Queue is empty — play a track from Home, Search or Library."),
            ),
        );
    } else {
        queue_section = queue_section.child(render_track_rows(app, theme, &app.queue, "queue", cx));
    }
    content.child(queue_section).into_any_element()
}

fn render_plugins(
    app: &mut SonariumApp,
    theme: &Theme,
    cx: &mut Context<SonariumApp>,
) -> gpui::AnyElement {
    let colors = &theme.colors;
    let mut content = div()
        .id("plugins-view")
        .track_focus(&app.plugin_focus)
        .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
            this.handle_plugin_input_key(event, cx);
            cx.notify();
        }))
        .flex()
        .flex_col()
        .gap(px(20.0));
    let mut tabs = div().flex().flex_row().flex_wrap().gap(px(8.0));
    for (index, plugin) in app.plugins.iter().enumerate() {
        let info = plugin.info();
        let selected = index == app.selected_plugin;
        let name = info.display_name.to_string();
        let tab = div()
            .id(SharedString::from(format!("plugin-tab-{index}")))
            .px_3()
            .py_2()
            .rounded(px(theme.radii.md))
            .bg(gpui_color(if selected {
                colors.primary
            } else {
                colors.card
            }))
            .text_color(gpui_color(if selected {
                colors.primary_foreground
            } else {
                colors.muted_foreground
            }))
            .text_size(px(13.0))
            .font_weight(FontWeight::SEMIBOLD)
            .cursor_pointer()
            .child(SharedString::from(name))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.selected_plugin = index;
                this.active_plugin_input = None;
                cx.notify();
            }));
        tabs = tabs.child(tab);
    }
    content = content.child(tabs);

    if let Some(plugin) = app.plugins.get(app.selected_plugin) {
        let info = plugin.info();
        let plugin_id = info.id.to_string();
        let mut document: UiDocument = plugin.document().clone();
        if let Some(overrides) = app.plugin_inputs.get(&plugin_id) {
            for (k, v) in overrides {
                if let Some(updated) = document.with_input_value(k, v.clone()) {
                    document = updated;
                }
            }
        }
        if plugin_id == "archive.org" {
            if let Some(items) = &app.archive_results_override {
                let _ = set_archive_results(&mut document, items.clone());
            }
        }
        if let Some((msg, tone)) = app.plugin_status_override.get(&plugin_id) {
            for node in &mut document.body {
                if let UiNode::Status { text, tone: t, .. } = node {
                    *text = msg.clone();
                    *t = *tone;
                    break;
                }
            }
        }
        content = content.child(
            info_card(theme)
                .child(
                    div()
                        .text_size(px(18.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(gpui_color(colors.card_foreground))
                        .child(SharedString::from(info.display_name)),
                )
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(gpui_color(colors.muted_foreground))
                        .child(SharedString::from(info.description)),
                ),
        );
        let active_input_id = app
            .active_plugin_input
            .as_ref()
            .filter(|(pid, _)| pid == &plugin_id)
            .map(|(_, iid)| iid.as_str());
        for node in &document.body {
            content = content.child(render_node(
                node,
                &plugin_id,
                active_input_id,
                theme,
                cx,
            ));
        }
    }
    if !app.effect_log.is_empty() {
        content = content.child(
            div()
                .text_size(px(11.0))
                .text_color(gpui_color(colors.muted_foreground))
                .child(SharedString::from(app.effect_log.join(" · "))),
        );
    }
    content.into_any_element()
}

fn settings_card(title: &str, theme: &Theme) -> gpui::Div {
    info_card(theme).child(
        div()
            .text_size(px(16.0))
            .font_weight(FontWeight::BOLD)
            .text_color(gpui_color(theme.colors.card_foreground))
            .child(SharedString::from(title.to_string())),
    )
}

fn settings_line(label: &str, value: &str, theme: &Theme) -> gpui::AnyElement {
    div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap_4()
        .child(
            div()
                .text_size(px(13.0))
                .text_color(gpui_color(theme.colors.muted_foreground))
                .child(SharedString::from(label.to_string())),
        )
        .child(
            div()
                .text_size(px(13.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(gpui_color(theme.colors.card_foreground))
                .child(SharedString::from(value.to_string())),
        )
        .into_any_element()
}

fn render_settings(
    app: &SonariumApp,
    theme: &Theme,
    cx: &mut Context<SonariumApp>,
) -> gpui::AnyElement {
    let colors = &theme.colors;
    let mut content = div().flex().flex_col().gap(px(16.0));

    let mode_label = match app.theme_mode {
        ThemeMode::Dark => "Dark",
        ThemeMode::Light => "Light",
    };
    let swatches = [
        (theme.colors.background, "Background"),
        (theme.colors.card, "Card"),
        (theme.colors.primary, "Primary"),
        (theme.colors.accent_cyan, "Cyan"),
        (theme.colors.accent_purple, "Purple"),
        (theme.colors.accent_green, "Green"),
    ];
    let mut swatch_row = div().flex().flex_row().gap_2();
    for (color, _) in swatches {
        swatch_row = swatch_row.child(
            div()
                .size(px(22.0))
                .rounded(px(6.0))
                .bg(gpui_color(color))
                .border(px(1.0))
                .border_color(gpui_color(colors.border)),
        );
    }
    let mut theme_row = div().flex().flex_row().flex_wrap().gap_2();
    for (idx, tf) in app.available_themes.iter().enumerate() {
        let is_active = idx == app.selected_theme;
        theme_row = theme_row.child(action_button(
            format!("settings-theme-{idx}"),
            &tf.name,
            if is_active {
                ActionKind::Primary
            } else {
                ActionKind::Secondary
            },
            theme,
            true,
            cx,
            move |this, _| this.select_theme(idx),
        ));
    }
    content = content.child(
        settings_card("Appearance", theme)
            .child(settings_line(
                "Theme",
                &format!("{} · {}", theme.name, mode_label),
                theme,
            ))
            .child(swatch_row)
            .child(theme_row)
            .child(action_button(
                "settings-toggle-theme",
                if app.theme_mode == ThemeMode::Dark {
                    "Switch to light mode"
                } else {
                    "Switch to dark mode"
                },
                ActionKind::Secondary,
                theme,
                true,
                cx,
                |this, _| this.toggle_theme(),
            )),
    );

    let output_status = match app.engine.error() {
        Some(error) => error.to_string(),
        None => "Native audio output ready (rodio)".to_string(),
    };
    content = content.child(
        settings_card("Audio", theme)
            .child(settings_line("Output", &output_status, theme))
            .child(settings_line(
                "Volume",
                &format!("{}%", (app.volume * 100.0).round() as i32),
                theme,
            ))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap_2()
                    .child(action_button(
                        "settings-volume-down",
                        "Volume −",
                        ActionKind::Secondary,
                        theme,
                        true,
                        cx,
                        |this, _| {
                            let volume = this.volume - 0.05;
                            this.set_volume(volume);
                        },
                    ))
                    .child(action_button(
                        "settings-volume-up",
                        "Volume +",
                        ActionKind::Secondary,
                        theme,
                        true,
                        cx,
                        |this, _| {
                            let volume = this.volume + 0.05;
                            this.set_volume(volume);
                        },
                    )),
            ),
    );

    let folders = if app.music_dirs.is_empty() {
        "No music folder found".to_string()
    } else {
        app.music_dirs
            .iter()
            .map(|path| path.display().to_string())
            .collect::<Vec<_>>()
            .join(", ")
    };
    content = content.child(
        settings_card("Library", theme)
            .child(settings_line(
                "Tracks",
                &app.library.len().to_string(),
                theme,
            ))
            .child(settings_line(
                "Albums",
                &library::album_groups(&app.library).len().to_string(),
                theme,
            ))
            .child(settings_line(
                "Artists",
                &library::unique_artists(&app.library).to_string(),
                theme,
            ))
            .child(settings_line("Music folder", &folders, theme))
            .child(action_button(
                "settings-rescan",
                "Rescan library",
                ActionKind::Primary,
                theme,
                true,
                cx,
                |this, _| this.rescan(),
            )),
    );

    content = content.child(
        settings_card("Integrations", theme)
            .child(settings_line(
                "Discord Rich Presence",
                if app.discord.enabled { "Enabled" } else { "Disabled" },
                theme,
            ))
            .child(
                div()
                    .text_size(px(12.0))
                    .text_color(gpui_color(colors.muted_foreground))
                    .child("Shows the current track in Discord/Vesktop when a compatible client is running."),
            )
            .child(action_button(
                "settings-toggle-discord",
                if app.discord.enabled {
                    "Disable Discord RPC"
                } else {
                    "Enable Discord RPC"
                },
                if app.discord.enabled {
                    ActionKind::Secondary
                } else {
                    ActionKind::Primary
                },
                theme,
                true,
                cx,
                |this, _| this.toggle_discord_rpc(),
            )),
    );

    content = content.child(
        settings_card("Data", theme)
            .child(settings_line(
                "Favorites",
                &app.favorites.len().to_string(),
                theme,
            ))
            .child(settings_line(
                "Playlists",
                &app.playlists.len().to_string(),
                theme,
            ))
            .child(settings_line(
                "Data directory",
                &app.data_dir.display().to_string(),
                theme,
            ))
            .child(action_button(
                "settings-import-desktop",
                "Import playlists & favorites from Sonarium Desktop",
                ActionKind::Secondary,
                theme,
                library::desktop_data_dir().is_some(),
                cx,
                |this, _| this.import_from_desktop_now(),
            ))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap(px(8.0))
                    .pt(px(6.0))
                    .child(
                        div()
                            .id("backup-passphrase-input")
                            .track_focus(&app.backup_pass_focus)
                            .w(px(220.0))
                            .h(px(40.0))
                            .px(px(12.0))
                            .flex()
                            .items_center()
                            .rounded(px(8.0))
                            .bg(gpui_color(colors.input))
                            .border(px(1.0))
                            .border_color(gpui_color(colors.border))
                            .text_size(px(13.0))
                            .text_color(gpui_color(if app.backup_pass_input.is_empty() {
                                colors.muted_foreground
                            } else {
                                colors.input_foreground
                            }))
                            .cursor_pointer()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, window, cx| {
                                    window.focus(&this.backup_pass_focus, cx);
                                    cx.notify();
                                }),
                            )
                            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                                if this.backup_pass_input.handle_key(event, cx) {
                                    this.export_encrypted_backup();
                                }
                                cx.notify();
                            }))
                            .child(SharedString::from(
                                app.backup_pass_input
                                    .display_text("Backup passphrase…", false, true),
                            )),
                    )
                    .child(action_button(
                        "settings-export-backup",
                        "Export Encrypted Backup (.snrb)",
                        ActionKind::Primary,
                        theme,
                        app.backup_pass_input.as_str().trim().len() >= 4,
                        cx,
                        |this, _| this.export_encrypted_backup(),
                    )),
            ),
    );

    content = content.child(
        settings_card("Sonarium Jam (LAN Phone Remote)", theme)
            .child(settings_line(
                "Status",
                if app.jam.is_enabled() {
                    "Listening (HTTP + SSE)"
                } else {
                    "Stopped"
                },
                theme,
            ))
            .child(settings_line("Endpoint", &app.jam.bind_addr, theme))
            .child(settings_line("Pairing code", &app.jam.pairing_code, theme))
            .child(action_button(
                "settings-toggle-jam",
                if app.jam.is_enabled() {
                    "Stop Sonarium Jam"
                } else {
                    "Start Sonarium Jam"
                },
                if app.jam.is_enabled() {
                    ActionKind::Secondary
                } else {
                    ActionKind::Primary
                },
                theme,
                true,
                cx,
                |this, _| this.toggle_jam(),
            )),
    );

    let preamp_ratio = ((app.dsp_config.preamp_db + 12.0) / 24.0).clamp(0.0, 1.0);
    let preamp_slider = slider::continuous_slider(
        "eq-preamp-slider",
        preamp_ratio,
        colors.border,
        colors.primary,
        colors.foreground,
        true,
        app.dsp_preamp_bounds.clone(),
        cx,
        |this, t, _| {
            let db = t * 24.0 - 12.0;
            this.set_dsp_preamp_db(db);
        },
    );

    let mut eq_sliders = div().flex().flex_col().gap(px(10.0)).w_full();
    eq_sliders = eq_sliders.child(
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(14.0))
            .child(
                div()
                    .w(px(64.0))
                    .flex_shrink_0()
                    .text_size(px(12.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(gpui_color(colors.foreground))
                    .child("Preamp"),
            )
            .child(div().flex_grow(1.0).max_w(px(360.0)).child(preamp_slider))
            .child(
                div()
                    .w(px(58.0))
                    .text_right()
                    .text_size(px(12.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(gpui_color(if app.dsp_config.preamp_db.abs() > 0.1 {
                        colors.primary
                    } else {
                        colors.muted_foreground
                    }))
                    .child(SharedString::from(format!(
                        "{:+.1} dB",
                        app.dsp_config.preamp_db
                    ))),
            ),
    );

    for (band_idx, label) in dsp::BAND_LABELS.iter().enumerate() {
        let db = app.dsp_config.bands_db[band_idx];
        let ratio = ((db + 12.0) / 24.0).clamp(0.0, 1.0);
        let band_slider = slider::continuous_slider(
            SharedString::from(format!("eq-band-slider-{band_idx}")),
            ratio,
            colors.border,
            colors.primary,
            colors.foreground,
            true,
            app.dsp_band_bounds[band_idx].clone(),
            cx,
            move |this, t, _| {
                let next_db = t * 24.0 - 12.0;
                this.set_dsp_band_db(band_idx, next_db);
            },
        );
        eq_sliders = eq_sliders.child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(14.0))
                .child(
                    div()
                        .w(px(64.0))
                        .flex_shrink_0()
                        .text_size(px(12.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(gpui_color(colors.muted_foreground))
                        .child(*label),
                )
                .child(div().flex_grow(1.0).max_w(px(360.0)).child(band_slider))
                .child(
                    div()
                        .w(px(58.0))
                        .text_right()
                        .text_size(px(12.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(gpui_color(if db.abs() > 0.1 {
                            colors.primary
                        } else {
                            colors.muted_foreground
                        }))
                        .child(SharedString::from(format!("{db:+.1} dB"))),
                ),
        );
    }

    content = content.child(
        settings_card("Equalizer & DSP (5-Band + Limiter)", theme)
            .child(settings_line(
                "Status",
                if app.dsp_config.enabled {
                    "Active (real-time)"
                } else {
                    "Bypassed"
                },
                theme,
            ))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap(px(8.0))
                    .child(action_button(
                        "dsp-toggle",
                        if app.dsp_config.enabled {
                            "Disable EQ"
                        } else {
                            "Enable EQ"
                        },
                        if app.dsp_config.enabled {
                            ActionKind::Primary
                        } else {
                            ActionKind::Secondary
                        },
                        theme,
                        true,
                        cx,
                        |this, _| this.toggle_dsp_enabled(),
                    ))
                    .child(action_button(
                        "dsp-preset-flat",
                        "Flat",
                        ActionKind::Quiet,
                        theme,
                        true,
                        cx,
                        |this, _| this.apply_dsp_preset("Flat", 0.0, [0.0; 5], false),
                    ))
                    .child(action_button(
                        "dsp-preset-bass",
                        "Bass Boost",
                        ActionKind::Quiet,
                        theme,
                        true,
                        cx,
                        |this, _| this.apply_dsp_preset("Bass Boost", -1.0, [5.0, 3.0, 0.0, 0.0, 1.0], true),
                    ))
                    .child(action_button(
                        "dsp-preset-vocal",
                        "Vocal",
                        ActionKind::Quiet,
                        theme,
                        true,
                        cx,
                        |this, _| this.apply_dsp_preset("Vocal", 0.0, [-2.0, 0.0, 3.0, 4.0, 1.0], true),
                    ))
                    .child(action_button(
                        "dsp-preset-elec",
                        "Electronic",
                        ActionKind::Quiet,
                        theme,
                        true,
                        cx,
                        |this, _| this.apply_dsp_preset("Electronic", -1.0, [4.5, 2.0, -1.0, 2.5, 4.0], true),
                    ))
                    .child(action_button(
                        "dsp-preset-rock",
                        "Rock",
                        ActionKind::Quiet,
                        theme,
                        true,
                        cx,
                        |this, _| this.apply_dsp_preset("Rock", -1.0, [3.5, 1.5, -1.5, 2.0, 3.5], true),
                    )),
            )
            .child(eq_sliders),
    );

    content = content.child(
        settings_card("Privacy & Strict Offline Gate", theme)
            .child(settings_line(
                "Strict Offline Mode",
                if app.strict_offline {
                    "Enabled (all network requests blocked)"
                } else {
                    "Disabled"
                },
                theme,
            ))
            .child(
                div()
                    .text_size(px(12.0))
                    .text_color(gpui_color(colors.muted_foreground))
                    .child("Zero telemetry, zero analytics, zero accounts. Adblock host list & SSRF protections active at the Rust boundary."),
            )
            .child(action_button(
                "settings-toggle-offline",
                if app.strict_offline {
                    "Disable Strict Offline"
                } else {
                    "Enable Strict Offline"
                },
                if app.strict_offline {
                    ActionKind::Primary
                } else {
                    ActionKind::Secondary
                },
                theme,
                true,
                cx,
                |this, _| this.toggle_strict_offline(),
            )),
    );

    content = content.child(
        settings_card("About", theme)
            .child(settings_line("Sonarium GPUI", "0.1.0", theme))
            .child(settings_line("UI", "Native GPUI · no webview", theme))
            .child(settings_line("Audio", "rodio + 5-band DSP + symphonia", theme))
            .child(settings_line(
                "Community QuickJS plugins",
                &format!("{} loaded from <data_dir>/plugins", app.quickjs_plugins_count),
                theme,
            ))
            .child(settings_line(
                "Theme source",
                "assets/sonarium-void.json via sonarium-themes",
                theme,
            )),
    );

    content.into_any_element()
}

fn render_player_bar(
    app: &SonariumApp,
    theme: &Theme,
    cx: &mut Context<SonariumApp>,
) -> gpui::AnyElement {
    let colors = &theme.colors;
    let current = app.current_track.and_then(|index| app.library.get(index));
    let stream = app.stream_now_playing.as_ref();
    let title = current
        .map(|track| track.title.clone())
        .or_else(|| stream.map(|s| s.title.clone()))
        .unwrap_or_else(|| "Nothing playing".to_string());
    let artist = current
        .map(|track| track.artist.clone())
        .or_else(|| stream.map(|s| s.artist.clone()))
        .unwrap_or_else(|| "Choose a track from your library".to_string());
    let cover_title = current
        .map(|track| track.album.clone())
        .or_else(|| stream.map(|s| s.album.clone()))
        .unwrap_or_else(|| "Sonarium".to_string());
    let accent = current
        .map(|track| album_accent(theme, &track.album))
        .unwrap_or(colors.primary);
    let total_ms = current
        .map(|track| track.duration_ms)
        .or_else(|| stream.map(|s| s.duration_ms))
        .unwrap_or(0);
    let pos_ms = app.engine.position().as_millis().min(u64::MAX as u128) as u64;
    let denominator = total_ms.max(pos_ms).max(1);
    let ratio = (pos_ms as f32 / denominator as f32).clamp(0.0, 1.0);
    let favorite = current
        .map(|track| app.favorites.contains(&track.path))
        .unwrap_or(false);
    let current_index = app.current_track;
    let heart_color = if favorite {
        mix(colors.primary, colors.foreground, 0.5)
    } else {
        colors.muted_foreground
    };

    let hover_bg = mix(colors.card, colors.foreground, 0.08);

    let left = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(12.0))
        .flex_grow(1.0)
        .flex_basis(px(220.0))
        .min_w(px(0.0))
        .child(
            div()
                .id("player-now-playing")
                .flex()
                .flex_row()
                .items_center()
                .gap(px(12.0))
                .flex_grow(1.0)
                .min_w(px(0.0))
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.selected_album = None;
                    this.set_view(View::Lyrics);
                    this.request_lyrics_for_current(false);
                    cx.notify();
                }))
                .child(cover_art(
                    theme,
                    &cover_title,
                    52.0,
                    accent,
                    current.and_then(|t| t.artwork_path.as_deref()),
                ))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .min_w(px(0.0))
                        .flex_grow(1.0)
                        .overflow_hidden()
                        .child(
                            div()
                                .text_size(px(14.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(gpui_color(colors.bottombar_foreground))
                                .overflow_hidden()
                                .text_ellipsis()
                                .whitespace_nowrap()
                                .child(SharedString::from(title)),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(gpui_color(colors.muted_foreground))
                                .overflow_hidden()
                                .text_ellipsis()
                                .whitespace_nowrap()
                                .child(SharedString::from(artist)),
                        ),
                ),
        )
        .when_some(
            stream.and_then(|s| s.path.as_ref()).map(|_| ()),
            |element, _| {
                element.child(
                    div()
                        .id("player-save-stream")
                        .px(px(8.0))
                        .py(px(4.0))
                        .rounded(px(6.0))
                        .bg(gpui_color(colors.popover))
                        .border(px(1.0))
                        .border_color(gpui_color(colors.border))
                        .hover(move |s| s.bg(gpui_color(hover_bg)))
                        .text_size(px(11.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(gpui_color(colors.foreground))
                        .cursor_pointer()
                        .child("Save")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.save_current_stream_to_library();
                            cx.notify();
                        })),
                )
            },
        )
        .when_some(current_index, |element, index| {
            element.child(
                div()
                    .id("player-favorite")
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(34.0))
                    .rounded(px(17.0))
                    .hover(move |s| s.bg(gpui_color(hover_bg)))
                    .cursor_pointer()
                    .child(icon(
                        if favorite {
                            ICON_HEART_FILLED
                        } else {
                            ICON_HEART
                        },
                        17.0,
                        heart_color,
                    ))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.toggle_favorite(index);
                        cx.notify();
                    })),
            )
        });

    let shuffle_color = if app.shuffle_enabled {
        colors.primary
    } else {
        colors.muted_foreground
    };
    let loop_color = match app.loop_mode {
        LoopMode::Off => colors.muted_foreground,
        LoopMode::All | LoopMode::One => colors.primary,
    };
    let loop_child = if app.loop_mode == LoopMode::One {
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(2.0))
            .child(icon(ICON_REPEAT, 16.0, loop_color))
            .child(
                div()
                    .text_size(px(10.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(gpui_color(loop_color))
                    .child("1"),
            )
            .into_any_element()
    } else {
        icon(ICON_REPEAT, 17.0, loop_color)
    };

    let can_seek = total_ms > 0 && app.engine.has_player();
    let seek_slider = slider::continuous_slider(
        "player-seek-slider",
        ratio,
        colors.border,
        colors.primary,
        colors.foreground,
        can_seek,
        app.seek_bounds.clone(),
        cx,
        move |this, t, _| {
            if total_ms > 0 {
                let target_ms = (total_ms as f64 * t as f64) as u64;
                this.seek_to(target_ms);
            }
        },
    );

    let center = div()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(4.0))
        .flex_grow(2.0)
        .flex_basis(px(340.0))
        .min_w(px(0.0))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(10.0))
                .child(
                    div()
                        .id("player-shuffle")
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(32.0))
                        .rounded(px(16.0))
                        .hover(move |s| s.bg(gpui_color(hover_bg)))
                        .cursor_pointer()
                        .child(icon(ICON_SHUFFLE, 16.0, shuffle_color))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.toggle_shuffle();
                            cx.notify();
                        })),
                )
                .child(
                    div()
                        .id("player-prev")
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(34.0))
                        .rounded(px(17.0))
                        .hover(move |s| s.bg(gpui_color(hover_bg)))
                        .cursor_pointer()
                        .child(icon(ICON_PREV, 16.0, colors.foreground))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.previous_track();
                            cx.notify();
                        })),
                )
                .child(
                    div()
                        .id("player-toggle")
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(38.0))
                        .rounded(px(19.0))
                        .bg(gpui_color(colors.primary))
                        .cursor_pointer()
                        .child(icon(
                            if app.playing { ICON_PAUSE } else { ICON_PLAY },
                            16.0,
                            colors.primary_foreground,
                        ))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.toggle_playback();
                            cx.notify();
                        })),
                )
                .child(
                    div()
                        .id("player-next")
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(34.0))
                        .rounded(px(17.0))
                        .hover(move |s| s.bg(gpui_color(hover_bg)))
                        .cursor_pointer()
                        .child(icon(ICON_NEXT, 16.0, colors.foreground))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.next_track();
                            cx.notify();
                        })),
                )
                .child(
                    div()
                        .id("player-loop")
                        .flex()
                        .items_center()
                        .justify_center()
                        .w(px(34.0))
                        .h(px(32.0))
                        .rounded(px(16.0))
                        .hover(move |s| s.bg(gpui_color(hover_bg)))
                        .cursor_pointer()
                        .child(loop_child)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.cycle_loop_mode();
                            cx.notify();
                        })),
                ),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(10.0))
                .w_full()
                .max_w(px(500.0))
                .child(
                    div()
                        .w(px(38.0))
                        .text_right()
                        .text_size(px(11.0))
                        .text_color(gpui_color(colors.muted_foreground))
                        .child(SharedString::from(library::format_duration(pos_ms))),
                )
                .child(div().flex_grow(1.0).child(seek_slider))
                .child(
                    div()
                        .w(px(38.0))
                        .text_size(px(11.0))
                        .text_color(gpui_color(colors.muted_foreground))
                        .child(SharedString::from(library::format_duration(total_ms))),
                ),
        );

    let lyrics_active = app.view == View::Lyrics;
    let queue_active = app.queue_open;
    let volume_slider = slider::continuous_slider(
        "player-volume-slider",
        app.volume.clamp(0.0, 1.0),
        colors.border,
        colors.primary,
        colors.foreground,
        true,
        app.volume_bounds.clone(),
        cx,
        |this, level, _| {
            this.muted_volume = None;
            this.set_volume(level);
        },
    );

    let right = div()
        .flex()
        .flex_row()
        .items_center()
        .justify_end()
        .gap(px(6.0))
        .flex_grow(1.0)
        .flex_basis(px(230.0))
        .min_w(px(0.0))
        .child(
            div()
                .id("player-lyrics-toggle")
                .flex()
                .items_center()
                .justify_center()
                .size(px(32.0))
                .rounded(px(16.0))
                .hover(move |s| s.bg(gpui_color(hover_bg)))
                .cursor_pointer()
                .child(icon(
                    ICON_LYRICS,
                    16.0,
                    if lyrics_active {
                        colors.primary
                    } else {
                        colors.muted_foreground
                    },
                ))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.selected_album = None;
                    if this.view == View::Lyrics {
                        this.set_view(View::Home);
                    } else {
                        this.set_view(View::Lyrics);
                        this.request_lyrics_for_current(false);
                    }
                    cx.notify();
                })),
        )
        .child(
            div()
                .id("player-queue-toggle")
                .flex()
                .items_center()
                .justify_center()
                .size(px(32.0))
                .rounded(px(16.0))
                .hover(move |s| s.bg(gpui_color(hover_bg)))
                .cursor_pointer()
                .child(icon(
                    ICON_QUEUE,
                    16.0,
                    if queue_active {
                        colors.primary
                    } else {
                        colors.muted_foreground
                    },
                ))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.toggle_queue_sidebar();
                    cx.notify();
                })),
        )
        .child(
            div()
                .id("player-volume-mute")
                .flex()
                .items_center()
                .justify_center()
                .size(px(32.0))
                .rounded(px(16.0))
                .hover(move |s| s.bg(gpui_color(hover_bg)))
                .cursor_pointer()
                .child(icon(
                    if app.volume <= 0.001 {
                        ICON_VOLUME_MUTE
                    } else {
                        ICON_VOLUME
                    },
                    17.0,
                    if app.volume <= 0.001 {
                        colors.accent_red
                    } else {
                        colors.muted_foreground
                    },
                ))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.toggle_mute();
                    cx.notify();
                })),
        )
        .child(div().w(px(108.0)).child(volume_slider))
        .child(
            div()
                .w(px(34.0))
                .text_right()
                .text_size(px(11.0))
                .text_color(gpui_color(colors.muted_foreground))
                .child(SharedString::from(format!(
                    "{}%",
                    (app.volume * 100.0).round() as i32
                ))),
        );

    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(20.0))
        .w_full()
        .h(px(82.0))
        .flex_shrink_0()
        .px(px(20.0))
        .bg(gpui_color(colors.card))
        .border_t(px(1.0))
        .border_color(gpui_color(colors.border))
        .child(left)
        .child(center)
        .child(right)
        .into_any_element()
}

fn render_node(
    node: &UiNode,
    plugin_id: &str,
    active_input_id: Option<&str>,
    theme: &Theme,
    cx: &mut Context<SonariumApp>,
) -> gpui::AnyElement {
    let colors = &theme.colors;
    match node {
        UiNode::Section {
            title,
            description,
            children,
            ..
        } => {
            let mut container = div()
                .flex()
                .flex_col()
                .gap_2()
                .p_4()
                .rounded(px(theme.radii.lg))
                .bg(gpui_color(colors.card))
                .border(px(theme.border_width))
                .border_color(gpui_color(colors.border));
            if let Some(title) = title {
                container = container.child(
                    div()
                        .text_lg()
                        .font_weight(FontWeight::BOLD)
                        .text_color(gpui_color(colors.card_foreground))
                        .child(SharedString::from(title.clone())),
                );
            }
            if let Some(description) = description {
                container = container.child(
                    div()
                        .text_sm()
                        .text_color(gpui_color(colors.muted_foreground))
                        .child(SharedString::from(description.clone())),
                );
            }
            for child in children {
                container = container.child(render_node(
                    child,
                    plugin_id,
                    active_input_id,
                    theme,
                    cx,
                ));
            }
            container.into_any_element()
        }
        UiNode::Row { children, .. } => {
            let mut row = div().flex().flex_row().flex_wrap().gap_2().items_center();
            for child in children {
                row = row.child(render_node(
                    child,
                    plugin_id,
                    active_input_id,
                    theme,
                    cx,
                ));
            }
            row.into_any_element()
        }
        UiNode::Text { text, emphasis } => {
            let (size, weight, color) = match emphasis {
                TextEmphasis::Body => (px(14.0), FontWeight::NORMAL, colors.foreground),
                TextEmphasis::Caption => (px(12.0), FontWeight::NORMAL, colors.muted_foreground),
                TextEmphasis::Heading => (px(20.0), FontWeight::BOLD, colors.foreground),
                TextEmphasis::Mono => (px(13.0), FontWeight::NORMAL, colors.muted_foreground),
            };
            div()
                .text_size(size)
                .font_weight(weight)
                .text_color(gpui_color(color))
                .child(SharedString::from(text.clone()))
                .into_any_element()
        }
        UiNode::Status { text, tone, .. } => {
            let color = tone_color(theme, *tone);
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .child(div().size(px(8.0)).rounded(px(4.0)).bg(gpui_color(color)))
                .child(
                    div()
                        .text_size(px(13.0))
                        .text_color(gpui_color(color))
                        .child(SharedString::from(text.clone())),
                )
                .into_any_element()
        }
        UiNode::Input {
            id,
            label,
            description,
            input,
            value,
            placeholder,
            options,
            disabled,
            error,
        } => {
            let is_focused = active_input_id == Some(id.as_str());
            let shown = match input {
                InputKind::Toggle => {
                    if value
                        .as_ref()
                        .and_then(|value| value.as_bool())
                        .unwrap_or(false)
                    {
                        "On (click to toggle)".to_string()
                    } else {
                        "Off (click to toggle)".to_string()
                    }
                }
                InputKind::Select => value
                    .as_ref()
                    .and_then(|value| value.as_str())
                    .and_then(|current| {
                        options
                            .iter()
                            .find(|option| option.value == current)
                            .map(|option| format!("{} (click to cycle)", option.label))
                    })
                    .unwrap_or_default(),
                InputKind::Password => {
                    let len = value
                        .as_ref()
                        .and_then(|v| v.as_str())
                        .map(|s| s.chars().count())
                        .unwrap_or(0);
                    if len == 0 {
                        String::new()
                    } else {
                        "•".repeat(len.min(24))
                    }
                }
                _ => value
                    .as_ref()
                    .and_then(|value| value.as_str())
                    .map(str::to_string)
                    .unwrap_or_default(),
            };
            let is_empty = shown.is_empty();
            let display = if is_empty {
                if is_focused {
                    "|".to_string()
                } else {
                    placeholder.clone().unwrap_or_default()
                }
            } else if is_focused {
                format!("{shown}|")
            } else {
                shown
            };
            let text_color = if is_empty && !is_focused {
                colors.muted_foreground
            } else {
                colors.input_foreground
            };
            let pid_owned = plugin_id.to_string();
            let id_owned = id.clone();
            let option_values: Vec<String> = options.iter().map(|o| o.value.clone()).collect();
            let input_kind = *input;
            let is_disabled = *disabled;

            let mut field = div()
                .flex()
                .flex_col()
                .gap_1()
                .flex_grow(1.0)
                .min_w(px(240.0));
            field = field.child(
                div()
                    .text_size(px(13.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(gpui_color(colors.foreground))
                    .child(SharedString::from(label.clone())),
            );
            field = field.child(
                div()
                    .id(SharedString::from(format!("plugin-input-{plugin_id}-{id}")))
                    .px_3()
                    .py_2()
                    .rounded(px(theme.radii.md))
                    .bg(gpui_color(colors.input))
                    .border(px(if is_focused { 2.0 } else { theme.border_width }))
                    .border_color(gpui_color(if error.is_some() {
                        colors.accent_red
                    } else if is_focused {
                        colors.ring
                    } else {
                        colors.border
                    }))
                    .text_color(gpui_color(text_color))
                    .when(!is_disabled, |el| {
                        el.cursor_pointer().on_click(cx.listener(
                            move |this, _, window, cx| match input_kind {
                                InputKind::Toggle => {
                                    this.toggle_plugin_bool_input(&pid_owned, &id_owned);
                                    cx.notify();
                                }
                                InputKind::Select => {
                                    this.cycle_plugin_select_input(
                                        &pid_owned,
                                        &id_owned,
                                        &option_values,
                                    );
                                    cx.notify();
                                }
                                _ => {
                                    this.active_plugin_input =
                                        Some((pid_owned.clone(), id_owned.clone()));
                                    window.focus(&this.plugin_focus, cx);
                                    cx.notify();
                                }
                            },
                        ))
                    })
                    .child(SharedString::from(display)),
            );
            if let Some(description) = description {
                field = field.child(
                    div()
                        .text_size(px(12.0))
                        .text_color(gpui_color(colors.muted_foreground))
                        .child(SharedString::from(description.clone())),
                );
            }
            if let Some(error) = error {
                field = field.child(
                    div()
                        .text_size(px(12.0))
                        .text_color(gpui_color(colors.accent_red))
                        .child(SharedString::from(error.clone())),
                );
            }
            field.into_any_element()
        }
        UiNode::Button {
            id,
            label,
            action,
            kind,
            disabled,
            busy,
        } => {
            let (background, foreground) = button_color(theme, *kind);
            let action_name = action.clone();
            let node_id = id.clone();
            let is_disabled = *disabled || *busy;
            let label_text = if *busy {
                format!("{label}…")
            } else {
                label.clone()
            };
            div()
                .id(SharedString::from(format!(
                    "button-{}-{}",
                    node_id.as_deref().unwrap_or(""),
                    action
                )))
                .px_4()
                .py_2()
                .rounded(px(theme.radii.md))
                .bg(gpui_color(if is_disabled {
                    colors.muted
                } else {
                    background
                }))
                .text_color(gpui_color(if is_disabled {
                    colors.muted_foreground
                } else {
                    foreground
                }))
                .text_size(px(13.0))
                .font_weight(FontWeight::SEMIBOLD)
                .when(!is_disabled, |element| element.cursor_pointer())
                .child(SharedString::from(label_text))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if is_disabled {
                        return;
                    }
                    this.dispatch(action_name.clone(), node_id.clone(), None);
                    cx.notify();
                }))
                .into_any_element()
        }
        UiNode::List {
            empty_text, items, ..
        } => {
            if items.is_empty() {
                return div()
                    .p_4()
                    .rounded(px(theme.radii.md))
                    .border(px(theme.border_width))
                    .border_color(gpui_color(colors.border))
                    .text_size(px(13.0))
                    .text_color(gpui_color(colors.muted_foreground))
                    .child(SharedString::from(
                        empty_text
                            .clone()
                            .unwrap_or_else(|| "Nothing here yet".to_string()),
                    ))
                    .into_any_element();
            }
            let mut list = div().flex().flex_col().gap_1();
            for item in items {
                list = list.child(render_list_item(item, theme, cx));
            }
            list.into_any_element()
        }
        UiNode::Divider => div()
            .h(px(1.0))
            .w_full()
            .bg(gpui_color(colors.border))
            .into_any_element(),
    }
}

fn render_list_item(
    item: &UiListItem,
    theme: &Theme,
    cx: &mut Context<SonariumApp>,
) -> gpui::AnyElement {
    let colors = &theme.colors;
    let mut row = div()
        .flex()
        .flex_row()
        .items_center()
        .gap_3()
        .px_3()
        .py_2()
        .rounded(px(theme.radii.md))
        .bg(gpui_color(if item.selected {
            colors.popover
        } else {
            colors.card
        }))
        .border(px(theme.border_width))
        .border_color(gpui_color(if item.selected {
            colors.primary
        } else {
            colors.border
        }));
    let mut text = div().flex().flex_col().gap_1().flex_grow(1.0);
    text = text.child(
        div()
            .text_size(px(14.0))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(gpui_color(colors.card_foreground))
            .child(SharedString::from(item.title.clone())),
    );
    if let Some(subtitle) = &item.subtitle {
        text = text.child(
            div()
                .text_size(px(12.0))
                .text_color(gpui_color(colors.muted_foreground))
                .child(SharedString::from(subtitle.clone())),
        );
    }
    row = row.child(text);
    if let Some(badge) = &item.badge {
        row = row.child(
            div()
                .px_2()
                .py_1()
                .rounded(px(theme.radii.sm))
                .bg(gpui_color(colors.muted))
                .text_size(px(11.0))
                .text_color(gpui_color(tone_color(theme, item.tone)))
                .child(SharedString::from(badge.clone())),
        );
    }
    for action in &item.actions {
        let (background, foreground) = button_color(theme, action.kind);
        let action_name = action.action.clone();
        let item_id = item.id.clone();
        let node_id = action.id.clone();
        let disabled = action.disabled || action.busy;
        row = row.child(
            div()
                .id(SharedString::from(format!(
                    "item-action-{}-{}-{}",
                    item.id,
                    action.action,
                    action.id.as_deref().unwrap_or("")
                )))
                .px_3()
                .py_1()
                .rounded(px(theme.radii.sm))
                .bg(gpui_color(background))
                .text_color(gpui_color(foreground))
                .text_size(px(12.0))
                .font_weight(FontWeight::SEMIBOLD)
                .when(!disabled, |element| element.cursor_pointer())
                .child(SharedString::from(action.label.clone()))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if disabled {
                        return;
                    }
                    this.dispatch(action_name.clone(), node_id.clone(), Some(item_id.clone()));
                    cx.notify();
                })),
        );
    }
    row.into_any_element()
}

fn render_lyrics(
    app: &SonariumApp,
    theme: &Theme,
    cx: &mut Context<SonariumApp>,
) -> gpui::AnyElement {
    let colors = &theme.colors;
    let current = app.current_track.and_then(|i| app.library.get(i));
    let stream = app.stream_now_playing.as_ref();

    let (title, artist) = if let Some(t) = current {
        (t.title.clone(), t.artist.clone())
    } else if let Some(s) = stream {
        (s.title.clone(), s.artist.clone())
    } else {
        return info_card(theme)
            .child(
                div()
                    .text_size(px(15.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(gpui_color(colors.foreground))
                    .child("No track playing"),
            )
            .child(
                div()
                    .text_size(px(13.0))
                    .text_color(gpui_color(colors.muted_foreground))
                    .child("Play any local track or online stream to automatically load synced lyrics from local .lrc files, embedded tags, or LRCLIB."),
            )
            .into_any_element();
    };

    let key = lyrics::track_key(&artist, &title);
    let offset_ms = app.lyrics_offsets.get(&key).copied().unwrap_or(0);
    let pos_ms = app.engine.position().as_millis().min(u64::MAX as u128) as u64;
    let is_loading = app.lyrics_loading_key.as_deref() == Some(key.as_str());

    let mut content = div().flex().flex_col().gap(px(16.0));

    let source_label = app
        .lyrics_doc
        .as_ref()
        .map(|d| d.source.clone())
        .unwrap_or_else(|| {
            if is_loading {
                "Fetching from LRCLIB…".to_string()
            } else {
                "No lyrics found".to_string()
            }
        });

    let accent = current
        .map(|t| album_accent(theme, &t.album))
        .unwrap_or(colors.primary);
    let art = current.and_then(|t| t.artwork_path.as_deref());
    let cover_label = current
        .map(|t| t.album.as_str())
        .unwrap_or(title.as_str());
    let grad_top = mix(accent, colors.card, 0.68);
    let grad_bot = colors.card;

    let toolbar = div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(px(16.0))
        .p(px(18.0))
        .rounded(px(14.0))
        .bg(linear_gradient(
            120.0,
            linear_color_stop(gpui_color(grad_top), 0.0),
            linear_color_stop(gpui_color(grad_bot), 1.0),
        ))
        .border(px(1.0))
        .border_color(gpui_color(colors.border))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(14.0))
                .child(cover_art(theme, cover_label, 64.0, accent, art))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .child(
                            div()
                                .text_size(px(20.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(gpui_color(colors.foreground))
                                .child(SharedString::from(title)),
                        )
                        .child(
                            div()
                                .text_size(px(13.0))
                                .text_color(gpui_color(colors.muted_foreground))
                                .child(SharedString::from(format!("{artist} · {source_label}"))),
                        ),
                ),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(8.0))
                .child(action_button(
                    "lyrics-offset-minus",
                    "−100ms",
                    ActionKind::Secondary,
                    theme,
                    true,
                    cx,
                    |this, _| this.adjust_lyrics_offset(-100),
                ))
                .child(action_button(
                    "lyrics-offset-reset",
                    SharedString::from(format!("Offset {:+}ms", offset_ms)),
                    ActionKind::Quiet,
                    theme,
                    offset_ms != 0,
                    cx,
                    |this, _| this.reset_lyrics_offset(),
                ))
                .child(action_button(
                    "lyrics-offset-plus",
                    "+100ms",
                    ActionKind::Secondary,
                    theme,
                    true,
                    cx,
                    |this, _| this.adjust_lyrics_offset(100),
                ))
                .child(action_button(
                    "lyrics-refresh",
                    "Refresh",
                    ActionKind::Primary,
                    theme,
                    !is_loading,
                    cx,
                    |this, _| this.request_lyrics_for_current(true),
                )),
        );

    content = content.child(toolbar);

    if is_loading {
        content = content.child(
            info_card(theme).child(
                div()
                    .text_size(px(14.0))
                    .text_color(gpui_color(colors.muted_foreground))
                    .child("Looking up lyrics (local .lrc → embedded tags → LRCLIB)…"),
            ),
        );
        return content.into_any_element();
    }

    if let Some(err) = &app.lyrics_error {
        content = content.child(
            info_card(theme).child(
                div()
                    .text_size(px(13.0))
                    .text_color(gpui_color(colors.accent_red))
                    .child(SharedString::from(err.clone())),
            ),
        );
    }

    let Some(doc) = app.lyrics_doc.as_ref() else {
        content = content.child(
            info_card(theme).child(
                div()
                    .text_size(px(14.0))
                    .text_color(gpui_color(colors.muted_foreground))
                    .child("No lyrics found for this track. Drop a matching .lrc file next to the audio file or click Refresh to retry LRCLIB."),
            ),
        );
        return content.into_any_element();
    };

    if doc.kind == lyrics::LyricsKind::Instrumental {
        content = content.child(
            info_card(theme).child(
                div()
                    .text_size(px(16.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(gpui_color(colors.foreground))
                    .child("♪ Instrumental track"),
            ),
        );
        return content.into_any_element();
    }

    let active_idx = if doc.kind == lyrics::LyricsKind::Synced {
        lyrics::active_line_index(&doc.lines, pos_ms, offset_ms)
    } else {
        None
    };

    let mut lines_box = div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .p(px(18.0))
        .rounded(px(14.0))
        .bg(gpui_color(colors.card))
        .border(px(1.0))
        .border_color(gpui_color(colors.border));

    for (idx, line) in doc.lines.iter().enumerate() {
        let is_active = active_idx == Some(idx);
        let is_past = active_idx.is_some_and(|a| idx < a);
        let text = if line.text.is_empty() {
            "♪".to_string()
        } else {
            line.text.clone()
        };
        let time_badge = line.time_ms.map(library::format_duration);
        let target_ms = line.time_ms;

        let mut row = div()
            .id(SharedString::from(format!("lyric-line-{idx}")))
            .flex()
            .flex_row()
            .items_baseline()
            .gap(px(14.0))
            .px(px(12.0))
            .py(px(if is_active { 10.0 } else { 6.0 }))
            .rounded(px(8.0))
            .bg(gpui_color(if is_active {
                mix(colors.card, colors.primary, 0.22)
            } else {
                colors.card
            }))
            .border_l(px(if is_active { 3.0 } else { 0.0 }))
            .border_color(gpui_color(colors.primary));

        if let Some(ts) = target_ms {
            row = row.cursor_pointer().on_click(cx.listener(move |this, _, _, cx| {
                this.seek_to(ts);
                cx.notify();
            }));
        }

        if let Some(badge) = time_badge {
            row = row.child(
                div()
                    .w(px(46.0))
                    .flex_shrink_0()
                    .text_size(px(11.0))
                    .text_color(gpui_color(if is_active {
                        colors.primary
                    } else {
                        colors.muted_foreground
                    }))
                    .child(SharedString::from(badge)),
            );
        }

        row = row.child(
            div()
                .flex_grow(1.0)
                .text_size(px(if is_active { 20.0 } else { 15.0 }))
                .font_weight(if is_active {
                    FontWeight::BOLD
                } else {
                    FontWeight::NORMAL
                })
                .text_color(gpui_color(if is_active {
                    colors.foreground
                } else if is_past {
                    colors.muted_foreground.with_alpha(0.65)
                } else {
                    colors.muted_foreground
                }))
                .child(SharedString::from(text)),
        );

        lines_box = lines_box.child(row);
    }

    content = content.child(lines_box);
    content.into_any_element()
}

fn render_queue_sidebar(
    app: &SonariumApp,
    theme: &Theme,
    cx: &mut Context<SonariumApp>,
) -> gpui::AnyElement {
    let colors = &theme.colors;
    let mut panel = div()
        .flex()
        .flex_col()
        .w(px(300.0))
        .h_full()
        .flex_shrink_0()
        .p(px(16.0))
        .gap(px(12.0))
        .bg(gpui_color(colors.card))
        .border_l(px(1.0))
        .border_color(gpui_color(colors.border));

    panel = panel.child(
        div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(px(8.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        div()
                            .text_size(px(15.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(gpui_color(colors.foreground))
                            .child("Queue"),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(gpui_color(colors.muted_foreground))
                            .child(SharedString::from(format!(
                                "{} track{}{}",
                                app.queue.len(),
                                if app.queue.len() == 1 { "" } else { "s" },
                                if app.shuffle_enabled { " · Shuffled" } else { "" }
                            ))),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .when(!app.queue.is_empty(), |el| {
                        el.child(
                            div()
                                .id("queue-clear-btn")
                                .px(px(8.0))
                                .py(px(4.0))
                                .rounded(px(6.0))
                                .bg(gpui_color(colors.popover))
                                .border(px(1.0))
                                .border_color(gpui_color(colors.border))
                                .text_size(px(11.0))
                                .text_color(gpui_color(colors.muted_foreground))
                                .cursor_pointer()
                                .child("Clear")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.clear_queue();
                                    cx.notify();
                                })),
                        )
                    })
                    .child(
                        div()
                            .id("queue-close-btn")
                            .px(px(8.0))
                            .py(px(4.0))
                            .rounded(px(6.0))
                            .bg(gpui_color(colors.popover))
                            .text_size(px(12.0))
                            .text_color(gpui_color(colors.muted_foreground))
                            .cursor_pointer()
                            .child("×")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_queue_sidebar();
                                cx.notify();
                            })),
                    ),
            ),
    );

    if let Some(stream) = app.stream_now_playing.as_ref() {
        panel = panel.child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .p(px(10.0))
                .rounded(px(10.0))
                .bg(gpui_color(mix(colors.card, colors.primary, 0.22)))
                .border(px(1.0))
                .border_color(gpui_color(colors.primary))
                .child(
                    div()
                        .text_size(px(10.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(gpui_color(colors.primary))
                        .child("STREAMING NOW"),
                )
                .child(
                    div()
                        .text_size(px(13.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(gpui_color(colors.foreground))
                        .child(SharedString::from(stream.title.clone())),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(gpui_color(colors.muted_foreground))
                        .child(SharedString::from(stream.artist.clone())),
                ),
        );
    }

    let mut list = div()
        .id("queue-sidebar-scroll")
        .flex()
        .flex_col()
        .flex_grow(1.0)
        .min_h(px(0.0))
        .gap(px(4.0))
        .overflow_y_scroll();

    if app.queue.is_empty() {
        list = list.child(
            div()
                .p(px(12.0))
                .text_size(px(12.0))
                .text_color(gpui_color(colors.muted_foreground))
                .child("Queue is empty. Play a track, album, or playlist to populate it."),
        );
    } else {
        for (pos, &track_idx) in app.queue.iter().enumerate() {
            let Some(track) = app.library.get(track_idx) else {
                continue;
            };
            let is_current = app.current_track == Some(track_idx) && pos == app.queue_pos;
            list = list.child(
                div()
                    .id(SharedString::from(format!("queue-row-{pos}-{track_idx}")))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .px(px(8.0))
                    .py(px(6.0))
                    .rounded(px(8.0))
                    .bg(gpui_color(if is_current {
                        mix(colors.card, colors.primary, 0.22)
                    } else {
                        colors.background
                    }))
                    .border(px(1.0))
                    .border_color(gpui_color(if is_current {
                        colors.primary
                    } else {
                        colors.border.with_alpha(0.5)
                    }))
                    .child(
                        div()
                            .id(SharedString::from(format!("queue-play-{pos}")))
                            .flex()
                            .flex_col()
                            .flex_grow(1.0)
                            .min_w(px(0.0))
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.play_queue_pos(pos);
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .font_weight(if is_current {
                                        FontWeight::BOLD
                                    } else {
                                        FontWeight::MEDIUM
                                    })
                                    .text_color(gpui_color(if is_current {
                                        colors.primary
                                    } else {
                                        colors.foreground
                                    }))
                                    .child(SharedString::from(track.title.clone())),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(gpui_color(colors.muted_foreground))
                                    .child(SharedString::from(track.artist.clone())),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .id(SharedString::from(format!("queue-up-{pos}")))
                                    .px(px(4.0))
                                    .py(px(2.0))
                                    .rounded(px(4.0))
                                    .text_size(px(11.0))
                                    .text_color(gpui_color(colors.muted_foreground))
                                    .cursor_pointer()
                                    .child("↑")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.move_queue_item(pos, -1);
                                        cx.notify();
                                    })),
                            )
                            .child(
                                div()
                                    .id(SharedString::from(format!("queue-down-{pos}")))
                                    .px(px(4.0))
                                    .py(px(2.0))
                                    .rounded(px(4.0))
                                    .text_size(px(11.0))
                                    .text_color(gpui_color(colors.muted_foreground))
                                    .cursor_pointer()
                                    .child("↓")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.move_queue_item(pos, 1);
                                        cx.notify();
                                    })),
                            )
                            .child(
                                div()
                                    .id(SharedString::from(format!("queue-remove-{pos}")))
                                    .px(px(5.0))
                                    .py(px(2.0))
                                    .rounded(px(4.0))
                                    .text_size(px(12.0))
                                    .text_color(gpui_color(colors.muted_foreground))
                                    .cursor_pointer()
                                    .child("×")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.remove_from_queue(pos);
                                        cx.notify();
                                    })),
                            ),
                    ),
            );
        }
    }

    panel = panel.child(list);
    panel.into_any_element()
}

fn render_history(
    app: &SonariumApp,
    theme: &Theme,
    cx: &mut Context<SonariumApp>,
) -> gpui::AnyElement {
    let colors = &theme.colors;
    let hover_bg = mix(colors.background, colors.foreground, 0.06);
    let snap = &app.history_snapshot;

    let mut content = div().flex().flex_col().gap(px(20.0));

    let mut artist_counts: BTreeMap<String, usize> = BTreeMap::new();
    for entry in &snap.recent {
        let a = entry
            .artists
            .first()
            .cloned()
            .unwrap_or_else(|| "Unknown Artist".to_string());
        *artist_counts.entry(a).or_insert(0) += 1;
    }
    let top_artist = artist_counts
        .into_iter()
        .max_by_key(|(_, c)| *c)
        .map(|(a, c)| format!("{a} ({c})"))
        .unwrap_or_else(|| "—".to_string());

    content = content.child(
        div()
            .flex()
            .flex_row()
            .flex_wrap()
            .gap(px(12.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .flex_grow(1.0)
                    .min_w(px(180.0))
                    .p(px(16.0))
                    .rounded(px(12.0))
                    .bg(gpui_color(colors.card))
                    .border(px(1.0))
                    .border_color(gpui_color(colors.border))
                    .child(
                        div()
                            .text_size(px(11.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(gpui_color(colors.muted_foreground))
                            .child("TOTAL PLAYS"),
                    )
                    .child(
                        div()
                            .text_size(px(24.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(gpui_color(colors.foreground))
                            .child(SharedString::from(snap.total_plays.to_string())),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .flex_grow(1.0)
                    .min_w(px(220.0))
                    .p(px(16.0))
                    .rounded(px(12.0))
                    .bg(gpui_color(colors.card))
                    .border(px(1.0))
                    .border_color(gpui_color(colors.border))
                    .child(
                        div()
                            .text_size(px(11.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(gpui_color(colors.muted_foreground))
                            .child("TOP RECENT ARTIST"),
                    )
                    .child(
                        div()
                            .text_size(px(18.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(gpui_color(colors.primary))
                            .overflow_hidden()
                            .text_ellipsis()
                            .whitespace_nowrap()
                            .child(SharedString::from(top_artist)),
                    ),
            ),
    );

    if !snap.top_artists.is_empty() || !snap.top_tracks.is_empty() {
        let mut stats_row = div().flex().flex_row().flex_wrap().gap(px(16.0));
        if !snap.top_artists.is_empty() {
            let mut card = div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .flex_grow(1.0)
                .min_w(px(260.0))
                .p(px(16.0))
                .rounded(px(12.0))
                .bg(gpui_color(colors.card))
                .border(px(1.0))
                .border_color(gpui_color(colors.border))
                .child(
                    div()
                        .text_size(px(12.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(gpui_color(colors.muted_foreground))
                        .child("TOP ARTISTS (ALL TIME)"),
                );
            for (i, a) in snap.top_artists.iter().enumerate() {
                card = card.child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap(px(8.0))
                        .child(
                            div()
                                .text_size(px(13.0))
                                .text_color(gpui_color(colors.foreground))
                                .overflow_hidden()
                                .text_ellipsis()
                                .whitespace_nowrap()
                                .child(SharedString::from(format!("{}. {}", i + 1, a.name))),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(gpui_color(colors.primary))
                                .child(SharedString::from(format!("{} plays", a.plays))),
                        ),
                );
            }
            stats_row = stats_row.child(card);
        }
        if !snap.top_tracks.is_empty() {
            let mut card = div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .flex_grow(1.0)
                .min_w(px(260.0))
                .p(px(16.0))
                .rounded(px(12.0))
                .bg(gpui_color(colors.card))
                .border(px(1.0))
                .border_color(gpui_color(colors.border))
                .child(
                    div()
                        .text_size(px(12.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(gpui_color(colors.muted_foreground))
                        .child("TOP TRACKS (ALL TIME)"),
                );
            for (i, t) in snap.top_tracks.iter().enumerate() {
                card = card.child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap(px(8.0))
                        .child(
                            div()
                                .text_size(px(13.0))
                                .text_color(gpui_color(colors.foreground))
                                .overflow_hidden()
                                .text_ellipsis()
                                .whitespace_nowrap()
                                .child(SharedString::from(format!("{}. {}", i + 1, t.title))),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(gpui_color(colors.primary))
                                .child(SharedString::from(format!("{} plays", t.plays))),
                        ),
                );
            }
            stats_row = stats_row.child(card);
        }
        content = content.child(stats_row);
    }

    if snap.recent.is_empty() {
        content = content.child(info_card(theme).child(
            div()
                .text_size(px(13.0))
                .text_color(gpui_color(colors.muted_foreground))
                .child("No listening history yet. Play any local track or online stream and it will be recorded in SQLite."),
        ));
        return content.into_any_element();
    }

    let mut list = div().flex().flex_col().gap(px(4.0));
    for (idx, entry) in snap.recent.iter().enumerate() {
        let artist = entry.artists.join(", ");
        let provider_id = entry.provider_id.clone().unwrap_or_default();
        let provider_label = entry
            .provider
            .clone()
            .unwrap_or_else(|| "track".to_string());
        let is_local = entry.provider.as_deref() == Some("local");
        let title_clone = entry.title.clone();
        let dur = entry
            .duration_ms
            .filter(|d| *d > 0)
            .map(|d| library::format_duration(d as u64))
            .unwrap_or_default();

        list = list.child(
            div()
                .id(SharedString::from(format!("hist-row-{idx}-{}", entry.play_id)))
                .flex()
                .flex_row()
                .items_center()
                .gap(px(12.0))
                .h(px(48.0))
                .px(px(12.0))
                .rounded(px(8.0))
                .hover(move |s| s.bg(gpui_color(hover_bg)))
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| {
                    if is_local {
                        if let Some(pos) = this
                            .library
                            .iter()
                            .position(|t| t.path.to_string_lossy() == provider_id)
                        {
                            this.play_list(vec![pos], 0);
                        }
                    } else {
                        this.search_query = title_clone.clone();
                        this.set_view(View::Search);
                        this.search_online_youtube();
                    }
                    cx.notify();
                }))
                .child(
                    div()
                        .px(px(7.0))
                        .py(px(2.0))
                        .rounded(px(5.0))
                        .bg(gpui_color(colors.card))
                        .border(px(1.0))
                        .border_color(gpui_color(colors.border))
                        .text_size(px(10.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(gpui_color(colors.primary))
                        .child(SharedString::from(provider_label)),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_grow(1.0)
                        .min_w(px(0.0))
                        .overflow_hidden()
                        .child(
                            div()
                                .text_size(px(14.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(gpui_color(colors.foreground))
                                .overflow_hidden()
                                .text_ellipsis()
                                .whitespace_nowrap()
                                .child(SharedString::from(entry.title.clone())),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(gpui_color(colors.muted_foreground))
                                .overflow_hidden()
                                .text_ellipsis()
                                .whitespace_nowrap()
                                .child(SharedString::from(artist)),
                        ),
                )
                .when(!dur.is_empty(), |el| {
                    el.child(
                        div()
                            .text_size(px(12.0))
                            .text_color(gpui_color(colors.muted_foreground))
                            .child(SharedString::from(dur)),
                    )
                }),
        );
    }

    content = content.child(list);
    content.into_any_element()
}

impl Render for SonariumApp {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme.clone();
        let colors = &theme.colors;

        let sidebar = render_sidebar(self, &theme, cx);
        let header = render_header(self, &theme, cx);
        let player_bar = render_player_bar(self, &theme, cx);
        let queue_sidebar = if self.queue_open {
            Some(render_queue_sidebar(self, &theme, cx))
        } else {
            None
        };

        let body: gpui::AnyElement = match self.view {
            View::Home => render_home(self, &theme, cx),
            View::Search => render_search(self, &theme, cx),
            View::Library => render_library(self, &theme, cx),
            View::Albums => render_albums(self, &theme, cx),
            View::Favorites => render_favorites(self, &theme, cx),
            View::Playlists => render_playlists(self, &theme, cx),
            View::History => render_history(self, &theme, cx),
            View::Lyrics => render_lyrics(self, &theme, cx),
            View::Plugins => render_plugins(self, &theme, cx),
            View::Settings => render_settings(self, &theme, cx),
        };

        div()
            .id("sonarium-root")
            .relative()
            .track_focus(&self.root_focus)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                this.handle_global_key(event, window, cx);
                cx.notify();
            }))
            .flex()
            .flex_col()
            .size_full()
            .bg(gpui_color(colors.background))
            .text_color(gpui_color(colors.foreground))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_grow(1.0)
                    .min_h(px(0.0))
                    .w_full()
                    .child(sidebar)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_grow(1.0)
                            .min_w(px(0.0))
                            .h_full()
                            .child(header)
                            .child(
                                div()
                                    .id("main-scroll")
                                    .flex()
                                    .flex_col()
                                    .flex_grow(1.0)
                                    .min_h(px(0.0))
                                    .w_full()
                                    .overflow_y_scroll()
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap(px(24.0))
                                            .w_full()
                                            .px(px(28.0))
                                            .py(px(22.0))
                                            .child(body),
                                    ),
                            ),
                    )
                    .when_some(queue_sidebar, |el, q| el.child(q)),
            )
            .child(player_bar)
            .when(!self.status_message.is_empty(), |el| {
                el.child(
                    div()
                        .id("status-toast")
                        .absolute()
                        .right(px(20.0))
                        .bottom(px(94.0))
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(10.0))
                        .max_w(px(420.0))
                        .px(px(14.0))
                        .py(px(8.0))
                        .rounded(px(20.0))
                        .bg(gpui_color(colors.popover))
                        .border(px(1.0))
                        .border_color(gpui_color(colors.primary.with_alpha(0.6)))
                        .child(
                            div()
                                .flex_grow(1.0)
                                .min_w(px(0.0))
                                .overflow_hidden()
                                .text_ellipsis()
                                .whitespace_nowrap()
                                .text_size(px(12.0))
                                .text_color(gpui_color(colors.foreground))
                                .child(SharedString::from(self.status_message.clone())),
                        )
                        .child(
                            div()
                                .id("status-toast-close")
                                .text_size(px(13.0))
                                .text_color(gpui_color(colors.muted_foreground))
                                .cursor_pointer()
                                .child("×")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.status_message.clear();
                                    cx.notify();
                                })),
                        ),
                )
            })
    }
}

fn count_quickjs_plugins(data_dir: &std::path::Path) -> usize {
    let dir = data_dir.join("plugins");
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    let mut loaded = 0;
    for entry in entries.flatten() {
        let p = entry.path();
        if !p.is_dir() {
            continue;
        }
        let manifest_path = p.join("manifest.json");
        let main_path = p.join("main.js");
        if let (Ok(m_raw), Ok(src)) = (
            std::fs::read_to_string(&manifest_path),
            std::fs::read_to_string(&main_path),
        ) {
            if let Ok(manifest) = serde_json::from_str::<sonarium_plugins::PluginManifest>(&m_raw) {
                if sonarium_plugins::rpc::QuickJsPlugin::load(manifest, &src).is_ok() {
                    loaded += 1;
                }
            }
        }
    }
    loaded
}

fn main() {
    application().run(|cx: &mut App| {
        let bounds = Bounds::centered(None, gpui::size(px(1180.0), px(800.0)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            |_, cx| cx.new(SonariumApp::new),
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_theme_resolves_for_both_modes() {
        let file = ThemeFile::parse(THEME_JSON).unwrap();
        let dark = file.resolve(ThemeMode::Dark).unwrap();
        assert_eq!(dark.name, "Sonarium Void");
        assert!(dark.colors.background.to_rgba8()[0] <= 16);
        assert!(file.resolve(ThemeMode::Light).is_ok());
    }

    #[test]
    fn shuffle_keeps_every_index() {
        let mut indices: Vec<usize> = (0..20).collect();
        shuffle(&mut indices);
        indices.sort_unstable();
        assert_eq!(indices, (0..20).collect::<Vec<_>>());
    }

    #[test]
    fn loop_mode_cycles_off_all_one_off() {
        let m = LoopMode::Off;
        let m = m.cycle();
        assert_eq!(m, LoopMode::All);
        let m = m.cycle();
        assert_eq!(m, LoopMode::One);
        let m = m.cycle();
        assert_eq!(m, LoopMode::Off);
    }
}
