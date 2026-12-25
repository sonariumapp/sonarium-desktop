pub(crate) mod browse;
pub(crate) mod chrome;
pub(crate) mod utility;

use gpui::{
    div, img, linear_color_stop, linear_gradient, prelude::*, px, rgba, svg, Context,
    FontWeight, ObjectFit, SharedString,
};
use sonarium_plugin_ui::{ActionKind, InputKind, TextEmphasis, Tone, UiListItem, UiNode};
use sonarium_themes::{Color, Theme};

use crate::icons::*;
use crate::library::{self, AlbumGroup, Track};
use crate::{SonariumApp, TrackMenuTarget, View};

pub(crate) fn gpui_color(color: Color) -> gpui::Rgba {
    rgba(color.to_rgba_u32())
}

pub(crate) fn mix(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    Color::new(
        a.r + (b.r - a.r) * t,
        a.g + (b.g - a.g) * t,
        a.b + (b.b - a.b) * t,
        a.a + (b.a - a.a) * t,
    )
}

pub(crate) fn icon(svg_data: &'static str, size: f32, color: Color) -> gpui::AnyElement {
    svg()
        .size(px(size))
        .flex_shrink_0()
        .data(svg_data.as_bytes())
        .text_color(gpui_color(color))
        .into_any_element()
}

pub(crate) fn tone_color(theme: &Theme, tone: Tone) -> Color {
    match tone {
        Tone::Neutral => theme.colors.muted_foreground,
        Tone::Info => theme.colors.accent_blue,
        Tone::Success => theme.colors.accent_green,
        Tone::Warning => theme.colors.accent_yellow,
        Tone::Error => theme.colors.accent_red,
    }
}

pub(crate) fn button_color(theme: &Theme, kind: ActionKind) -> (Color, Color) {
    match kind {
        ActionKind::Primary => (theme.colors.primary, theme.colors.primary_foreground),
        ActionKind::Secondary => (theme.colors.popover, theme.colors.foreground),
        ActionKind::Quiet => (theme.colors.card, theme.colors.muted_foreground),
        ActionKind::Destructive => (theme.colors.accent_red, theme.colors.accent_red_foreground),
    }
}

pub(crate) fn action_button(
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
pub(crate) fn hero_button(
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
pub(crate) fn square_button(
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

pub(crate) fn section_title(title: &str, subtitle: Option<&str>, theme: &Theme) -> gpui::AnyElement {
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

pub(crate) fn info_card(theme: &Theme) -> gpui::Div {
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
pub(crate) fn stat_card(label: &str, value: String, accent: Color, theme: &Theme) -> gpui::AnyElement {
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

pub(crate) fn album_accent(theme: &Theme, name: &str) -> Color {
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

pub(crate) fn cover_initial(title: &str) -> String {
    title
        .chars()
        .find(|character| character.is_alphanumeric())
        .map(|character| character.to_uppercase().to_string())
        .unwrap_or_else(|| "♪".to_string())
}

pub(crate) fn cover_art(theme: &Theme, title: &str, size: f32, accent: Color, artwork: Option<&std::path::Path>) -> gpui::Div {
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

pub(crate) fn album_artwork<'a>(app: &'a SonariumApp, album: &AlbumGroup) -> Option<&'a std::path::Path> {
    album
        .track_indices
        .iter()
        .filter_map(|&index| app.library.get(index))
        .find_map(|track| track.artwork_path.as_deref())
}

pub(crate) fn track_row(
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
        .child(
            div()
                .id(SharedString::from(format!("more-{row_key}-{number}-{track_index}")))
                .flex()
                .items_center()
                .justify_center()
                .size(px(30.0))
                .flex_shrink_0()
                .rounded(px(15.0))
                .hover(move |s| s.bg(gpui_color(hover_bg)))
                .cursor_pointer()
                .child(icon(ICON_MORE, 15.0, colors.muted_foreground))
                .on_click(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    window.focus(&this.root_focus, cx);
                    this.track_menu = Some(TrackMenuTarget::Local(track_index));
                    cx.notify();
                })),
        )
        .into_any_element()
}


pub(crate) fn render_track_rows(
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
            .child(div().w(px(72.0)).flex_shrink_0()),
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

pub(crate) fn album_card(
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

pub(crate) fn render_album_grid(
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


pub(crate) fn settings_card(title: &str, theme: &Theme) -> gpui::Div {
    info_card(theme).child(
        div()
            .text_size(px(16.0))
            .font_weight(FontWeight::BOLD)
            .text_color(gpui_color(theme.colors.card_foreground))
            .child(SharedString::from(title.to_string())),
    )
}

pub(crate) fn settings_line(label: &str, value: &str, theme: &Theme) -> gpui::AnyElement {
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


pub(crate) fn render_node(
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

pub(crate) fn render_list_item(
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

