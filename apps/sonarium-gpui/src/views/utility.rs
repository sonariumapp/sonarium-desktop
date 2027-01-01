use std::collections::BTreeMap;
use std::path::PathBuf;

use gpui::{
    div, linear_color_stop, linear_gradient, prelude::*, px, Context, FontWeight, KeyDownEvent,
    MouseButton, SharedString,
};
use sonarium_plugin_ui::{ActionKind, UiDocument};
use sonarium_plugins::set_archive_results;
use sonarium_themes::{Theme, ThemeMode};

use super::*;
use crate::icons::*;
use crate::updater::UpdateStatus;
use crate::{dsp, health, library, lyrics, slider, ytdlp_setup, HistoryRange, SonariumApp};

pub(crate) fn render_plugins(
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

    let mut reg_card = info_card(theme).child(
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
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .text_size(px(16.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(gpui_color(colors.card_foreground))
                                    .child("Community Plugin Registry"),
                            )
                            .when(app.registry_plugins_verified, |el| {
                                el.child(
                                    div()
                                        .px(px(8.0))
                                        .py(px(2.0))
                                        .rounded(px(10.0))
                                        .bg(gpui_color(colors.accent_green.with_alpha(0.2)))
                                        .text_size(px(11.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(gpui_color(colors.accent_green))
                                        .child("Ed25519 Verified"),
                                )
                            }),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(gpui_color(colors.muted_foreground))
                            .child("Signed manifest fetched from git.cafe (fallback: GitHub) and verified against Sonarium's pinned Ed25519 key."),
                    ),
            )
            .child(action_button(
                "plugins-fetch-registry",
                if app.registry_plugins_loading {
                    "Verifying…"
                } else {
                    "Fetch Verified Registry"
                },
                ActionKind::Primary,
                theme,
                !app.registry_plugins_loading,
                cx,
                |this, _| this.fetch_plugin_registry(),
            )),
    );
    if !app.registry_plugins.is_empty() {
        let mut grid = div().flex().flex_row().flex_wrap().gap(px(10.0));
        for rp in &app.registry_plugins {
            let safe_id: String = rp
                .id
                .chars()
                .map(|c| {
                    if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                        c
                    } else {
                        '_'
                    }
                })
                .collect();
            let installed = app.data_dir.join("plugins").join(&safe_id).is_dir();
            let rp_inst = rp.clone();
            let rp_uninst = rp.id.clone();
            let has_dl = rp.download_url.is_some();
            grid = grid.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .w(px(260.0))
                    .p(px(12.0))
                    .rounded(px(10.0))
                    .bg(gpui_color(colors.background))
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
                                    .text_size(px(13.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(gpui_color(colors.foreground))
                                    .child(SharedString::from(rp.name.clone())),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(gpui_color(colors.muted_foreground))
                                    .child(SharedString::from(rp.version.clone())),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(gpui_color(colors.primary))
                            .child(SharedString::from(format!(
                                "by {} · {}",
                                rp.author,
                                if rp.categories.is_empty() {
                                    "plugin".to_string()
                                } else {
                                    rp.categories.join(", ")
                                }
                            ))),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(gpui_color(colors.muted_foreground))
                            .child(SharedString::from(rp.description.clone())),
                    )
                    .child(
                        div()
                            .pt(px(6.0))
                            .child(if installed {
                                action_button(
                                    format!("reg-plug-uninst-{}", rp.id),
                                    "Uninstall",
                                    ActionKind::Quiet,
                                    theme,
                                    true,
                                    cx,
                                    move |this, _| this.uninstall_registry_plugin(rp_uninst.clone()),
                                )
                            } else {
                                action_button(
                                    format!("reg-plug-inst-{}", rp.id),
                                    if has_dl { "Install" } else { "No Archive" },
                                    ActionKind::Secondary,
                                    theme,
                                    has_dl,
                                    cx,
                                    move |this, _| this.install_registry_plugin(rp_inst.clone()),
                                )
                            }),
                    ),
            );
        }
        reg_card = reg_card.child(grid);
    }
    content = content.child(reg_card);
    content.into_any_element()
}


pub(crate) fn render_settings(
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
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap(px(8.0))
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
                    ))
                    .child(action_button(
                        "settings-browse-themes",
                        if app.registry_themes_loading {
                            "Loading Themes…"
                        } else {
                            "Browse Community Themes"
                        },
                        ActionKind::Primary,
                        theme,
                        !app.registry_themes_loading,
                        cx,
                        |this, _| this.fetch_theme_registry(),
                    ))
                    .child(action_button(
                        "settings-shortcuts-btn",
                        "Shortcuts (?)",
                        ActionKind::Quiet,
                        theme,
                        true,
                        cx,
                        |this, _| this.shortcuts_open = true,
                    )),
            )
            .when(!app.registry_themes.is_empty(), |card| {
                let mut trow = div().flex().flex_row().flex_wrap().gap(px(8.0));
                for entry in &app.registry_themes {
                    let e_clone = entry.clone();
                    trow = trow.child(
                        div()
                            .id(SharedString::from(format!("reg-theme-{}", entry.id)))
                            .flex()
                            .flex_col()
                            .gap(px(3.0))
                            .w(px(210.0))
                            .p(px(10.0))
                            .rounded(px(8.0))
                            .bg(gpui_color(colors.background))
                            .border(px(1.0))
                            .border_color(gpui_color(colors.border))
                            .child(
                                div()
                                    .text_size(px(13.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(gpui_color(colors.foreground))
                                    .child(SharedString::from(entry.name.clone())),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(gpui_color(colors.muted_foreground))
                                    .child(SharedString::from(format!("by {}", entry.author))),
                            )
                            .child(action_button(
                                format!("reg-theme-inst-{}", entry.id),
                                "Install & Apply",
                                ActionKind::Secondary,
                                theme,
                                true,
                                cx,
                                move |this, _| this.install_registry_theme(e_clone.clone()),
                            )),
                    );
                }
                card.child(trow)
            }),
    );

    let output_status = match app.engine.error() {
        Some(error) => error.to_string(),
        None => "Native audio output ready (rodio)".to_string(),
    };
    let mut speed_row = div().flex().flex_row().flex_wrap().items_center().gap(px(6.0));
    speed_row = speed_row.child(
        div()
            .text_size(px(12.0))
            .text_color(gpui_color(colors.muted_foreground))
            .pr(px(6.0))
            .child("Speed:"),
    );
    for spd in [0.75_f32, 1.0, 1.25, 1.5, 2.0] {
        let active = (app.playback_prefs.speed - spd).abs() < 0.01;
        speed_row = speed_row.child(action_button(
            format!("settings-spd-{}", (spd * 100.0) as u32),
            format!("{spd}x"),
            if active {
                ActionKind::Primary
            } else {
                ActionKind::Secondary
            },
            theme,
            true,
            cx,
            move |this, _| this.set_playback_speed(spd),
        ));
    }
    let mut cf_row = div().flex().flex_row().flex_wrap().items_center().gap(px(6.0));
    cf_row = cf_row.child(
        div()
            .text_size(px(12.0))
            .text_color(gpui_color(colors.muted_foreground))
            .pr(px(6.0))
            .child("Crossfade:"),
    );
    for secs in [0_u8, 2, 4, 6, 8] {
        let active = app.playback_prefs.crossfade_secs == secs;
        let lbl = if secs == 0 {
            "Off".to_string()
        } else {
            format!("{secs}s")
        };
        cf_row = cf_row.child(action_button(
            format!("settings-cf-{secs}"),
            lbl,
            if active {
                ActionKind::Primary
            } else {
                ActionKind::Secondary
            },
            theme,
            true,
            cx,
            move |this, _| this.set_crossfade_secs(secs),
        ));
    }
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
                    .flex_wrap()
                    .gap(px(8.0))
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
                    ))
                    .child(action_button(
                        "settings-lyric-ticker",
                        if app.playback_prefs.show_lyric_ticker {
                            "Lyric Ticker: On"
                        } else {
                            "Lyric Ticker: Off"
                        },
                        if app.playback_prefs.show_lyric_ticker {
                            ActionKind::Primary
                        } else {
                            ActionKind::Secondary
                        },
                        theme,
                        true,
                        cx,
                        |this, _| this.toggle_lyric_ticker(),
                    )),
            )
            .child(speed_row)
            .child(cf_row),
    );

    let custom_dirs = library::load_custom_music_dirs(&app.data_dir);
    let mut sources_list = div().flex().flex_col().gap(px(6.0));
    for (idx, dir) in app.music_dirs.iter().enumerate() {
        let count = app
            .library
            .iter()
            .filter(|t| t.path.starts_with(dir))
            .count();
        let is_custom = custom_dirs.contains(dir);
        let dir_rm = dir.clone();
        sources_list = sources_list.child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .px(px(10.0))
                .py(px(6.0))
                .rounded(px(6.0))
                .bg(gpui_color(colors.background))
                .child(
                    div()
                        .flex_grow(1.0)
                        .min_w(px(0.0))
                        .overflow_hidden()
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .text_size(px(12.0))
                        .text_color(gpui_color(colors.foreground))
                        .child(SharedString::from(format!(
                            "{} ({count} tracks)",
                            dir.display()
                        ))),
                )
                .when(is_custom, |el| {
                    el.child(action_button(
                        format!("source-rm-{idx}"),
                        "Remove",
                        ActionKind::Quiet,
                        theme,
                        true,
                        cx,
                        move |this, _| this.remove_source_dir(&dir_rm),
                    ))
                }),
        );
    }
    content = content.child(
        settings_card("Library & Music Folders (Sources)", theme)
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
            .child(sources_list)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .id("source-dir-input")
                            .track_focus(&app.source_dir_focus)
                            .flex_grow(1.0)
                            .min_w(px(220.0))
                            .h(px(38.0))
                            .px(px(12.0))
                            .flex()
                            .items_center()
                            .rounded(px(8.0))
                            .bg(gpui_color(colors.input))
                            .border(px(1.0))
                            .border_color(gpui_color(colors.border))
                            .text_size(px(12.0))
                            .text_color(gpui_color(if app.source_dir_input.is_empty() {
                                colors.muted_foreground
                            } else {
                                colors.input_foreground
                            }))
                            .cursor_pointer()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, window, cx| {
                                    window.focus(&this.source_dir_focus, cx);
                                    cx.notify();
                                }),
                            )
                            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                                if this.source_dir_input.handle_key(event, cx) {
                                    this.add_source_dir();
                                }
                                cx.notify();
                            }))
                            .child(SharedString::from(app.source_dir_input.display_text(
                                "Add folder path (e.g. ~/Downloads/Music)…",
                                false,
                                false,
                            ))),
                    )
                    .child(action_button(
                        "settings-browse-source",
                        "Browse…",
                        ActionKind::Secondary,
                        theme,
                        true,
                        cx,
                        |this, _| this.pick_folder_dialog("source_dir", "Select Music Folder"),
                    ))
                    .child(action_button(
                        "settings-add-source",
                        "Add Folder",
                        ActionKind::Secondary,
                        theme,
                        !app.source_dir_input.is_empty(),
                        cx,
                        |this, _| this.add_source_dir(),
                    ))
                    .child(action_button(
                        "settings-rescan",
                        "Rescan library",
                        ActionKind::Primary,
                        theme,
                        true,
                        cx,
                        |this, _| this.rescan(),
                    )),
            ),
    );

    let active_stream_provider =
        crate::stream_overrides::canonical_provider(&app.active_streaming_provider);
    let mut stream_provider_row = div().flex().flex_row().flex_wrap().gap(px(8.0));
    for (idx, provider) in [
        crate::stream_overrides::MONOCHROME_PROVIDER,
        crate::stream_overrides::YOUTUBE_PROVIDER,
        crate::stream_overrides::ARCHIVE_PROVIDER,
    ]
    .iter()
    .enumerate()
    {
        let active = active_stream_provider.eq_ignore_ascii_case(provider);
        let provider_owned = provider.to_string();
        stream_provider_row = stream_provider_row.child(action_button(
            format!("settings-stream-provider-{idx}"),
            *provider,
            if active {
                ActionKind::Primary
            } else {
                ActionKind::Secondary
            },
            theme,
            true,
            cx,
            move |this, _| this.set_active_streaming_provider(&provider_owned),
        ));
    }
    content = content.child(
        settings_card("Streaming Provider (Sources)", theme)
            .child(settings_line("Active provider", &active_stream_provider, theme))
            .child(stream_provider_row),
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

    let update_status_text = app.update_status.message();
    let update_status_color = match &app.update_status {
        UpdateStatus::Available(_) => colors.accent_green,
        UpdateStatus::Error(_) => colors.accent_red,
        UpdateStatus::Checking => colors.primary,
        _ => colors.muted_foreground,
    };
    let update_checking = matches!(app.update_status, UpdateStatus::Checking);
    let mut updates_card = settings_card("Updates", theme)
        .child(settings_line(
            "Current version",
            env!("CARGO_PKG_VERSION"),
            theme,
        ))
        .child(settings_line("Backend API", &app.backend_api_url, theme))
        .child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(8.0))
                .child(
                    div()
                        .id("backend-url-input")
                        .track_focus(&app.backend_url_focus)
                        .flex_grow(1.0)
                        .min_w(px(220.0))
                        .h(px(38.0))
                        .px(px(12.0))
                        .flex()
                        .items_center()
                        .rounded(px(8.0))
                        .bg(gpui_color(colors.input))
                        .border(px(1.0))
                        .border_color(gpui_color(colors.border))
                        .text_size(px(12.0))
                        .text_color(gpui_color(colors.input_foreground))
                        .cursor_pointer()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, window, cx| {
                                window.focus(&this.backend_url_focus, cx);
                                cx.notify();
                            }),
                        )
                        .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                            if this.backend_url_input.handle_key(event, cx) {
                                this.save_backend_api_url();
                            }
                            cx.notify();
                        }))
                        .child(SharedString::from(app.backend_url_input.display_text(
                            sonarium_core::api::DEFAULT_BASE_URL,
                            false,
                            false,
                        ))),
                )
                .child(action_button(
                    "settings-save-backend-url",
                    "Save URL",
                    ActionKind::Secondary,
                    theme,
                    true,
                    cx,
                    |this, _| this.save_backend_api_url(),
                )),
        )
        .child(
            div()
                .text_size(px(12.0))
                .text_color(gpui_color(colors.muted_foreground))
                .child("Checks the Sonarium API backend for the latest desktop release. Downloads open in your browser; nothing installs automatically."),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_4()
                .child(
                    div()
                        .text_size(px(13.0))
                        .text_color(gpui_color(colors.muted_foreground))
                        .child("Status"),
                )
                .child(
                    div()
                        .text_size(px(13.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(gpui_color(update_status_color))
                        .child(SharedString::from(update_status_text)),
                ),
        )
        .child(
            div().flex().flex_row().flex_wrap().items_center().gap(px(8.0)).child(
                action_button(
                    "settings-check-updates",
                    if update_checking {
                        "Checking…"
                    } else {
                        "Check for updates"
                    },
                    ActionKind::Primary,
                    theme,
                    app.network_allowed() && !update_checking,
                    cx,
                    |this, cx| this.check_for_updates(cx),
                ),
            ),
        );
    if let Some(url) = app.update_status.download_url() {
        updates_card = updates_card.child(settings_line("Download", url, theme));
    }
    content = content.child(updates_card);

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
            )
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
                            .id("restore-path-input")
                            .track_focus(&app.restore_path_focus)
                            .flex_grow(1.0)
                            .min_w(px(220.0))
                            .h(px(38.0))
                            .px(px(12.0))
                            .flex()
                            .items_center()
                            .rounded(px(8.0))
                            .bg(gpui_color(colors.input))
                            .border(px(1.0))
                            .border_color(gpui_color(colors.border))
                            .text_size(px(12.0))
                            .text_color(gpui_color(if app.restore_path_input.is_empty() {
                                colors.muted_foreground
                            } else {
                                colors.input_foreground
                            }))
                            .cursor_pointer()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, window, cx| {
                                    window.focus(&this.restore_path_focus, cx);
                                    cx.notify();
                                }),
                            )
                            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                                if this.restore_path_input.handle_key(event, cx) {
                                    this.restore_encrypted_backup();
                                }
                                cx.notify();
                            }))
                            .child(SharedString::from(app.restore_path_input.display_text(
                                "Path to .snrb backup file to restore…",
                                false,
                                false,
                            ))),
                    )
                    .child(action_button(
                        "settings-browse-backup",
                        "Browse…",
                        ActionKind::Secondary,
                        theme,
                        true,
                        cx,
                        |this, _| {
                            this.pick_file_dialog(
                                "restore_backup",
                                "Select Encrypted Sonarium Backup",
                                "Sonarium Backup",
                                "*.snrb",
                            );
                        },
                    ))
                    .child(action_button(
                        "settings-restore-backup",
                        "Restore .snrb",
                        ActionKind::Secondary,
                        theme,
                        !app.restore_path_input.is_empty()
                            && !app.backup_pass_input.is_empty(),
                        cx,
                        |this, _| this.restore_encrypted_backup(),
                    )),
            )
            .child({
                let mut found = Vec::new();
                for dir in [
                    app.data_dir.join("backups"),
                    std::env::var_os("HOME")
                        .map(|h| PathBuf::from(h).join("Downloads"))
                        .unwrap_or_default(),
                ] {
                    if let Ok(entries) = std::fs::read_dir(dir) {
                        for e in entries.flatten() {
                            let p = e.path();
                            if p.extension().and_then(|x| x.to_str()) == Some("snrb") {
                                found.push(p);
                            }
                        }
                    }
                }
                let mut chips = div().flex().flex_row().flex_wrap().gap(px(6.0));
                for (i, p) in found.into_iter().take(6).enumerate() {
                    let fname = p
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("backup.snrb")
                        .to_string();
                    let p_str = p.to_string_lossy().to_string();
                    chips = chips.child(action_button(
                        format!("backup-chip-{i}"),
                        fname,
                        ActionKind::Quiet,
                        theme,
                        true,
                        cx,
                        move |this, _| {
                            this.restore_path_input.set(p_str.clone());
                        },
                    ));
                }
                chips
            }),
    );

    let mpd_running = app.mpd.is_some();
    let mpd_endpoint = app
        .mpd
        .as_ref()
        .map(|m| format!("127.0.0.1:{}", m.port))
        .unwrap_or_else(|| "127.0.0.1:6600".to_string());
    content = content.child(
        settings_card("MPD Server (mpc / ncmpcpp / Waybar)", theme)
            .child(settings_line(
                "Status",
                if mpd_running { "Listening" } else { "Stopped" },
                theme,
            ))
            .child(settings_line("Endpoint", &mpd_endpoint, theme))
            .child(action_button(
                "settings-toggle-mpd",
                if mpd_running {
                    "Stop MPD Server"
                } else {
                    "Start MPD Server"
                },
                if mpd_running {
                    ActionKind::Secondary
                } else {
                    ActionKind::Primary
                },
                theme,
                true,
                cx,
                |this, _| this.toggle_mpd(),
            )),
    );

    let managed_ytdlp = ytdlp_setup::managed_binary_path(&app.data_dir);
    let ytdlp_status = if managed_ytdlp.is_file() {
        format!("Installed ({})", managed_ytdlp.display())
    } else {
        "Using system yt-dlp (not yet managed)".to_string()
    };
    content = content.child(
        settings_card("Managed yt-dlp (PGP + SHA-256 Verified)", theme)
            .child(settings_line("Binary", &ytdlp_status, theme))
            .child(action_button(
                "settings-install-ytdlp",
                if managed_ytdlp.is_file() {
                    "Update Managed yt-dlp"
                } else {
                    "Install Verified yt-dlp"
                },
                ActionKind::Primary,
                theme,
                app.network_allowed(),
                cx,
                |this, _| this.install_managed_ytdlp(),
            )),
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
                if app.dsp_config.bit_perfect {
                    "Bypassed (bit-perfect)"
                } else if app.dsp_config.enabled {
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
                        "dsp-bit-perfect-toggle",
                        if app.dsp_config.bit_perfect {
                            "Disable Bit-perfect"
                        } else {
                            "Enable Bit-perfect"
                        },
                        if app.dsp_config.bit_perfect {
                            ActionKind::Primary
                        } else {
                            ActionKind::Secondary
                        },
                        theme,
                        true,
                        cx,
                        |this, _| this.toggle_bit_perfect(),
                    ))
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
                "Connection",
                if app.online {
                    "Online"
                } else {
                    "Offline (local library, downloads, favorites and playlists still work)"
                },
                theme,
            ))
            .child(settings_line(
                "Media Privacy Shield",
                if app.media_shield {
                    "Enabled (track details hidden from MPRIS, remote APIs and Discord)"
                } else {
                    "Disabled (track details shared with system media surfaces)"
                },
                theme,
            ))
            .child(
                div()
                    .text_size(px(12.0))
                    .text_color(gpui_color(colors.muted_foreground))
                    .child("While on, playback controls keep working but track title, artist, album, artwork and queue metadata are suppressed outside the app."),
            )
            .child(action_button(
                "settings-toggle-media-shield",
                if app.media_shield {
                    "Disable Media Privacy Shield"
                } else {
                    "Enable Media Privacy Shield"
                },
                if app.media_shield {
                    ActionKind::Primary
                } else {
                    ActionKind::Secondary
                },
                theme,
                true,
                cx,
                |this, _| this.toggle_media_shield(),
            ))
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
            .child(settings_line("Sonarium GPUI", env!("CARGO_PKG_VERSION"), theme))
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


fn lyrics_columns(focus_left: gpui::Div, right_col: gpui::Div) -> gpui::Div {
    div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_start()
        .gap(px(20.0))
        .w_full()
        .min_w(px(0.0))
        .child(focus_left)
        .child(right_col)
}

pub(crate) fn render_lyrics(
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

    let key = app.current_lyrics_key().unwrap_or_default();
    let offset_ms = app.lyrics_offsets.get(&key).copied().unwrap_or(0);
    let pos_ms = app.engine.position().as_millis().min(u64::MAX as u128) as u64;
    let is_loading = app.lyrics.loading_for(&key);
    let visible_doc = app.lyrics.document_for(&key);
    let lyrics_error = app.lyrics.error_for(&key).map(str::to_string);

    let mut content = div().flex().flex_col().gap(px(16.0)).w_full().min_w(px(0.0));

    let source_label = visible_doc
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
    let art = current
        .and_then(|t| t.artwork_path.as_deref())
        .or_else(|| stream.and_then(|s| s.artwork_path.as_deref()));
    let cover_label = current
        .map(|t| t.album.as_str())
        .unwrap_or(title.as_str());
    let grad_top = mix(accent, colors.card, 0.68);
    let grad_bot = colors.card;

    let album_label = current
        .map(|t| t.album.clone())
        .or_else(|| stream.map(|s| s.album.clone()))
        .unwrap_or_default();

    let focus_left = div()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(12.0))
        .w(px(244.0))
        .flex_shrink_0()
        .p(px(16.0))
        .rounded(px(14.0))
        .bg(linear_gradient(
            155.0,
            linear_color_stop(gpui_color(grad_top), 0.0),
            linear_color_stop(gpui_color(grad_bot), 1.0),
        ))
        .border(px(1.0))
        .border_color(gpui_color(colors.border))
        .child(cover_art(theme, cover_label, 210.0, accent, art))
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(3.0))
                .w_full()
                .child(
                    div()
                        .text_size(px(17.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(gpui_color(colors.foreground))
                        .text_center()
                        .w_full()
                        .min_w(px(0.0))
                        .whitespace_normal()
                        .child(SharedString::from(title.clone())),
                )
                .child(
                    div()
                        .text_size(px(13.0))
                        .text_color(gpui_color(colors.muted_foreground))
                        .text_center()
                        .w_full()
                        .min_w(px(0.0))
                        .whitespace_normal()
                        .child(SharedString::from(artist.clone())),
                )
                .when(!album_label.is_empty(), |el| {
                    el.child(
                        div()
                            .text_size(px(11.0))
                            .text_color(gpui_color(colors.muted_foreground.with_alpha(0.75)))
                            .text_center()
                            .w_full()
                            .min_w(px(0.0))
                            .whitespace_normal()
                            .child(SharedString::from(album_label)),
                    )
                }),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(10.0))
                .pt(px(4.0))
                .child(
                    div()
                        .id("focus-prev")
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(34.0))
                        .rounded(px(17.0))
                        .bg(gpui_color(colors.popover))
                        .cursor_pointer()
                        .child(icon(ICON_PREV, 14.0, colors.foreground))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.previous_track();
                            cx.notify();
                        })),
                )
                .child(
                    div()
                        .id("focus-toggle")
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(42.0))
                        .rounded(px(21.0))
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
                        .id("focus-next")
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(34.0))
                        .rounded(px(17.0))
                        .bg(gpui_color(colors.popover))
                        .cursor_pointer()
                        .child(icon(ICON_NEXT, 14.0, colors.foreground))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.next_track();
                            cx.notify();
                        })),
                ),
        );

    let toolbar = div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(px(12.0))
        .w_full()
        .min_w(px(0.0))
        .p(px(14.0))
        .rounded(px(12.0))
        .bg(gpui_color(colors.card))
        .border(px(1.0))
        .border_color(gpui_color(colors.border))
        .child(
            div()
                .flex_grow(1.0)
                .flex_basis(px(160.0))
                .min_w(px(0.0))
                .whitespace_normal()
                .text_size(px(12.0))
                .text_color(gpui_color(colors.muted_foreground))
                .child(SharedString::from(format!("Source: {source_label}"))),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(8.0))
                .min_w(px(0.0))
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

    let mut right_col = div()
        .flex()
        .flex_col()
        .gap(px(14.0))
        .flex_grow(1.0)
        .flex_basis(px(300.0))
        .min_w(px(0.0));
    right_col = right_col.child(toolbar);

    if is_loading {
        right_col = right_col.child(
            info_card(theme).child(
                div()
                    .text_size(px(14.0))
                    .text_color(gpui_color(colors.muted_foreground))
                    .child("Looking up lyrics (local .lrc → embedded tags → LRCLIB)…"),
            ),
        );
        return content
            .child(lyrics_columns(focus_left, right_col))
            .into_any_element();
    }

    if let Some(err) = &lyrics_error {
        right_col = right_col.child(
            info_card(theme).child(
                div()
                    .text_size(px(13.0))
                    .text_color(gpui_color(colors.accent_red))
                    .child(SharedString::from(err.clone())),
            ),
        );
    }

    let Some(doc) = visible_doc else {
        right_col = right_col.child(
            info_card(theme).child(
                div()
                    .text_size(px(14.0))
                    .text_color(gpui_color(colors.muted_foreground))
                    .child("No lyrics found for this track. Drop a matching .lrc file next to the audio file or click Refresh to retry LRCLIB."),
            ),
        );
        return content
            .child(lyrics_columns(focus_left, right_col))
            .into_any_element();
    };

    if doc.kind == lyrics::LyricsKind::Instrumental {
        right_col = right_col.child(
            info_card(theme).child(
                div()
                    .text_size(px(16.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(gpui_color(colors.foreground))
                    .child("♪ Instrumental track"),
            ),
        );
        return content
            .child(lyrics_columns(focus_left, right_col))
            .into_any_element();
    }

    let active_idx = if doc.kind == lyrics::LyricsKind::Synced {
        lyrics::active_line_index(&doc.lines, pos_ms, offset_ms)
    } else {
        None
    };

    let mut lines_box = div()
        .flex()
        .flex_col()
        .w_full()
        .min_w(px(0.0))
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
            .w_full()
            .min_w(px(0.0))
            .items_start()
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
            let seek_ms = (ts as i64 - offset_ms).max(0) as u64;
            row = row.cursor_pointer().on_click(cx.listener(move |this, _, _, cx| {
                this.seek_to(seek_ms);
                cx.notify();
            }));
        }

        if let Some(badge) = time_badge {
            row = row.child(
                div()
                    .w(px(46.0))
                    .flex_shrink_0()
                    .pt(px(3.0))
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
                .flex_shrink(1.0)
                .min_w(px(0.0))
                .w_full()
                .pr(px(6.0))
                .whitespace_normal()
                .text_size(px(if is_active { 18.0 } else { 15.0 }))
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

    right_col = right_col.child(lines_box);
    content = content.child(lyrics_columns(focus_left, right_col));
    content.into_any_element()
}


pub(crate) fn render_history(
    app: &SonariumApp,
    theme: &Theme,
    cx: &mut Context<SonariumApp>,
) -> gpui::AnyElement {
    let colors = &theme.colors;
    let hover_bg = mix(colors.background, colors.foreground, 0.06);
    let snap = &app.history_snapshot;

    let mut content = div().flex().flex_col().gap(px(20.0));

    let mut range_row = div().flex().flex_row().flex_wrap().items_center().gap(px(8.0));
    for r in [
        HistoryRange::Today,
        HistoryRange::Days7,
        HistoryRange::Days30,
        HistoryRange::AllTime,
    ] {
        let active = app.history_range == r;
        range_row = range_row.child(action_button(
            format!("history-range-{}", r.label()),
            r.label(),
            if active {
                ActionKind::Primary
            } else {
                ActionKind::Secondary
            },
            theme,
            true,
            cx,
            move |this, _| this.set_history_range(r),
        ));
    }
    content = content.child(range_row);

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
                .on_click(cx.listener(move |this, _, window, cx| {
                    if is_local {
                        if let Some(pos) = this
                            .library
                            .iter()
                            .position(|t| t.path.to_string_lossy() == provider_id)
                        {
                            this.play_list(vec![pos], 0);
                        }
                    } else {
                        this.set_search_query(title_clone.clone());
                        window.focus(&this.search_focus, cx);
                        this.navigate_to(View::Search, None, None, None);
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

pub(crate) fn render_health(
    app: &SonariumApp,
    theme: &Theme,
    cx: &mut Context<SonariumApp>,
) -> gpui::AnyElement {
    let colors = &theme.colors;
    let hover_bg = mix(colors.card, colors.foreground, 0.06);
    let computed;
    let report = if let Some(r) = &app.health_report {
        r
    } else {
        computed = health::audit_library(&app.library, &app.playlists);
        &computed
    };

    let mut content = div().flex().flex_col().gap(px(20.0));
    content = content.child(
        div()
            .flex()
            .flex_row()
            .flex_wrap()
            .gap(px(12.0))
            .child(stat_card(
                "Missing Artwork",
                report.missing_artwork.len().to_string(),
                colors.accent_yellow,
                theme,
            ))
            .child(stat_card(
                "Missing Tags",
                report.missing_tags.len().to_string(),
                colors.accent_orange,
                theme,
            ))
            .child(stat_card(
                "Duplicates",
                report.duplicate_groups.len().to_string(),
                colors.accent_purple,
                theme,
            ))
            .child(stat_card(
                "Broken Refs",
                report.missing_files.len().to_string(),
                colors.accent_red,
                theme,
            )),
    );

    content = content.child(
        div()
            .flex()
            .flex_row()
            .flex_wrap()
            .gap(px(10.0))
            .child(action_button(
                "health-rescan",
                "Rescan & Audit",
                ActionKind::Secondary,
                theme,
                true,
                cx,
                |this, _| {
                    this.rescan();
                    this.refresh_health();
                },
            ))
            .child(action_button(
                "health-enrich-art",
                "Enrich Missing Artwork (up to 25)",
                ActionKind::Primary,
                theme,
                !report.missing_artwork.is_empty(),
                cx,
                |this, _| this.enrich_health_missing_artwork(),
            ))
            .child(action_button(
                "health-prune-broken",
                "Prune Broken Playlist Entries",
                ActionKind::Secondary,
                theme,
                !report.missing_files.is_empty(),
                cx,
                |this, _| this.prune_broken_playlist_refs(),
            )),
    );

    if !report.missing_files.is_empty() {
        let mut card = settings_card("Broken Playlist Entries", theme);
        for (i, (_, pl_name, path)) in report.missing_files.iter().take(40).enumerate() {
            card = card.child(
                div()
                    .id(SharedString::from(format!("health-miss-{i}")))
                    .flex()
                    .flex_row()
                    .justify_between()
                    .gap(px(10.0))
                    .px(px(10.0))
                    .py(px(6.0))
                    .rounded(px(6.0))
                    .bg(gpui_color(colors.background))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(gpui_color(colors.accent_red))
                            .child(SharedString::from(pl_name.clone())),
                    )
                    .child(
                        div()
                            .flex_grow(1.0)
                            .min_w(px(0.0))
                            .overflow_hidden()
                            .text_ellipsis()
                            .whitespace_nowrap()
                            .text_size(px(12.0))
                            .text_color(gpui_color(colors.muted_foreground))
                            .child(SharedString::from(path.display().to_string())),
                    ),
            );
        }
        content = content.child(card);
    }

    if !report.missing_tags.is_empty() {
        let mut card = settings_card("Missing Tags (click to edit)", theme);
        for &idx in report.missing_tags.iter().take(40) {
            let Some(tr) = app.library.get(idx) else {
                continue;
            };
            card = card.child(
                div()
                    .id(SharedString::from(format!("health-tag-{idx}")))
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(px(10.0))
                    .px(px(10.0))
                    .py(px(7.0))
                    .rounded(px(6.0))
                    .bg(gpui_color(colors.background))
                    .hover(move |s| s.bg(gpui_color(hover_bg)))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_tag_editor(idx, window, cx);
                        cx.notify();
                    }))
                    .child(
                        div()
                            .text_size(px(13.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(gpui_color(colors.foreground))
                            .child(SharedString::from(tr.title.clone())),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(gpui_color(colors.muted_foreground))
                            .child(SharedString::from(format!("{} · {}", tr.artist, tr.album))),
                    ),
            );
        }
        content = content.child(card);
    }

    if !report.duplicate_groups.is_empty() {
        let mut card = settings_card("Duplicate Tracks", theme);
        for (gi, group) in report.duplicate_groups.iter().take(25).enumerate() {
            let mut gbox = div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .p(px(10.0))
                .rounded(px(8.0))
                .bg(gpui_color(colors.background));
            for &idx in group {
                let Some(tr) = app.library.get(idx) else {
                    continue;
                };
                gbox = gbox.child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap(px(10.0))
                        .child(
                            div()
                                .flex_grow(1.0)
                                .min_w(px(0.0))
                                .overflow_hidden()
                                .text_ellipsis()
                                .whitespace_nowrap()
                                .text_size(px(12.0))
                                .text_color(gpui_color(colors.foreground))
                                .child(SharedString::from(format!(
                                    "{} — {} ({})",
                                    tr.title,
                                    tr.artist,
                                    tr.path.display()
                                ))),
                        )
                        .child(action_button(
                            format!("health-dup-dir-{gi}-{idx}"),
                            "Folder",
                            ActionKind::Quiet,
                            theme,
                            true,
                            cx,
                            move |this, _| this.reveal_in_folder(idx),
                        )),
                );
            }
            card = card.child(gbox);
        }
        content = content.child(card);
    }

    if report.missing_files.is_empty()
        && report.missing_tags.is_empty()
        && report.duplicate_groups.is_empty()
        && report.missing_artwork.is_empty()
    {
        content = content.child(
            info_card(theme).child(
                div()
                    .text_size(px(14.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(gpui_color(colors.accent_green))
                    .child("Library looks healthy — no issues detected!"),
            ),
        );
    }

    content.into_any_element()
}

