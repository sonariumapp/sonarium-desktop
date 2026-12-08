pub mod adblock;
pub mod bridge;
pub mod commands;
pub mod db;
pub mod discord;
pub mod history;
pub mod http;
pub mod http_api;
pub mod karaoke_ai;
pub mod logging;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub mod media_controls;
pub mod mpd;
pub mod net;
pub mod pagination;
pub mod profile;
mod setup;
pub mod stream_server;
#[cfg(windows)]
mod win_mixer;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub mod windows;
pub mod ytdlp;
pub mod ytdlp_setup;
pub mod ytdlp_verify;

// Maximizes the window when running as a non-steam app in steam
#[cfg(target_os = "linux")]
fn maximize_for_gamescope(app: &tauri::App) {
    use tauri::Manager;

    let is_gamescope = std::env::var("GAMESCOPE_WAYLAND_DISPLAY").is_ok()
        || std::env::var("SteamDeck").map_or(false, |v| v == "1");

    if is_gamescope {
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.maximize();
        }
    }
}

fn typescript_export_config() -> specta_typescript::Typescript {
    specta_typescript::Typescript::default().header("/* eslint-disable */")
}

macro_rules! specta_commands {
    ($($module:ident :: $command:ident),* $(,)?) => {
        tauri_specta::collect_commands![
            commands::is_flatpak,
            commands::copy_dir_recursive,
            commands::extract_zip,
            commands::download_file,
            commands::cancel_download,
            commands::self_update_appimage,
            commands::relaunch_appimage,
            commands::get_runtime_platform,
            commands::self_update_windows,
            commands::self_update_macos,
            commands::sha256_file,
            http::http_fetch,
            ytdlp::ytdlp_search,
            ytdlp::ytdlp_get_stream,
            ytdlp::ytdlp_get_playlist,
            logging::get_startup_logs,
            http_api::http_api_start,
            http_api::http_api_stop,
            http_api::http_api_clear_tokens,
            mpd::mpd_start,
            mpd::mpd_stop,
            stream_server::stream_server_port,
            karaoke_ai::karaoke_ai_status,
            karaoke_ai::karaoke_ai_ensure_ready,
            karaoke_ai::karaoke_ai_separate_track,
            karaoke_ai::karaoke_ai_cancel,
            karaoke_ai::karaoke_ai_clear_cache,
            ytdlp_setup::ytdlp_ensure_installed,
            discord::discord_connect,
            discord::discord_disconnect,
            discord::discord_set_activity,
            discord::discord_clear_activity,
            bridge::bridge_respond,
            bridge::bridge_notify,
            history::commands::history_record_event,
            history::commands::history_fetch,
            history::commands::history_delete_range,
            history::commands::history_hourly_listening_time,
            history::commands::history_daily_listening_time,
            history::commands::history_first_play_at,
            history::commands::history_top_artists,
            history::commands::history_top_albums,
            history::commands::history_top_tracks
            $(, $module::$command)*
        ]
    };
}

fn specta_builder() -> tauri_specta::Builder<tauri::Wry> {
    // `windows` is desktop-only, so its commands are appended only there.
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    let builder = tauri_specta::Builder::<tauri::Wry>::new().commands(specta_commands!(
        windows::windows_prepare,
        windows::windows_close
    ));
    #[cfg(any(target_os = "android", target_os = "ios"))]
    let builder = tauri_specta::Builder::<tauri::Wry>::new().commands(specta_commands!());

    builder
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    let is_flatpak = std::env::var("FLATPAK_ID").is_ok();

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    let profile = profile::parse_profile(std::env::args()).unwrap_or_else(|message| {
        eprintln!("{message}");
        std::process::exit(1);
    });
    #[cfg(any(target_os = "android", target_os = "ios"))]
    let profile: Option<String> = None;

    let mut context: tauri::Context<tauri::Wry> = tauri::generate_context!();
    let default_identifier = context.config().identifier.clone();
    if let Some(name) = &profile {
        context.config_mut().identifier = profile::profile_identifier(&default_identifier, name);
    }

    let specta_builder = specta_builder();

    #[cfg(all(debug_assertions, not(any(target_os = "android", target_os = "ios"))))]
    specta_builder
        .export(
            typescript_export_config(),
            concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../src/services/tauri/bindings.ts"
            ),
        )
        .expect("failed to export typescript bindings");

    let mut builder = tauri::Builder::default()
        .plugin(tauri_plugin_os::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_store::Builder::new().build())
        .plugin(tauri_plugin_upload::init())
        .plugin(setup::log_plugin());

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        builder = builder.plugin(
            tauri_plugin_window_state::Builder::default()
                .with_filter(|label| label == "main")
                .with_state_flags(
                    tauri_plugin_window_state::StateFlags::all()
                        .difference(tauri_plugin_window_state::StateFlags::VISIBLE),
                )
                .build(),
        );

        if !is_flatpak {
            builder = builder
                .plugin(tauri_plugin_updater::Builder::new().build())
                .plugin(tauri_plugin_process::init());
        }
    }

    let builder = builder
        .invoke_handler(specta_builder.invoke_handler())
        .manage(profile::DefaultIdentifier(default_identifier))
        .manage(commands::DownloadRegistry::default());

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    let builder = builder.manage(windows::WaitingWindow::default());

    builder
        .setup(move |app| {
            // The main window is created by us (`create: false` in the config) so
            // the child-window handlers for the window API are attached to it.
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            {
                windows::build_main_window(app.handle())?;
                windows::apply_main_window_identity(app.handle());
            }
            if let Some(name) = &profile {
                log::info!("Using profile {name}");
            }
            logging::mark_startup_complete();
            bridge::init_bridge(app.handle().clone());
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            media_controls::init_media_controls(app.handle().clone());
            mpd::init_mpd(app.handle().clone());
            http_api::init_http_api(app.handle().clone());
            stream_server::init_stream_server(app.handle().clone());
            discord::init_discord(app.handle().clone());
            history::init_history(app.handle().clone());

            #[cfg(windows)]
            win_mixer::init_win_mixer(app.handle().clone());

            #[cfg(target_os = "linux")]
            maximize_for_gamescope(app);

            Ok(())
        })
        .run(context)
        .expect("error while running tauri application");
}
