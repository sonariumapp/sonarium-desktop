//! Sonarium GPUI desktop shell (native desktop architecture).
//!
//! A real native music player shell: local library scanning, native audio
//! playback through rodio, search, playlists, favorites, history-safe local
//! persistence and declarative plugin UI documents. No webview, React, HTML or
//! DOM is involved; theme tokens come from the shared `sonarium-themes` crate
//! and native plugins from `sonarium-plugins`.

mod discord;
mod library;
mod player;

use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use gpui::{
    div, hsla, img, linear_color_stop, linear_gradient, prelude::*, px, relative, rgba, svg, App,
    Bounds, BoxShadow, Context, FocusHandle, FontWeight, KeyDownEvent, MouseButton, ObjectFit,
    SharedString, Window, WindowBounds, WindowOptions,
};
use gpui_platform::application;
use library::{AlbumGroup, Playlist, Track};
use player::AudioEngine;
use sonarium_plugin_ui::{
    ActionKind, InputKind, TextEmphasis, Tone, UiActionEvent, UiListItem, UiNode,
};
use sonarium_plugins::{core_plugins, NativePlugin, PluginEffect};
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
            View::Plugins => ICON_PLUGINS,
            View::Settings => ICON_SETTINGS,
        }
    }
}

// Hand-coded monochrome SVG icons. GPUI renders SVG alpha masks tinted by the
// element's text color, so every icon follows the active theme palette.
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

struct SonariumApp {
    plugins: Vec<Box<dyn NativePlugin>>,
    selected_plugin: usize,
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
    search_focus: FocusHandle,
    data_dir: PathBuf,
    music_dirs: Vec<PathBuf>,
    status_message: String,
    discord: discord::DiscordPresence,
}

impl SonariumApp {
    fn new(cx: &mut Context<Self>) -> Self {
        let theme_file = ThemeFile::parse(THEME_JSON).expect("embedded theme is valid");
        let theme = theme_file
            .resolve(ThemeMode::Dark)
            .expect("embedded dark theme resolves");
        let data_dir = library::data_dir();
        let music_dirs = library::music_dirs();
        let library = library::scan_library(&music_dirs);
        let favorites = library::load_favorites(&data_dir);
        let playlists = library::load_playlists(&data_dir);
        let volume = library::load_volume(&data_dir);
        let status_message = if music_dirs.is_empty() {
            "No ~/Music folder found — add audio files to ~/Music and rescan".to_string()
        } else {
            format!(
                "Library ready · {} tracks from {}",
                library.len(),
                music_dirs
                    .iter()
                    .map(|path| path.display().to_string())
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        };
        let discord_enabled = library::load_discord_enabled(&data_dir);
        let mut app = Self {
            plugins: core_plugins(),
            selected_plugin: 0,
            theme,
            theme_mode: ThemeMode::Dark,
            effect_log: Vec::new(),
            view: View::Home,
            library,
            favorites,
            playlists,
            queue: Vec::new(),
            queue_pos: 0,
            current_track: None,
            playing: false,
            engine: AudioEngine::new(),
            volume,
            search_query: String::new(),
            search_focus: cx.focus_handle(),
            data_dir,
            music_dirs,
            status_message,
            discord: discord::DiscordPresence::new(discord_enabled),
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
                if this.playing {
                    if this.engine.is_finished() {
                        this.advance_internal(false);
                    }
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
        let values: BTreeMap<String, serde_json::Value> = plugin.document().input_values();
        let event = UiActionEvent {
            view_id: "settings".into(),
            node_id,
            item_id,
            action: action.clone(),
            values,
        };
        match plugin.handle(&event) {
            Ok(update) => {
                for effect in update.effects {
                    match effect {
                        PluginEffect::SaveSettings { plugin_id, .. } => {
                            self.effect_log.push(format!("save settings: {plugin_id}"));
                        }
                        PluginEffect::Command {
                            plugin_id, method, ..
                        } => {
                            self.effect_log
                                .push(format!("command: {plugin_id}/{method}"));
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

    fn play_list(&mut self, indices: Vec<usize>, start: usize) {
        if indices.is_empty() {
            return;
        }
        self.queue = indices;
        let start = start.min(self.queue.len() - 1);
        self.play_queue_pos(start);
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
        if !self.queue.is_empty() {
            let next = (self.queue_pos + 1) % self.queue.len();
            self.play_queue_pos(next);
        }
    }

    fn previous_track(&mut self) {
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
        let file = ThemeFile::parse(THEME_JSON).expect("embedded theme is valid");
        if let Ok(theme) = file.resolve(self.theme_mode) {
            self.theme = theme;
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

/// Cover art: real embedded artwork when available, otherwise a hand-built
/// tinted gradient square with geometric shapes and the title initial.
/// No generated imagery, no external files.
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
    let play_id = SharedString::from(format!("play-{row_key}-{number}-{track_index}"));
    let fav_id = SharedString::from(format!("fav-{row_key}-{number}-{track_index}"));
    let active = current;
    let show_pause = current && playing;
    let title_color = if active {
        mix(colors.primary, colors.foreground, 0.62)
    } else {
        colors.foreground
    };
    let play_background = if active {
        colors.primary
    } else {
        mix(colors.card, colors.foreground, 0.08)
    };
    let play_icon = icon(
        if show_pause { ICON_PAUSE } else { ICON_PLAY },
        14.0,
        colors.primary_foreground,
    );
    let play_button = square_button(
        play_id,
        play_icon,
        44.0,
        44.0,
        Some(play_background),
        colors.primary.with_alpha(0.7),
        true,
        cx,
        move |this, _| {
            if this.current_track == Some(track_index) {
                this.toggle_playback();
            } else {
                this.play_list(queue.clone(), queue_pos);
            }
        },
    );
    let heart_color = if favorite {
        mix(colors.primary, colors.foreground, 0.5)
    } else {
        colors.muted_foreground
    };
    let heart_button = square_button(
        fav_id,
        icon(
            if favorite {
                ICON_HEART_FILLED
            } else {
                ICON_HEART
            },
            18.0,
            heart_color,
        ),
        44.0,
        44.0,
        None,
        colors.primary.with_alpha(0.7),
        true,
        cx,
        move |this, _| this.toggle_favorite(track_index),
    );

    div()
        .id(row_id)
        .flex()
        .flex_row()
        .items_center()
        .gap(px(14.0))
        .px(px(8.0))
        .py(px(4.0))
        .rounded(px(8.0))
        .bg(gpui_color(if active {
            colors.popover
        } else {
            colors.background
        }))
        .child(play_button)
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
                        .text_color(gpui_color(title_color))
                        .child(SharedString::from(track.title.clone())),
                )
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(gpui_color(colors.muted_foreground))
                        .child(SharedString::from(track.artist.clone())),
                ),
        )
        .child(
            div()
                .w(px(54.0))
                .text_size(px(13.0))
                .text_color(gpui_color(colors.muted_foreground))
                .child(SharedString::from(library::format_duration(
                    track.duration_ms,
                ))),
        )
        .child(heart_button)
        .into_any_element()
}

fn render_sidebar(
    app: &SonariumApp,
    theme: &Theme,
    cx: &mut Context<SonariumApp>,
) -> gpui::AnyElement {
    let colors = &theme.colors;
    let mut sidebar = div()
        .flex()
        .flex_col()
        .w(px(104.0))
        .h_full()
        .flex_shrink_0()
        .px(px(8.0))
        .py(px(16.0))
        .gap(px(6.0))
        .rounded(px(16.0))
        .bg(gpui_color(colors.card))
        .border(px(1.0))
        .border_color(gpui_color(colors.border));

    sidebar = sidebar.child(
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(6.0))
            .pb(px(10.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(30.0))
                    .rounded(px(9.0))
                    .bg(gpui_color(colors.primary))
                    .text_size(px(17.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(gpui_color(colors.primary_foreground))
                    .child("S"),
            )
            .child(
                div()
                    .text_size(px(10.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(gpui_color(colors.muted_foreground))
                    .child("SONARIUM"),
            ),
    );

    let nav_item = |view: View| -> gpui::AnyElement {
        let selected = app.view == view;
        let foreground = if selected {
            mix(colors.primary, colors.foreground, 0.62)
        } else {
            colors.sidebar_left_foreground
        };
        let background = if selected {
            mix(colors.card, colors.primary, 0.28)
        } else {
            colors.card
        };
        let border = if selected {
            colors.primary.with_alpha(0.7)
        } else {
            colors.card.with_alpha(0.0)
        };
        let id = SharedString::from(format!("nav-{}", view.label().to_ascii_lowercase()));
        div()
            .id(id)
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(4.0))
            .min_h(px(58.0))
            .flex_shrink_0()
            .px(px(2.0))
            .py(px(6.0))
            .rounded(px(12.0))
            .border(px(1.0))
            .border_color(gpui_color(border))
            .bg(gpui_color(background))
            .cursor_pointer()
            .child(icon(view.icon_svg(), 22.0, foreground))
            .child(
                div()
                    .text_size(px(13.0))
                    .font_weight(if selected {
                        FontWeight::BOLD
                    } else {
                        FontWeight::MEDIUM
                    })
                    .text_color(gpui_color(foreground))
                    .child(SharedString::from(view.label())),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.set_view(view);
                cx.notify();
            }))
            .into_any_element()
    };

    for view in [
        View::Home,
        View::Search,
        View::Library,
        View::Albums,
        View::Favorites,
        View::Playlists,
    ] {
        sidebar = sidebar.child(nav_item(view));
    }
    sidebar = sidebar.child(div().flex_grow(1.0).min_h(px(6.0)));
    for view in [View::Plugins, View::Settings] {
        sidebar = sidebar.child(nav_item(view));
    }
    sidebar.into_any_element()
}

fn render_header(
    app: &SonariumApp,
    theme: &Theme,
    cx: &mut Context<SonariumApp>,
) -> gpui::AnyElement {
    let colors = &theme.colors;
    let stats = format!(
        "{} tracks · {} albums",
        app.library.len(),
        library::album_groups(&app.library).len()
    );
    let placeholder = app.search_query.is_empty();
    let query_text = if placeholder {
        "Search titles, artists, albums".to_string()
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
        .w(px(320.0))
        .h(px(44.0))
        .px(px(12.0))
        .flex_shrink_0()
        .rounded(px(8.0))
        .bg(gpui_color(colors.input))
        .border(px(1.0))
        .border_color(gpui_color(colors.border))
        .track_focus(&app.search_focus)
        .cursor_pointer()
        .child(icon(ICON_SEARCH, 16.0, colors.muted_foreground))
        .child(
            div()
                .flex_grow(1.0)
                .min_w(px(0.0))
                .text_size(px(14.0))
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
            this.handle_search_key(event);
            cx.notify();
        }));
    if !app.search_query.is_empty() {
        search_box = search_box.child(
            div()
                .id("header-search-clear")
                .px(px(6.0))
                .py(px(2.0))
                .rounded(px(4.0))
                .bg(gpui_color(colors.popover))
                .text_color(gpui_color(colors.muted_foreground))
                .text_size(px(12.0))
                .cursor_pointer()
                .child("×")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.search_query.clear();
                    cx.notify();
                })),
        );
    }

    div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .w_full()
        .child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(16.0))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_baseline()
                        .flex_wrap()
                        .gap(px(14.0))
                        .min_w(px(0.0))
                        .flex_grow(1.0)
                        .child(
                            div()
                                .text_size(px(32.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(gpui_color(colors.foreground))
                                .child(SharedString::from(app.view.label())),
                        )
                        .child(
                            div()
                                .text_size(px(14.0))
                                .text_color(gpui_color(colors.muted_foreground))
                                .child(SharedString::from(stats)),
                        ),
                )
                .child(search_box),
        )
        .child(
            div()
                .text_size(px(11.0))
                .text_color(gpui_color(colors.muted_foreground))
                .child(SharedString::from(app.status_message.clone())),
        )
        .into_any_element()
}

fn render_track_rows(
    app: &SonariumApp,
    theme: &Theme,
    indices: &[usize],
    row_key: &str,
    cx: &mut Context<SonariumApp>,
) -> gpui::AnyElement {
    let queue = indices.to_vec();
    let mut list = div().flex().flex_col().gap(px(4.0));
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
    let album_name = album.album.clone();
    let artist_name = album.artist.clone();
    div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .w(px(160.0))
        .child(
            div()
                .id(SharedString::from(format!(
                    "album-{}-{}",
                    album.album, album.artist
                )))
                .relative()
                .cursor_pointer()
                .child(cover_art(theme, &album.album, 160.0, accent, artwork))
                .child(
                    div()
                        .absolute()
                        .right(px(8.0))
                        .bottom(px(8.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(44.0))
                        .rounded(px(8.0))
                        .bg(gpui_color(colors.background))
                        .border(px(1.0))
                        .border_color(gpui_color(accent.with_alpha(0.7)))
                        .child(icon(ICON_PLAY, 14.0, colors.foreground)),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.play_album(&album_name, &artist_name);
                    cx.notify();
                })),
        )
        .child(
            div()
                .text_size(px(14.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(gpui_color(colors.foreground))
                .child(SharedString::from(album.album.clone())),
        )
        .child(
            div()
                .text_size(px(13.0))
                .text_color(gpui_color(colors.muted_foreground))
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
    let album_groups = library::album_groups(&app.library);
    let recent = app.recent_indices();
    let recent_take: Vec<usize> = recent.iter().take(6).copied().collect();
    let mut content = div().flex().flex_col().gap(px(28.0));

    if let Some(&newest_index) = recent.first() {
        let newest = &app.library[newest_index];
        let accent = album_accent(theme, &newest.album);
        let hero_album = newest.album.clone();
        let hero_artist = newest.artist.clone();
        let play_album = hero_album.clone();
        let play_artist = hero_artist.clone();
        let shuffle_album = hero_album.clone();
        let shuffle_artist = hero_artist.clone();
        let hero_top = mix(colors.primary, colors.background, 0.72);
        let hero_bottom = mix(colors.background, colors.card, 0.55);
        let hero = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(px(28.0))
            .p(px(24.0))
            .rounded(px(10.0))
            .bg(linear_gradient(
                115.0,
                linear_color_stop(gpui_color(hero_top), 0.0),
                linear_color_stop(gpui_color(hero_bottom), 1.0),
            ))
            .child(cover_art(theme, &newest.album, 176.0, accent, newest.artwork_path.as_deref()))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_grow(1.0)
                    .flex_basis(px(320.0))
                    .min_w(px(0.0))
                    .gap(px(10.0))
                    .child(
                        div()
                            .text_size(px(14.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(gpui_color(mix(colors.primary, colors.foreground, 0.62)))
                            .child("Recently added"),
                    )
                    .child(
                        div()
                            .text_size(px(30.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(gpui_color(colors.foreground))
                            .child(SharedString::from(hero_album)),
                    )
                    .child(
                        div()
                            .text_size(px(15.0))
                            .text_color(gpui_color(mix(
                                colors.muted_foreground,
                                colors.foreground,
                                0.4,
                            )))
                            .child(SharedString::from(hero_artist)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(10.0))
                            .pt(px(6.0))
                            .child(hero_button(
                                "home-play",
                                "Play",
                                Some(ICON_PLAY),
                                true,
                                theme,
                                true,
                                cx,
                                move |this, _| this.play_album(&play_album, &play_artist),
                            ))
                            .child(hero_button(
                                "home-shuffle",
                                "Shuffle",
                                None,
                                false,
                                theme,
                                true,
                                cx,
                                move |this, _| this.shuffle_album(&shuffle_album, &shuffle_artist),
                            )),
                    ),
            );
        content = content.child(hero);
    }

    content = content.child(
        div()
            .flex()
            .flex_row()
            .flex_wrap()
            .gap(px(12.0))
            .child(stat_card(
                "Tracks",
                app.library.len().to_string(),
                colors.accent_cyan,
                theme,
            ))
            .child(stat_card(
                "Albums",
                album_groups.len().to_string(),
                colors.accent_purple,
                theme,
            ))
            .child(stat_card(
                "Favorites",
                app.favorites_indices().len().to_string(),
                mix(colors.primary, colors.foreground, 0.35),
                theme,
            ))
            .child(stat_card(
                "Playlists",
                app.playlists.len().to_string(),
                colors.accent_green,
                theme,
            )),
    );

    if !recent_take.is_empty() {
        content = content.child(render_track_rows(app, theme, &recent_take, "recent", cx));
    } else {
        content = content.child(
            info_card(theme)
                .child(
                    div()
                        .text_size(px(15.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(gpui_color(colors.foreground))
                        .child("Your library is empty"),
                )
                .child(
                    div()
                        .text_size(px(13.0))
                        .text_color(gpui_color(colors.muted_foreground))
                        .child(
                            "Add FLAC, MP3, WAV, OGG or M4A files to ~/Music, then rescan from Settings.",
                        ),
                )
                .child(action_button(
                    "home-rescan",
                    "Rescan library",
                    ActionKind::Primary,
                    theme,
                    true,
                    cx,
                    |this, _| this.rescan(),
                )),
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
    if query.is_empty() {
        content = content.child(
            info_card(theme)
                .child(
                    div()
                        .text_size(px(15.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(gpui_color(colors.foreground))
                        .child("Search your library"),
                )
                .child(
                    div()
                        .text_size(px(13.0))
                        .text_color(gpui_color(colors.muted_foreground))
                        .child("Start typing in the search box above. Press Enter to play the first match."),
                ),
        );
        return content.into_any_element();
    }
    let results = app.filtered_indices();
    content = content.child(
        div()
            .text_size(px(13.0))
            .text_color(gpui_color(colors.muted_foreground))
            .child(SharedString::from(format!(
                "{} result{} for “{}”",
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
                    .child("No tracks matched. Try a different artist, album or title."),
            ),
        );
    } else {
        content = content.child(render_track_rows(app, theme, &results, "search", cx));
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
            .child(action_button(
                "playlist-save-queue",
                format!("Save queue as playlist ({})", app.queue.len()),
                ActionKind::Primary,
                theme,
                !app.queue.is_empty(),
                cx,
                |this, _| this.save_queue_as_playlist(),
            )),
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
        let mut saved = div().flex().flex_col().gap(px(8.0));
        for playlist in &app.playlists {
            let playlist_id_for_play = playlist.id.clone();
            let playlist_id_for_delete = playlist.id.clone();
            saved = saved.child(
                div()
                    .id(SharedString::from(format!("playlist-row-{}", playlist.id)))
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(px(16.0))
                    .px(px(16.0))
                    .py(px(12.0))
                    .rounded(px(10.0))
                    .bg(gpui_color(colors.card))
                    .border(px(theme.border_width))
                    .border_color(gpui_color(colors.border))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(3.0))
                            .child(
                                div()
                                    .text_size(px(15.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(gpui_color(colors.card_foreground))
                                    .child(SharedString::from(playlist.name.clone())),
                            )
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(gpui_color(colors.muted_foreground))
                                    .child(SharedString::from(format!(
                                        "{} tracks",
                                        playlist.tracks.len()
                                    ))),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap(px(8.0))
                            .child(action_button(
                                SharedString::from(format!("play-playlist-{}", playlist.id)),
                                "Play",
                                ActionKind::Secondary,
                                theme,
                                !playlist.tracks.is_empty(),
                                cx,
                                move |this, _| this.play_playlist(&playlist_id_for_play),
                            ))
                            .child(action_button(
                                SharedString::from(format!("delete-playlist-{}", playlist.id)),
                                "Delete",
                                ActionKind::Quiet,
                                theme,
                                true,
                                cx,
                                move |this, _| this.delete_playlist(&playlist_id_for_delete),
                            )),
                    ),
            );
        }
        content = content.child(saved);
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
    let mut content = div().flex().flex_col().gap(px(20.0));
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
                cx.notify();
            }));
        tabs = tabs.child(tab);
    }
    content = content.child(tabs);

    if let Some(plugin) = app.plugins.get(app.selected_plugin) {
        let info = plugin.info();
        let document = plugin.document().clone();
        let header_text = format!("{}\n{}", info.display_name, info.description);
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
        let _ = header_text;
        for node in &document.body {
            content = content.child(render_node(node, theme, cx));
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
    content = content.child(
        settings_card("Appearance", theme)
            .child(settings_line(
                "Theme",
                &format!("{} · {}", theme.name, mode_label),
                theme,
            ))
            .child(swatch_row)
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
            )),
    );

    content = content.child(
        settings_card("About", theme)
            .child(settings_line("Sonarium GPUI", "0.1.0", theme))
            .child(settings_line("UI", "Native GPUI · no webview", theme))
            .child(settings_line("Audio", "rodio + symphonia decoders", theme))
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
    let title = current
        .map(|track| track.title.clone())
        .unwrap_or_else(|| "Nothing playing".to_string());
    let artist = current
        .map(|track| track.artist.clone())
        .unwrap_or_else(|| "Choose a track from your library".to_string());
    let cover_title = current
        .map(|track| track.album.clone())
        .unwrap_or_else(|| "Sonarium".to_string());
    let accent = current
        .map(|track| album_accent(theme, &track.album))
        .unwrap_or(colors.primary);
    let total_ms = current.map(|track| track.duration_ms).unwrap_or(0);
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

    let left = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(12.0))
        .flex_grow(1.0)
        .flex_basis(px(200.0))
        .min_w(px(0.0))
        .child(cover_art(theme, &cover_title, 52.0, accent, current.and_then(|t| t.artwork_path.as_deref())))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(3.0))
                .min_w(px(0.0))
                .flex_grow(1.0)
                .child(
                    div()
                        .text_size(px(14.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(gpui_color(colors.bottombar_foreground))
                        .child(SharedString::from(title)),
                )
                .child(
                    div()
                        .text_size(px(13.0))
                        .text_color(gpui_color(colors.muted_foreground))
                        .child(SharedString::from(artist)),
                ),
        )
        .when_some(current_index, |element, index| {
            element.child(square_button(
                "player-favorite",
                icon(
                    if favorite {
                        ICON_HEART_FILLED
                    } else {
                        ICON_HEART
                    },
                    18.0,
                    heart_color,
                ),
                36.0,
                36.0,
                None,
                colors.primary.with_alpha(0.7),
                true,
                cx,
                move |this, _| this.toggle_favorite(index),
            ))
        });

    let center = div()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(6.0))
        .flex_grow(2.0)
        .flex_basis(px(320.0))
        .min_w(px(0.0))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(square_button(
                    "player-prev",
                    icon(ICON_PREV, 18.0, colors.foreground),
                    44.0,
                    44.0,
                    None,
                    colors.primary.with_alpha(0.7),
                    !app.queue.is_empty(),
                    cx,
                    |this, _| this.previous_track(),
                ))
                .child(square_button(
                    "player-toggle",
                    icon(
                        if app.playing { ICON_PAUSE } else { ICON_PLAY },
                        18.0,
                        colors.primary_foreground,
                    ),
                    56.0,
                    44.0,
                    Some(colors.primary),
                    colors.primary.with_alpha(0.7),
                    current.is_some() || !app.library.is_empty(),
                    cx,
                    |this, _| this.toggle_playback(),
                ))
                .child(square_button(
                    "player-next",
                    icon(ICON_NEXT, 18.0, colors.foreground),
                    44.0,
                    44.0,
                    None,
                    colors.primary.with_alpha(0.7),
                    !app.queue.is_empty(),
                    cx,
                    |this, _| this.next_track(),
                )),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(10.0))
                .w_full()
                .max_w(px(460.0))
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(gpui_color(colors.muted_foreground))
                        .child(SharedString::from(library::format_duration(pos_ms))),
                )
                .child(
                    div()
                        .flex_grow(1.0)
                        .h(px(4.0))
                        .rounded(px(2.0))
                        .bg(gpui_color(colors.border))
                        .child(
                            div()
                                .h(px(4.0))
                                .rounded(px(2.0))
                                .w(relative(ratio))
                                .bg(gpui_color(colors.primary)),
                        ),
                )
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(gpui_color(colors.muted_foreground))
                        .child(SharedString::from(library::format_duration(total_ms))),
                ),
        );

    let right = div()
        .flex()
        .flex_row()
        .items_center()
        .justify_end()
        .gap(px(8.0))
        .flex_grow(1.0)
        .flex_basis(px(200.0))
        .min_w(px(0.0))
        .child(icon(ICON_VOLUME, 18.0, colors.muted_foreground))
        .child(
            div()
                .id("player-volume-down")
                .flex()
                .items_center()
                .justify_center()
                .size(px(26.0))
                .rounded(px(6.0))
                .border(px(1.0))
                .border_color(gpui_color(colors.border))
                .text_size(px(14.0))
                .text_color(gpui_color(colors.muted_foreground))
                .cursor_pointer()
                .child("−")
                .on_click(cx.listener(|this, _, _, cx| {
                    let volume = this.volume - 0.05;
                    this.set_volume(volume);
                    cx.notify();
                })),
        )
        .child(
            div()
                .w(px(100.0))
                .h(px(4.0))
                .rounded(px(2.0))
                .bg(gpui_color(colors.border))
                .child(
                    div()
                        .h(px(4.0))
                        .rounded(px(2.0))
                        .w(relative(app.volume.clamp(0.0, 1.0)))
                        .bg(gpui_color(colors.primary)),
                ),
        )
        .child(
            div()
                .id("player-volume-up")
                .flex()
                .items_center()
                .justify_center()
                .size(px(26.0))
                .rounded(px(6.0))
                .border(px(1.0))
                .border_color(gpui_color(colors.border))
                .text_size(px(14.0))
                .text_color(gpui_color(colors.muted_foreground))
                .cursor_pointer()
                .child("+")
                .on_click(cx.listener(|this, _, _, cx| {
                    let volume = this.volume + 0.05;
                    this.set_volume(volume);
                    cx.notify();
                })),
        )
        .child(
            div()
                .w(px(38.0))
                .text_size(px(12.0))
                .text_color(gpui_color(colors.muted_foreground))
                .child(SharedString::from(format!(
                    "{}%",
                    (app.volume * 100.0).round() as i32
                ))),
        );

    div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(20.0))
        .mx(px(16.0))
        .mb(px(4.0))
        .px(px(16.0))
        .py(px(12.0))
        .rounded(px(10.0))
        .bg(gpui_color(colors.popover))
        .border(px(1.0))
        .border_color(gpui_color(colors.border))
        .shadow(vec![BoxShadow::new(
            px(0.0),
            px(12.0),
            hsla(0.0, 0.0, 0.0, 0.45),
        )
        .blur_radius(px(32.0))])
        .child(left)
        .child(center)
        .child(right)
        .into_any_element()
}

fn render_node(node: &UiNode, theme: &Theme, cx: &mut Context<SonariumApp>) -> gpui::AnyElement {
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
                container = container.child(render_node(child, theme, cx));
            }
            container.into_any_element()
        }
        UiNode::Row { children, .. } => {
            let mut row = div().flex().flex_row().flex_wrap().gap_2().items_center();
            for child in children {
                row = row.child(render_node(child, theme, cx));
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
            let _ = (id, disabled);
            let shown = match input {
                InputKind::Toggle => {
                    if value
                        .as_ref()
                        .and_then(|value| value.as_bool())
                        .unwrap_or(false)
                    {
                        "On".to_string()
                    } else {
                        "Off".to_string()
                    }
                }
                InputKind::Select => value
                    .as_ref()
                    .and_then(|value| value.as_str())
                    .and_then(|current| {
                        options
                            .iter()
                            .find(|option| option.value == current)
                            .map(|option| option.label.clone())
                    })
                    .unwrap_or_default(),
                InputKind::Password => "••••••••".to_string(),
                _ => value
                    .as_ref()
                    .and_then(|value| value.as_str())
                    .map(str::to_string)
                    .unwrap_or_default(),
            };
            let is_empty = shown.is_empty();
            let display = if is_empty {
                placeholder.clone().unwrap_or_default()
            } else {
                shown
            };
            let text_color = if is_empty {
                colors.muted_foreground
            } else {
                colors.input_foreground
            };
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
                    .px_3()
                    .py_2()
                    .rounded(px(theme.radii.md))
                    .bg(gpui_color(colors.input))
                    .border(px(theme.border_width))
                    .border_color(gpui_color(if error.is_some() {
                        colors.accent_red
                    } else {
                        colors.border
                    }))
                    .text_color(gpui_color(text_color))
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

impl Render for SonariumApp {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme.clone();
        let colors = &theme.colors;

        let sidebar = render_sidebar(self, &theme, cx);
        let header = render_header(self, &theme, cx);
        let player_bar = render_player_bar(self, &theme, cx);

        let body: gpui::AnyElement = match self.view {
            View::Home => render_home(self, &theme, cx),
            View::Search => render_search(self, &theme, cx),
            View::Library => render_library(self, &theme, cx),
            View::Albums => render_albums(self, &theme, cx),
            View::Favorites => render_favorites(self, &theme, cx),
            View::Playlists => render_playlists(self, &theme, cx),
            View::Plugins => render_plugins(self, &theme, cx),
            View::Settings => render_settings(self, &theme, cx),
        };

        div()
            .flex()
            .flex_row()
            .size_full()
            .pt(px(12.0))
            .pb(px(12.0))
            .pl(px(12.0))
            .bg(gpui_color(colors.background))
            .text_color(gpui_color(colors.foreground))
            .child(sidebar)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_grow(1.0)
                    .min_w(px(0.0))
                    .h_full()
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
                                    .gap(px(28.0))
                                    .w_full()
                                    .px(px(32.0))
                                    .pt(px(20.0))
                                    .pb(px(24.0))
                                    .child(header)
                                    .child(body),
                            ),
                    )
                    .child(player_bar),
            )
    }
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
}
