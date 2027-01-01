#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod discord;
mod discord_artwork;
mod dsp;
mod file_dialog;
mod health;
mod icons;
mod history_store;
mod jam;
mod library;
mod lyrics;
mod metadata;
mod mpd;
mod mpris;
mod player;
mod plugin_host;
mod slider;
mod stream_overrides;
mod text_input;
mod updater;
mod ytdlp_setup;
mod ytdlp_verify;
mod views;

use std::collections::{BTreeMap, HashSet};
use icons::*;
use views::browse::*;
use views::chrome::*;
use views::utility::*;
use views::{action_button, gpui_color, icon, mix, tone_color};
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use gpui::{
    div, prelude::*, px, App, Bounds, Context, FocusHandle, FontWeight, KeyDownEvent, MouseButton,
    NavigationDirection, SharedString, TitlebarOptions, Window, WindowBounds, WindowOptions,
};
use gpui_platform::application;
use library::{AlbumGroup, Playlist, Track};
use player::AudioEngine;
use plugin_host::{
    OnlineAlbum, OnlineTrack, PluginHost, PluginHostEvent, RegistryPluginEntry, RegistryThemeEntry,
};
use sonarium_plugin_ui::{ActionKind, Tone, UiActionEvent, UiListItem};
use sonarium_plugins::{core_plugins, NativePlugin, PluginEffect};
use sonarium_themes::{Theme, ThemeFile, ThemeMode};

const THEME_JSON: &str = include_str!("../assets/sonarium-void.json");
const BUILTIN_THEMES: &[&str] = &[
    THEME_JSON,
    include_str!("../assets/spotify.json"),
    include_str!("../assets/apple-music.json"),
    include_str!("../assets/aurora.json"),
    include_str!("../assets/ember.json"),
    include_str!("../assets/lagoon.json"),
    include_str!("../assets/arctic-moss.json"),
];

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum View {
    Home,
    Search,
    Library,
    Artists,
    Albums,
    Favorites,
    Playlists,
    History,
    Health,
    Lyrics,
    Plugins,
    Settings,
}

impl View {
    pub(crate) fn label(self) -> &'static str {
        match self {
            View::Home => "Home",
            View::Search => "Search",
            View::Library => "Library",
            View::Artists => "Artists",
            View::Albums => "Albums",
            View::Favorites => "Favorites",
            View::Playlists => "Playlists",
            View::History => "History",
            View::Health => "Health",
            View::Lyrics => "Lyrics",
            View::Plugins => "Plugins",
            View::Settings => "Settings",
        }
    }

    pub(crate) fn icon_svg(self) -> &'static str {
        match self {
            View::Home => ICON_HOME,
            View::Search => ICON_SEARCH,
            View::Library => ICON_LIBRARY,
            View::Artists => ICON_ARTISTS,
            View::Albums => ICON_ALBUMS,
            View::Favorites => ICON_HEART,
            View::Playlists => ICON_PLAYLISTS,
            View::History => ICON_HISTORY,
            View::Health => ICON_HEALTH,
            View::Lyrics => ICON_LYRICS,
            View::Plugins => ICON_PLUGINS,
            View::Settings => ICON_SETTINGS,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PlaylistPickerTarget {
    Local(usize),
    Remote(library::RemoteTrackRef),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum TrackMenuTarget {
    Local(usize),
    Remote(library::RemoteTrackRef),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum HistoryRange {
    Today,
    Days7,
    Days30,
    AllTime,
}

impl HistoryRange {
    pub(crate) fn label(self) -> &'static str {
        match self {
            HistoryRange::Today => "Today",
            HistoryRange::Days7 => "7d",
            HistoryRange::Days30 => "30d",
            HistoryRange::AllTime => "All-Time",
        }
    }

    pub(crate) fn from_ms(self) -> i64 {
        let now_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        match self {
            HistoryRange::Today => now_ms.saturating_sub(24 * 3600 * 1000),
            HistoryRange::Days7 => now_ms.saturating_sub(7 * 24 * 3600 * 1000),
            HistoryRange::Days30 => now_ms.saturating_sub(30 * 24 * 3600 * 1000),
            HistoryRange::AllTime => 0,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum SortBy {
    Artist,
    Title,
    Album,
    Duration,
}

#[derive(Clone, PartialEq, Eq)]
struct NavEntry {
    view: View,
    album: Option<(String, String)>,
    playlist: Option<String>,
    artist: Option<String>,
}



#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum LoopMode {
    Off,
    All,
    One,
}

impl LoopMode {
    pub(crate) fn cycle(self) -> Self {
        match self {
            LoopMode::Off => LoopMode::All,
            LoopMode::All => LoopMode::One,
            LoopMode::One => LoopMode::Off,
        }
    }
}

pub(crate) struct ToastItem {
    pub(crate) id: u64,
    pub(crate) message: String,
    pub(crate) tone: Tone,
    pub(crate) expires_at: Instant,
}

pub(crate) struct StreamTrack {
    pub(crate) title: String,
    pub(crate) artist: String,
    pub(crate) album: String,
    pub(crate) duration_ms: u64,
    pub(crate) path: Option<PathBuf>,
    pub(crate) artwork_path: Option<PathBuf>,
}

pub(crate) struct PendingStream {
    pub(crate) gen: u64,
    pub(crate) title: String,
    pub(crate) artist: String,
    pub(crate) explicit_override: bool,
    pub(crate) attempts: u8,
    pub(crate) fallback_attempted: bool,
    pub(crate) fallback_error: Option<String>,
}

pub(crate) struct SonariumApp {
    pub(crate) plugins: Vec<Box<dyn NativePlugin>>,
    pub(crate) selected_plugin: usize,
    pub(crate) plugin_inputs: BTreeMap<String, BTreeMap<String, serde_json::Value>>,
    pub(crate) plugin_host: PluginHost,
    pub(crate) plugin_focus: FocusHandle,
    pub(crate) active_plugin_input: Option<(String, String)>,
    pub(crate) archive_results_override: Option<Vec<UiListItem>>,
    pub(crate) plugin_status_override: BTreeMap<String, (String, Tone)>,
    pub(crate) stream_now_playing: Option<StreamTrack>,
    pub(crate) play_generation: u64,
    pub(crate) crossfade_triggered_gen: u64,
    pub(crate) dragging_queue_pos: Option<usize>,
    pub(crate) dragging_playlist_pos: Option<(String, usize)>,
    pub(crate) online_results: Vec<OnlineTrack>,
    pub(crate) online_searching: bool,
    pub(crate) online_search_generation: u64,
    pub(crate) shuffle_enabled: bool,
    pub(crate) unshuffled_queue: Vec<usize>,
    pub(crate) unshuffled_remote_queue: Vec<library::RemoteTrackRef>,
    pub(crate) loop_mode: LoopMode,
    pub(crate) queue_open: bool,
    pub(crate) muted_volume: Option<f32>,
    pub(crate) playback_prefs: library::PlaybackPrefs,
    pub(crate) stream_picker_target: Option<(String, String)>,
    pub(crate) stream_candidates: Vec<OnlineTrack>,
    pub(crate) stream_candidates_loading: bool,
    pub(crate) stream_overrides: BTreeMap<String, stream_overrides::StreamOverride>,
    pub(crate) active_streaming_provider: String,
    pub(crate) pending_stream: Option<PendingStream>,
    pub(crate) remote_favorites: Vec<library::RemoteTrackRef>,
    pub(crate) online_artist_data: Option<(String, Vec<OnlineAlbum>, Vec<OnlineTrack>)>,
    pub(crate) online_artist_loading: bool,
    pub(crate) selected_online_album: Option<(String, String, String)>,
    pub(crate) online_album_tracks: Vec<OnlineTrack>,
    pub(crate) online_album_loading: bool,
    pub(crate) track_menu: Option<TrackMenuTarget>,
    pub(crate) shortcuts_open: bool,
    pub(crate) history_range: HistoryRange,
    pub(crate) health_report: Option<health::LibraryHealthReport>,
    pub(crate) registry_themes: Vec<RegistryThemeEntry>,
    pub(crate) registry_themes_loading: bool,
    pub(crate) registry_plugins: Vec<RegistryPluginEntry>,
    pub(crate) registry_plugins_verified: bool,
    pub(crate) registry_plugins_loading: bool,
    pub(crate) backend_api_url: String,
    pub(crate) backend_url_input: text_input::TextState,
    pub(crate) backend_url_focus: FocusHandle,
    pub(crate) update_status: updater::UpdateStatus,
    pub(crate) update_check_rx: Option<std::sync::mpsc::Receiver<updater::UpdateStatus>>,
    pub(crate) playlist_url_input: text_input::TextState,
    pub(crate) playlist_url_focus: FocusHandle,
    pub(crate) source_dir_input: text_input::TextState,
    pub(crate) source_dir_focus: FocusHandle,
    pub(crate) restore_path_input: text_input::TextState,
    pub(crate) restore_path_focus: FocusHandle,
    pub(crate) lyrics: lyrics::LyricsState,
    pub(crate) lyrics_offsets: BTreeMap<String, i64>,
    pub(crate) seek_bounds: slider::SliderBounds,
    pub(crate) seek_scrub_ratio: Option<f32>,
    pub(crate) volume_bounds: slider::SliderBounds,
    pub(crate) dsp_preamp_bounds: slider::SliderBounds,
    pub(crate) dsp_band_bounds: [slider::SliderBounds; 5],
    pub(crate) selected_album: Option<(String, String)>,
    pub(crate) selected_playlist: Option<String>,
    pub(crate) selected_artist: Option<String>,
    pub(crate) confirm_delete_playlist: Option<String>,
    pub(crate) playlist_picker_track: Option<PlaylistPickerTarget>,
    pub(crate) renaming_playlist: Option<String>,
    pub(crate) rename_playlist_input: text_input::TextState,
    pub(crate) rename_playlist_focus: FocusHandle,
    pub(crate) editing_track: Option<usize>,
    pub(crate) edit_title_input: text_input::TextState,
    pub(crate) edit_title_focus: FocusHandle,
    pub(crate) edit_artist_input: text_input::TextState,
    pub(crate) edit_artist_focus: FocusHandle,
    pub(crate) edit_album_input: text_input::TextState,
    pub(crate) edit_album_focus: FocusHandle,
    pub(crate) cached_albums: Vec<AlbumGroup>,
    pub(crate) library_sort: SortBy,
    pub(crate) nav_back: Vec<NavEntry>,
    pub(crate) nav_forward: Vec<NavEntry>,
    pub(crate) root_focus: FocusHandle,
    pub(crate) mpris: mpris::MprisHandle,
    pub(crate) history: history_store::HistoryStore,
    pub(crate) history_snapshot: history_store::HistorySnapshot,
    pub(crate) history_artwork: BTreeMap<String, PathBuf>,
    pub(crate) dsp_config: dsp::DspConfig,
    pub(crate) strict_offline: bool,
    pub(crate) online: bool,
    pub(crate) pending_online_search: bool,
    pub(crate) media_shield: bool,
    pub(crate) available_themes: Vec<ThemeFile>,
    pub(crate) selected_theme: usize,
    pub(crate) theme: Theme,
    pub(crate) theme_mode: ThemeMode,
    pub(crate) effect_log: Vec<String>,
    pub(crate) view: View,
    pub(crate) library: Vec<Track>,
    pub(crate) favorites: HashSet<PathBuf>,
    pub(crate) playlists: Vec<Playlist>,
    pub(crate) queue: Vec<usize>,
    pub(crate) queue_pos: usize,
    pub(crate) current_track: Option<usize>,
    pub(crate) playing: bool,
    pub(crate) engine: AudioEngine,
    pub(crate) volume: f32,
    pub(crate) search_query: String,
    pub(crate) search_input: text_input::TextState,
    pub(crate) search_focus: FocusHandle,
    pub(crate) playlist_name_input: text_input::TextState,
    pub(crate) playlist_name_focus: FocusHandle,
    pub(crate) backup_pass_input: text_input::TextState,
    pub(crate) backup_pass_focus: FocusHandle,
    pub(crate) remote_queue: Vec<library::RemoteTrackRef>,
    pub(crate) remote_queue_pos: usize,
    pub(crate) jam: jam::JamServer,
    pub(crate) mpd: Option<mpd::MpdServerHandle>,
    pub(crate) quickjs_plugins_count: usize,
    pub(crate) data_dir: PathBuf,
    pub(crate) music_dirs: Vec<PathBuf>,
    pub(crate) status_message: String,
    pub(crate) last_toasted_status: String,
    pub(crate) toasts: Vec<ToastItem>,
    pub(crate) next_toast_id: u64,
    pub(crate) discord: discord::DiscordPresence,
    pub(crate) discord_artwork: discord_artwork::DiscordArtwork,
    pub(crate) last_discord_refresh: Instant,
}

impl SonariumApp {
    pub(crate) fn new(cx: &mut Context<Self>) -> Self {
        let data_dir = library::data_dir();
        let _ = std::fs::create_dir_all(&data_dir);
        let logo_bytes = include_bytes!("../assets/sonarium-logo.png");
        let logo_path = data_dir.join("sonarium-logo.png");
        if std::fs::metadata(&logo_path).map(|m| m.len()).ok() != Some(logo_bytes.len() as u64) {
            let _ = std::fs::write(&logo_path, logo_bytes);
        }
        let mut available_themes = Vec::new();
        for raw in BUILTIN_THEMES {
            if let Ok(tf) = ThemeFile::parse(raw) {
                if !available_themes.iter().any(|t: &ThemeFile| t.name == tf.name) {
                    available_themes.push(tf);
                }
            }
        }
        if available_themes.is_empty() {
            available_themes.push(ThemeFile::parse(THEME_JSON).expect("embedded theme is valid"));
        }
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

        let music_dirs = library::effective_music_dirs(&data_dir);
        let library = library::scan_library(&music_dirs);
        let mut favorites = library::load_favorites(&data_dir);
        let mut playlists = library::load_playlists(&data_dir);
        let mut remote_favorites = library::load_remote_favorites(&data_dir);
        let stream_overrides = stream_overrides::load_overrides(&data_dir);
        let active_streaming_provider = stream_overrides::load_active_provider(&data_dir);
        let playback_prefs = library::load_playback_prefs(&data_dir);

        let mut import_note = String::new();
        if favorites.is_empty() && playlists.is_empty() && remote_favorites.is_empty() {
            if let Some(desktop) = library::desktop_data_dir() {
                let remote_before = remote_favorites.len();
                let summary = library::import_from_desktop_with_remote(
                    &desktop,
                    &library,
                    &mut favorites,
                    &mut playlists,
                    Some(&mut remote_favorites),
                );
                let remote_added = remote_favorites.len().saturating_sub(remote_before);
                if summary.favorites_added > 0
                    || remote_added > 0
                    || summary.playlists_imported > 0
                {
                    library::save_favorites(&data_dir, &favorites);
                    library::save_playlists(&data_dir, &playlists);
                    library::save_remote_favorites(&data_dir, &remote_favorites);
                    import_note = format!(
                        " · imported {} favs, {} streams, {} playlists from Sonarium Desktop",
                        summary.favorites_added, remote_added, summary.playlists_imported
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
        let media_shield = library::load_media_shield(&data_dir);
        let lyrics_offsets = lyrics::load_offsets(&data_dir);
        let dsp_config = dsp::load_dsp_config(&data_dir);
        let strict_offline = std::fs::read_to_string(data_dir.join("offline.txt"))
            .ok()
            .is_some_and(|s| s.trim() == "1");
        sonarium_core::offline::set_strict_offline(strict_offline);
        let backend_api_url = updater::load_backend_url(&data_dir);
        let backend_url_input = text_input::TextState::new(backend_api_url.clone());
        let history_artwork: BTreeMap<String, PathBuf> =
            std::fs::read_to_string(data_dir.join("history-artwork.json"))
                .ok()
                .and_then(|raw| serde_json::from_str(&raw).ok())
                .unwrap_or_default();
        let history = history_store::HistoryStore::new(data_dir.clone());
        let discord_artwork = discord_artwork::DiscordArtwork::start(&data_dir);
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
            play_generation: 0,
            crossfade_triggered_gen: u64::MAX,
            dragging_queue_pos: None,
            dragging_playlist_pos: None,
            online_results: Vec::new(),
            online_searching: false,
            online_search_generation: 0,
            shuffle_enabled: false,
            unshuffled_queue: Vec::new(),
            unshuffled_remote_queue: Vec::new(),
            loop_mode: LoopMode::Off,
            queue_open: false,
            muted_volume: None,
            playback_prefs: playback_prefs.clone(),
            stream_picker_target: None,
            stream_candidates: Vec::new(),
            stream_candidates_loading: false,
            stream_overrides,
            active_streaming_provider,
            pending_stream: None,
            remote_favorites,
            online_artist_data: None,
            online_artist_loading: false,
            selected_online_album: None,
            online_album_tracks: Vec::new(),
            online_album_loading: false,
            track_menu: None,
            shortcuts_open: false,
            history_range: HistoryRange::AllTime,
            health_report: None,
            registry_themes: Vec::new(),
            registry_themes_loading: false,
            registry_plugins: Vec::new(),
            registry_plugins_verified: false,
            registry_plugins_loading: false,
            backend_api_url,
            backend_url_input,
            backend_url_focus: cx.focus_handle(),
            update_status: updater::UpdateStatus::default(),
            update_check_rx: None,
            playlist_url_input: text_input::TextState::default(),
            playlist_url_focus: cx.focus_handle(),
            source_dir_input: text_input::TextState::default(),
            source_dir_focus: cx.focus_handle(),
            restore_path_input: text_input::TextState::default(),
            restore_path_focus: cx.focus_handle(),
            lyrics: lyrics::LyricsState::default(),
            lyrics_offsets,
            seek_bounds: slider::new_slider_bounds(),
            seek_scrub_ratio: None,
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
            selected_artist: None,
            confirm_delete_playlist: None,
            playlist_picker_track: None,
            renaming_playlist: None,
            rename_playlist_input: text_input::TextState::default(),
            rename_playlist_focus: cx.focus_handle(),
            editing_track: None,
            edit_title_input: text_input::TextState::default(),
            edit_title_focus: cx.focus_handle(),
            edit_artist_input: text_input::TextState::default(),
            edit_artist_focus: cx.focus_handle(),
            edit_album_input: text_input::TextState::default(),
            edit_album_focus: cx.focus_handle(),
            cached_albums: library::album_groups(&library),
            library_sort: SortBy::Artist,
            nav_back: Vec::new(),
            nav_forward: Vec::new(),
            root_focus: cx.focus_handle(),
            mpris: mpris::MprisHandle::new(),
            history,
            history_snapshot: history_store::HistorySnapshot::default(),
            history_artwork,
            dsp_config: dsp_config.clone(),
            strict_offline,
            online: sonarium_core::offline::is_online(),
            pending_online_search: false,
            media_shield,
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
            engine: AudioEngine::new_with_device(
                &dsp_config,
                player::preferred_audio_device(Some(&data_dir)),
            ),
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
            mpd: None,
            quickjs_plugins_count: count_quickjs_plugins(&data_dir),
            data_dir,
            music_dirs,
            last_toasted_status: status_message.clone(),
            toasts: Vec::new(),
            next_toast_id: 1,
            status_message,
            discord: discord::DiscordPresence::new(discord_enabled),
            discord_artwork,
            last_discord_refresh: Instant::now(),
        };
        app.engine.set_volume(volume);
        app.engine.set_speed(playback_prefs.speed);
        app.engine.set_crossfade_secs(playback_prefs.crossfade_secs);
        app.start_ticker(cx);
        app
    }

    pub(crate) fn push_toast(&mut self, message: String, tone: Tone) {
        self.toasts.retain(|t| t.message != message);
        let ttl_ms = if matches!(tone, Tone::Error | Tone::Warning) {
            5000
        } else {
            3500
        };
        let id = self.next_toast_id;
        self.next_toast_id = self.next_toast_id.wrapping_add(1);
        self.toasts.push(ToastItem {
            id,
            message,
            tone,
            expires_at: Instant::now() + Duration::from_millis(ttl_ms),
        });
        if self.toasts.len() > 3 {
            let excess = self.toasts.len() - 3;
            self.toasts.drain(..excess);
        }
    }

    pub(crate) fn sync_toasts(&mut self) -> bool {
        let mut changed = false;
        if !self.status_message.is_empty() && self.status_message != self.last_toasted_status {
            let msg = self.status_message.clone();
            self.last_toasted_status = msg.clone();
            let skip = msg.starts_with("Playing ")
                || msg.starts_with("Streaming ")
                || msg.starts_with("Library ready");
            if !skip {
                let lower = msg.to_ascii_lowercase();
                let tone = if lower.contains("failed")
                    || lower.contains("error")
                    || lower.contains("could not")
                    || lower.contains("refused")
                    || lower.contains("invalid")
                {
                    Tone::Error
                } else if lower.contains("offline")
                    || lower.contains("nothing in queue")
                    || lower.starts_with("no ")
                    || lower.contains("unsupported")
                    || lower.contains("already in")
                {
                    Tone::Warning
                } else if lower.contains("saved")
                    || lower.contains("installed")
                    || lower.contains("imported")
                    || lower.contains("restored")
                    || lower.contains("copied")
                    || lower.contains("added")
                    || lower.contains("pruned")
                    || lower.contains("shuffled")
                    || lower.contains("uninstalled")
                {
                    Tone::Success
                } else {
                    Tone::Info
                };
                self.push_toast(msg, tone);
                changed = true;
            }
        }
        let now = Instant::now();
        let before = self.toasts.len();
        self.toasts.retain(|t| t.expires_at > now);
        if self.toasts.len() != before {
            changed = true;
        }
        changed
    }

    pub(crate) fn start_ticker(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| loop {
            cx.background_executor()
                .timer(Duration::from_millis(250))
                .await;
            let Ok(keep_going) = this.update(cx, |this, cx| {
                let mut changed = this.sync_connectivity();
                this.sync_lyrics_track();
                if this.poll_discord_artwork() {
                    changed = true;
                }
                if this.poll_plugin_host() {
                    changed = true;
                }
                if this.poll_mpris() {
                    changed = true;
                }
                if this.poll_jam() {
                    changed = true;
                }
                if this.poll_mpd() {
                    changed = true;
                }
                if this.poll_history() {
                    changed = true;
                }
                if this.poll_update_check() {
                    changed = true;
                }
                if this.sync_toasts() {
                    changed = true;
                }
                if this.playing {
                    this.engine.tick_crossfade();
                    let cf_secs = this.engine.crossfade_secs();
                    if cf_secs > 0
                        && this.loop_mode != LoopMode::One
                        && this.crossfade_triggered_gen != this.play_generation
                        && this.stream_now_playing.is_none()
                    {
                        let total_ms = this
                            .current_track
                            .and_then(|i| this.library.get(i))
                            .map(|t| t.duration_ms)
                            .unwrap_or(0);
                        let pos_ms = this.engine.position().as_millis() as u64;
                        let cf_ms = (cf_secs as u64) * 1000;
                        let has_next = this.queue_pos + 1 < this.queue.len()
                            || (this.loop_mode == LoopMode::All && this.queue.len() > 1);
                        if has_next && total_ms > cf_ms + 2500 && total_ms.saturating_sub(pos_ms) <= cf_ms {
                            this.crossfade_triggered_gen = this.play_generation;
                            this.advance_internal(this.loop_mode == LoopMode::All);
                        }
                    }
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
                this.sync_mpd();
                if this.discord.enabled
                    && this.online
                    && !this.strict_offline
                    && !this.media_shield
                    && this.last_discord_refresh.elapsed() >= Duration::from_secs(5)
                {
                    this.last_discord_refresh = Instant::now();
                    if this.current_track.is_some() || this.stream_now_playing.is_some() {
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

    pub(crate) fn poll_plugin_host(&mut self) -> bool {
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
                PluginHostEvent::OnlineResults {
                    provider,
                    items,
                    generation,
                } => {
                    if !online_results_are_current(generation, self.online_search_generation) {
                        continue;
                    }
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
                            artwork_path: None,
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
                        self.sync_discord_presence();
                    }
                    Err(err) => {
                        self.playing = false;
                        self.status_message = err.clone();
                        self.effect_log.push(format!("stream error: {err}"));
                    }
                },
                PluginHostEvent::StreamFileReady {
                    gen,
                    provider,
                    title,
                    artist,
                    album,
                    path,
                    duration_ms,
                    artwork_path,
                } => {
                    if gen != 0 && gen != self.play_generation {
                        continue;
                    }
                    match self.engine.play(&path) {
                    Ok(()) => {
                        if self.pending_stream.as_ref().is_some_and(|pending| pending.gen == gen) {
                            self.pending_stream = None;
                        }
                        if let Some(ref art) = artwork_path {
                            let nt: String = title
                                .chars()
                                .filter(|c| c.is_alphanumeric())
                                .flat_map(|c| c.to_lowercase())
                                .collect();
                            let na: String = artist
                                .chars()
                                .filter(|c| c.is_alphanumeric())
                                .flat_map(|c| c.to_lowercase())
                                .collect();
                            self.history_artwork
                                .insert(format!("{nt}::{na}"), art.clone());
                            if let Ok(json) = serde_json::to_string_pretty(&self.history_artwork) {
                                let _ = std::fs::write(
                                    self.data_dir.join("history-artwork.json"),
                                    json,
                                );
                            }
                        }
                        self.current_track = None;
                        self.stream_now_playing = Some(StreamTrack {
                            title: title.clone(),
                            artist: artist.clone(),
                            album,
                            duration_ms,
                            path: Some(path),
                            artwork_path,
                        });
                        self.playing = true;
                        self.status_message = format!("Streaming {title} — {artist}");
                        self.effect_log.push(format!("streaming: {title}"));
                        self.history.record_play(
                            title.clone(),
                            artist.clone(),
                            Some(provider.clone()),
                            duration_ms,
                            "stream",
                            title,
                        );
                        self.request_lyrics_for_current(false);
                        self.sync_discord_presence();
                    }
                    Err(err) => {
                        self.handle_stream_failure(gen, &provider, &title, &artist, err);
                    }
                }
                }
                PluginHostEvent::StreamFailed {
                    gen,
                    provider,
                    title,
                    artist,
                    error,
                } => {
                    self.handle_stream_failure(gen, &provider, &title, &artist, error);
                }
                PluginHostEvent::LyricsLoaded {
                    key,
                    request_id,
                    document,
                    error,
                } => {
                    self.lyrics.apply_response(&key, request_id, document, error);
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
                        if let Some(url) = override_data.artwork_url {
                            track.artwork_url = discord_artwork::public_artwork_url(&url);
                        }
                        self.status_message = format!(
                            "Enriched metadata: {} — {}",
                            track.title, track.artist
                        );
                        self.cached_albums = library::album_groups(&self.library);
                    }
                    if self.discord.enabled && !self.media_shield {
                        self.sync_discord_presence();
                    }
                }
                PluginHostEvent::TrackDownloaded {
                    title,
                    artist,
                    path,
                } => {
                    let art_key = format!(
                        "{}::{}",
                        artist.trim().to_ascii_lowercase(),
                        title.trim().to_ascii_lowercase()
                    );
                    let existing_art = self.history_artwork.get(&art_key).cloned();
                    let mut overrides = metadata::load_overrides(&self.data_dir);
                    let key = metadata::path_key(&path);
                    let mut ov = overrides.remove(&key).unwrap_or_default();
                    ov.title = Some(title.clone());
                    ov.artist = Some(artist.clone());
                    if ov.artwork_path.is_none() {
                        ov.artwork_path = existing_art.clone();
                    }
                    let needs_art = ov.artwork_path.is_none();
                    overrides.insert(key, ov);
                    metadata::save_overrides(&self.data_dir, &overrides);
                    self.rescan();
                    if needs_art && self.network_allowed() {
                        self.plugin_host.enqueue(
                            "metadata".to_string(),
                            "metadata.enrich".to_string(),
                            serde_json::json!({
                                "path": path.to_string_lossy().to_string(),
                                "title": title,
                                "artist": artist,
                                "data_dir": self.data_dir.to_string_lossy().to_string(),
                            }),
                        );
                    }
                    self.status_message = format!("Downloaded “{title}” to {}", path.display());
                }
                PluginHostEvent::PlaylistTrackDownloaded {
                    playlist_id,
                    title,
                    artist,
                    path,
                } => {
                    let mut preserved_album: Option<String> = None;
                    let art_key = format!(
                        "{}::{}",
                        artist.trim().to_ascii_lowercase(),
                        title.trim().to_ascii_lowercase()
                    );
                    let existing_art = self.history_artwork.get(&art_key).cloned();
                    if let Some(pl) = self.playlists.iter_mut().find(|p| p.id == playlist_id) {
                        if let Some(r) = pl.remote_tracks.iter().find(|r| {
                            r.title.eq_ignore_ascii_case(&title)
                                && r.artist.eq_ignore_ascii_case(&artist)
                        }) {
                            if !r.album.is_empty() {
                                preserved_album = Some(r.album.clone());
                            }
                        }
                        if !pl.tracks.contains(&path) {
                            pl.tracks.push(path.clone());
                        }
                        pl.remote_tracks.retain(|r| {
                            !(r.title.eq_ignore_ascii_case(&title)
                                && r.artist.eq_ignore_ascii_case(&artist))
                        });
                        library::save_playlists(&self.data_dir, &self.playlists);
                    }
                    let mut overrides = metadata::load_overrides(&self.data_dir);
                    let key = metadata::path_key(&path);
                    let mut ov = overrides.remove(&key).unwrap_or_default();
                    ov.title = Some(title.clone());
                    ov.artist = Some(artist.clone());
                    if preserved_album.is_some() {
                        ov.album = preserved_album;
                    }
                    if ov.artwork_path.is_none() {
                        ov.artwork_path = existing_art;
                    }
                    let needs_art = ov.artwork_path.is_none();
                    overrides.insert(key, ov);
                    metadata::save_overrides(&self.data_dir, &overrides);
                    self.rescan();
                    if needs_art && self.network_allowed() {
                        self.plugin_host.enqueue(
                            "metadata".to_string(),
                            "metadata.enrich".to_string(),
                            serde_json::json!({
                                "path": path.to_string_lossy().to_string(),
                                "title": title,
                                "artist": artist,
                                "data_dir": self.data_dir.to_string_lossy().to_string(),
                            }),
                        );
                    }
                    self.status_message = format!("Saved “{title}” offline");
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
                PluginHostEvent::StreamCandidates {
                    key,
                    title,
                    artist,
                    items,
                } => {
                    self.stream_candidates_loading = false;
                    if let Some((ta, tt)) = &self.stream_picker_target {
                        if stream_overrides::track_key(ta, tt) == key {
                            self.stream_candidates = items;
                        }
                    } else {
                        self.stream_candidates = items;
                    }
                    self.status_message =
                        format!("Found {} alternate stream(s) for {title} — {artist}", self.stream_candidates.len());
                }
                PluginHostEvent::OnlineArtistLoaded {
                    artist,
                    albums,
                    top_tracks,
                } => {
                    self.online_artist_loading = false;
                    let alb_count = albums.len();
                    let tr_count = top_tracks.len();
                    self.online_artist_data = Some((artist.clone(), albums, top_tracks));
                    self.status_message = format!("Loaded {alb_count} albums & {tr_count} streams for {artist}");
                }
                PluginHostEvent::OnlineAlbumLoaded {
                    album,
                    artist,
                    tracks,
                } => {
                    self.online_album_loading = false;
                    let count = tracks.len();
                    self.online_album_tracks = tracks;
                    self.status_message = format!("Loaded {count} tracks for {album} — {artist}");
                }
                PluginHostEvent::BackupRestored { summary } => {
                    self.reload_after_backup_restore(summary);
                }
                PluginHostEvent::ThemeRegistryLoaded { items } => {
                    self.registry_themes_loading = false;
                    self.status_message = format!("Loaded {} community theme(s)", items.len());
                    self.registry_themes = items;
                }
                PluginHostEvent::ThemeInstalled { name } => {
                    self.reload_themes();
                    if let Some(pos) = self
                        .available_themes
                        .iter()
                        .position(|t| t.name.eq_ignore_ascii_case(&name))
                    {
                        self.select_theme(pos);
                    } else {
                        self.status_message = format!("Installed theme “{name}”");
                    }
                }
                PluginHostEvent::PluginRegistryLoaded { verified, items } => {
                    self.registry_plugins_loading = false;
                    self.registry_plugins_verified = verified;
                    let count = items.len();
                    self.registry_plugins = items;
                    if verified {
                        self.status_message =
                            format!("Verified Ed25519 plugin registry ({count} plugins)");
                    }
                }
                PluginHostEvent::PluginInstalled { name } => {
                    self.quickjs_plugins_count = count_quickjs_plugins(&self.data_dir);
                    self.status_message = format!("Installed plugin “{name}”");
                }
                PluginHostEvent::PluginUninstalled { id } => {
                    self.quickjs_plugins_count = count_quickjs_plugins(&self.data_dir);
                    self.status_message = format!("Uninstalled plugin “{id}”");
                }
                PluginHostEvent::DialogPicked { purpose, path } => {
                    match purpose.as_str() {
                        "source_dir" => {
                            let mut custom = library::load_custom_music_dirs(&self.data_dir);
                            if !custom.contains(&path) {
                                custom.push(path);
                                library::save_custom_music_dirs(&self.data_dir, &custom);
                            }
                            self.rescan();
                        }
                        "restore_backup" => {
                            self.restore_path_input.set(path.to_string_lossy().to_string());
                            self.status_message = format!(
                                "Selected backup: {}",
                                path.file_name()
                                    .and_then(|n| n.to_str())
                                    .unwrap_or("backup.snrb")
                            );
                        }
                        "import_m3u8" => {
                            self.import_m3u8_from_path(&path);
                        }
                        _ => {}
                    }
                }
            }
        }
        if self.effect_log.len() > 8 {
            let excess = self.effect_log.len() - 8;
            self.effect_log.drain(..excess);
        }
        true
    }

    pub(crate) fn handle_plugin_input_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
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

    pub(crate) fn toggle_plugin_bool_input(&mut self, plugin_id: &str, input_id: &str) {
        let entry = self
            .plugin_inputs
            .entry(plugin_id.to_string())
            .or_default()
            .entry(input_id.to_string())
            .or_insert(serde_json::Value::Bool(false));
        let next = !entry.as_bool().unwrap_or(false);
        *entry = serde_json::Value::Bool(next);
    }

    pub(crate) fn cycle_plugin_select_input(&mut self, plugin_id: &str, input_id: &str, options: &[String]) {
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

    pub(crate) fn seek_to(&mut self, target_ms: u64) {
        if let Err(err) = self.engine.seek(Duration::from_millis(target_ms)) {
            self.status_message = err;
        } else {
            self.sync_discord_presence();
        }
    }

    pub(crate) fn import_from_desktop_now(&mut self) {
        let Some(desktop) = library::desktop_data_dir() else {
            self.status_message = "No Sonarium Desktop data directory found".to_string();
            return;
        };
        let remote_before = self.remote_favorites.len();
        let summary = library::import_from_desktop_with_remote(
            &desktop,
            &self.library,
            &mut self.favorites,
            &mut self.playlists,
            Some(&mut self.remote_favorites),
        );
        let remote_added = self.remote_favorites.len().saturating_sub(remote_before);
        library::save_favorites(&self.data_dir, &self.favorites);
        library::save_playlists(&self.data_dir, &self.playlists);
        library::save_remote_favorites(&self.data_dir, &self.remote_favorites);
        self.status_message = format!(
            "Desktop import: +{} favorites, +{} streams, +{} playlists ({} tracks matched)",
            summary.favorites_added,
            remote_added,
            summary.playlists_imported,
            summary.playlist_tracks_matched
        );
    }

    pub(crate) fn select_theme(&mut self, index: usize) {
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

    pub(crate) fn set_volume(&mut self, volume: f32) {
        self.volume = library::clamp_volume(volume);
        self.engine.set_volume(self.volume);
        library::save_volume(&self.data_dir, self.volume);
    }

    fn current_discord_track(&self) -> Option<Track> {
        if let Some(track) = self.current_track.and_then(|index| self.library.get(index)) {
            return Some(track.clone());
        }
        self.stream_now_playing.as_ref().map(|stream| Track {
            path: PathBuf::new(),
            title: stream.title.clone(),
            artist: stream.artist.clone(),
            album: stream.album.clone(),
            album_artist: None,
            genre: None,
            year: None,
            track_no: None,
            duration_ms: stream.duration_ms,
            modified_s: 0,
            artwork_path: stream.artwork_path.clone(),
            artwork_url: None,
            replaygain_track_gain_db: None,
            replaygain_track_peak: None,
        })
    }

    fn current_discord_artwork_key(&self) -> Option<String> {
        let track = self.current_discord_track()?;
        Some(discord_artwork::artwork_key(
            &track.title,
            &track.artist,
            &track.album,
        ))
    }

    fn discord_artwork_url(&mut self, track: &Track) -> Option<String> {
        if let Some(url) = track
            .artwork_url
            .as_deref()
            .and_then(discord_artwork::public_artwork_url)
        {
            return Some(url);
        }
        let allow_lookup = self.network_allowed();
        self.discord_artwork.url_for(
            &track.title,
            &track.artist,
            &track.album,
            allow_lookup,
        )
    }

    pub(crate) fn poll_discord_artwork(&mut self) -> bool {
        let resolved = self.discord_artwork.poll();
        if resolved.is_empty() {
            return false;
        }
        if self.discord.enabled
            && !self.media_shield
            && self
                .current_discord_artwork_key()
                .is_some_and(|key| resolved.contains(&key))
        {
            self.sync_discord_presence();
        }
        false
    }

    pub(crate) fn sync_discord_presence(&mut self) {
        if self.media_shield {
            self.discord.clear();
            return;
        }
        let track = self.current_discord_track();
        let artwork_url = match track.as_ref() {
            Some(track) => self.discord_artwork_url(track),
            None => None,
        };
        let pos_ms = self.engine.position().as_millis().min(u64::MAX as u128) as u64;
        self.discord
            .update(track.as_ref(), self.playing, pos_ms, artwork_url.as_deref());
    }

    pub(crate) fn refresh_discord_presence(&mut self) {
        if self.media_shield {
            self.discord.clear();
            return;
        }
        let track = self.current_discord_track();
        let artwork_url = match track.as_ref() {
            Some(track) => self.discord_artwork_url(track),
            None => None,
        };
        let pos_ms = self.engine.position().as_millis().min(u64::MAX as u128) as u64;
        self.discord.refresh_if_disconnected(
            track.as_ref(),
            self.playing,
            pos_ms,
            artwork_url.as_deref(),
        );
    }

    pub(crate) fn toggle_discord_rpc(&mut self) {
        let enabled = !self.discord.enabled;
        self.discord.set_enabled(enabled);
        library::save_discord_enabled(&self.data_dir, enabled);
        if enabled {
            self.sync_discord_presence();
            self.status_message = if self.media_shield {
                "Discord Rich Presence enabled (suppressed by Media Privacy Shield)".to_string()
            } else {
                "Discord Rich Presence enabled".to_string()
            };
        } else {
            self.status_message = "Discord Rich Presence disabled".to_string();
        }
    }

    pub(crate) fn set_view(&mut self, view: View) {
        self.view = view;
    }

    pub(crate) fn network_allowed(&self) -> bool {
        self.online && !self.strict_offline && sonarium_core::offline::is_online()
    }

    pub(crate) fn network_block_message(&self) -> String {
        if self.strict_offline {
            "Strict offline mode is enabled — network requests are blocked".to_string()
        } else {
            "You're offline — local library, downloads, favorites and playlists still work"
                .to_string()
        }
    }

    pub(crate) fn sync_connectivity(&mut self) -> bool {
        let online = sonarium_core::offline::is_online();
        if online == self.online {
            return false;
        }
        self.online = online;
        if !online {
            self.invalidate_online_search();
            self.stream_candidates_loading = false;
            self.online_artist_loading = false;
            self.online_album_loading = false;
            self.registry_themes_loading = false;
            self.registry_plugins_loading = false;
            if !self.strict_offline {
                self.status_message =
                    "Offline — using local library, downloads, favorites and playlists".to_string();
            }
        } else if self.strict_offline {
            self.status_message =
                "Connection restored — strict offline mode still blocks network".to_string();
        } else {
            self.status_message = "Back online".to_string();
            if self.pending_online_search && !self.search_query.trim().is_empty() {
                self.pending_online_search = false;
                self.search_online();
            }
            if self.view == View::Lyrics {
                if let Some(key) = self.current_lyrics_key() {
                    if self.lyrics.document_for(&key).is_none()
                        && self
                            .lyrics
                            .error_for(&key)
                            .is_some_and(|err| err.to_ascii_lowercase().contains("offline"))
                    {
                        self.request_lyrics_for_current(false);
                    }
                }
            }
            if self.view == View::Artists {
                if let Some(artist) = self.selected_artist.clone() {
                    let already = self
                        .online_artist_data
                        .as_ref()
                        .is_some_and(|(a, _, _)| a.eq_ignore_ascii_case(&artist));
                    if !already {
                        self.browse_online_artist(artist);
                    }
                }
            }
        }
        true
    }

    #[allow(dead_code)]
    pub(crate) fn handle_search_key(&mut self, event: &KeyDownEvent) {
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

    pub(crate) fn dispatch(&mut self, action: String, node_id: Option<String>, item_id: Option<String>) {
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

    pub(crate) fn configured_ytdlp_binary(&self) -> String {
        self.plugin_inputs
            .get("youtube")
            .and_then(|m| m.get("ytdlp"))
            .and_then(serde_json::Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string()
    }

    pub(crate) fn configured_monochrome_endpoint(&self) -> String {
        self.plugin_inputs
            .get("monochrome")
            .and_then(|m| {
                m.get("monochrome.endpoint")
                    .or_else(|| m.get("endpoint"))
            })
            .and_then(serde_json::Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or(sonarium_plugins::monochrome::API_ROOT)
            .to_string()
    }

    pub(crate) fn configured_monochrome_session(&self) -> String {
        self.plugin_inputs
            .get("monochrome")
            .and_then(|m| {
                m.get("monochrome.session")
                    .or_else(|| m.get("session"))
            })
            .and_then(serde_json::Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string()
    }

    pub(crate) fn configured_monochrome_fallback(&self) -> bool {
        self.plugin_inputs
            .get("monochrome")
            .and_then(|m| {
                m.get("monochrome.fallback")
                    .or_else(|| m.get("fallback"))
            })
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(true)
    }

    pub(crate) fn set_active_streaming_provider(&mut self, provider: &str) {
        let next = stream_overrides::canonical_provider(provider);
        if next.is_empty() {
            return;
        }
        self.active_streaming_provider = next.clone();
        stream_overrides::save_active_provider(&self.data_dir, &next);
        // Drop cached picker candidates from the previous provider so they
        // cannot be reused after switching.
        self.stream_candidates
            .retain(|candidate| stream_overrides::candidate_matches_provider(&candidate.provider, &next));
        self.stream_candidates_loading = false;
        self.status_message = format!("Streaming provider: {next}");
    }

    pub(crate) fn invalidate_online_search(&mut self) {
        self.next_online_search_generation();
        self.online_results.clear();
        self.online_searching = false;
        self.pending_online_search = false;
    }

    pub(crate) fn next_online_search_generation(&mut self) -> u64 {
        loop {
            self.online_search_generation = self.online_search_generation.wrapping_add(1);
            if self.online_search_generation != 0 {
                return self.online_search_generation;
            }
        }
    }

    pub(crate) fn set_search_query(&mut self, query: impl Into<String>) {
        let query = query.into();
        self.search_input.set(query.clone());
        self.search_query = query;
        self.invalidate_online_search();
    }

    pub(crate) fn search_online(&mut self) {
        let query = self.search_query.trim().to_string();
        if query.is_empty() {
            return;
        }
        let generation = self.next_online_search_generation();
        self.online_results.clear();
        if !self.network_allowed() {
            self.online_searching = false;
            if !self.strict_offline {
                self.pending_online_search = true;
                self.status_message =
                    "You're offline — showing local matches. Online search will resume when you reconnect."
                        .to_string();
            } else {
                self.status_message =
                    "Strict offline mode — online search is disabled".to_string();
            }
            return;
        }
        self.pending_online_search = false;
        self.online_searching = true;
        self.status_message = format!("Searching online for “{query}”…");
        self.plugin_host.enqueue(
            "online".to_string(),
            "online.search".to_string(),
            serde_json::json!({
                "query": query,
                "binary": self.configured_ytdlp_binary(),
                "endpoint": self.configured_monochrome_endpoint(),
                "generation": generation,
            }),
        );
    }

    pub(crate) fn current_nav(&self) -> NavEntry {
        NavEntry {
            view: self.view,
            album: self.selected_album.clone(),
            playlist: self.selected_playlist.clone(),
            artist: self.selected_artist.clone(),
        }
    }

    pub(crate) fn navigate_to(
        &mut self,
        view: View,
        album: Option<(String, String)>,
        playlist: Option<String>,
        artist: Option<String>,
    ) {
        let prev = self.current_nav();
        let next = NavEntry {
            view,
            album,
            playlist,
            artist,
        };
        if prev == next {
            return;
        }
        self.nav_back.push(prev);
        if self.nav_back.len() > 40 {
            self.nav_back.remove(0);
        }
        self.nav_forward.clear();
        self.apply_nav(next);
    }

    pub(crate) fn apply_nav(&mut self, entry: NavEntry) {
        self.view = entry.view;
        self.selected_album = entry.album;
        self.selected_playlist = entry.playlist;
        self.selected_artist = entry.artist;
        self.confirm_delete_playlist = None;
        self.playlist_picker_track = None;
        self.track_menu = None;
        self.stream_picker_target = None;
        if self.view != View::Artists {
            self.selected_online_album = None;
        }
        if self.view == View::Lyrics {
            self.request_lyrics_for_current(false);
        } else if self.view == View::History {
            self.history.refresh_range(self.history_range.from_ms());
        } else if self.view == View::Health {
            self.refresh_health();
        } else if self.view == View::Artists {
            if let Some(artist) = self.selected_artist.clone() {
                let already = self
                    .online_artist_data
                    .as_ref()
                    .is_some_and(|(a, _, _)| a.eq_ignore_ascii_case(&artist));
                if !already && self.network_allowed() {
                    self.browse_online_artist(artist);
                }
            }
        }
    }

    pub(crate) fn go_back(&mut self) {
        if let Some(target) = self.nav_back.pop() {
            let cur = self.current_nav();
            self.nav_forward.push(cur);
            self.apply_nav(target);
        }
    }

    pub(crate) fn go_forward(&mut self) {
        if let Some(target) = self.nav_forward.pop() {
            let cur = self.current_nav();
            self.nav_back.push(cur);
            self.apply_nav(target);
        }
    }

    pub(crate) fn sorted_library_indices(&self) -> Vec<usize> {
        let mut indices: Vec<usize> = (0..self.library.len()).collect();
        match self.library_sort {
            SortBy::Artist => {
                indices.sort_by(|&a, &b| {
                    library::compare_tracks(&self.library[a], &self.library[b])
                });
            }
            SortBy::Title => {
                indices.sort_by(|&a, &b| {
                    let first = &self.library[a];
                    let second = &self.library[b];
                    first
                        .title
                        .trim()
                        .to_lowercase()
                        .cmp(&second.title.trim().to_lowercase())
                        .then_with(|| {
                            first
                                .artist
                                .trim()
                                .to_lowercase()
                                .cmp(&second.artist.trim().to_lowercase())
                        })
                        .then_with(|| first.path.cmp(&second.path))
                });
            }
            SortBy::Album => {
                indices.sort_by(|&a, &b| {
                    let first = &self.library[a];
                    let second = &self.library[b];
                    first
                        .album
                        .trim()
                        .to_lowercase()
                        .cmp(&second.album.trim().to_lowercase())
                        .then_with(|| {
                            library::album_artist_for(first)
                                .trim()
                                .to_lowercase()
                                .cmp(
                                    &library::album_artist_for(second)
                                        .trim()
                                        .to_lowercase(),
                                )
                        })
                        .then_with(|| {
                            first
                                .track_no
                                .unwrap_or(u32::MAX)
                                .cmp(&second.track_no.unwrap_or(u32::MAX))
                        })
                        .then_with(|| {
                            first
                                .title
                                .trim()
                                .to_lowercase()
                                .cmp(&second.title.trim().to_lowercase())
                        })
                        .then_with(|| first.path.cmp(&second.path))
                });
            }
            SortBy::Duration => {
                indices.sort_by(|&a, &b| {
                    self.library[b]
                        .duration_ms
                        .cmp(&self.library[a].duration_ms)
                        .then_with(|| {
                            self.library[a]
                                .title
                                .trim()
                                .to_lowercase()
                                .cmp(&self.library[b].title.trim().to_lowercase())
                        })
                });
            }
        }
        indices
    }

    pub(crate) fn add_track_to_specific_playlist(&mut self, track_index: usize, playlist_id: &str) {
        let Some(track) = self.library.get(track_index) else {
            return;
        };
        let path = track.path.clone();
        let title = track.title.clone();
        if let Some(pl) = self.playlists.iter_mut().find(|p| p.id == playlist_id) {
            let pl_name = pl.name.clone();
            if !pl.tracks.contains(&path) {
                pl.tracks.push(path);
                library::save_playlists(&self.data_dir, &self.playlists);
                self.status_message = format!("Added “{title}” to {pl_name}");
            } else {
                self.status_message = format!("Already in {pl_name}");
            }
        }
        self.playlist_picker_track = None;
    }

    pub(crate) fn search_online_youtube(&mut self) {
        let query = self.search_query.trim().to_string();
        if query.is_empty() {
            return;
        }
        let generation = self.next_online_search_generation();
        self.online_results.clear();
        if !self.network_allowed() {
            self.online_searching = false;
            self.status_message = self.network_block_message();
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
                "endpoint": self.configured_monochrome_endpoint(),
                "generation": generation,
            }),
        );
    }

    #[allow(dead_code)]
    pub(crate) fn search_online_archive(&mut self) {
        let query = self.search_query.trim().to_string();
        if query.is_empty() {
            return;
        }
        let generation = self.next_online_search_generation();
        self.online_results.clear();
        if !self.network_allowed() {
            self.online_searching = false;
            self.status_message = self.network_block_message();
            return;
        }
        self.online_searching = true;
        self.status_message = format!("Searching archive.org for “{query}”…");
        self.plugin_host.enqueue(
            "archive.org".to_string(),
            "online.archive.search".to_string(),
            serde_json::json!({
                "query": query,
                "generation": generation,
            }),
        );
    }

    pub(crate) fn play_online_track(&mut self, idx: usize) {
        let Some(track) = self.online_results.get(idx).cloned() else {
            return;
        };
        self.start_explicit_stream(track);
    }

    pub(crate) fn play_list(&mut self, indices: Vec<usize>, start: usize) {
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

    pub(crate) fn toggle_shuffle(&mut self) {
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
            if self.remote_queue.len() > 1 {
                self.unshuffled_remote_queue = self.remote_queue.clone();
                let cur_remote = self.remote_queue.get(self.remote_queue_pos).cloned();
                let mut rest: Vec<library::RemoteTrackRef> = self
                    .remote_queue
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| *i != self.remote_queue_pos)
                    .map(|(_, r)| r.clone())
                    .collect();
                let mut order: Vec<usize> = (0..rest.len()).collect();
                shuffle(&mut order);
                rest = order.into_iter().map(|i| rest[i].clone()).collect();
                self.remote_queue.clear();
                if let Some(cur) = cur_remote {
                    self.remote_queue.push(cur);
                }
                self.remote_queue.extend(rest);
                self.remote_queue_pos = 0;
            }
            self.status_message = "Shuffle: On (queue shuffled)".to_string();
        } else {
            if !self.unshuffled_queue.is_empty() {
                let current_idx = self
                    .current_track
                    .or_else(|| self.queue.get(self.queue_pos).copied());
                self.queue = std::mem::take(&mut self.unshuffled_queue);
                if let Some(cur) = current_idx {
                    if let Some(pos) = self.queue.iter().position(|&i| i == cur) {
                        self.queue_pos = pos;
                    }
                }
            }
            if !self.unshuffled_remote_queue.is_empty() {
                let cur_remote = self.remote_queue.get(self.remote_queue_pos).cloned();
                self.remote_queue = std::mem::take(&mut self.unshuffled_remote_queue);
                if let Some(cur) = cur_remote {
                    if let Some(pos) = self
                        .remote_queue
                        .iter()
                        .position(|r| r.title == cur.title && r.artist == cur.artist)
                    {
                        self.remote_queue_pos = pos;
                    }
                }
            }
            self.status_message = "Shuffle: Off (original order restored)".to_string();
        }
    }

    pub(crate) fn shuffle_queue_now(&mut self) {
        let mut changed = false;
        if self.queue.len() > 1 {
            if self.unshuffled_queue.is_empty() {
                self.unshuffled_queue = self.queue.clone();
            }
            let keep = (self.queue_pos + 1).min(self.queue.len());
            let mut rest = self.queue.split_off(keep);
            if rest.len() > 1 {
                shuffle(&mut rest);
                changed = true;
            }
            self.queue.extend(rest);
        }
        if self.remote_queue.len() > 1 {
            if self.unshuffled_remote_queue.is_empty() {
                self.unshuffled_remote_queue = self.remote_queue.clone();
            }
            let keep = if self.stream_now_playing.is_some() {
                (self.remote_queue_pos + 1).min(self.remote_queue.len())
            } else {
                0
            };
            let mut rest = self.remote_queue.split_off(keep);
            if rest.len() > 1 {
                let mut order: Vec<usize> = (0..rest.len()).collect();
                shuffle(&mut order);
                rest = order.into_iter().map(|i| rest[i].clone()).collect();
                changed = true;
            }
            self.remote_queue.extend(rest);
        }
        if changed {
            self.shuffle_enabled = true;
            self.status_message = "Shuffled upcoming queue".to_string();
        }
    }

    pub(crate) fn cycle_loop_mode(&mut self) {
        self.loop_mode = self.loop_mode.cycle();
        self.status_message = match self.loop_mode {
            LoopMode::Off => "Loop: Off".to_string(),
            LoopMode::All => "Loop: Queue".to_string(),
            LoopMode::One => "Loop: Repeat One (1)".to_string(),
        };
    }

    pub(crate) fn toggle_queue_sidebar(&mut self) {
        self.queue_open = !self.queue_open;
    }

    pub(crate) fn remove_from_queue(&mut self, pos: usize) {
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

    pub(crate) fn clear_queue(&mut self) {
        self.queue.clear();
        self.unshuffled_queue.clear();
        self.queue_pos = 0;
        self.remote_queue.clear();
        self.remote_queue_pos = 0;
        self.status_message = "Queue cleared".to_string();
    }

    pub(crate) fn toggle_mute(&mut self) {
        if self.volume > 0.001 {
            self.muted_volume = Some(self.volume);
            self.set_volume(0.0);
        } else {
            let restore = self.muted_volume.take().unwrap_or(0.75);
            self.set_volume(restore);
        }
    }

    fn current_lyrics_identity(&self) -> Option<lyrics::TrackIdentity> {
        if let Some(track) = self.current_track.and_then(|i| self.library.get(i)) {
            return Some(lyrics::TrackIdentity {
                provider: "local".to_string(),
                id: track.path.to_string_lossy().to_string(),
                artist: track.artist.clone(),
                title: track.title.clone(),
                duration_ms: track.duration_ms,
            });
        }
        if let Some(stream) = self.stream_now_playing.as_ref() {
            let provider = match stream.album.as_str() {
                "YouTube" => "youtube",
                "archive.org" => "archive.org",
                _ => "stream",
            };
            let id = stream
                .path
                .as_ref()
                .map(|path| path.to_string_lossy().to_string())
                .unwrap_or_default();
            return Some(lyrics::TrackIdentity {
                provider: provider.to_string(),
                id,
                artist: stream.artist.clone(),
                title: stream.title.clone(),
                duration_ms: stream.duration_ms,
            });
        }
        None
    }

    pub(crate) fn current_lyrics_key(&self) -> Option<String> {
        self.current_lyrics_identity()
            .map(|identity| lyrics::track_key(&identity))
    }

    pub(crate) fn sync_lyrics_track(&mut self) {
        let key = self.current_lyrics_key();
        self.lyrics.set_active_track(key);
    }

    pub(crate) fn request_lyrics_for_current(&mut self, force: bool) {
        self.sync_lyrics_track();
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
                return;
            };

        let Some(key) = self.current_lyrics_key() else {
            return;
        };
        let Some(request_id) = self.lyrics.begin_request(&key, force) else {
            return;
        };
        self.plugin_host.enqueue(
            "lyrics".to_string(),
            "lyrics.fetch".to_string(),
            serde_json::json!({
                "key": key,
                "request_id": request_id,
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

    pub(crate) fn adjust_lyrics_offset(&mut self, delta_ms: i64) {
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

    pub(crate) fn reset_lyrics_offset(&mut self) {
        let Some(key) = self.current_lyrics_key() else {
            return;
        };
        self.lyrics_offsets.remove(&key);
        lyrics::save_offsets(&self.data_dir, &self.lyrics_offsets);
    }

    pub(crate) fn poll_history(&mut self) -> bool {
        if let Some(snap) = self.history.poll() {
            self.history_snapshot = snap;
            true
        } else {
            false
        }
    }

    pub(crate) fn poll_mpris(&mut self) -> bool {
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

    pub(crate) fn sync_mpris(&mut self) {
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
        let snapshot = mpris::MprisSnapshot {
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
        };
        let snapshot = if self.media_shield {
            mpris::shield_snapshot(snapshot)
        } else {
            snapshot
        };
        self.mpris.update(snapshot);
    }

    pub(crate) fn handle_global_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.search_focus.is_focused(window)
            || self.plugin_focus.is_focused(window)
            || self.playlist_name_focus.is_focused(window)
            || self.backup_pass_focus.is_focused(window)
            || self.rename_playlist_focus.is_focused(window)
            || self.edit_title_focus.is_focused(window)
            || self.edit_artist_focus.is_focused(window)
            || self.edit_album_focus.is_focused(window)
            || self.playlist_url_focus.is_focused(window)
            || self.source_dir_focus.is_focused(window)
            || self.restore_path_focus.is_focused(window)
        {
            return;
        }
        let key = event.keystroke.key.as_str();
        let mods = event.keystroke.modifiers;
        let edit_key = text_input::TextState::is_consumed_key(key, mods);
        if self.view == View::Search
            && !mods.alt
            && ((!mods.control && !mods.platform) || edit_key)
        {
            let before = self.search_input.value.clone();
            let enter = self.search_input.handle_key(event, cx);
            if enter {
                self.search_query = self.search_input.value.clone();
                if !self.search_query.trim().is_empty() {
                    self.search_online();
                }
                return;
            }
            if self.search_input.value != before {
                self.search_query = self.search_input.value.clone();
                self.invalidate_online_search();
                return;
            }
            if edit_key {
                return;
            }
            if event
                .keystroke
                .key_char
                .as_ref()
                .is_some_and(|ch| !ch.is_empty())
            {
                return;
            }
        }
        if (mods.control || mods.platform) && key == "f" {
            window.focus(&self.search_focus, cx);
            return;
        }
        if key == "?" || (key == "/" && mods.shift) {
            self.shortcuts_open = !self.shortcuts_open;
            return;
        }
        if mods.control || mods.alt || mods.platform {
            return;
        }
        match key {
            "escape" => {
                self.playlist_picker_track = None;
                self.track_menu = None;
                self.stream_picker_target = None;
                self.shortcuts_open = false;
                self.confirm_delete_playlist = None;
                self.renaming_playlist = None;
                self.editing_track = None;
            }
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

    pub(crate) fn enqueue_track(&mut self, track_index: usize) {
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

    pub(crate) fn play_next(&mut self, track_index: usize) {
        let Some(track) = self.library.get(track_index) else {
            return;
        };
        let title = track.title.clone();
        if self.queue.is_empty() {
            self.queue.push(track_index);
            self.queue_pos = 0;
        } else {
            let insert_at = (self.queue_pos + 1).min(self.queue.len());
            self.queue.insert(insert_at, track_index);
        }
        if self.shuffle_enabled {
            self.unshuffled_queue.push(track_index);
        }
        self.status_message = format!("Up next: “{title}”");
    }

    pub(crate) fn build_share_text(title: &str, artist: &str) -> String {
        let query = if artist.is_empty() || artist.eq_ignore_ascii_case("unknown artist") {
            title.to_string()
        } else {
            format!("{artist} - {title}")
        };
        let encoded: String = query
            .bytes()
            .map(|b| match b {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                    (b as char).to_string()
                }
                b' ' => "+".to_string(),
                _ => format!("%{b:02X}"),
            })
            .collect();
        format!("{title} — {artist}\nhttps://www.youtube.com/results?search_query={encoded}")
    }

    pub(crate) fn share_track(&mut self, track_index: usize, cx: &mut Context<Self>) {
        let Some(track) = self.library.get(track_index) else {
            return;
        };
        let text = Self::build_share_text(&track.title, &track.artist);
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
        self.status_message = format!("Copied share link for “{}”", track.title);
    }

    pub(crate) fn share_current_track(&mut self, cx: &mut Context<Self>) {
        if let Some(idx) = self.current_track {
            self.share_track(idx, cx);
            return;
        }
        if let Some(stream) = &self.stream_now_playing {
            let text = Self::build_share_text(&stream.title, &stream.artist);
            cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
            self.status_message = format!("Copied share link for “{}”", stream.title);
        }
    }

    pub(crate) fn reveal_in_folder(&mut self, track_index: usize) {
        let Some(track) = self.library.get(track_index) else {
            return;
        };
        let target = track
            .path
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| track.path.clone());
        let title = track.title.clone();
        #[cfg(target_os = "linux")]
        let cmd = std::process::Command::new("xdg-open").arg(&target).spawn();
        #[cfg(target_os = "macos")]
        let cmd = std::process::Command::new("open").arg(&target).spawn();
        #[cfg(target_os = "windows")]
        let cmd = std::process::Command::new("explorer").arg(&target).spawn();
        match cmd {
            Ok(_) => self.status_message = format!("Opened folder for “{title}”"),
            Err(err) => self.status_message = format!("Could not open folder: {err}"),
        }
    }

    #[allow(dead_code)]
    pub(crate) fn start_rename_playlist(
        &mut self,
        playlist_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(pl) = self.playlists.iter().find(|p| p.id == playlist_id) {
            self.rename_playlist_input.set(pl.name.clone());
            self.renaming_playlist = Some(playlist_id.to_string());
            window.focus(&self.rename_playlist_focus, cx);
        }
    }

    pub(crate) fn commit_rename_playlist(&mut self) {
        let Some(id) = self.renaming_playlist.take() else {
            return;
        };
        let new_name = self.rename_playlist_input.value.trim().to_string();
        if new_name.is_empty() {
            self.status_message = "Playlist name cannot be empty".to_string();
            return;
        }
        if self
            .playlists
            .iter()
            .any(|p| p.id != id && p.name.trim().eq_ignore_ascii_case(&new_name))
        {
            self.status_message = format!("Playlist “{new_name}” already exists");
            return;
        }
        if let Some(pl) = self.playlists.iter_mut().find(|p| p.id == id) {
            pl.name = new_name.clone();
            library::save_playlists(&self.data_dir, &self.playlists);
            self.status_message = format!("Renamed playlist to “{new_name}”");
        }
    }

    pub(crate) fn move_playlist_track(&mut self, playlist_id: &str, pos: usize, delta: isize) {
        let Some(pl) = self.playlists.iter_mut().find(|p| p.id == playlist_id) else {
            return;
        };
        let target = pos as isize + delta;
        if pos >= pl.tracks.len() || target < 0 || (target as usize) >= pl.tracks.len() {
            return;
        }
        pl.tracks.swap(pos, target as usize);
        library::save_playlists(&self.data_dir, &self.playlists);
    }

    pub(crate) fn export_playlist_m3u8(&mut self, playlist_id: &str) {
        let Some(pl) = self.playlists.iter().find(|p| p.id == playlist_id) else {
            return;
        };
        let exports_dir = self.data_dir.join("exports");
        let _ = std::fs::create_dir_all(&exports_dir);
        let safe: String = pl
            .name
            .chars()
            .map(|c| {
                if c.is_alphanumeric() || c == '-' || c == '_' || c == ' ' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let safe = safe.trim();
        let file_stem = if safe.is_empty() || safe.chars().all(|c| c == '.') {
            "playlist"
        } else {
            safe
        };
        let file_path = exports_dir.join(format!("{file_stem}.m3u8"));
        let mut out = String::from("#EXTM3U\n");
        out.push_str(&format!("#PLAYLIST:{}\n", pl.name.trim()));
        for path in &pl.tracks {
            if let Some(t) = self
                .library
                .iter()
                .find(|t| &t.path == path)
                .or_else(|| {
                    library::resolve_library_index(&self.library, path)
                        .map(|index| &self.library[index])
                })
            {
                let secs = t.duration_ms / 1000;
                out.push_str(&format!("#EXTINF:{secs},{} - {}\n", t.artist, t.title));
            }
            out.push_str(&format!("{}\n", path.display()));
        }
        match std::fs::write(&file_path, out) {
            Ok(()) => {
                self.status_message = format!("Exported M3U8 to {}", file_path.display());
            }
            Err(err) => {
                self.status_message = format!("M3U8 export failed: {err}");
            }
        }
    }

    pub(crate) fn import_m3u8_playlists(&mut self) {
        let mut dirs = vec![self.data_dir.join("exports")];
        dirs.extend(self.music_dirs.iter().cloned());
        let mut files = Vec::new();
        for dir in dirs {
            collect_m3u8_files(&dir, &mut files, 0);
        }
        files.sort();
        files.dedup();
        let mut imported = 0usize;
        for path in files {
            let Ok(raw) = std::fs::read_to_string(&path) else {
                continue;
            };
            let parent = path.parent().unwrap_or_else(|| std::path::Path::new("."));
            let parsed = library::parse_m3u8(&raw, parent, &self.library);
            let name = parsed
                .name
                .or_else(|| {
                    path.file_stem()
                        .and_then(|s| s.to_str())
                        .map(str::to_string)
                })
                .unwrap_or_else(|| "Imported Playlist".to_string());
            if name.trim().is_empty()
                || self
                    .playlists
                    .iter()
                    .any(|p| p.name.eq_ignore_ascii_case(name.trim()))
            {
                continue;
            }
            let tracks = parsed.tracks;
            let remote_tracks = parsed.remote_tracks;
            if tracks.is_empty() && remote_tracks.is_empty() {
                continue;
            }
            let stamp = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            self.playlists.push(Playlist {
                id: format!("m3u-{stamp}-{imported}"),
                name: name.trim().to_string(),
                tracks,
                remote_tracks,
                artwork_path: None,
            });
            imported += 1;
        }
        if imported > 0 {
            library::save_playlists(&self.data_dir, &self.playlists);
            self.status_message = format!("Imported {imported} M3U8 playlist(s)");
        } else {
            self.status_message = format!(
                "No new .m3u8 files found in ~/Music or {}/exports",
                self.data_dir.display()
            );
        }
    }

    pub(crate) fn open_tag_editor(
        &mut self,
        track_index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(track) = self.library.get(track_index) else {
            return;
        };
        self.edit_title_input.set(track.title.clone());
        self.edit_artist_input.set(track.artist.clone());
        self.edit_album_input.set(track.album.clone());
        self.editing_track = Some(track_index);
        window.focus(&self.edit_title_focus, cx);
    }

    pub(crate) fn save_tag_editor(&mut self) {
        let Some(idx) = self.editing_track.take() else {
            return;
        };
        let Some(track) = self.library.get_mut(idx) else {
            return;
        };
        let title = self.edit_title_input.value.trim().to_string();
        let artist = self.edit_artist_input.value.trim().to_string();
        let album = self.edit_album_input.value.trim().to_string();
        if !title.is_empty() {
            track.title = title.clone();
        }
        if !artist.is_empty() {
            track.artist = artist.clone();
        }
        if !album.is_empty() {
            track.album = album.clone();
        }
        let path = track.path.clone();
        let final_title = track.title.clone();
        let final_artist = track.artist.clone();
        let final_album = track.album.clone();
        let art = track.artwork_path.clone();

        let mut overrides = metadata::load_overrides(&self.data_dir);
        let key = metadata::path_key(&path);
        let mut entry = overrides.remove(&key).unwrap_or_default();
        if entry.title.as_deref() != Some(final_title.as_str())
            || entry.artist.as_deref() != Some(final_artist.as_str())
            || entry.album.as_deref() != Some(final_album.as_str())
        {
            entry.artwork_url = None;
            track.artwork_url = None;
        }
        entry.title = Some(final_title.clone());
        entry.artist = Some(final_artist);
        entry.album = Some(final_album);
        if entry.artwork_path.is_none() {
            entry.artwork_path = art;
        }
        overrides.insert(key, entry);
        metadata::save_overrides(&self.data_dir, &overrides);
        self.cached_albums = library::album_groups(&self.library);
        self.status_message = format!("Saved tags for “{final_title}”");
    }

    pub(crate) fn move_queue_item_to(&mut self, from: usize, to: usize) {
        if from >= self.queue.len() || to >= self.queue.len() || from == to {
            return;
        }
        let item = self.queue.remove(from);
        self.queue.insert(to, item);
        if self.queue_pos == from {
            self.queue_pos = to;
        } else if from < self.queue_pos && to >= self.queue_pos {
            self.queue_pos -= 1;
        } else if from > self.queue_pos && to <= self.queue_pos {
            self.queue_pos += 1;
        }
    }

    pub(crate) fn move_playlist_track_to(&mut self, playlist_id: &str, from: usize, to: usize) {
        if let Some(pl) = self.playlists.iter_mut().find(|p| p.id == playlist_id) {
            if from >= pl.tracks.len() || to >= pl.tracks.len() || from == to {
                return;
            }
            let item = pl.tracks.remove(from);
            pl.tracks.insert(to, item);
            library::save_playlists(&self.data_dir, &self.playlists);
        }
    }

    pub(crate) fn import_m3u8_from_path(&mut self, path: &std::path::Path) {
        let Ok(raw) = std::fs::read_to_string(path) else {
            self.status_message = format!("Could not read {}", path.display());
            return;
        };
        let parent = path.parent().unwrap_or_else(|| std::path::Path::new("."));
        let parsed = library::parse_m3u8(&raw, parent, &self.library);
        let name = parsed
            .name
            .unwrap_or_else(|| {
                path.file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("Imported Playlist")
                    .to_string()
            })
            .trim()
            .to_string();
        if self
            .playlists
            .iter()
            .any(|p| p.name.eq_ignore_ascii_case(&name))
        {
            self.status_message = format!("Playlist “{name}” already exists");
            return;
        }
        let tracks = parsed.tracks;
        let remote_tracks = parsed.remote_tracks;
        if tracks.is_empty() && remote_tracks.is_empty() {
            self.status_message = format!("No valid local tracks found in {name}.m3u8");
            return;
        }
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let count = tracks.len() + remote_tracks.len();
        self.playlists.push(Playlist {
            id: format!("m3u-{stamp}"),
            name: name.clone(),
            tracks,
            remote_tracks,
            artwork_path: None,
        });
        library::save_playlists(&self.data_dir, &self.playlists);
        self.status_message = format!("Imported “{name}” ({count} tracks)");
    }

    pub(crate) fn pick_folder_dialog(&self, purpose: &str, title: &str) {
        self.plugin_host.enqueue(
            "dialog".to_string(),
            "dialog.pick_folder".to_string(),
            serde_json::json!({
                "purpose": purpose,
                "title": title,
            }),
        );
    }

    pub(crate) fn pick_file_dialog(&self, purpose: &str, title: &str, filter_label: &str, ext_glob: &str) {
        self.plugin_host.enqueue(
            "dialog".to_string(),
            "dialog.pick_file".to_string(),
            serde_json::json!({
                "purpose": purpose,
                "title": title,
                "filter_label": filter_label,
                "ext_glob": ext_glob,
            }),
        );
    }

    pub(crate) fn install_registry_plugin(&mut self, entry: RegistryPluginEntry) {
        if !self.network_allowed() {
            self.status_message = self.network_block_message();
            return;
        }
        let Some(url) = entry.download_url else {
            self.status_message = format!("{} has no downloadable archive", entry.name);
            return;
        };
        self.status_message = format!("Installing plugin “{}”…", entry.name);
        self.plugin_host.enqueue(
            "registry".to_string(),
            "registry.install_plugin".to_string(),
            serde_json::json!({
                "id": entry.id,
                "name": entry.name,
                "download_url": url,
                "sha256": entry.sha256.unwrap_or_default(),
                "data_dir": self.data_dir.to_string_lossy().to_string(),
            }),
        );
    }

    pub(crate) fn uninstall_registry_plugin(&mut self, id: String) {
        self.status_message = format!("Uninstalling plugin “{id}”…");
        self.plugin_host.enqueue(
            "registry".to_string(),
            "registry.uninstall_plugin".to_string(),
            serde_json::json!({
                "id": id,
                "data_dir": self.data_dir.to_string_lossy().to_string(),
            }),
        );
    }

    pub(crate) fn move_queue_item(&mut self, pos: usize, delta: isize) {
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

    pub(crate) fn add_track_to_playlist(&mut self, track_index: usize) {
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

    pub(crate) fn remove_track_from_playlist(&mut self, playlist_id: &str, track_path: &std::path::Path) {
        if let Some(pl) = self.playlists.iter_mut().find(|p| p.id == playlist_id) {
            pl.tracks.retain(|p| p != track_path);
            library::save_playlists(&self.data_dir, &self.playlists);
        }
    }

    pub(crate) fn stream_remote_track(&mut self, title: String, artist: String) {
        if !self.network_allowed() {
            self.status_message = self.network_block_message();
            return;
        }
        self.stream_remote_track_inner(title, artist, false, 1, None, false, None);
    }

    #[allow(clippy::too_many_arguments)]
    fn stream_remote_track_inner(
        &mut self,
        title: String,
        artist: String,
        is_recovery: bool,
        attempts: u8,
        forced_provider: Option<&str>,
        fallback_attempted: bool,
        fallback_error: Option<String>,
    ) {
        let key = stream_overrides::track_key(&artist, &title);
        let override_entry = if is_recovery || forced_provider.is_some() {
            None
        } else {
            self.stream_overrides.get(&key).cloned()
        };
        self.play_generation = self.play_generation.wrapping_add(1);
        let gen = self.play_generation;
        self.engine.stop();
        self.playing = false;
        self.lyrics.clear();
        let cache_dir = self.data_dir.join("stream-cache");
        let endpoint = self.configured_monochrome_endpoint();
        let session = self.configured_monochrome_session();
        if let Some(ov) = override_entry {
            let provider = stream_overrides::canonical_provider(&ov.provider);
            self.pending_stream = Some(PendingStream {
                gen,
                title: title.clone(),
                artist: artist.clone(),
                explicit_override: true,
                attempts,
                fallback_attempted,
                fallback_error: fallback_error.clone(),
            });
            self.status_message = format!("Streaming {title} — {artist} via {provider}…");
            self.plugin_host.enqueue(
                provider.clone(),
                "online.play".to_string(),
                serde_json::json!({
                    "gen": gen,
                    "provider": provider,
                    "id": ov.id,
                    "title": title,
                    "artist": if artist.is_empty() { ov.channel } else { artist },
                    "duration_ms": ov.duration_ms,
                    "binary": self.configured_ytdlp_binary(),
                    "cache_dir": cache_dir.to_string_lossy().to_string(),
                    "endpoint": endpoint,
                    "session": session,
                }),
            );
            return;
        }
        let mut provider = forced_provider
            .map(stream_overrides::canonical_provider)
            .filter(|provider| !provider.is_empty())
            .unwrap_or_else(|| {
                let active =
                    stream_overrides::canonical_provider(&self.active_streaming_provider);
                if active.is_empty() {
                    stream_overrides::DEFAULT_STREAMING_PROVIDER.to_string()
                } else {
                    active
                }
            });
        if provider.is_empty() {
            provider = stream_overrides::DEFAULT_STREAMING_PROVIDER.to_string();
        }
        self.pending_stream = Some(PendingStream {
            gen,
            title: title.clone(),
            artist: artist.clone(),
            explicit_override: false,
            attempts,
            fallback_attempted,
            fallback_error: fallback_error.clone(),
        });
        self.status_message = if let Some(reason) = fallback_error.as_deref() {
            format!("Trying {provider} for {title} — {artist} (Monochrome failed: {reason})")
        } else if is_recovery {
            format!("Retrying {title} — {artist} on {provider}…")
        } else {
            format!("Streaming {title} — {artist} via {provider}…")
        };
        self.plugin_host.enqueue(
            provider.clone(),
            "stream.play_query".to_string(),
            serde_json::json!({
                "gen": gen,
                "provider": provider,
                "title": title,
                "artist": artist,
                "binary": self.configured_ytdlp_binary(),
                "cache_dir": cache_dir.to_string_lossy().to_string(),
                "endpoint": endpoint,
                "session": session,
                "skip_override": is_recovery,
            }),
        );
    }

    pub(crate) fn handle_stream_failure(
        &mut self,
        gen: u64,
        failed_provider: &str,
        title: &str,
        artist: &str,
        error: String,
    ) {
        if gen != 0 && gen != self.play_generation {
            return;
        }
        let active = stream_overrides::canonical_provider(&self.active_streaming_provider);
        let (attempts, explicit_override, fallback_attempted, fallback_error) = self
            .pending_stream
            .as_ref()
            .filter(|pending| gen == 0 || pending.gen == gen)
            .map(|pending| {
                (
                    pending.attempts,
                    pending.explicit_override,
                    pending.fallback_attempted,
                    pending.fallback_error.clone(),
                )
            })
            .unwrap_or((1, false, false, None));
        let pending_title = self
            .pending_stream
            .as_ref()
            .map(|pending| pending.title.clone())
            .unwrap_or_else(|| title.to_string());
        let pending_artist = self
            .pending_stream
            .as_ref()
            .map(|pending| pending.artist.clone())
            .unwrap_or_else(|| artist.to_string());
        let recovery_plan = if fallback_attempted {
            None
        } else {
            stream_overrides::plan_stream_recovery(
                &active,
                failed_provider,
                attempts,
                explicit_override,
            )
        };
        if let Some(plan) = recovery_plan {
            self.pending_stream = None;
            self.status_message = format!(
                "{failed_provider} failed: {error} — retrying with {}…",
                plan.provider
            );
            self.stream_remote_track_inner(
                pending_title,
                pending_artist,
                true,
                plan.attempt,
                None,
                false,
                None,
            );
            return;
        }
        if stream_overrides::monochrome_fallback_allowed(
            &active,
            failed_provider,
            fallback_attempted,
            self.configured_monochrome_fallback(),
            self.network_allowed(),
        ) {
            self.pending_stream = None;
            self.status_message =
                format!("Monochrome unavailable ({error}) — trying YouTube…");
            self.effect_log.push(format!(
                "monochrome fallback: {error} -> trying YouTube"
            ));
            self.stream_remote_track_inner(
                pending_title,
                pending_artist,
                true,
                1,
                Some(stream_overrides::YOUTUBE_PROVIDER),
                true,
                Some(error),
            );
            return;
        }
        self.pending_stream = None;
        self.playing = false;
        self.stream_now_playing = None;
        let provider = stream_overrides::canonical_provider(failed_provider);
        self.status_message = match fallback_error.as_deref() {
            Some(original) => {
                format!("{provider}: {error} (Monochrome fallback failed too: {original})")
            }
            None => format!("{provider}: {error}"),
        };
        self.effect_log
            .push(format!("stream error ({provider}): {error}"));
        self.sync_discord_presence();
    }

    pub(crate) fn play_remote_queue(&mut self, tracks: Vec<library::RemoteTrackRef>, start: usize) {
        if tracks.is_empty() {
            return;
        }
        self.remote_queue = tracks;
        let pos = start.min(self.remote_queue.len() - 1);
        self.play_remote_queue_pos(pos);
    }

    pub(crate) fn play_remote_queue_pos(&mut self, pos: usize) {
        let Some(track) = self.remote_queue.get(pos).cloned() else {
            self.playing = false;
            return;
        };
        self.remote_queue_pos = pos;
        self.stream_remote_track(track.title, track.artist);
        self.prefetch_next_remote();
    }

    pub(crate) fn advance_remote_queue(&mut self, wrap: bool) {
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

    pub(crate) fn prefetch_next_remote(&self) {
        self.prefetch_remote_at(self.remote_queue_pos + 1);
    }

    pub(crate) fn prefetch_remote_at(&self, next: usize) {
        if !self.network_allowed() {
            return;
        }
        let Some(track) = self.remote_queue.get(next) else {
            return;
        };
        let key = stream_overrides::track_key(&track.artist, &track.title);
        let provider = self
            .stream_overrides
            .get(&key)
            .map(|ov| stream_overrides::canonical_provider(&ov.provider))
            .unwrap_or_else(|| {
                stream_overrides::canonical_provider(&self.active_streaming_provider)
            });
        if provider != stream_overrides::YOUTUBE_PROVIDER {
            return;
        }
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

    pub(crate) fn create_named_playlist(&mut self) {
        let name = self.playlist_name_input.as_str().trim().to_string();
        if name.is_empty() {
            self.status_message = "Enter a playlist name first".to_string();
            return;
        }
        if self
            .playlists
            .iter()
            .any(|p| p.name.trim().eq_ignore_ascii_case(&name))
        {
            self.status_message = format!("Playlist “{name}” already exists");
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

    pub(crate) fn export_encrypted_backup(&mut self) {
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

    pub(crate) fn toggle_jam(&mut self) {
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

    pub(crate) fn toggle_mpd(&mut self) {
        if let Some(handle) = self.mpd.take() {
            handle.stop();
            self.status_message = "MPD server stopped".to_string();
        } else {
            match mpd::MpdServerHandle::start() {
                Ok(handle) => {
                    let port = handle.port;
                    self.mpd = Some(handle);
                    self.sync_mpd();
                    self.status_message = format!("MPD server listening on 127.0.0.1:{port}");
                }
                Err(err) => {
                    self.status_message = format!("MPD server failed: {err}");
                }
            }
        }
    }

    pub(crate) fn install_managed_ytdlp(&mut self) {
        if !self.network_allowed() {
            self.status_message = self.network_block_message();
            return;
        }
        self.plugin_host.enqueue(
            "youtube".to_string(),
            "ytdlp.install".to_string(),
            serde_json::json!({
                "data_dir": self.data_dir.to_string_lossy().to_string(),
            }),
        );
    }

    pub(crate) fn poll_mpd(&mut self) -> bool {
        let Some(cmds) = self.mpd.as_ref().map(|m| m.drain_commands()) else {
            return false;
        };
        if cmds.is_empty() {
            return false;
        }
        for cmd in cmds {
            match cmd {
                mpd::MpdCommand::Play(Some(pos)) => {
                    if pos < self.queue.len() {
                        self.play_queue_pos(pos);
                    }
                }
                mpd::MpdCommand::Play(None) => {
                    if !self.playing {
                        self.toggle_playback();
                    }
                }
                mpd::MpdCommand::Pause(Some(true)) => {
                    if self.playing {
                        self.toggle_playback();
                    }
                }
                mpd::MpdCommand::Pause(Some(false)) => {
                    if !self.playing {
                        self.toggle_playback();
                    }
                }
                mpd::MpdCommand::Pause(None) => self.toggle_playback(),
                mpd::MpdCommand::Stop => {
                    self.engine.stop();
                    self.playing = false;
                }
                mpd::MpdCommand::Next => self.next_track(),
                mpd::MpdCommand::Previous => self.previous_track(),
                mpd::MpdCommand::SeekMs(ms) => self.seek_to(ms),
                mpd::MpdCommand::Volume(v) => {
                    self.muted_volume = None;
                    self.set_volume(v);
                }
                mpd::MpdCommand::SetRandom(on) => {
                    self.shuffle_enabled = on;
                }
                mpd::MpdCommand::SetRepeat(on) => {
                    self.loop_mode = if on { LoopMode::All } else { LoopMode::Off };
                }
                mpd::MpdCommand::SetSingle(on) => {
                    self.loop_mode = if on { LoopMode::One } else { LoopMode::Off };
                }
                mpd::MpdCommand::ClearQueue => {
                    self.queue.clear();
                    self.queue_pos = 0;
                    self.engine.stop();
                    self.playing = false;
                }
            }
        }
        true
    }

    pub(crate) fn sync_mpd(&self) {
        let Some(handle) = self.mpd.as_ref() else {
            return;
        };
        let current = self.current_track.and_then(|i| self.library.get(i));
        let stream = self.stream_now_playing.as_ref();
        let (cur_info, duration_secs) = if let Some(t) = current {
            let dur = t.duration_ms as f64 / 1000.0;
            (
                Some(mpd::MpdTrackInfo {
                    file: t.path.to_string_lossy().to_string(),
                    title: t.title.clone(),
                    artist: t.artist.clone(),
                    album: t.album.clone(),
                    duration_secs: dur,
                    pos: self.queue_pos,
                }),
                dur,
            )
        } else if let Some(s) = stream {
            let dur = s.duration_ms as f64 / 1000.0;
            (
                Some(mpd::MpdTrackInfo {
                    file: s
                        .path
                        .as_ref()
                        .map(|p| p.to_string_lossy().to_string())
                        .unwrap_or_else(|| s.title.clone()),
                    title: s.title.clone(),
                    artist: s.artist.clone(),
                    album: s.album.clone(),
                    duration_secs: dur,
                    pos: 0,
                }),
                dur,
            )
        } else {
            (None, 0.0)
        };
        let queue = self
            .queue
            .iter()
            .enumerate()
            .filter_map(|(pos, &idx)| {
                let t = self.library.get(idx)?;
                Some(mpd::MpdTrackInfo {
                    file: t.path.to_string_lossy().to_string(),
                    title: t.title.clone(),
                    artist: t.artist.clone(),
                    album: t.album.clone(),
                    duration_secs: t.duration_ms as f64 / 1000.0,
                    pos,
                })
            })
            .collect();
        let mut snapshot = mpd::MpdStateSnapshot {
            playing: self.playing,
            stopped: cur_info.is_none(),
            volume_pct: (self.volume.clamp(0.0, 1.0) * 100.0).round() as u8,
            random: self.shuffle_enabled,
            repeat: self.loop_mode != LoopMode::Off,
            single: self.loop_mode == LoopMode::One,
            position_secs: self.engine.position().as_secs_f64(),
            duration_secs,
            current: cur_info,
            queue,
        };
        if self.media_shield {
            snapshot.apply_privacy_shield();
        }
        handle.update_snapshot(snapshot);
    }

    pub(crate) fn poll_jam(&mut self) -> bool {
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

    pub(crate) fn sync_jam(&self) {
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
        let mut snapshot = jam::JamStateSnapshot {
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
        };
        if self.media_shield {
            snapshot.apply_privacy_shield();
        }
        self.jam.update(snapshot);
    }

    pub(crate) fn toggle_strict_offline(&mut self) {
        self.strict_offline = !self.strict_offline;
        sonarium_core::offline::set_strict_offline(self.strict_offline);
        let _ = std::fs::create_dir_all(&self.data_dir);
        let _ = std::fs::write(
            self.data_dir.join("offline.txt"),
            if self.strict_offline { "1" } else { "0" },
        );
        if self.strict_offline {
            self.invalidate_online_search();
        }
        self.status_message = if self.strict_offline {
            "Strict offline mode enabled — all network requests blocked".to_string()
        } else if !self.online {
            "Strict offline mode disabled — still offline".to_string()
        } else {
            "Strict offline mode disabled".to_string()
        };
    }

    pub(crate) fn toggle_media_shield(&mut self) {
        self.media_shield = !self.media_shield;
        library::save_media_shield(&self.data_dir, self.media_shield);
        if self.media_shield {
            self.discord.clear();
        } else if self.discord.enabled {
            self.sync_discord_presence();
        }
        self.sync_mpris();
        self.sync_jam();
        self.sync_mpd();
        self.status_message = if self.media_shield {
            "Media Privacy Shield enabled — hidden from system media, remote APIs and Discord".to_string()
        } else {
            "Media Privacy Shield disabled — track details shared".to_string()
        };
    }

    pub(crate) fn toggle_bit_perfect(&mut self) {
        self.dsp_config.bit_perfect = !self.dsp_config.bit_perfect;
        self.engine.dsp().set_bit_perfect(self.dsp_config.bit_perfect);
        self.engine.set_volume(self.volume);
        dsp::save_dsp_config(&self.data_dir, &self.dsp_config);
        self.status_message = if self.dsp_config.bit_perfect {
            "Bit-perfect mode enabled — DSP, limiter and ReplayGain bypassed".to_string()
        } else {
            "Bit-perfect mode disabled".to_string()
        };
    }

    pub(crate) fn toggle_dsp_enabled(&mut self) {
        self.dsp_config.enabled = !self.dsp_config.enabled;
        self.engine.dsp().set_enabled(self.dsp_config.enabled);
        dsp::save_dsp_config(&self.data_dir, &self.dsp_config);
        self.status_message = if self.dsp_config.enabled {
            "Equalizer & DSP enabled".to_string()
        } else {
            "Equalizer bypassed".to_string()
        };
    }

    pub(crate) fn set_dsp_preamp_db(&mut self, db: f32) {
        let clamped = dsp::clamp_db(db);
        let snapped = dsp::clamp_db((clamped * 2.0).round() / 2.0);
        self.dsp_config.enabled = true;
        self.dsp_config.preamp_db = snapped;
        self.engine.dsp().set_enabled(true);
        self.engine.dsp().set_preamp_db(snapped);
        dsp::save_dsp_config(&self.data_dir, &self.dsp_config);
    }

    pub(crate) fn set_dsp_band_db(&mut self, band: usize, db: f32) {
        if band < 5 {
            let clamped = dsp::clamp_db(db);
            let snapped = dsp::clamp_db((clamped * 2.0).round() / 2.0);
            self.dsp_config.enabled = true;
            self.dsp_config.bands_db[band] = snapped;
            self.engine.dsp().set_enabled(true);
            self.engine.dsp().set_band_db(band, snapped);
            dsp::save_dsp_config(&self.data_dir, &self.dsp_config);
        }
    }

    pub(crate) fn apply_dsp_preset(&mut self, name: &str, preamp: f32, bands: [f32; 5], enabled: bool) {
        let preamp = dsp::clamp_db(preamp);
        let bands = bands.map(dsp::clamp_db);
        self.dsp_config.enabled = enabled;
        self.dsp_config.preamp_db = preamp;
        self.dsp_config.bands_db = bands;
        self.engine.dsp().apply_preset(preamp, bands, enabled);
        dsp::save_dsp_config(&self.data_dir, &self.dsp_config);
        self.status_message = format!("EQ preset: {name}");
    }

    pub(crate) fn enrich_track_metadata(&self, track: &Track) {
        if !self.network_allowed() {
            return;
        }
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

    pub(crate) fn enrich_missing_metadata(&mut self) {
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

    pub(crate) fn save_current_stream_to_library(&mut self) {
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
                self.status_message = format!("Downloaded to {}", dest_path.display());
            }
            Err(err) => {
                self.status_message = format!("Download failed: {err}");
            }
        }
    }

    pub(crate) fn download_online_track(&mut self, idx: usize) {
        let Some(track) = self.online_results.get(idx).cloned() else {
            return;
        };
        if !self.network_allowed() {
            self.status_message = self.network_block_message();
            return;
        }
        let dest_dir = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir)
            .join("Downloads/Sonarium");
        let provider = stream_overrides::canonical_provider(&track.provider);
        self.plugin_host.enqueue(
            provider.clone(),
            "online.download".to_string(),
            serde_json::json!({
                "provider": provider,
                "id": track.id,
                "title": track.title,
                "artist": track.artist,
                "dest_dir": dest_dir.to_string_lossy().to_string(),
                "endpoint": self.configured_monochrome_endpoint(),
                "session": self.configured_monochrome_session(),
            }),
        );
        self.status_message = format!("Downloading “{}”…", track.title);
    }

    pub(crate) fn download_remote_track(&mut self, rtrack: &library::RemoteTrackRef) {
        if !self.network_allowed() {
            self.status_message = self.network_block_message();
            return;
        }
        let dest_dir = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir)
            .join("Downloads/Sonarium");
        let query = format!("{} - {}", rtrack.artist, rtrack.title);
        let provider = stream_overrides::canonical_provider(&self.active_streaming_provider);
        self.plugin_host.enqueue(
            provider.clone(),
            "online.download".to_string(),
            serde_json::json!({
                "provider": provider,
                "query": query,
                "title": rtrack.title,
                "artist": rtrack.artist,
                "dest_dir": dest_dir.to_string_lossy().to_string(),
                "endpoint": self.configured_monochrome_endpoint(),
                "session": self.configured_monochrome_session(),
            }),
        );
        self.status_message = format!("Downloading “{}”…", rtrack.title);
    }

    pub(crate) fn download_playlist_all(&mut self, playlist_id: &str) {
        if !self.network_allowed() {
            self.status_message = self.network_block_message();
            return;
        }
        let Some(pl) = self.playlists.iter().find(|p| p.id == playlist_id) else {
            return;
        };
        if pl.remote_tracks.is_empty() {
            self.status_message = "All tracks in this playlist are already local".to_string();
            return;
        }
        let safe_pl: String = pl
            .name
            .chars()
            .map(|c| match c {
                '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
                _ => c,
            })
            .collect::<String>()
            .trim()
            .to_string();
        let dest_dir = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir)
            .join("Downloads/Sonarium")
            .join(if safe_pl.is_empty() { "Playlist" } else { &safe_pl });
        let tracks_json: Vec<serde_json::Value> = pl
            .remote_tracks
            .iter()
            .map(|r| {
                serde_json::json!({
                    "title": r.title,
                    "artist": r.artist,
                })
            })
            .collect();
        let count = tracks_json.len();
        let pl_name = pl.name.clone();
        self.plugin_host.enqueue(
            "youtube".to_string(),
            "playlist.download_all".to_string(),
            serde_json::json!({
                "playlist_id": playlist_id,
                "playlist_name": pl_name,
                "dest_dir": dest_dir.to_string_lossy().to_string(),
                "tracks": tracks_json,
            }),
        );
        self.status_message = format!("Queued {count} tracks from “{pl_name}” for download…");
    }

    pub(crate) fn play_queue_pos(&mut self, pos: usize) -> bool {
        let Some(&track_index) = self.queue.get(pos) else {
            self.playing = false;
            return false;
        };
        self.queue_pos = pos;
        self.load_track(track_index)
    }

    pub(crate) fn load_track(&mut self, track_index: usize) -> bool {
        self.play_generation = self.play_generation.wrapping_add(1);
        self.stream_now_playing = None;
        let Some(track) = self.library.get(track_index).cloned() else {
            self.playing = false;
            return false;
        };
        self.current_track = Some(track_index);
        self.sync_lyrics_track();
        let replay_gain = library::replay_gain_linear(&track);
        match self.engine.play_with_replay_gain(&track.path, replay_gain) {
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
                if self.network_allowed()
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

    pub(crate) fn play_album(&mut self, album: &str, artist: &str) {
        let indices = library::album_track_indices(&self.library, album, artist);
        self.play_list(indices, 0);
    }

    pub(crate) fn shuffle_album(&mut self, album: &str, artist: &str) {
        let mut indices = library::album_track_indices(&self.library, album, artist);
        shuffle(&mut indices);
        self.play_list(indices, 0);
    }

    pub(crate) fn advance_internal(&mut self, wrap: bool) -> bool {
        if self.queue.is_empty() {
            if !self.remote_queue.is_empty() {
                self.play_remote_queue_pos(0);
                return true;
            }
            self.playing = false;
            return false;
        }
        let next = self.queue_pos + 1;
        if next < self.queue.len() {
            self.play_queue_pos(next)
        } else if !self.remote_queue.is_empty() {
            self.play_remote_queue_pos(0);
            true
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

    pub(crate) fn next_track(&mut self) {
        if self.stream_now_playing.is_some() && !self.remote_queue.is_empty() {
            self.advance_remote_queue(true);
            return;
        }
        if !self.queue.is_empty() {
            if self.queue_pos + 1 < self.queue.len() {
                self.play_queue_pos(self.queue_pos + 1);
            } else if !self.remote_queue.is_empty() {
                self.play_remote_queue_pos(0);
            } else {
                self.play_queue_pos(0);
            }
        } else if !self.remote_queue.is_empty() {
            self.play_remote_queue_pos(0);
        }
    }

    pub(crate) fn previous_track(&mut self) {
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

    pub(crate) fn toggle_playback(&mut self) {
        if self.playing {
            self.engine.pause();
            self.playing = false;
            self.sync_discord_presence();
            return;
        }
        if self.stream_now_playing.is_some() && self.engine.has_player() {
            self.engine.resume();
            self.playing = true;
            self.sync_discord_presence();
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
        } else if !self.remote_queue.is_empty() {
            let pos = self.remote_queue_pos.min(self.remote_queue.len() - 1);
            self.play_remote_queue_pos(pos);
        } else {
            self.status_message = "Nothing in queue — pick a track or playlist to play".to_string();
        }
    }

    pub(crate) fn toggle_favorite(&mut self, track_index: usize) {
        let Some(track) = self.library.get(track_index) else {
            return;
        };
        let path = track.path.clone();
        let equivalent: Vec<PathBuf> = self
            .favorites
            .iter()
            .filter(|stored| {
                *stored == &path
                    || library::resolve_library_index(
                        std::slice::from_ref(track),
                        stored,
                    )
                    .is_some()
            })
            .cloned()
            .collect();
        if !equivalent.is_empty() {
            for stored in equivalent {
                self.favorites.remove(&stored);
            }
            self.status_message = format!("Removed {} from favorites", track.title);
        } else {
            self.favorites.insert(path);
            self.status_message = format!("Added {} to favorites", track.title);
        }
        library::save_favorites(&self.data_dir, &self.favorites);
    }

    pub(crate) fn favorites_indices(&self) -> Vec<usize> {
        let exact: Vec<usize> = self
            .library
            .iter()
            .enumerate()
            .filter(|(_, track)| self.favorites.contains(&track.path))
            .map(|(index, _)| index)
            .collect();
        let has_unmatched = self.favorites.iter().any(|stored| {
            !self.library.iter().any(|track| &track.path == stored)
        });
        if !has_unmatched {
            return exact;
        }
        let mut canonical_favorites: HashSet<PathBuf> = HashSet::new();
        for stored in &self.favorites {
            if let Ok(path) = std::fs::canonicalize(stored) {
                canonical_favorites.insert(path);
            }
        }
        if canonical_favorites.is_empty() {
            return exact;
        }
        let mut indices = exact;
        for (index, track) in self.library.iter().enumerate() {
            if self.favorites.contains(&track.path) {
                continue;
            }
            if std::fs::canonicalize(&track.path)
                .ok()
                .is_some_and(|path| canonical_favorites.contains(&path))
            {
                indices.push(index);
            }
        }
        indices.sort_unstable();
        indices
    }

    pub(crate) fn play_favorites(&mut self) {
        let indices = self.favorites_indices();
        if indices.is_empty() {
            self.status_message = "No favorites yet — tap the heart on a track".to_string();
            return;
        }
        self.play_list(indices, 0);
    }

    pub(crate) fn save_queue_as_playlist(&mut self) {
        let tracks: Vec<PathBuf> = self
            .queue
            .iter()
            .filter_map(|&index| self.library.get(index).map(|track| track.path.clone()))
            .collect();
        let remote_tracks: Vec<library::RemoteTrackRef> = self.remote_queue.clone();
        if tracks.is_empty() && remote_tracks.is_empty() {
            self.status_message = "Queue is empty — play something first".to_string();
            return;
        }
        let mut number = self.playlists.len() + 1;
        let name = loop {
            let candidate = format!("Playlist {number}");
            if !self
                .playlists
                .iter()
                .any(|p| p.name.trim().eq_ignore_ascii_case(&candidate))
            {
                break candidate;
            }
            number += 1;
        };
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        let total = tracks.len() + remote_tracks.len();
        let playlist = Playlist {
            id: format!("playlist-{stamp}"),
            name: name.clone(),
            tracks,
            remote_tracks,
            artwork_path: None,
        };
        self.playlists.push(playlist);
        library::save_playlists(&self.data_dir, &self.playlists);
        self.status_message = format!("Saved {total} tracks as {name}");
    }

    pub(crate) fn play_playlist(&mut self, playlist_id: &str) {
        let Some(playlist) = self.playlists.iter().find(|item| item.id == playlist_id) else {
            return;
        };
        let paths = playlist.tracks.clone();
        let mut remote = playlist.remote_tracks.clone();
        let indices: Vec<usize> = paths
            .iter()
            .filter_map(|path| library::resolve_library_index(&self.library, path))
            .collect();
        if indices.is_empty() && remote.is_empty() {
            self.status_message = "Playlist is empty".to_string();
            return;
        }
        if self.shuffle_enabled && remote.len() > 1 {
            self.unshuffled_remote_queue = remote.clone();
            let mut order: Vec<usize> = (0..remote.len()).collect();
            shuffle(&mut order);
            remote = order.into_iter().map(|i| remote[i].clone()).collect();
        } else {
            self.unshuffled_remote_queue.clear();
        }
        if indices.is_empty() {
            self.play_remote_queue(remote, 0);
            return;
        }
        self.play_list(indices, 0);
        self.remote_queue = remote;
        self.remote_queue_pos = 0;
        self.prefetch_remote_at(0);
    }

    pub(crate) fn delete_playlist(&mut self, playlist_id: &str) {
        let before = self.playlists.len();
        self.playlists.retain(|playlist| playlist.id != playlist_id);
        if self.playlists.len() != before {
            if self.selected_playlist.as_deref() == Some(playlist_id) {
                self.selected_playlist = None;
            }
            if self.confirm_delete_playlist.as_deref() == Some(playlist_id) {
                self.confirm_delete_playlist = None;
            }
            library::save_playlists(&self.data_dir, &self.playlists);
            self.status_message = "Playlist deleted".to_string();
        }
    }

    pub(crate) fn play_all(&mut self) {
        let all: Vec<usize> = (0..self.library.len()).collect();
        self.play_list(all, 0);
    }

    pub(crate) fn shuffle_all(&mut self) {
        let mut indices: Vec<usize> = (0..self.library.len()).collect();
        shuffle(&mut indices);
        self.play_list(indices, 0);
    }

    pub(crate) fn toggle_theme(&mut self) {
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

    pub(crate) fn open_stream_picker(&mut self, title: String, artist: String) {
        if !self.network_allowed() {
            self.stream_candidates_loading = false;
            self.status_message = self.network_block_message();
            return;
        }
        self.stream_picker_target = Some((artist.clone(), title.clone()));
        self.stream_candidates.clear();
        self.stream_candidates_loading = true;
        self.status_message = format!("Searching alternate streams for {title}…");
        self.plugin_host.enqueue(
            "youtube".to_string(),
            "stream.candidates".to_string(),
            serde_json::json!({
                "title": title,
                "artist": artist,
                "binary": self.configured_ytdlp_binary(),
                "endpoint": self.configured_monochrome_endpoint(),
            }),
        );
    }

    pub(crate) fn select_stream_override(&mut self, candidate: OnlineTrack) {
        let Some((artist, title)) = self.stream_picker_target.take() else {
            return;
        };
        let key = stream_overrides::track_key(&artist, &title);
        let ov = stream_overrides::StreamOverride {
            provider: stream_overrides::canonical_provider(&candidate.provider),
            id: candidate.id.clone(),
            title: candidate.title.clone(),
            channel: candidate.artist.clone(),
            duration_ms: candidate.duration_ms,
        };
        self.stream_overrides.insert(key, ov);
        stream_overrides::save_overrides(&self.data_dir, &self.stream_overrides);
        self.play_online_track_direct(OnlineTrack {
            provider: candidate.provider,
            id: candidate.id,
            title,
            artist,
            duration_ms: candidate.duration_ms,
        });
    }

    pub(crate) fn clear_stream_override(&mut self) {
        let Some((artist, title)) = self.stream_picker_target.take() else {
            return;
        };
        let key = stream_overrides::track_key(&artist, &title);
        self.stream_overrides.remove(&key);
        stream_overrides::save_overrides(&self.data_dir, &self.stream_overrides);
        self.status_message = format!("Reset stream override for {title}");
        self.stream_remote_track(title, artist);
    }

    pub(crate) fn start_explicit_stream(&mut self, track: OnlineTrack) {
        let provider = stream_overrides::canonical_provider(&track.provider);
        if provider.eq_ignore_ascii_case("query") {
            self.stream_remote_track(track.title, track.artist);
            return;
        }
        self.play_generation = self.play_generation.wrapping_add(1);
        let gen = self.play_generation;
        self.engine.stop();
        self.playing = false;
        self.lyrics.clear();
        let cache_dir = self.data_dir.join("stream-cache");
        self.pending_stream = Some(PendingStream {
            gen,
            title: track.title.clone(),
            artist: track.artist.clone(),
            explicit_override: true,
            attempts: 1,
            fallback_attempted: false,
            fallback_error: None,
        });
        self.status_message = format!("Loading {provider} stream: {}…", track.title);
        self.plugin_host.enqueue(
            provider.clone(),
            "online.play".to_string(),
            serde_json::json!({
                "gen": gen,
                "provider": provider,
                "id": track.id,
                "title": track.title,
                "artist": track.artist,
                "duration_ms": track.duration_ms,
                "binary": self.configured_ytdlp_binary(),
                "cache_dir": cache_dir.to_string_lossy().to_string(),
                "endpoint": self.configured_monochrome_endpoint(),
                "session": self.configured_monochrome_session(),
            }),
        );
    }

    pub(crate) fn play_online_track_direct(&mut self, track: OnlineTrack) {
        self.start_explicit_stream(track);
    }

    pub(crate) fn is_remote_favorite(&self, title: &str, artist: &str) -> bool {
        self.remote_favorites.iter().any(|r| {
            r.title.trim().eq_ignore_ascii_case(title.trim())
                && r.artist.trim().eq_ignore_ascii_case(artist.trim())
        })
    }

    pub(crate) fn toggle_remote_favorite(&mut self, track: library::RemoteTrackRef) {
        if let Some(pos) = self.remote_favorites.iter().position(|r| {
            r.title.trim().eq_ignore_ascii_case(track.title.trim())
                && r.artist.trim().eq_ignore_ascii_case(track.artist.trim())
        }) {
            let removed = self.remote_favorites.remove(pos);
            self.status_message = format!("Removed “{}” from favorites", removed.title);
        } else {
            self.status_message = format!("Added “{}” to favorites", track.title);
            self.remote_favorites.push(track);
        }
        library::save_remote_favorites(&self.data_dir, &self.remote_favorites);
    }

    pub(crate) fn add_remote_to_specific_playlist(
        &mut self,
        track: library::RemoteTrackRef,
        playlist_id: &str,
    ) {
        let title = track.title.clone();
        if let Some(pl) = self.playlists.iter_mut().find(|p| p.id == playlist_id) {
            let pl_name = pl.name.clone();
            let exists = pl.remote_tracks.iter().any(|r| {
                r.title.trim().eq_ignore_ascii_case(track.title.trim())
                    && r.artist.trim().eq_ignore_ascii_case(track.artist.trim())
            });
            if !exists {
                pl.remote_tracks.push(track);
                library::save_playlists(&self.data_dir, &self.playlists);
                self.status_message = format!("Added stream “{title}” to {pl_name}");
            } else {
                self.status_message = format!("Already in {pl_name}");
            }
        }
        self.playlist_picker_track = None;
    }

    pub(crate) fn add_remote_to_new_playlist(&mut self, track: library::RemoteTrackRef) {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let title = track.title.clone();
        let name = library::unique_playlist_name(&self.playlists, "My Playlist");
        self.playlists.push(Playlist {
            id: format!("playlist-{stamp}"),
            name: name.clone(),
            tracks: Vec::new(),
            remote_tracks: vec![track],
            artwork_path: None,
        });
        library::save_playlists(&self.data_dir, &self.playlists);
        self.playlist_picker_track = None;
        self.status_message = format!("Added stream “{title}” to {name}");
    }

    pub(crate) fn enqueue_remote_track(&mut self, track: library::RemoteTrackRef, play_next: bool) {
        let title = track.title.clone();
        if play_next && !self.remote_queue.is_empty() {
            let insert_at = (self.remote_queue_pos + 1).min(self.remote_queue.len());
            self.remote_queue.insert(insert_at, track.clone());
            if self.shuffle_enabled {
                self.unshuffled_remote_queue.push(track);
            }
            self.status_message = format!("Queued next: “{title}”");
        } else {
            self.remote_queue.push(track.clone());
            if self.shuffle_enabled {
                self.unshuffled_remote_queue.push(track);
            }
            self.status_message = format!("Added stream “{title}” to queue");
        }
    }

    pub(crate) fn save_playback_prefs_now(&self) {
        library::save_playback_prefs(&self.data_dir, &self.playback_prefs);
    }

    pub(crate) fn set_playback_speed(&mut self, speed: f32) {
        let clamped = if speed.is_finite() {
            speed.clamp(0.5, 2.0)
        } else {
            1.0
        };
        self.playback_prefs.speed = clamped;
        self.engine.set_speed(clamped);
        self.save_playback_prefs_now();
        self.status_message = format!("Playback speed: {:.2}x", clamped);
    }

    pub(crate) fn set_crossfade_secs(&mut self, secs: u8) {
        let clamped = secs.clamp(0, 10);
        self.playback_prefs.crossfade_secs = clamped;
        self.engine.set_crossfade_secs(clamped);
        self.save_playback_prefs_now();
        if clamped == 0 {
            self.status_message = "Crossfade: Off".to_string();
        } else {
            self.status_message = format!("Crossfade: {clamped}s");
        }
    }

    pub(crate) fn toggle_lyric_ticker(&mut self) {
        self.playback_prefs.show_lyric_ticker = !self.playback_prefs.show_lyric_ticker;
        self.save_playback_prefs_now();
        self.status_message = if self.playback_prefs.show_lyric_ticker {
            "Live lyric ticker enabled".to_string()
        } else {
            "Live lyric ticker hidden".to_string()
        };
    }

    pub(crate) fn browse_online_artist(&mut self, artist: String) {
        if !self.network_allowed() {
            self.online_artist_loading = false;
            self.status_message = self.network_block_message();
            return;
        }
        self.online_artist_loading = true;
        self.status_message = format!("Loading online discography for {artist}…");
        self.plugin_host.enqueue(
            "musicbrainz".to_string(),
            "online.artist.browse".to_string(),
            serde_json::json!({
                "artist": artist,
                "binary": self.configured_ytdlp_binary(),
            }),
        );
    }

    pub(crate) fn browse_online_album(&mut self, id: String, album: String, artist: String) {
        if !self.network_allowed() {
            self.online_album_loading = false;
            self.status_message = self.network_block_message();
            return;
        }
        self.selected_online_album = Some((id.clone(), album.clone(), artist.clone()));
        self.online_album_tracks.clear();
        self.online_album_loading = true;
        self.status_message = format!("Loading tracklist for {album}…");
        self.plugin_host.enqueue(
            "musicbrainz".to_string(),
            "online.album.browse".to_string(),
            serde_json::json!({
                "id": id,
                "album": album,
                "artist": artist,
            }),
        );
    }

    pub(crate) fn import_playlist_url(&mut self) {
        let url = self.playlist_url_input.value.trim().to_string();
        if url.is_empty() {
            self.status_message = "Paste a YouTube or Spotify playlist URL first".to_string();
            return;
        }
        if !self.network_allowed() {
            self.status_message = self.network_block_message();
            return;
        }
        self.playlist_url_input.clear();
        self.status_message = "Importing playlist from URL…".to_string();
        self.plugin_host.enqueue(
            "playlist".to_string(),
            "playlist.import_url".to_string(),
            serde_json::json!({
                "url": url,
                "binary": self.configured_ytdlp_binary(),
            }),
        );
    }

    pub(crate) fn add_source_dir(&mut self) {
        let raw = self.source_dir_input.value.trim().to_string();
        if raw.is_empty() {
            return;
        }
        let expanded = if let Some(rest) = raw.strip_prefix("~/") {
            std::env::var_os("HOME")
                .map(|h| PathBuf::from(h).join(rest))
                .unwrap_or_else(|| PathBuf::from(&raw))
        } else {
            PathBuf::from(&raw)
        };
        if !expanded.is_dir() {
            self.status_message = format!("Folder does not exist: {}", expanded.display());
            return;
        }
        let expanded = std::fs::canonicalize(&expanded).unwrap_or(expanded);
        let mut custom = library::load_custom_music_dirs(&self.data_dir);
        let already_loaded = custom.iter().any(|path| {
            std::fs::canonicalize(path).unwrap_or_else(|_| path.clone()) == expanded
        }) || library::effective_music_dirs(&self.data_dir).iter().any(|path| {
            std::fs::canonicalize(path).unwrap_or_else(|_| path.clone()) == expanded
        });
        if !already_loaded {
            custom.push(expanded.clone());
            library::save_custom_music_dirs(&self.data_dir, &custom);
        }
        self.source_dir_input.clear();
        self.rescan();
    }

    pub(crate) fn remove_source_dir(&mut self, path: &std::path::Path) {
        let target = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        let mut custom = library::load_custom_music_dirs(&self.data_dir);
        custom.retain(|p| std::fs::canonicalize(p).unwrap_or_else(|_| p.clone()) != target);
        library::save_custom_music_dirs(&self.data_dir, &custom);
        self.rescan();
    }

    pub(crate) fn reload_after_backup_restore(&mut self, summary: String) {
        // Stop pre-restore playback before loading restored state so the old
        // session cannot keep playing or write over restored files.
        self.engine.stop();
        self.playing = false;
        self.current_track = None;
        self.queue.clear();
        self.queue_pos = 0;
        self.remote_queue.clear();
        self.remote_queue_pos = 0;
        self.stream_now_playing = None;
        self.unshuffled_queue.clear();
        self.unshuffled_remote_queue.clear();
        self.play_generation = self.play_generation.wrapping_add(1);
        self.crossfade_triggered_gen = u64::MAX;
        self.lyrics.clear();
        self.discord.clear();

        let restored = library::load_restored_session(&self.data_dir);
        self.favorites = restored.favorites;
        self.playlists = restored.playlists;
        self.remote_favorites = restored.remote_favorites;
        self.stream_overrides = stream_overrides::load_overrides(&self.data_dir);
        self.playback_prefs = restored.playback_prefs;
        self.lyrics_offsets = lyrics::load_offsets(&self.data_dir);
        self.volume = restored.volume;
        self.muted_volume = None;
        self.dsp_config = dsp::load_dsp_config(&self.data_dir);
        self.engine.dsp().apply_config(&self.dsp_config);
        self.engine.set_speed(self.playback_prefs.speed);
        self.engine.set_crossfade_secs(self.playback_prefs.crossfade_secs);
        self.engine.set_volume(self.volume);
        self.strict_offline = restored.strict_offline;
        sonarium_core::offline::set_strict_offline(self.strict_offline);
        self.media_shield = restored.media_shield;
        self.discord.set_enabled(restored.discord_enabled);

        let reloaded_inputs: Vec<(String, BTreeMap<String, serde_json::Value>)> = self
            .plugins
            .iter()
            .map(|plugin| {
                let pid = plugin.info().id.to_string();
                let mut merged = plugin.document().input_values();
                for (k, v) in library::load_plugin_settings(&self.data_dir, &pid) {
                    merged.insert(k, v);
                }
                (pid, merged)
            })
            .collect();
        for (pid, values) in reloaded_inputs {
            self.plugin_inputs.insert(pid, values);
        }

        self.reload_themes();
        if let Some(name) = restored.theme_name {
            if let Some(pos) = self
                .available_themes
                .iter()
                .position(|t| t.name == name)
            {
                if let Ok(resolved) = self.available_themes[pos].resolve(self.theme_mode) {
                    self.selected_theme = pos;
                    self.theme = resolved;
                }
            }
        }
        self.rescan();
        self.history.reload();
        if self.discord.enabled && !self.media_shield {
            self.sync_discord_presence();
        }
        self.sync_mpris();
        self.sync_jam();
        self.sync_mpd();
        self.status_message = summary;
    }

    pub(crate) fn restore_encrypted_backup(&mut self) {
        let path = self.restore_path_input.value.trim().to_string();
        let passphrase = self.backup_pass_input.value.trim().to_string();
        if path.is_empty() || passphrase.is_empty() {
            self.status_message = "Select/enter a .snrb backup file and passphrase".to_string();
            return;
        }
        self.status_message = "Restoring encrypted backup…".to_string();
        self.plugin_host.enqueue(
            "backup".to_string(),
            "backup.restore".to_string(),
            serde_json::json!({
                "data_dir": self.data_dir.to_string_lossy().to_string(),
                "path": path,
                "passphrase": passphrase,
            }),
        );
    }

    pub(crate) fn refresh_health(&mut self) {
        self.health_report = Some(health::audit_library(&self.library, &self.playlists));
    }

    pub(crate) fn prune_broken_playlist_refs(&mut self) {
        let mut removed = 0usize;
        for pl in &mut self.playlists {
            let before = pl.tracks.len();
            pl.tracks.retain(|p| p.is_file());
            removed += before - pl.tracks.len();
        }
        if removed > 0 {
            library::save_playlists(&self.data_dir, &self.playlists);
        }
        self.refresh_health();
        self.status_message = format!("Pruned {removed} missing file reference(s) from playlists");
    }

    pub(crate) fn enrich_health_missing_artwork(&mut self) {
        if !self.network_allowed() {
            self.status_message = self.network_block_message();
            return;
        }
        let mut queued = 0usize;
        for track in &self.library {
            if track.artwork_path.is_none() && queued < 25 {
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
                queued += 1;
            }
        }
        self.status_message = format!("Queued metadata & artwork fetch for {queued} track(s)");
    }

    pub(crate) fn set_history_range(&mut self, range: HistoryRange) {
        self.history_range = range;
        self.history.refresh_range(range.from_ms());
    }

    pub(crate) fn fetch_theme_registry(&mut self) {
        if !self.network_allowed() {
            self.registry_themes_loading = false;
            self.status_message = self.network_block_message();
            return;
        }
        self.registry_themes_loading = true;
        self.status_message = "Fetching community themes…".to_string();
        self.plugin_host.enqueue(
            "registry".to_string(),
            "registry.fetch_themes".to_string(),
            serde_json::json!({}),
        );
    }

    pub(crate) fn install_registry_theme(&mut self, entry: RegistryThemeEntry) {
        if !self.network_allowed() {
            self.status_message = self.network_block_message();
            return;
        }
        self.status_message = format!("Installing theme “{}”…", entry.name);
        self.plugin_host.enqueue(
            "registry".to_string(),
            "registry.install_theme".to_string(),
            serde_json::json!({
                "id": entry.id,
                "path": entry.path,
                "data_dir": self.data_dir.to_string_lossy().to_string(),
            }),
        );
    }

    pub(crate) fn fetch_plugin_registry(&mut self) {
        if !self.network_allowed() {
            self.registry_plugins_loading = false;
            self.status_message = self.network_block_message();
            return;
        }
        self.registry_plugins_loading = true;
        self.status_message = "Fetching signed plugin registry…".to_string();
        self.plugin_host.enqueue(
            "registry".to_string(),
            "registry.fetch_plugins".to_string(),
            serde_json::json!({}),
        );
    }

    pub(crate) fn save_backend_api_url(&mut self) {
        let normalized = updater::normalize_backend_url(self.backend_url_input.as_str());
        self.backend_api_url = normalized.clone();
        self.backend_url_input.set(normalized.clone());
        match updater::save_backend_url(&self.data_dir, &normalized) {
            Ok(()) => self.status_message = format!("Backend API URL saved: {normalized}"),
            Err(error) => {
                self.status_message = format!("Failed to save backend API URL: {error}")
            }
        }
    }

    pub(crate) fn check_for_updates(&mut self, cx: &mut Context<Self>) {
        if !self.network_allowed() {
            let message = self.network_block_message();
            self.update_status = updater::UpdateStatus::Error(message.clone());
            self.status_message = message;
            cx.notify();
            return;
        }
        if matches!(self.update_status, updater::UpdateStatus::Checking) {
            return;
        }
        let base_url = updater::normalize_backend_url(&self.backend_api_url);
        let platform = updater::current_platform().to_string();
        let arch = updater::current_arch().to_string();
        let (tx, rx) = std::sync::mpsc::channel();
        self.update_check_rx = Some(rx);
        self.update_status = updater::UpdateStatus::Checking;
        self.status_message = "Checking for updates…".to_string();
        let spawn = std::thread::Builder::new()
            .name("sonarium-update-check".to_string())
            .spawn(move || {
                let result = match tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    Ok(rt) => rt.block_on(updater::check_latest_release(
                        &base_url, &platform, &arch,
                    )),
                    Err(error) => updater::UpdateStatus::Error(format!(
                        "could not start update check runtime: {error}"
                    )),
                };
                let _ = tx.send(result);
            });
        if let Err(error) = spawn {
            self.update_check_rx = None;
            self.update_status = updater::UpdateStatus::Error(format!(
                "could not start update check: {error}"
            ));
            self.status_message = self.update_status.message();
        }
        cx.notify();
    }

    pub(crate) fn poll_update_check(&mut self) -> bool {
        let Some(rx) = &self.update_check_rx else {
            return false;
        };
        match rx.try_recv() {
            Ok(status) => {
                self.update_check_rx = None;
                self.status_message = status.message();
                self.update_status = status;
                true
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => false,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.update_check_rx = None;
                self.update_status = updater::UpdateStatus::Error(
                    "update check stopped before returning a result".to_string(),
                );
                self.status_message = self.update_status.message();
                true
            }
        }
    }

    pub(crate) fn reload_themes(&mut self) {
        let mut available_themes = Vec::new();
        for raw in BUILTIN_THEMES {
            if let Ok(tf) = ThemeFile::parse(raw) {
                if !available_themes.iter().any(|t: &ThemeFile| t.name == tf.name) {
                    available_themes.push(tf);
                }
            }
        }
        for path in library::discover_theme_files(&self.data_dir) {
            if let Ok(raw) = std::fs::read_to_string(&path) {
                if let Ok(tf) = ThemeFile::parse(&raw) {
                    if !available_themes.iter().any(|t| t.name == tf.name) {
                        available_themes.push(tf);
                    }
                }
            }
        }
        if !available_themes.is_empty() {
            self.available_themes = available_themes;
        }
    }

    pub(crate) fn share_remote_track(&mut self, title: &str, artist: &str, cx: &mut Context<Self>) {
        let query = url::form_urlencoded::byte_serialize(format!("{artist} {title}").as_bytes())
            .collect::<String>();
        let text = format!("{title} — {artist}\nhttps://www.youtube.com/results?search_query={query}");
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
        self.status_message = format!("Copied share link for “{title}”");
    }

    pub(crate) fn rescan(&mut self) {
        let old_queue_paths: Vec<PathBuf> = self
            .queue
            .iter()
            .filter_map(|&index| self.library.get(index).map(|track| track.path.clone()))
            .collect();
        let current_path = self
            .current_track
            .and_then(|index| self.library.get(index))
            .map(|track| track.path.clone());
        self.music_dirs = library::effective_music_dirs(&self.data_dir);
        self.library = library::scan_library(&self.music_dirs);
        self.cached_albums = library::album_groups(&self.library);
        if self.view == View::Health {
            self.refresh_health();
        }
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

    pub(crate) fn filtered_indices(&self) -> Vec<usize> {
        self.library
            .iter()
            .enumerate()
            .filter(|(_, track)| library::matches_query(track, &self.search_query))
            .map(|(index, _)| index)
            .collect()
    }

    pub(crate) fn offline_filtered_indices(&self) -> Vec<usize> {
        library::offline_search_indices(
            &self.library,
            &self.favorites,
            &self.playlists,
            &self.search_query,
        )
    }

    #[allow(dead_code)]
    pub(crate) fn recent_indices(&self) -> Vec<usize> {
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

fn collect_m3u8_files(dir: &std::path::Path, out: &mut Vec<PathBuf>, depth: usize) {
    if depth > 6 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_dir() {
            if entry.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            collect_m3u8_files(&path, out, depth + 1);
        } else if file_type.is_file() {
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.to_ascii_lowercase());
            if matches!(ext.as_deref(), Some("m3u") | Some("m3u8")) {
                out.push(path);
            }
        }
    }
}

fn online_results_are_current(generation: u64, current_generation: u64) -> bool {
    generation == 0 || generation == current_generation
}

pub(crate) fn shuffle(indices: &mut [usize]) {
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


impl Render for SonariumApp {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_lyrics_track();
        let theme = self.theme.clone();
        let colors = &theme.colors;

        let sidebar = render_sidebar(self, &theme, cx);
        let header = render_header(self, &theme, cx);
        let offline_banner = render_offline_banner(self, &theme);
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
            View::Artists => render_artists(self, &theme, cx),
            View::Albums => render_albums(self, &theme, cx),
            View::Favorites => render_favorites(self, &theme, cx),
            View::Playlists => render_playlists(self, &theme, cx),
            View::History => render_history(self, &theme, cx),
            View::Health => render_health(self, &theme, cx),
            View::Lyrics => render_lyrics(self, &theme, cx),
            View::Plugins => render_plugins(self, &theme, cx),
            View::Settings => render_settings(self, &theme, cx),
        };

        div()
            .id("sonarium-root")
            .relative()
            .track_focus(&self.root_focus)
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Back),
                cx.listener(|this, _, window, cx| {
                    window.focus(&this.root_focus, cx);
                    if this.selected_online_album.is_some() {
                        this.selected_online_album = None;
                    } else if !this.nav_back.is_empty() {
                        this.go_back();
                    } else {
                        this.selected_album = None;
                        this.selected_playlist = None;
                        this.selected_artist = None;
                    }
                    cx.notify();
                }),
            )
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Forward),
                cx.listener(|this, _, window, cx| {
                    window.focus(&this.root_focus, cx);
                    this.go_forward();
                    cx.notify();
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.dragging_queue_pos = None;
                    this.dragging_playlist_pos = None;
                    if let Some(t) = this.seek_scrub_ratio.take() {
                        let total_ms = this
                            .current_track
                            .and_then(|i| this.library.get(i))
                            .map(|tr| tr.duration_ms)
                            .or_else(|| this.stream_now_playing.as_ref().map(|s| s.duration_ms))
                            .unwrap_or(0);
                        if total_ms > 0 {
                            let target_ms = (total_ms as f64 * t as f64) as u64;
                            this.seek_to(target_ms);
                        }
                        cx.notify();
                    }
                }),
            )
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
                            .when_some(offline_banner, |el, banner| el.child(banner))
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
            .when(self.playback_prefs.show_lyric_ticker, |el| {
                let active_line = self
                    .current_lyrics_key()
                    .and_then(|k| {
                        self.lyrics
                            .document_for(&k)
                            .filter(|d| d.kind == lyrics::LyricsKind::Synced)
                            .map(|d| (k, d))
                    })
                    .and_then(|(k, d)| {
                        let offset = self.lyrics_offsets.get(&k).copied().unwrap_or(0);
                        let pos = self.engine.position().as_millis().min(u64::MAX as u128) as u64;
                        let idx = lyrics::active_line_index(&d.lines, pos, offset)?;
                        let text = d.lines.get(idx)?.text.trim().to_string();
                        if text.is_empty() {
                            None
                        } else {
                            Some(text)
                        }
                    });
                if let Some(line_text) = active_line {
                    el.child(
                        div()
                            .id("live-lyric-ticker")
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_center()
                            .gap(px(8.0))
                            .w_full()
                            .h(px(28.0))
                            .px(px(20.0))
                            .bg(gpui_color(mix(colors.card, colors.primary, 0.12)))
                            .border_t(px(1.0))
                            .border_color(gpui_color(colors.border.with_alpha(0.6)))
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.navigate_to(View::Lyrics, None, None, None);
                                cx.notify();
                            }))
                            .child(icon(ICON_LYRICS, 12.0, colors.primary))
                            .child(
                                div()
                                    .overflow_hidden()
                                    .text_ellipsis()
                                    .whitespace_nowrap()
                                    .text_size(px(12.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(gpui_color(colors.foreground))
                                    .child(SharedString::from(line_text)),
                            ),
                    )
                } else {
                    el
                }
            })
            .child(player_bar)
            .when_some(self.playlist_picker_track.clone(), |el, target| {
                let track_title = match &target {
                    PlaylistPickerTarget::Local(track_idx) => self
                        .library
                        .get(*track_idx)
                        .map(|t| t.title.clone())
                        .unwrap_or_else(|| "Track".to_string()),
                    PlaylistPickerTarget::Remote(r) => format!("{} (Stream)", r.title),
                };
                let hover_bg = mix(colors.card, colors.foreground, 0.08);
                let mut modal = div()
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .w(px(340.0))
                    .max_h(px(420.0))
                    .p(px(18.0))
                    .rounded(px(14.0))
                    .bg(gpui_color(colors.popover))
                    .border(px(1.0))
                    .border_color(gpui_color(colors.border))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(15.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(gpui_color(colors.foreground))
                                    .child("Add to Playlist"),
                            )
                            .child(
                                div()
                                    .id("picker-close")
                                    .px(px(8.0))
                                    .py(px(2.0))
                                    .rounded(px(6.0))
                                    .hover(move |s| s.bg(gpui_color(hover_bg)))
                                    .text_size(px(14.0))
                                    .text_color(gpui_color(colors.muted_foreground))
                                    .cursor_pointer()
                                    .child("×")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.playlist_picker_track = None;
                                        window.focus(&this.root_focus, cx);
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(gpui_color(colors.muted_foreground))
                            .overflow_hidden()
                            .text_ellipsis()
                            .whitespace_nowrap()
                            .child(SharedString::from(track_title)),
                    );

                let mut pl_list = div()
                    .id("picker-scroll")
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .overflow_y_scroll();
                if self.playlists.is_empty() {
                    let t_clone = target.clone();
                    pl_list = pl_list.child(
                        div()
                            .id("picker-create-default")
                            .px(px(12.0))
                            .py(px(10.0))
                            .rounded(px(8.0))
                            .bg(gpui_color(colors.primary))
                            .text_size(px(13.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(gpui_color(colors.primary_foreground))
                            .cursor_pointer()
                            .child("+ Create “My Playlist” & add")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                match t_clone.clone() {
                                    PlaylistPickerTarget::Local(idx) => {
                                        this.add_track_to_playlist(idx);
                                    }
                                    PlaylistPickerTarget::Remote(r) => {
                                        this.add_remote_to_new_playlist(r);
                                    }
                                }
                                this.playlist_picker_track = None;
                                window.focus(&this.root_focus, cx);
                                cx.notify();
                            })),
                    );
                } else {
                    for pl in &self.playlists {
                        let pid = pl.id.clone();
                        let t_clone = target.clone();
                        let count = pl.tracks.len() + pl.remote_tracks.len();
                        pl_list = pl_list.child(
                            div()
                                .id(SharedString::from(format!("picker-pl-{}", pl.id)))
                                .flex()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .px(px(12.0))
                                .py(px(9.0))
                                .rounded(px(8.0))
                                .bg(gpui_color(colors.card))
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
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(gpui_color(colors.foreground))
                                        .child(SharedString::from(pl.name.clone())),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(gpui_color(colors.muted_foreground))
                                        .child(SharedString::from(format!("{count}"))),
                                )
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    match t_clone.clone() {
                                        PlaylistPickerTarget::Local(idx) => {
                                            this.add_track_to_specific_playlist(idx, &pid);
                                        }
                                        PlaylistPickerTarget::Remote(r) => {
                                            this.add_remote_to_specific_playlist(r, &pid);
                                        }
                                    }
                                    window.focus(&this.root_focus, cx);
                                    cx.notify();
                                })),
                        );
                    }
                }
                modal = modal.child(pl_list);

                el.child(
                    div()
                        .id("picker-backdrop")
                        .absolute()
                        .inset_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(gpui_color(colors.background.with_alpha(0.65)))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.playlist_picker_track = None;
                            window.focus(&this.root_focus, cx);
                            cx.notify();
                        }))
                        .child(
                            div()
                                .id("picker-stop-prop")
                                .on_click(cx.listener(|_, _, _, cx| {
                                    cx.stop_propagation();
                                }))
                                .child(modal),
                        ),
                )
            })
            .when_some(self.stream_picker_target.clone(), |el, (t_artist, t_title)| {
                let hover_bg = mix(colors.card, colors.foreground, 0.08);
                let ov_key = stream_overrides::track_key(&t_artist, &t_title);
                let pinned_id = self.stream_overrides.get(&ov_key).map(|o| o.id.clone());
                let mut modal = div()
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .w(px(480.0))
                    .max_h(px(500.0))
                    .p(px(18.0))
                    .rounded(px(14.0))
                    .bg(gpui_color(colors.popover))
                    .border(px(1.0))
                    .border_color(gpui_color(colors.border))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(15.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(gpui_color(colors.foreground))
                                    .child("Change Stream"),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(8.0))
                                    .when(pinned_id.is_some(), |r| {
                                        r.child(action_button(
                                            "stream-reset-auto",
                                            "Reset to Auto",
                                            ActionKind::Quiet,
                                            &theme,
                                            true,
                                            cx,
                                            |this, _| this.clear_stream_override(),
                                        ))
                                    })
                                    .child(
                                        div()
                                            .id("stream-picker-close")
                                            .px(px(8.0))
                                            .py(px(2.0))
                                            .rounded(px(6.0))
                                            .hover(move |s| s.bg(gpui_color(hover_bg)))
                                            .text_size(px(14.0))
                                            .text_color(gpui_color(colors.muted_foreground))
                                            .cursor_pointer()
                                            .child("×")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.stream_picker_target = None;
                                                window.focus(&this.root_focus, cx);
                                                cx.notify();
                                            })),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(gpui_color(colors.muted_foreground))
                            .child(SharedString::from(format!("{t_title} — {t_artist}"))),
                    );

                let mut list = div()
                    .id("stream-picker-scroll")
                    .flex()
                    .flex_col()
                    .gap(px(5.0))
                    .overflow_y_scroll();
                if self.stream_candidates_loading {
                    list = list.child(
                        div()
                            .p(px(14.0))
                            .text_size(px(13.0))
                            .text_color(gpui_color(colors.muted_foreground))
                            .child("Searching YouTube, archive.org & Monochrome candidates…"),
                    );
                } else if self.stream_candidates.is_empty() {
                    list = list.child(
                        div()
                            .p(px(14.0))
                            .text_size(px(13.0))
                            .text_color(gpui_color(colors.muted_foreground))
                            .child("No alternate streams found."),
                    );
                } else {
                    for (ci, cand) in self.stream_candidates.iter().enumerate() {
                        let is_pinned = pinned_id.as_deref() == Some(cand.id.as_str());
                        let cand_clone = cand.clone();
                        let dur = if cand.duration_ms > 0 {
                            library::format_duration(cand.duration_ms)
                        } else {
                            String::new()
                        };
                        list = list.child(
                            div()
                                .id(SharedString::from(format!("stream-cand-{ci}")))
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(10.0))
                                .px(px(10.0))
                                .py(px(8.0))
                                .rounded(px(8.0))
                                .bg(gpui_color(if is_pinned {
                                    mix(colors.card, colors.primary, 0.22)
                                } else {
                                    colors.card
                                }))
                                .border(px(1.0))
                                .border_color(gpui_color(if is_pinned {
                                    colors.primary
                                } else {
                                    colors.border
                                }))
                                .hover(move |s| s.bg(gpui_color(hover_bg)))
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.select_stream_override(cand_clone.clone());
                                    window.focus(&this.root_focus, cx);
                                    cx.notify();
                                }))
                                .child(
                                    div()
                                        .px(px(6.0))
                                        .py(px(2.0))
                                        .rounded(px(4.0))
                                        .bg(gpui_color(colors.muted))
                                        .text_size(px(10.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(gpui_color(colors.primary))
                                        .child(SharedString::from(cand.provider.clone())),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .flex_grow(1.0)
                                        .min_w(px(0.0))
                                        .child(
                                            div()
                                                .text_size(px(12.0))
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(gpui_color(colors.foreground))
                                                .overflow_hidden()
                                                .text_ellipsis()
                                                .whitespace_nowrap()
                                                .child(SharedString::from(cand.title.clone())),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(11.0))
                                                .text_color(gpui_color(colors.muted_foreground))
                                                .child(SharedString::from(cand.artist.clone())),
                                        ),
                                )
                                .when(is_pinned, |r| {
                                    r.child(
                                        div()
                                            .px(px(6.0))
                                            .py(px(2.0))
                                            .rounded(px(4.0))
                                            .bg(gpui_color(colors.primary))
                                            .text_size(px(10.0))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(gpui_color(colors.primary_foreground))
                                            .child("Pinned"),
                                    )
                                })
                                .when(!dur.is_empty(), |r| {
                                    r.child(
                                        div()
                                            .text_size(px(11.0))
                                            .text_color(gpui_color(colors.muted_foreground))
                                            .child(SharedString::from(dur)),
                                    )
                                }),
                        );
                    }
                }
                modal = modal.child(list);

                el.child(
                    div()
                        .id("stream-picker-backdrop")
                        .absolute()
                        .inset_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(gpui_color(colors.background.with_alpha(0.65)))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.stream_picker_target = None;
                            window.focus(&this.root_focus, cx);
                            cx.notify();
                        }))
                        .child(
                            div()
                                .id("stream-picker-stop-prop")
                                .on_click(cx.listener(|_, _, _, cx| {
                                    cx.stop_propagation();
                                }))
                                .child(modal),
                        ),
                )
            })
            .when_some(self.track_menu.clone(), |el, target| {
                let hover_bg = mix(colors.card, colors.foreground, 0.08);
                let (m_title, m_artist) = match &target {
                    TrackMenuTarget::Local(idx) => self
                        .library
                        .get(*idx)
                        .map(|t| (t.title.clone(), t.artist.clone()))
                        .unwrap_or_else(|| ("Track".to_string(), String::new())),
                    TrackMenuTarget::Remote(r) => (r.title.clone(), r.artist.clone()),
                };
                let mut modal = div()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .w(px(300.0))
                    .p(px(14.0))
                    .rounded(px(14.0))
                    .bg(gpui_color(colors.popover))
                    .border(px(1.0))
                    .border_color(gpui_color(colors.border))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .pb(px(8.0))
                            .mb(px(4.0))
                            .border_b(px(1.0))
                            .border_color(gpui_color(colors.border))
                            .child(
                                div()
                                    .text_size(px(14.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(gpui_color(colors.foreground))
                                    .overflow_hidden()
                                    .text_ellipsis()
                                    .whitespace_nowrap()
                                    .child(SharedString::from(m_title)),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(gpui_color(colors.muted_foreground))
                                    .overflow_hidden()
                                    .text_ellipsis()
                                    .whitespace_nowrap()
                                    .child(SharedString::from(m_artist)),
                            ),
                    );

                let menu_btn = |id: &'static str,
                                label: String,
                                cx: &mut Context<SonariumApp>,
                                on_pick: Box<dyn Fn(&mut SonariumApp, &mut Window, &mut Context<SonariumApp>)>| {
                    div()
                        .id(id)
                        .px(px(10.0))
                        .py(px(8.0))
                        .rounded(px(8.0))
                        .hover(move |s| s.bg(gpui_color(hover_bg)))
                        .text_size(px(13.0))
                        .text_color(gpui_color(colors.foreground))
                        .cursor_pointer()
                        .child(SharedString::from(label))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.track_menu = None;
                            on_pick(this, window, cx);
                            cx.notify();
                        }))
                };

                match target {
                    TrackMenuTarget::Local(idx) => {
                        let is_fav = self
                            .library
                            .get(idx)
                            .is_some_and(|t| self.favorites.contains(&t.path));
                        let artist = self
                            .library
                            .get(idx)
                            .map(|t| t.artist.clone())
                            .unwrap_or_default();
                        let album = self
                            .library
                            .get(idx)
                            .map(|t| t.album.clone())
                            .unwrap_or_default();
                        let a_nav = artist.clone();
                        let al_artist = artist.clone();
                        let al_name = album.clone();
                        modal = modal
                            .child(menu_btn("tm-play", "Play Now".into(), cx, Box::new(move |this, w, cx| {
                                this.play_list(vec![idx], 0);
                                w.focus(&this.root_focus, cx);
                            })))
                            .child(menu_btn("tm-next", "Play Next".into(), cx, Box::new(move |this, w, cx| {
                                this.play_next(idx);
                                w.focus(&this.root_focus, cx);
                            })))
                            .child(menu_btn("tm-queue", "Add to Queue".into(), cx, Box::new(move |this, w, cx| {
                                this.enqueue_track(idx);
                                w.focus(&this.root_focus, cx);
                            })))
                            .child(menu_btn("tm-pl", "Add to Playlist…".into(), cx, Box::new(move |this, w, cx| {
                                this.playlist_picker_track = Some(PlaylistPickerTarget::Local(idx));
                                w.focus(&this.root_focus, cx);
                            })))
                            .child(menu_btn(
                                "tm-fav",
                                if is_fav { "Remove from Favorites" } else { "Add to Favorites" }.into(),
                                cx,
                                Box::new(move |this, w, cx| {
                                    this.toggle_favorite(idx);
                                    w.focus(&this.root_focus, cx);
                                }),
                            ))
                            .child(menu_btn("tm-edit", "Edit Tags…".into(), cx, Box::new(move |this, w, cx| {
                                this.open_tag_editor(idx, w, cx);
                            })))
                            .child(menu_btn("tm-artist", "Go to Artist".into(), cx, Box::new(move |this, w, cx| {
                                this.navigate_to(View::Artists, None, None, Some(a_nav.clone()));
                                w.focus(&this.root_focus, cx);
                            })))
                            .child(menu_btn("tm-album", "Go to Album".into(), cx, Box::new(move |this, w, cx| {
                                this.navigate_to(View::Albums, Some((al_name.clone(), al_artist.clone())), None, None);
                                w.focus(&this.root_focus, cx);
                            })))
                            .child(menu_btn("tm-folder", "Show in Folder".into(), cx, Box::new(move |this, w, cx| {
                                this.reveal_in_folder(idx);
                                w.focus(&this.root_focus, cx);
                            })))
                            .child(menu_btn("tm-share", "Share Link".into(), cx, Box::new(move |this, w, cx| {
                                this.share_track(idx, cx);
                                w.focus(&this.root_focus, cx);
                            })));
                    }
                    TrackMenuTarget::Remote(r) => {
                        let is_fav = self.is_remote_favorite(&r.title, &r.artist);
                        let r1 = r.clone();
                        let r2 = r.clone();
                        let r3 = r.clone();
                        let r4 = r.clone();
                        let r5 = r.clone();
                        let r6 = r.clone();
                        let r7 = r.clone();
                        let r8 = r.clone();
                        let r9 = r.clone();
                        modal = modal
                            .child(menu_btn("tmr-play", "Play Now".into(), cx, Box::new(move |this, w, cx| {
                                this.play_remote_queue(vec![r1.clone()], 0);
                                w.focus(&this.root_focus, cx);
                            })))
                            .child(menu_btn("tmr-next", "Play Next".into(), cx, Box::new(move |this, w, cx| {
                                this.enqueue_remote_track(r2.clone(), true);
                                w.focus(&this.root_focus, cx);
                            })))
                            .child(menu_btn("tmr-queue", "Add to Queue".into(), cx, Box::new(move |this, w, cx| {
                                this.enqueue_remote_track(r3.clone(), false);
                                w.focus(&this.root_focus, cx);
                            })))
                            .child(menu_btn("tmr-pl", "Add to Playlist…".into(), cx, Box::new(move |this, w, cx| {
                                this.playlist_picker_track = Some(PlaylistPickerTarget::Remote(r4.clone()));
                                w.focus(&this.root_focus, cx);
                            })))
                            .child(menu_btn(
                                "tmr-fav",
                                if is_fav { "Remove from Favorites" } else { "Add to Favorites" }.into(),
                                cx,
                                Box::new(move |this, w, cx| {
                                    this.toggle_remote_favorite(r5.clone());
                                    w.focus(&this.root_focus, cx);
                                }),
                            ))
                            .child(menu_btn("tmr-swap", "Change Stream…".into(), cx, Box::new(move |this, w, cx| {
                                this.open_stream_picker(r6.title.clone(), r6.artist.clone());
                                w.focus(&this.root_focus, cx);
                            })))
                            .child(menu_btn("tmr-dl", "Download Offline".into(), cx, Box::new(move |this, w, cx| {
                                this.download_remote_track(&r7);
                                w.focus(&this.root_focus, cx);
                            })))
                            .child(menu_btn("tmr-artist", "Go to Artist".into(), cx, Box::new(move |this, w, cx| {
                                this.navigate_to(View::Artists, None, None, Some(r8.artist.clone()));
                                w.focus(&this.root_focus, cx);
                            })))
                            .child(menu_btn("tmr-share", "Share Link".into(), cx, Box::new(move |this, w, cx| {
                                this.share_remote_track(&r9.title, &r9.artist, cx);
                                w.focus(&this.root_focus, cx);
                            })));
                    }
                }

                el.child(
                    div()
                        .id("track-menu-backdrop")
                        .absolute()
                        .inset_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(gpui_color(colors.background.with_alpha(0.55)))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.track_menu = None;
                            window.focus(&this.root_focus, cx);
                            cx.notify();
                        }))
                        .child(
                            div()
                                .id("track-menu-stop-prop")
                                .on_click(cx.listener(|_, _, _, cx| {
                                    cx.stop_propagation();
                                }))
                                .child(modal),
                        ),
                )
            })
            .when(self.shortcuts_open, |el| {
                let hover_bg = mix(colors.card, colors.foreground, 0.08);
                let rows = [
                    ("Space", "Play / Pause"),
                    ("← / →", "Seek −5s / +5s"),
                    ("Shift + ← / →", "Previous / Next track"),
                    ("↑ / ↓", "Volume +5% / −5%"),
                    ("M", "Mute / Unmute"),
                    ("S", "Toggle physical shuffle"),
                    ("R", "Cycle repeat (Off → Queue → One)"),
                    ("Q", "Toggle Queue sidebar"),
                    ("L", "Toggle Now Playing & Lyrics"),
                    ("/ or Ctrl+F", "Focus Search"),
                    ("?", "Toggle Keyboard Shortcuts"),
                    ("Escape", "Close modal / clear focus"),
                ];
                let mut modal = div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .w(px(380.0))
                    .p(px(20.0))
                    .rounded(px(14.0))
                    .bg(gpui_color(colors.popover))
                    .border(px(1.0))
                    .border_color(gpui_color(colors.border))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .pb(px(6.0))
                            .child(
                                div()
                                    .text_size(px(16.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(gpui_color(colors.foreground))
                                    .child("Keyboard Shortcuts"),
                            )
                            .child(
                                div()
                                    .id("shortcuts-close")
                                    .px(px(8.0))
                                    .py(px(2.0))
                                    .rounded(px(6.0))
                                    .hover(move |s| s.bg(gpui_color(hover_bg)))
                                    .text_size(px(14.0))
                                    .text_color(gpui_color(colors.muted_foreground))
                                    .cursor_pointer()
                                    .child("×")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.shortcuts_open = false;
                                        window.focus(&this.root_focus, cx);
                                        cx.notify();
                                    })),
                            ),
                    );
                for (k, desc) in rows {
                    modal = modal.child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap(px(12.0))
                            .py(px(4.0))
                            .child(
                                div()
                                    .px(px(8.0))
                                    .py(px(2.0))
                                    .rounded(px(5.0))
                                    .bg(gpui_color(colors.card))
                                    .border(px(1.0))
                                    .border_color(gpui_color(colors.border))
                                    .text_size(px(11.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(gpui_color(colors.primary))
                                    .child(k),
                            )
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(gpui_color(colors.foreground))
                                    .child(desc),
                            ),
                    );
                }
                el.child(
                    div()
                        .id("shortcuts-backdrop")
                        .absolute()
                        .inset_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(gpui_color(colors.background.with_alpha(0.65)))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.shortcuts_open = false;
                            window.focus(&this.root_focus, cx);
                            cx.notify();
                        }))
                        .child(
                            div()
                                .id("shortcuts-stop-prop")
                                .on_click(cx.listener(|_, _, _, cx| {
                                    cx.stop_propagation();
                                }))
                                .child(modal),
                        ),
                )
            })
            .when_some(self.editing_track, |el, _track_idx| {
                let mut modal = div()
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .w(px(400.0))
                    .p(px(20.0))
                    .rounded(px(14.0))
                    .bg(gpui_color(colors.popover))
                    .border(px(1.0))
                    .border_color(gpui_color(colors.border))
                    .child(
                        div()
                            .text_size(px(16.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(gpui_color(colors.foreground))
                            .child("Edit Track Tags"),
                    );

                let field = |id: &'static str,
                             label: &'static str,
                             focus: &FocusHandle,
                             text: String,
                             on_click_focus: Box<dyn Fn(&mut SonariumApp, &mut Window, &mut Context<SonariumApp>)>,
                             on_key: Box<dyn Fn(&mut SonariumApp, &KeyDownEvent, &mut Window, &mut Context<SonariumApp>)>,
                             cx: &mut Context<SonariumApp>| {
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .child(
                            div()
                                .text_size(px(11.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(gpui_color(colors.muted_foreground))
                                .child(label),
                        )
                        .child(
                            div()
                                .id(id)
                                .track_focus(focus)
                                .h(px(36.0))
                                .px(px(10.0))
                                .flex()
                                .items_center()
                                .rounded(px(8.0))
                                .bg(gpui_color(colors.input))
                                .border(px(1.0))
                                .border_color(gpui_color(colors.border))
                                .text_size(px(13.0))
                                .text_color(gpui_color(colors.input_foreground))
                                .cursor_pointer()
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, window, cx| {
                                        on_click_focus(this, window, cx);
                                        cx.notify();
                                    }),
                                )
                                .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                                    on_key(this, event, window, cx);
                                    cx.notify();
                                }))
                                .child(SharedString::from(text)),
                        )
                };

                let t_text = self.edit_title_input.display_text("Title…", false, false);
                let a_text = self.edit_artist_input.display_text("Artist…", false, false);
                let al_text = self.edit_album_input.display_text("Album…", false, false);
                let t_focus = self.edit_title_focus.clone();
                let a_focus = self.edit_artist_focus.clone();
                let al_focus = self.edit_album_focus.clone();

                modal = modal
                    .child(field(
                        "tag-edit-title",
                        "TITLE",
                        &t_focus,
                        t_text,
                        Box::new(|this, window, cx| window.focus(&this.edit_title_focus, cx)),
                        Box::new(|this, event, window, cx| {
                            if event.keystroke.key == "escape" {
                                this.editing_track = None;
                                window.focus(&this.root_focus, cx);
                            } else if this.edit_title_input.handle_key(event, cx) {
                                this.save_tag_editor();
                                window.focus(&this.root_focus, cx);
                            }
                        }),
                        cx,
                    ))
                    .child(field(
                        "tag-edit-artist",
                        "ARTIST",
                        &a_focus,
                        a_text,
                        Box::new(|this, window, cx| window.focus(&this.edit_artist_focus, cx)),
                        Box::new(|this, event, window, cx| {
                            if event.keystroke.key == "escape" {
                                this.editing_track = None;
                                window.focus(&this.root_focus, cx);
                            } else if this.edit_artist_input.handle_key(event, cx) {
                                this.save_tag_editor();
                                window.focus(&this.root_focus, cx);
                            }
                        }),
                        cx,
                    ))
                    .child(field(
                        "tag-edit-album",
                        "ALBUM",
                        &al_focus,
                        al_text,
                        Box::new(|this, window, cx| window.focus(&this.edit_album_focus, cx)),
                        Box::new(|this, event, window, cx| {
                            if event.keystroke.key == "escape" {
                                this.editing_track = None;
                                window.focus(&this.root_focus, cx);
                            } else if this.edit_album_input.handle_key(event, cx) {
                                this.save_tag_editor();
                                window.focus(&this.root_focus, cx);
                            }
                        }),
                        cx,
                    ))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .justify_end()
                            .gap(px(8.0))
                            .pt(px(6.0))
                            .child(action_button(
                                "tag-edit-cancel",
                                "Cancel",
                                ActionKind::Quiet,
                                &theme,
                                true,
                                cx,
                                |this, _| this.editing_track = None,
                            ))
                            .child(action_button(
                                "tag-edit-save",
                                "Save Tags",
                                ActionKind::Primary,
                                &theme,
                                true,
                                cx,
                                |this, _| this.save_tag_editor(),
                            )),
                    );

                el.child(
                    div()
                        .id("tag-edit-backdrop")
                        .absolute()
                        .inset_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(gpui_color(colors.background.with_alpha(0.65)))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.editing_track = None;
                            window.focus(&this.root_focus, cx);
                            cx.notify();
                        }))
                        .child(
                            div()
                                .id("tag-edit-stop-prop")
                                .on_click(cx.listener(|_, _, _, cx| {
                                    cx.stop_propagation();
                                }))
                                .child(modal),
                        ),
                )
            })
            .when(!self.toasts.is_empty(), |el| {
                let mut stack = div()
                    .id("toast-stack")
                    .absolute()
                    .right(px(20.0))
                    .bottom(px(92.0))
                    .flex()
                    .flex_col()
                    .gap(px(8.0));
                for toast in &self.toasts {
                    let tid = toast.id;
                    let accent = tone_color(&theme, toast.tone);
                    stack = stack.child(
                        div()
                            .id(SharedString::from(format!("toast-{tid}")))
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap(px(10.0))
                            .w(px(320.0))
                            .px(px(14.0))
                            .py(px(11.0))
                            .rounded(px(8.0))
                            .bg(gpui_color(colors.popover))
                            .border(px(1.0))
                            .border_color(gpui_color(colors.border))
                            .border_l(px(3.0))
                            .border_color(gpui_color(accent))
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.toasts.retain(|t| t.id != tid);
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .flex_grow(1.0)
                                    .min_w(px(0.0))
                                    .text_size(px(12.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(gpui_color(colors.foreground))
                                    .child(SharedString::from(toast.message.clone())),
                            )
                            .child(
                                div()
                                    .text_size(px(13.0))
                                    .text_color(gpui_color(colors.muted_foreground))
                                    .child("×"),
                            ),
                    );
                }
                el.child(stack)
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

fn windowing_mode_from_env(
    windowing: Option<&str>,
    force_x11: Option<&str>,
    force_wayland: Option<&str>,
) -> Option<&'static str> {
    match windowing.map(str::trim).map(str::to_ascii_lowercase).as_deref() {
        Some("x11") => Some("x11"),
        Some("wayland") => Some("wayland"),
        _ => {
            if force_x11.is_some_and(|value| value.trim() == "1") {
                Some("x11")
            } else if force_wayland.is_some_and(|value| value.trim() == "1") {
                Some("wayland")
            } else {
                None
            }
        }
    }
}

#[cfg(target_os = "linux")]
fn wayland_display_connectable(
    display: &std::ffi::OsStr,
    runtime_dir: Option<&std::ffi::OsStr>,
) -> bool {
    if display.is_empty() {
        return false;
    }
    let display = PathBuf::from(display);
    let socket = if display.is_absolute() {
        display
    } else {
        let Some(dir) = runtime_dir.filter(|dir| !dir.is_empty()) else {
            return false;
        };
        PathBuf::from(dir).join(display)
    };
    std::os::unix::net::UnixStream::connect(socket).is_ok()
}

#[cfg(target_os = "linux")]
fn configure_linux_windowing() {
    let windowing = std::env::var("SONARIUM_WINDOWING").ok();
    let force_x11 = std::env::var("SONARIUM_FORCE_X11").ok();
    let force_wayland = std::env::var("SONARIUM_FORCE_WAYLAND").ok();
    match windowing_mode_from_env(
        windowing.as_deref(),
        force_x11.as_deref(),
        force_wayland.as_deref(),
    ) {
        Some("x11") => {
            std::env::remove_var("WAYLAND_DISPLAY");
            std::env::remove_var("WAYLAND_SOCKET");
        }
        Some("wayland") => {
            std::env::remove_var("DISPLAY");
        }
        _ => {
            let wayland_ok = std::env::var_os("WAYLAND_SOCKET")
                .filter(|value| !value.is_empty())
                .is_some()
                || (std::env::var_os("WAYLAND_DISPLAY")
                    .filter(|value| !value.is_empty())
                    .is_some_and(|display| {
                        wayland_display_connectable(
                            &display,
                            std::env::var_os("XDG_RUNTIME_DIR").as_deref(),
                        )
                    }));
            if !wayland_ok
                && std::env::var_os("DISPLAY")
                    .filter(|value| !value.is_empty())
                    .is_some()
            {
                std::env::remove_var("WAYLAND_DISPLAY");
                std::env::remove_var("WAYLAND_SOCKET");
            }
        }
    }
}

#[cfg(not(target_os = "linux"))]
fn configure_linux_windowing() {}

fn window_icon() -> Option<std::sync::Arc<image::RgbaImage>> {
    let bytes = include_bytes!("../assets/sonarium-logo.png");
    image::load_from_memory(bytes)
        .ok()
        .map(|logo| std::sync::Arc::new(logo.thumbnail(128, 128).to_rgba8()))
}

fn main() {
    configure_linux_windowing();
    application().run(|cx: &mut App| {
        let bounds = Bounds::centered(None, gpui::size(px(1180.0), px(800.0)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("Sonarium".into()),
                    ..Default::default()
                }),
                app_id: Some("com.sonarium.desktop".to_string()),
                window_min_size: Some(gpui::size(px(880.0), px(600.0))),
                icon: window_icon(),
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
    fn windowing_override_accepts_new_and_legacy_env() {
        assert_eq!(windowing_mode_from_env(Some(" X11 "), None, None), Some("x11"));
        assert_eq!(
            windowing_mode_from_env(Some("wayland"), Some("1"), None),
            Some("wayland")
        );
        assert_eq!(windowing_mode_from_env(None, Some("1"), None), Some("x11"));
        assert_eq!(
            windowing_mode_from_env(None, None, Some("1")),
            Some("wayland")
        );
        assert_eq!(windowing_mode_from_env(None, Some("0"), None), None);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn stale_wayland_socket_is_not_considered_connectable() {
        let dir = tempfile::tempdir().unwrap();
        let stale = dir.path().join("wayland-stale");
        std::fs::write(&stale, b"not a socket").unwrap();
        assert!(!wayland_display_connectable(
            stale.as_os_str(),
            Some(dir.path().as_os_str())
        ));
        assert!(!wayland_display_connectable(
            std::ffi::OsStr::new("missing-wayland"),
            Some(dir.path().as_os_str())
        ));
        let listener = std::os::unix::net::UnixListener::bind(dir.path().join("wayland-live")).unwrap();
        assert!(wayland_display_connectable(
            std::ffi::OsStr::new("wayland-live"),
            Some(dir.path().as_os_str())
        ));
        drop(listener);
    }

    #[test]
    fn stale_online_results_are_ignored() {
        assert!(online_results_are_current(0, 4));
        assert!(online_results_are_current(4, 4));
        assert!(!online_results_are_current(3, 4));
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
