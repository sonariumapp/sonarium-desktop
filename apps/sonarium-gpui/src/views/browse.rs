use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use gpui::{
    div, linear_color_stop, linear_gradient, prelude::*, px, Context, FontWeight, KeyDownEvent,
    MouseButton, SharedString,
};
use sonarium_plugin_ui::ActionKind;
use sonarium_themes::Theme;

use super::*;
use crate::icons::*;
use crate::{library, shuffle, SonariumApp, SortBy, TrackMenuTarget, View};

pub(crate) fn render_home(
    app: &SonariumApp,
    theme: &Theme,
    cx: &mut Context<SonariumApp>,
) -> gpui::AnyElement {
    let colors = &theme.colors;
    let hover_bg = mix(colors.card, colors.foreground, 0.08);
    let album_groups = &app.cached_albums;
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

pub(crate) fn render_search(
    app: &SonariumApp,
    theme: &Theme,
    cx: &mut Context<SonariumApp>,
) -> gpui::AnyElement {
    let colors = &theme.colors;
    let query = app.search_query.trim().to_string();
    let mut content = div().flex().flex_col().gap(px(16.0));
    let offline = !app.online && !app.strict_offline;
    let network_allowed = app.network_allowed();
    if query.is_empty() && app.online_results.is_empty() {
        content = content.child(
            info_card(theme)
                .child(
                    div()
                        .text_size(px(15.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(gpui_color(colors.foreground))
                        .child(if network_allowed {
                            "Search library & online streams"
                        } else {
                            "Search your offline library"
                        }),
                )
                .child(
                    div()
                        .text_size(px(13.0))
                        .text_color(gpui_color(colors.muted_foreground))
                        .child(if network_allowed {
                            "Start typing in the search box above to filter local tracks or stream from YouTube, archive.org and Monochrome."
                        } else if app.strict_offline {
                            "Strict offline mode is on — searching local library, downloads, favorites and playlists only."
                        } else {
                            "You're offline — searching local library, downloads, favorites and playlists. Online search will resume when you reconnect."
                        }),
                ),
        );
        return content.into_any_element();
    }

    if !network_allowed {
        content = content.child(
            info_card(theme).child(
                div()
                    .text_size(px(13.0))
                    .text_color(gpui_color(colors.muted_foreground))
                    .child(if app.strict_offline {
                        "Strict offline mode is on — showing local library, downloads, favorites and playlists only."
                    } else {
                        "You're offline — showing local library, downloads, favorites and playlists. Online search will resume when you reconnect."
                    }),
            ),
        );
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
                    "search-online-unified",
                    if app.online_searching {
                        "Searching online…"
                    } else if app.strict_offline {
                        "Strict Offline — Local Only"
                    } else if offline {
                        "Offline — Local Search Only"
                    } else {
                        "Search Online"
                    },
                    ActionKind::Primary,
                    theme,
                    !app.online_searching && network_allowed,
                    cx,
                    |this, _| this.search_online(),
                )),
        );

        let results = if network_allowed {
            app.filtered_indices()
        } else {
            app.offline_filtered_indices()
        };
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
            let empty_note = if network_allowed {
                "No local tracks matched. Press Enter or click Search Online above to stream from YouTube, archive.org & Monochrome."
            } else if app.strict_offline {
                "No local tracks matched. Strict offline mode blocks online search."
            } else {
                "No local tracks matched. Online search is unavailable while offline — try again when the connection returns."
            };
            content = content.child(
                info_card(theme).child(
                    div()
                        .text_size(px(13.0))
                        .text_color(gpui_color(colors.muted_foreground))
                        .child(empty_note),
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
                    .child({
                        let fav_ref = library::RemoteTrackRef {
                            title: item.title.clone(),
                            artist: item.artist.clone(),
                            album: item.provider.clone(),
                            duration_ms: item.duration_ms,
                        };
                        let is_fav = app.is_remote_favorite(&item.title, &item.artist);
                        let fav_color = if is_fav {
                            mix(colors.primary, colors.foreground, 0.4)
                        } else {
                            colors.muted_foreground
                        };
                        div()
                            .id(SharedString::from(format!("online-fav-{idx}-{}", item.id)))
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(28.0))
                            .rounded(px(14.0))
                            .cursor_pointer()
                            .child(icon(
                                if is_fav {
                                    ICON_HEART_FILLED
                                } else {
                                    ICON_HEART
                                },
                                14.0,
                                fav_color,
                            ))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                cx.stop_propagation();
                                window.focus(&this.root_focus, cx);
                                this.toggle_remote_favorite(fav_ref.clone());
                                cx.notify();
                            }))
                    })
                    .child({
                        let q_ref = library::RemoteTrackRef {
                            title: item.title.clone(),
                            artist: item.artist.clone(),
                            album: item.provider.clone(),
                            duration_ms: item.duration_ms,
                        };
                        div()
                            .id(SharedString::from(format!("online-more-{idx}-{}", item.id)))
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(28.0))
                            .rounded(px(14.0))
                            .cursor_pointer()
                            .child(icon(ICON_MORE, 14.0, colors.muted_foreground))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                cx.stop_propagation();
                                window.focus(&this.root_focus, cx);
                                this.track_menu = Some(TrackMenuTarget::Remote(q_ref.clone()));
                                cx.notify();
                            }))
                    })
                    .child(
                        div()
                            .id(SharedString::from(format!("online-dl-{idx}-{}", item.id)))
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(5.0))
                            .px(px(10.0))
                            .py(px(5.0))
                            .rounded(px(theme.radii.sm))
                            .bg(gpui_color(colors.popover))
                            .border(px(1.0))
                            .border_color(gpui_color(colors.border))
                            .text_size(px(12.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(gpui_color(colors.foreground))
                            .cursor_pointer()
                            .child(icon(ICON_DOWNLOAD, 13.0, colors.foreground))
                            .child("Download")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                cx.stop_propagation();
                                window.focus(&this.root_focus, cx);
                                this.download_online_track(idx);
                                cx.notify();
                            })),
                    )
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

pub(crate) fn render_library(
    app: &SonariumApp,
    theme: &Theme,
    cx: &mut Context<SonariumApp>,
) -> gpui::AnyElement {
    let colors = &theme.colors;
    let indices = app.sorted_library_indices();
    let mut content = div().flex().flex_col().gap(px(18.0));
    let sort_pill = |label: &'static str, mode: SortBy, cx: &mut Context<SonariumApp>| {
        let active = app.library_sort == mode;
        div()
            .id(SharedString::from(format!("sort-{label}")))
            .px(px(10.0))
            .py(px(5.0))
            .rounded(px(14.0))
            .bg(gpui_color(if active { colors.primary } else { colors.card }))
            .text_size(px(12.0))
            .font_weight(if active { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
            .text_color(gpui_color(if active {
                colors.primary_foreground
            } else {
                colors.muted_foreground
            }))
            .cursor_pointer()
            .child(label)
            .on_click(cx.listener(move |this, _, window, cx| {
                window.focus(&this.root_focus, cx);
                this.library_sort = mode;
                cx.notify();
            }))
    };
    content = content.child(
        div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(px(10.0))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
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
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .child(sort_pill("Artist", SortBy::Artist, cx))
                    .child(sort_pill("Title", SortBy::Title, cx))
                    .child(sort_pill("Album", SortBy::Album, cx))
                    .child(sort_pill("Duration", SortBy::Duration, cx)),
            ),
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

pub(crate) fn render_artists(
    app: &SonariumApp,
    theme: &Theme,
    cx: &mut Context<SonariumApp>,
) -> gpui::AnyElement {
    let colors = &theme.colors;
    let hover_bg = mix(colors.card, colors.foreground, 0.06);

    if let Some((rg_id, alb_title, alb_artist)) = app.selected_online_album.clone() {
        let mut view = div().flex().flex_col().gap(px(20.0));
        let back_artist = alb_artist.clone();
        let queue_refs: Vec<library::RemoteTrackRef> = app
            .online_album_tracks
            .iter()
            .map(|t| library::RemoteTrackRef {
                title: t.title.clone(),
                artist: t.artist.clone(),
                album: alb_title.clone(),
                duration_ms: t.duration_ms,
            })
            .collect();
        let q_play = queue_refs.clone();
        let q_shuf = queue_refs.clone();
        view = view.child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .child(
                            div()
                                .text_size(px(11.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(gpui_color(colors.primary))
                                .child("ONLINE ALBUM"),
                        )
                        .child(
                            div()
                                .text_size(px(26.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(gpui_color(colors.foreground))
                                .child(SharedString::from(alb_title.clone())),
                        )
                        .child(
                            div()
                                .text_size(px(13.0))
                                .text_color(gpui_color(colors.muted_foreground))
                                .child(SharedString::from(format!(
                                    "{alb_artist} · {} tracks",
                                    app.online_album_tracks.len()
                                ))),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap(px(8.0))
                        .child(action_button(
                            "online-alb-back",
                            "← Artist",
                            ActionKind::Quiet,
                            theme,
                            true,
                            cx,
                            move |this, _| {
                                this.selected_online_album = None;
                                this.selected_artist = Some(back_artist.clone());
                            },
                        ))
                        .child(action_button(
                            "online-alb-play",
                            "Play All",
                            ActionKind::Primary,
                            theme,
                            !q_play.is_empty(),
                            cx,
                            move |this, _| this.play_remote_queue(q_play.clone(), 0),
                        ))
                        .child(action_button(
                            "online-alb-shuffle",
                            "Shuffle",
                            ActionKind::Secondary,
                            theme,
                            !q_shuf.is_empty(),
                            cx,
                            move |this, _| {
                                let mut s = q_shuf.clone();
                                let mut ord: Vec<usize> = (0..s.len()).collect();
                                shuffle(&mut ord);
                                s = ord.into_iter().map(|i| s[i].clone()).collect();
                                this.play_remote_queue(s, 0);
                            },
                        )),
                ),
        );
        if app.online_album_loading {
            view = view.child(info_card(theme).child(
                div()
                    .text_size(px(13.0))
                    .text_color(gpui_color(colors.muted_foreground))
                    .child("Loading tracklist from MusicBrainz…"),
            ));
        } else if app.online_album_tracks.is_empty() {
            let message = if !app.network_allowed() {
                "Online album tracklists are unavailable offline. Local library, downloads and playlists still work."
                    .to_string()
            } else {
                format!("No tracks found for {rg_id}.")
            };
            view = view.child(info_card(theme).child(
                div()
                    .text_size(px(13.0))
                    .text_color(gpui_color(colors.muted_foreground))
                    .child(SharedString::from(message)),
            ));
        } else {
            let mut rows = div().flex().flex_col().gap(px(4.0));
            for (idx, tr) in app.online_album_tracks.iter().enumerate() {
                let r_all = queue_refs.clone();
                let r_ref = queue_refs[idx].clone();
                let dur = if tr.duration_ms > 0 {
                    library::format_duration(tr.duration_ms)
                } else {
                    String::new()
                };
                rows = rows.child(
                    div()
                        .id(SharedString::from(format!("online-alb-tr-{idx}")))
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(12.0))
                        .px(px(12.0))
                        .py(px(8.0))
                        .rounded(px(8.0))
                        .bg(gpui_color(colors.card))
                        .hover(move |s| s.bg(gpui_color(hover_bg)))
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.play_remote_queue(r_all.clone(), idx);
                            cx.notify();
                        }))
                        .child(
                            div()
                                .w(px(26.0))
                                .text_size(px(12.0))
                                .text_color(gpui_color(colors.muted_foreground))
                                .child(SharedString::from((idx + 1).to_string())),
                        )
                        .child(
                            div()
                                .flex_grow(1.0)
                                .min_w(px(0.0))
                                .text_size(px(14.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(gpui_color(colors.foreground))
                                .child(SharedString::from(tr.title.clone())),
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
                                .id(SharedString::from(format!("online-alb-more-{idx}")))
                                .flex()
                                .items_center()
                                .justify_center()
                                .size(px(28.0))
                                .rounded(px(14.0))
                                .cursor_pointer()
                                .child(icon(ICON_MORE, 14.0, colors.muted_foreground))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    cx.stop_propagation();
                                    window.focus(&this.root_focus, cx);
                                    this.track_menu = Some(TrackMenuTarget::Remote(r_ref.clone()));
                                    cx.notify();
                                })),
                        ),
                );
            }
            view = view.child(rows);
        }
        return view.into_any_element();
    }

    if let Some(artist_name) = &app.selected_artist {
        let indices: Vec<usize> = app
            .library
            .iter()
            .enumerate()
            .filter(|(_, t)| &t.artist == artist_name)
            .map(|(i, _)| i)
            .collect();
        let artwork = indices
            .iter()
            .filter_map(|&i| app.library.get(i))
            .find_map(|t| t.artwork_path.as_deref());
        let accent = album_accent(theme, artist_name);
        let play_list = indices.clone();
        let shuf_list = indices.clone();
        let fetch_artist = artist_name.clone();
        let mut detail = div()
            .flex()
            .flex_col()
            .gap(px(22.0))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_end()
                    .gap(px(22.0))
                    .p(px(22.0))
                    .rounded(px(14.0))
                    .bg(linear_gradient(
                        150.0,
                        linear_color_stop(gpui_color(mix(accent, colors.card, 0.6)), 0.0),
                        linear_color_stop(gpui_color(colors.background), 1.0),
                    ))
                    .child(cover_art(theme, artist_name, 140.0, accent, artwork))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(gpui_color(colors.muted_foreground))
                                    .child("ARTIST"),
                            )
                            .child(
                                div()
                                    .text_size(px(30.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(gpui_color(colors.foreground))
                                    .child(SharedString::from(artist_name.clone())),
                            )
                            .child(
                                div()
                                    .text_size(px(13.0))
                                    .text_color(gpui_color(colors.muted_foreground))
                                    .child(SharedString::from(format!("{} songs", indices.len()))),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .flex_wrap()
                                    .gap(px(10.0))
                                    .pt(px(6.0))
                                    .child(action_button(
                                        "artist-detail-play",
                                        "Play",
                                        ActionKind::Primary,
                                        theme,
                                        !play_list.is_empty(),
                                        cx,
                                        move |this, _| this.play_list(play_list.clone(), 0),
                                    ))
                                    .child(action_button(
                                        "artist-detail-shuffle",
                                        "Shuffle",
                                        ActionKind::Secondary,
                                        theme,
                                        !shuf_list.is_empty(),
                                        cx,
                                        move |this, _| {
                                            let mut s = shuf_list.clone();
                                            shuffle(&mut s);
                                            this.play_list(s, 0);
                                        },
                                    ))
                                    .child(action_button(
                                        "artist-detail-online",
                                        if app.online_artist_loading {
                                            "Loading Online…"
                                        } else if !app.network_allowed() {
                                            "Online Discography Offline"
                                        } else {
                                            "Online Discography"
                                        },
                                        ActionKind::Quiet,
                                        theme,
                                        !app.online_artist_loading && app.network_allowed(),
                                        cx,
                                        move |this, _| this.browse_online_artist(fetch_artist.clone()),
                                    )),
                            ),
                    ),
            )
            .child(render_track_rows(app, theme, &indices, "artist-detail", cx));

        if let Some((loaded_artist, albums, top_tracks)) = &app.online_artist_data {
            if loaded_artist.eq_ignore_ascii_case(artist_name) {
                if !albums.is_empty() {
                    detail = detail.child(section_title(
                        "Online Discography",
                        Some("Click any album to browse its tracklist"),
                        theme,
                    ));
                    let mut ag = div().flex().flex_row().flex_wrap().gap(px(12.0));
                    for alb in albums {
                        let aid = alb.id.clone();
                        let atitle = alb.title.clone();
                        let aartist = alb.artist.clone();
                        let alb_accent = album_accent(theme, &alb.title);
                        ag = ag.child(
                            div()
                                .id(SharedString::from(format!("online-disc-{}", alb.id)))
                                .flex()
                                .flex_col()
                                .gap(px(6.0))
                                .w(px(164.0))
                                .p(px(10.0))
                                .rounded(px(10.0))
                                .bg(gpui_color(colors.card))
                                .border(px(1.0))
                                .border_color(gpui_color(colors.border))
                                .hover(move |s| s.bg(gpui_color(hover_bg)))
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.browse_online_album(
                                        aid.clone(),
                                        atitle.clone(),
                                        aartist.clone(),
                                    );
                                    cx.notify();
                                }))
                                .child(cover_art(theme, &alb.title, 144.0, alb_accent, None))
                                .child(
                                    div()
                                        .text_size(px(13.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(gpui_color(colors.foreground))
                                        .overflow_hidden()
                                        .text_ellipsis()
                                        .whitespace_nowrap()
                                        .child(SharedString::from(alb.title.clone())),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(gpui_color(colors.muted_foreground))
                                        .child(SharedString::from(
                                            alb.year.clone().unwrap_or_else(|| "Album".to_string()),
                                        )),
                                ),
                        );
                    }
                    detail = detail.child(ag);
                }
                if !top_tracks.is_empty() {
                    detail = detail.child(section_title("Top Online Tracks", None, theme));
                    let mut list = div().flex().flex_col().gap(px(4.0));
                    for (idx, tr) in top_tracks.iter().enumerate() {
                        let direct = tr.clone();
                        let r_ref = library::RemoteTrackRef {
                            title: tr.title.clone(),
                            artist: tr.artist.clone(),
                            album: tr.provider.clone(),
                            duration_ms: tr.duration_ms,
                        };
                        list = list.child(
                            div()
                                .id(SharedString::from(format!("online-top-{idx}")))
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(12.0))
                                .px(px(12.0))
                                .py(px(8.0))
                                .rounded(px(8.0))
                                .bg(gpui_color(colors.card))
                                .hover(move |s| s.bg(gpui_color(hover_bg)))
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.play_online_track_direct(direct.clone());
                                    cx.notify();
                                }))
                                .child(
                                    div()
                                        .flex_grow(1.0)
                                        .min_w(px(0.0))
                                        .text_size(px(13.0))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(gpui_color(colors.foreground))
                                        .overflow_hidden()
                                        .text_ellipsis()
                                        .whitespace_nowrap()
                                        .child(SharedString::from(tr.title.clone())),
                                )
                                .child(
                                    div()
                                        .id(SharedString::from(format!("online-top-more-{idx}")))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .size(px(28.0))
                                        .rounded(px(14.0))
                                        .cursor_pointer()
                                        .child(icon(ICON_MORE, 14.0, colors.muted_foreground))
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            cx.stop_propagation();
                                            window.focus(&this.root_focus, cx);
                                            this.track_menu =
                                                Some(TrackMenuTarget::Remote(r_ref.clone()));
                                            cx.notify();
                                        })),
                                ),
                        );
                    }
                    detail = detail.child(list);
                }
            }
        }
        return detail.into_any_element();
    }

    let mut by_artist: BTreeMap<String, (usize, Option<PathBuf>)> = BTreeMap::new();
    for track in &app.library {
        let entry = by_artist
            .entry(track.artist.clone())
            .or_insert((0, None));
        entry.0 += 1;
        if entry.1.is_none() {
            entry.1 = track.artwork_path.clone();
        }
    }

    if by_artist.is_empty() {
        return info_card(theme)
            .child(
                div()
                    .text_size(px(13.0))
                    .text_color(gpui_color(colors.muted_foreground))
                    .child("No artists yet."),
            )
            .into_any_element();
    }

    let mut grid = div().flex().flex_row().flex_wrap().gap(px(16.0));
    for (artist, (count, art)) in by_artist {
        let accent = album_accent(theme, &artist);
        let open_artist = artist.clone();
        grid = grid.child(
            div()
                .id(SharedString::from(format!("artist-card-{artist}")))
                .flex()
                .flex_col()
                .gap(px(8.0))
                .w(px(164.0))
                .p(px(10.0))
                .rounded(px(12.0))
                .bg(gpui_color(colors.card))
                .hover(move |s| s.bg(gpui_color(hover_bg)))
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, window, cx| {
                    window.focus(&this.root_focus, cx);
                    this.navigate_to(View::Artists, None, None, Some(open_artist.clone()));
                    cx.notify();
                }))
                .child(cover_art(theme, &artist, 144.0, accent, art.as_deref()))
                .child(
                    div()
                        .text_size(px(14.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(gpui_color(colors.foreground))
                        .overflow_hidden()
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .child(SharedString::from(artist)),
                )
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(gpui_color(colors.muted_foreground))
                        .child(SharedString::from(format!(
                            "{count} song{}",
                            if count == 1 { "" } else { "s" }
                        ))),
                ),
        );
    }
    grid.into_any_element()
}

pub(crate) fn render_albums(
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

    let album_groups = &app.cached_albums;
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

pub(crate) fn render_favorites(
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
    if indices.is_empty() && app.remote_favorites.is_empty() {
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
                        .child("Tap the heart on any local or streamed track to save it here."),
                ),
        );
    } else if !indices.is_empty() {
        content = content.child(render_track_rows(app, theme, &indices, "favorites", cx));
    }
    if !app.remote_favorites.is_empty() {
        let hover_bg = mix(colors.card, colors.foreground, 0.06);
        content = content.child(section_title(
            "Streamed Favorites",
            Some("Saved from YouTube & Archive.org search"),
            theme,
        ));
        let mut rlist = div().flex().flex_col().gap(px(4.0));
        for (idx, rtrack) in app.remote_favorites.iter().enumerate() {
            let all_r = app.remote_favorites.clone();
            let r_menu = rtrack.clone();
            let r_unfav = rtrack.clone();
            rlist = rlist.child(
                div()
                    .id(SharedString::from(format!("fav-remote-{idx}")))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(12.0))
                    .px(px(12.0))
                    .py(px(8.0))
                    .rounded(px(8.0))
                    .bg(gpui_color(colors.card))
                    .hover(move |s| s.bg(gpui_color(hover_bg)))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.play_remote_queue(all_r.clone(), idx);
                        cx.notify();
                    }))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_grow(1.0)
                            .min_w(px(0.0))
                            .child(
                                div()
                                    .text_size(px(14.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(gpui_color(colors.foreground))
                                    .child(SharedString::from(rtrack.title.clone())),
                            )
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(gpui_color(colors.muted_foreground))
                                    .child(SharedString::from(rtrack.artist.clone())),
                            ),
                    )
                    .child(
                        div()
                            .px(px(7.0))
                            .py(px(2.0))
                            .rounded(px(5.0))
                            .bg(gpui_color(colors.muted))
                            .text_size(px(10.0))
                            .text_color(gpui_color(colors.primary))
                            .child("Stream"),
                    )
                    .child(
                        div()
                            .id(SharedString::from(format!("fav-remote-heart-{idx}")))
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(28.0))
                            .rounded(px(14.0))
                            .cursor_pointer()
                            .child(icon(ICON_HEART_FILLED, 14.0, colors.primary))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.toggle_remote_favorite(r_unfav.clone());
                                cx.notify();
                            })),
                    )
                    .child(
                        div()
                            .id(SharedString::from(format!("fav-remote-more-{idx}")))
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(28.0))
                            .rounded(px(14.0))
                            .cursor_pointer()
                            .child(icon(ICON_MORE, 14.0, colors.muted_foreground))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                cx.stop_propagation();
                                window.focus(&this.root_focus, cx);
                                this.track_menu = Some(TrackMenuTarget::Remote(r_menu.clone()));
                                cx.notify();
                            })),
                    ),
            );
        }
        content = content.child(rlist);
    }
    content.into_any_element()
}

pub(crate) fn render_playlists(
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
                            .child(if app.renaming_playlist.as_deref() == Some(pl.id.as_str()) {
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(
                                        div()
                                            .id("pl-rename-input")
                                            .track_focus(&app.rename_playlist_focus)
                                            .w(px(280.0))
                                            .h(px(38.0))
                                            .px(px(12.0))
                                            .flex()
                                            .items_center()
                                            .rounded(px(8.0))
                                            .bg(gpui_color(colors.input))
                                            .border(px(1.0))
                                            .border_color(gpui_color(colors.primary))
                                            .text_size(px(15.0))
                                            .text_color(gpui_color(colors.input_foreground))
                                            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                                                if event.keystroke.key == "escape" {
                                                    this.renaming_playlist = None;
                                                    window.focus(&this.root_focus, cx);
                                                } else if this.rename_playlist_input.handle_key(event, cx) {
                                                    this.commit_rename_playlist();
                                                    window.focus(&this.root_focus, cx);
                                                }
                                                cx.notify();
                                            }))
                                            .child(SharedString::from(
                                                app.rename_playlist_input.display_text("Playlist name…", false, true),
                                            )),
                                    )
                                    .child(action_button(
                                        "pl-rename-save",
                                        "Save",
                                        ActionKind::Primary,
                                        theme,
                                        true,
                                        cx,
                                        |this, _| this.commit_rename_playlist(),
                                    ))
                                    .child(action_button(
                                        "pl-rename-cancel",
                                        "Cancel",
                                        ActionKind::Quiet,
                                        theme,
                                        true,
                                        cx,
                                        |this, _| this.renaming_playlist = None,
                                    ))
                                    .into_any_element()
                            } else {
                                div()
                                    .text_size(px(34.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(gpui_color(colors.foreground))
                                    .child(SharedString::from(pl.name.clone()))
                                    .into_any_element()
                            })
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
                                    .when(!pl.remote_tracks.is_empty(), |el| {
                                        let dl_id = pl.id.clone();
                                        let rem_count = pl.remote_tracks.len();
                                        el.child(action_button(
                                            "pl-detail-download-all",
                                            format!("Download All ({rem_count})"),
                                            ActionKind::Secondary,
                                            theme,
                                            app.network_allowed(),
                                            cx,
                                            move |this, _| this.download_playlist_all(&dl_id),
                                        ))
                                    })
                                    .child(action_button(
                                        "pl-detail-rename",
                                        "Rename",
                                        ActionKind::Quiet,
                                        theme,
                                        true,
                                        cx,
                                        {
                                            let rid = pl.id.clone();
                                            move |this, _| {
                                                if let Some(p) = this.playlists.iter().find(|p| p.id == rid) {
                                                    this.rename_playlist_input.set(p.name.clone());
                                                    this.renaming_playlist = Some(rid.clone());
                                                }
                                            }
                                        },
                                    ))
                                    .child(action_button(
                                        "pl-detail-export-m3u",
                                        "Export .m3u8",
                                        ActionKind::Quiet,
                                        theme,
                                        has_local,
                                        cx,
                                        {
                                            let eid = pl.id.clone();
                                            move |this, _| this.export_playlist_m3u8(&eid)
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
                    let pl_id_drag = pl.id.clone();
                    let pl_id_drop = pl.id.clone();
                    let is_dragging = app
                        .dragging_playlist_pos
                        .as_ref()
                        .is_some_and(|(id, p)| id == &pl.id && *p == pos);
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
                            .bg(gpui_color(if is_dragging {
                                mix(colors.card, colors.primary, 0.30)
                            } else if is_active {
                                active_bg
                            } else {
                                colors.background.with_alpha(0.0)
                            }))
                            .hover(move |s| {
                                s.bg(gpui_color(if is_active { active_bg } else { hover_bg }))
                            })
                            .cursor_pointer()
                            .on_mouse_up(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    if let Some((from_id, from_pos)) =
                                        this.dragging_playlist_pos.take()
                                    {
                                        if from_id == pl_id_drop {
                                            this.move_playlist_track_to(
                                                &pl_id_drop,
                                                from_pos,
                                                pos,
                                            );
                                            cx.notify();
                                        }
                                    }
                                }),
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.play_list(queue_clone.clone(), pos);
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .id(SharedString::from(format!("pl-drag-{pos}")))
                                    .px(px(2.0))
                                    .text_size(px(12.0))
                                    .text_color(gpui_color(colors.muted_foreground.with_alpha(0.55)))
                                    .cursor_grab()
                                    .child("⋮⋮")
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _, _, cx| {
                                            cx.stop_propagation();
                                            this.dragging_playlist_pos =
                                                Some((pl_id_drag.clone(), pos));
                                            cx.notify();
                                        }),
                                    ),
                            )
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
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(2.0))
                                    .flex_shrink_0()
                                    .child(
                                        div()
                                            .id(SharedString::from(format!("pl-up-{pos}")))
                                            .w(px(22.0))
                                            .text_center()
                                            .py(px(4.0))
                                            .rounded(px(5.0))
                                            .text_size(px(11.0))
                                            .text_color(gpui_color(colors.muted_foreground))
                                            .cursor_pointer()
                                            .child("↑")
                                            .on_click({
                                                let pid = pl_id_rem.clone();
                                                cx.listener(move |this, _, _, cx| {
                                                    cx.stop_propagation();
                                                    this.move_playlist_track(&pid, pos, -1);
                                                    cx.notify();
                                                })
                                            }),
                                    )
                                    .child(
                                        div()
                                            .id(SharedString::from(format!("pl-dn-{pos}")))
                                            .w(px(22.0))
                                            .text_center()
                                            .py(px(4.0))
                                            .rounded(px(5.0))
                                            .text_size(px(11.0))
                                            .text_color(gpui_color(colors.muted_foreground))
                                            .cursor_pointer()
                                            .child("↓")
                                            .on_click({
                                                let pid = pl_id_rem.clone();
                                                cx.listener(move |this, _, _, cx| {
                                                    cx.stop_propagation();
                                                    this.move_playlist_track(&pid, pos, 1);
                                                    cx.notify();
                                                })
                                            }),
                                    )
                                    .child(
                                        div()
                                            .id(SharedString::from(format!("pl-rem-{pos}")))
                                            .w(px(24.0))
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
                            .child(
                                div()
                                    .id(SharedString::from(format!("pl-remote-swap-{rpos}")))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .w(px(28.0))
                                    .h(px(28.0))
                                    .flex_shrink_0()
                                    .rounded(px(14.0))
                                    .cursor_pointer()
                                    .child(icon(ICON_SWAP, 13.0, colors.muted_foreground))
                                    .on_click({
                                        let rt = rtrack.title.clone();
                                        let ra = rtrack.artist.clone();
                                        cx.listener(move |this, _, window, cx| {
                                            cx.stop_propagation();
                                            window.focus(&this.root_focus, cx);
                                            this.open_stream_picker(rt.clone(), ra.clone());
                                            cx.notify();
                                        })
                                    }),
                            )
                            .child(
                                div()
                                    .id(SharedString::from(format!("pl-remote-dl-{rpos}")))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .w(px(28.0))
                                    .h(px(28.0))
                                    .flex_shrink_0()
                                    .rounded(px(14.0))
                                    .cursor_pointer()
                                    .child(icon(ICON_DOWNLOAD, 14.0, colors.muted_foreground))
                                    .on_click({
                                        let rtrack_dl = rtrack.clone();
                                        cx.listener(move |this, _, window, cx| {
                                            cx.stop_propagation();
                                            window.focus(&this.root_focus, cx);
                                            this.download_remote_track(&rtrack_dl);
                                            cx.notify();
                                        })
                                    }),
                            ),
                    );
                }
                detail = detail.child(rows);
            }
            return detail.into_any_element();
        }
    }

    let mut content = div().flex().flex_col().gap(px(28.0));
    content = content.child(
        info_card(theme).child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(10.0))
                .child(
                    div()
                        .id("playlist-url-input")
                        .track_focus(&app.playlist_url_focus)
                        .flex_grow(1.0)
                        .min_w(px(260.0))
                        .h(px(40.0))
                        .px(px(12.0))
                        .flex()
                        .items_center()
                        .rounded(px(8.0))
                        .bg(gpui_color(colors.input))
                        .border(px(1.0))
                        .border_color(gpui_color(colors.border))
                        .text_size(px(13.0))
                        .text_color(gpui_color(if app.playlist_url_input.is_empty() {
                            colors.muted_foreground
                        } else {
                            colors.input_foreground
                        }))
                        .cursor_pointer()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, window, cx| {
                                window.focus(&this.playlist_url_focus, cx);
                                cx.notify();
                            }),
                        )
                        .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                            if this.playlist_url_input.handle_key(event, cx) {
                                this.import_playlist_url();
                            }
                            cx.notify();
                        }))
                        .child(SharedString::from(app.playlist_url_input.display_text(
                            "Paste YouTube or Spotify playlist URL to import…",
                            false,
                            false,
                        ))),
                )
                .child(action_button(
                    "playlist-url-import-btn",
                    "Import URL",
                    ActionKind::Primary,
                    theme,
                    !app.playlist_url_input.is_empty(),
                    cx,
                    |this, _| this.import_playlist_url(),
                )),
        ),
    );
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
                    ))
                    .child(action_button(
                        "playlist-import-m3u8",
                        "Import .m3u8",
                        ActionKind::Quiet,
                        theme,
                        true,
                        cx,
                        |this, _| {
                            this.pick_file_dialog(
                                "import_m3u8",
                                "Import M3U8 Playlist",
                                "M3U8 Playlist",
                                "*.m3u *.m3u8",
                            );
                        },
                    ))
                    .child(action_button(
                        "playlist-scan-m3u8",
                        "Scan Folders",
                        ActionKind::Quiet,
                        theme,
                        true,
                        cx,
                        |this, _| this.import_m3u8_playlists(),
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

