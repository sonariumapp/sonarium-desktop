use gpui::{
    div, img, prelude::*, px, Context, FontWeight, KeyDownEvent, MouseButton, ObjectFit,
    SharedString,
};
use sonarium_themes::Theme;

use super::*;
use crate::icons::*;
use crate::{library, slider, LoopMode, SonariumApp, View};

pub(crate) fn render_sidebar(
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
                    .size(px(28.0))
                    .rounded(px(8.0))
                    .overflow_hidden()
                    .flex_shrink_0()
                    .child(
                        img(app.data_dir.join("sonarium-logo.png"))
                            .size(px(28.0))
                            .object_fit(ObjectFit::Cover),
                    ),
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
            .on_click(cx.listener(move |this, _, window, cx| {
                if view == View::Search {
                    window.focus(&this.search_focus, cx);
                } else {
                    window.focus(&this.root_focus, cx);
                }
                this.navigate_to(view, None, None, None);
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
    sidebar = sidebar.child(nav_item(View::Artists, None));
    sidebar = sidebar.child(nav_item(View::Albums, None));
    sidebar = sidebar.child(nav_item(View::Favorites, None));
    sidebar = sidebar.child(nav_item(View::Playlists, None));
    sidebar = sidebar.child(nav_item(View::History, None));
    sidebar = sidebar.child(nav_item(View::Health, None));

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
                    .on_click(cx.listener(move |this, _, window, cx| {
                        window.focus(&this.root_focus, cx);
                        this.navigate_to(View::Playlists, None, Some(pl_id.clone()), None);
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

pub(crate) fn render_offline_banner(
    app: &SonariumApp,
    theme: &Theme,
) -> Option<gpui::AnyElement> {
    if app.online || app.strict_offline {
        return None;
    }
    let colors = &theme.colors;
    Some(
        div()
            .id("offline-banner")
            .flex()
            .flex_row()
            .items_center()
            .justify_center()
            .gap(px(8.0))
            .w_full()
            .h(px(30.0))
            .flex_shrink_0()
            .px(px(16.0))
            .bg(gpui_color(colors.muted))
            .border_b(px(1.0))
            .border_color(gpui_color(colors.border))
            .child(
                div()
                    .size(px(7.0))
                    .rounded(px(4.0))
                    .flex_shrink_0()
                    .bg(gpui_color(colors.accent_orange)),
            )
            .child(
                div()
                    .text_size(px(11.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(gpui_color(colors.foreground))
                    .child("OFFLINE"),
            )
            .child(
                div()
                    .text_size(px(12.0))
                    .text_color(gpui_color(colors.muted_foreground))
                    .overflow_hidden()
                    .text_ellipsis()
                    .whitespace_nowrap()
                    .child("No internet connection — library, downloads, favorites and playlists still work"),
            )
            .into_any_element(),
    )
}

pub(crate) fn render_header(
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
        .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
            if event.keystroke.key.as_str() == "escape" {
                window.focus(&this.root_focus, cx);
                cx.notify();
                return;
            }
            let enter = this.search_input.handle_key(event, cx);
            let next_query = this.search_input.value.clone();
            if next_query != this.search_query {
                this.search_query = next_query;
                this.online_results.clear();
                this.online_searching = false;
            }
            if !this.search_query.is_empty() && this.view != View::Search {
                this.navigate_to(View::Search, None, None, None);
            }
            if enter && !this.search_query.trim().is_empty() {
                this.search_online();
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
                    this.online_results.clear();
                    this.online_searching = false;
                    cx.notify();
                })),
        );
    }

    let heading_text = if let Some((album, _)) = &app.selected_album {
        album.clone()
    } else if let Some(artist) = &app.selected_artist {
        artist.clone()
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
    let can_go_back = !app.nav_back.is_empty()
        || app.selected_album.is_some()
        || app.selected_playlist.is_some()
        || app.selected_artist.is_some();
    let can_go_forward = !app.nav_forward.is_empty();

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
                .gap(px(10.0))
                .min_w(px(0.0))
                .flex_grow(1.0)
                .child(
                    div()
                        .id("header-nav-back")
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(30.0))
                        .rounded(px(15.0))
                        .bg(gpui_color(colors.card))
                        .when(can_go_back, |el| {
                            el.hover(move |s| s.bg(gpui_color(hover_bg)))
                                .cursor_pointer()
                                .on_click(cx.listener(|this, _, window, cx| {
                                    window.focus(&this.root_focus, cx);
                                    if !this.nav_back.is_empty() {
                                        this.go_back();
                                    } else {
                                        this.selected_album = None;
                                        this.selected_playlist = None;
                                        this.selected_artist = None;
                                    }
                                    cx.notify();
                                }))
                        })
                        .text_size(px(14.0))
                        .text_color(gpui_color(if can_go_back {
                            colors.foreground
                        } else {
                            colors.muted_foreground.with_alpha(0.35)
                        }))
                        .child("←"),
                )
                .child(
                    div()
                        .id("header-nav-forward")
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(30.0))
                        .rounded(px(15.0))
                        .bg(gpui_color(colors.card))
                        .when(can_go_forward, |el| {
                            el.hover(move |s| s.bg(gpui_color(hover_bg)))
                                .cursor_pointer()
                                .on_click(cx.listener(|this, _, window, cx| {
                                    window.focus(&this.root_focus, cx);
                                    this.go_forward();
                                    cx.notify();
                                }))
                        })
                        .text_size(px(14.0))
                        .text_color(gpui_color(if can_go_forward {
                            colors.foreground
                        } else {
                            colors.muted_foreground.with_alpha(0.35)
                        }))
                        .child("→"),
                )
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


pub(crate) fn render_player_bar(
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
    let pos_ms = if let Some(scrub) = app.seek_scrub_ratio {
        (total_ms as f64 * scrub as f64) as u64
    } else {
        app.engine.position().as_millis().min(u64::MAX as u128) as u64
    };
    let denominator = total_ms.max(pos_ms).max(1);
    let ratio = app
        .seek_scrub_ratio
        .unwrap_or_else(|| (pos_ms as f32 / denominator as f32).clamp(0.0, 1.0));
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
        .flex_basis(px(300.0))
        .min_w(px(0.0))
        .child(
            div()
                .id("player-now-playing")
                .role(gpui::Role::Button)
                .aria_label(format!("Open lyrics for {title} by {artist}"))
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
                    current
                        .and_then(|t| t.artwork_path.as_deref())
                        .or_else(|| stream.and_then(|s| s.artwork_path.as_deref())),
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
                        .child({
                            let can_jump = (current.is_some() || stream.is_some())
                                && !artist.trim().is_empty();
                            let artist_jump = artist.clone();
                            div()
                                .id("player-artist-link")
                                .text_size(px(12.0))
                                .text_color(gpui_color(colors.muted_foreground))
                                .overflow_hidden()
                                .text_ellipsis()
                                .whitespace_nowrap()
                                .when(can_jump, |el| {
                                    el.role(gpui::Role::Button)
                                        .aria_label(format!("Browse artist {artist_jump}"))
                                        .hover(|s| s.underline())
                                        .cursor_pointer()
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            cx.stop_propagation();
                                            window.focus(&this.root_focus, cx);
                                            this.navigate_to(
                                                View::Artists,
                                                None,
                                                None,
                                                Some(artist_jump.clone()),
                                            );
                                            cx.notify();
                                        }))
                                })
                                .child(SharedString::from(artist.clone()))
                        }),
                ),
        )
        .when_some(
            stream.and_then(|s| s.path.as_ref()).map(|_| ()),
            |element, _| {
                let st_title = stream.map(|s| s.title.clone()).unwrap_or_default();
                let st_artist = stream.map(|s| s.artist.clone()).unwrap_or_default();
                element
                    .child(
                        div()
                            .id("player-change-stream")
                            .role(gpui::Role::Button)
                            .aria_label("Change stream source")
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(4.0))
                            .px(px(8.0))
                            .py(px(5.0))
                            .rounded(px(6.0))
                            .bg(gpui_color(colors.popover))
                            .border(px(1.0))
                            .border_color(gpui_color(colors.border))
                            .hover(move |s| s.bg(gpui_color(hover_bg)))
                            .text_size(px(11.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(gpui_color(colors.foreground))
                            .cursor_pointer()
                            .child(icon(ICON_SWAP, 12.0, colors.foreground))
                            .child("Stream")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                window.focus(&this.root_focus, cx);
                                this.open_stream_picker(st_title.clone(), st_artist.clone());
                                cx.notify();
                            })),
                    )
                    .child(
                        div()
                            .id("player-save-stream")
                            .role(gpui::Role::Button)
                            .aria_label("Save stream to library")
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(5.0))
                            .px(px(9.0))
                            .py(px(5.0))
                            .rounded(px(6.0))
                            .bg(gpui_color(colors.popover))
                            .border(px(1.0))
                            .border_color(gpui_color(colors.border))
                            .hover(move |s| s.bg(gpui_color(hover_bg)))
                            .text_size(px(11.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(gpui_color(colors.foreground))
                            .cursor_pointer()
                            .child(icon(ICON_DOWNLOAD, 13.0, colors.foreground))
                            .child("Download")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.save_current_stream_to_library();
                                cx.notify();
                            })),
                    )
            },
        )
        .when(current_index.is_some() || stream.is_some(), |element| {
            element.child(
                div()
                    .id("player-share")
                    .role(gpui::Role::Button)
                    .aria_label("Share current track")
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(32.0))
                    .rounded(px(16.0))
                    .hover(move |s| s.bg(gpui_color(hover_bg)))
                    .cursor_pointer()
                    .child(icon(ICON_SHARE, 15.0, colors.muted_foreground))
                    .on_click(cx.listener(|this, _, window, cx| {
                        window.focus(&this.root_focus, cx);
                        this.share_current_track(cx);
                        cx.notify();
                    })),
            )
        })
        .when_some(current_index, |element, index| {
            element.child(
                div()
                    .id("player-reveal-folder")
                    .role(gpui::Role::Button)
                    .aria_label("Reveal track in folder")
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(32.0))
                    .rounded(px(16.0))
                    .hover(move |s| s.bg(gpui_color(hover_bg)))
                    .cursor_pointer()
                    .child(icon(ICON_FOLDER, 15.0, colors.muted_foreground))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        window.focus(&this.root_focus, cx);
                        this.reveal_in_folder(index);
                        cx.notify();
                    })),
            )
        })
        .when_some(current_index, |element, index| {
            element.child(
                div()
                    .id("player-favorite")
                    .role(gpui::Role::Button)
                    .aria_label(if favorite {
                        "Remove track from favorites"
                    } else {
                        "Add track to favorites"
                    })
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
    let seek_slider = slider::scrub_slider(
        "player-seek-slider",
        ratio,
        colors.border,
        colors.primary,
        colors.foreground,
        can_seek,
        app.seek_bounds.clone(),
        cx,
        move |this, t, _| {
            this.seek_scrub_ratio = Some(t);
        },
        move |this, t, _| {
            this.seek_scrub_ratio = None;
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
        .flex_basis(px(230.0))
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
                        .role(gpui::Role::Button)
                        .aria_label("Toggle shuffle")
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
                        .role(gpui::Role::Button)
                        .aria_label("Previous track")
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
                        .role(gpui::Role::Button)
                        .aria_label(if app.playing { "Pause" } else { "Play" })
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
                        .role(gpui::Role::Button)
                        .aria_label("Next track")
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
                        .role(gpui::Role::Button)
                        .aria_label("Cycle loop mode")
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
        .flex_basis(px(250.0))
        .min_w(px(0.0))
        .when((app.playback_prefs.speed - 1.0).abs() >= 0.01, |el| {
            el.child(
                div()
                    .id("player-speed-pill")
                    .px(px(7.0))
                    .py(px(3.0))
                    .rounded(px(10.0))
                    .bg(gpui_color(colors.primary.with_alpha(0.18)))
                    .text_size(px(11.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(gpui_color(colors.primary))
                    .cursor_pointer()
                    .child(SharedString::from(format!("{:.2}x", app.playback_prefs.speed)))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.set_playback_speed(1.0);
                        cx.notify();
                    })),
            )
        })
        .child(
            div()
                .id("player-lyrics-toggle")
                .role(gpui::Role::Button)
                .aria_label("Toggle lyrics view")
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
                .role(gpui::Role::Button)
                .aria_label("Toggle queue sidebar")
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
                .role(gpui::Role::Button)
                .aria_label(if app.volume <= 0.001 { "Unmute" } else { "Mute" })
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


pub(crate) fn render_queue_sidebar(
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
                            .child(SharedString::from({
                                let total = app.queue.len() + app.remote_queue.len();
                                format!(
                                    "{total} track{}{}",
                                    if total == 1 { "" } else { "s" },
                                    if app.shuffle_enabled { " · Shuffled" } else { "" }
                                )
                            })),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .when(!app.queue.is_empty() || !app.remote_queue.is_empty(), |el| {
                        el.child(
                            div()
                                .id("queue-shuffle-btn")
                                .px(px(8.0))
                                .py(px(4.0))
                                .rounded(px(6.0))
                                .bg(gpui_color(colors.popover))
                                .border(px(1.0))
                                .border_color(gpui_color(colors.border))
                                .text_size(px(11.0))
                                .text_color(gpui_color(colors.foreground))
                                .cursor_pointer()
                                .child("Shuffle")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.shuffle_queue_now();
                                    cx.notify();
                                })),
                        )
                        .when(!app.queue.is_empty(), |el| {
                            el.child(
                                div()
                                    .id("queue-save-pl-btn")
                                    .px(px(8.0))
                                    .py(px(4.0))
                                    .rounded(px(6.0))
                                    .bg(gpui_color(colors.primary))
                                    .text_size(px(11.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(gpui_color(colors.primary_foreground))
                                    .cursor_pointer()
                                    .child("Save")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.save_queue_as_playlist();
                                        cx.notify();
                                    })),
                            )
                        })
                        .child(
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
                .flex_row()
                .items_center()
                .gap(px(10.0))
                .p(px(10.0))
                .rounded(px(10.0))
                .bg(gpui_color(mix(colors.card, colors.primary, 0.22)))
                .border(px(1.0))
                .border_color(gpui_color(colors.primary))
                .child(cover_art(
                    theme,
                    &stream.title,
                    40.0,
                    colors.primary,
                    stream.artwork_path.as_deref(),
                ))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .min_w(px(0.0))
                        .flex_grow(1.0)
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
                                .overflow_hidden()
                                .text_ellipsis()
                                .whitespace_nowrap()
                                .child(SharedString::from(stream.title.clone())),
                        )
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(gpui_color(colors.muted_foreground))
                                .overflow_hidden()
                                .text_ellipsis()
                                .whitespace_nowrap()
                                .child(SharedString::from(stream.artist.clone())),
                        ),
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

    if app.queue.is_empty() && app.remote_queue.is_empty() {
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
            let is_dragging = app.dragging_queue_pos == Some(pos);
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
                    .bg(gpui_color(if is_dragging {
                        mix(colors.card, colors.primary, 0.35)
                    } else if is_current {
                        mix(colors.card, colors.primary, 0.22)
                    } else {
                        colors.background
                    }))
                    .border(px(1.0))
                    .border_color(gpui_color(if is_current || is_dragging {
                        colors.primary
                    } else {
                        colors.border.with_alpha(0.5)
                    }))
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            if let Some(from) = this.dragging_queue_pos.take() {
                                this.move_queue_item_to(from, pos);
                                cx.notify();
                            }
                        }),
                    )
                    .child(
                        div()
                            .id(SharedString::from(format!("queue-drag-{pos}")))
                            .px(px(2.0))
                            .text_size(px(11.0))
                            .text_color(gpui_color(colors.muted_foreground.with_alpha(0.6)))
                            .cursor_grab()
                            .child("⋮⋮")
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.dragging_queue_pos = Some(pos);
                                    cx.notify();
                                }),
                            ),
                    )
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
        for (rpos, rtrack) in app.remote_queue.iter().enumerate() {
            let is_current =
                app.stream_now_playing.is_some() && rpos == app.remote_queue_pos;
            list = list.child(
                div()
                    .id(SharedString::from(format!("queue-remote-row-{rpos}")))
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
                        colors.background.with_alpha(0.0)
                    }))
                    .border(px(1.0))
                    .border_color(gpui_color(if is_current {
                        colors.primary
                    } else {
                        colors.background.with_alpha(0.0)
                    }))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.play_remote_queue_pos(rpos);
                        cx.notify();
                    }))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_grow(1.0)
                            .min_w(px(0.0))
                            .overflow_hidden()
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .font_weight(if is_current {
                                        FontWeight::SEMIBOLD
                                    } else {
                                        FontWeight::MEDIUM
                                    })
                                    .text_color(gpui_color(if is_current {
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
                                    .text_size(px(11.0))
                                    .text_color(gpui_color(colors.muted_foreground))
                                    .overflow_hidden()
                                    .text_ellipsis()
                                    .whitespace_nowrap()
                                    .child(SharedString::from(rtrack.artist.clone())),
                            ),
                    )
                    .child(
                        div()
                            .px(px(5.0))
                            .py(px(1.0))
                            .rounded(px(4.0))
                            .bg(gpui_color(colors.popover))
                            .text_size(px(9.0))
                            .text_color(gpui_color(colors.primary))
                            .child("Stream"),
                    )
                    .child(
                        div()
                            .id(SharedString::from(format!("queue-remote-rem-{rpos}")))
                            .px(px(5.0))
                            .py(px(2.0))
                            .rounded(px(4.0))
                            .text_size(px(12.0))
                            .text_color(gpui_color(colors.muted_foreground))
                            .cursor_pointer()
                            .child("×")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                if rpos < this.remote_queue.len() {
                                    this.remote_queue.remove(rpos);
                                    if this.remote_queue_pos > rpos {
                                        this.remote_queue_pos =
                                            this.remote_queue_pos.saturating_sub(1);
                                    }
                                }
                                cx.notify();
                            })),
                    ),
            );
        }
    }

    panel = panel.child(list);
    panel.into_any_element()
}

