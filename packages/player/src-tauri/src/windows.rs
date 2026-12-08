use std::sync::Mutex;

use serde::Deserialize;
use specta::{datatype::DataType, Types};
use tauri::{
    command, utils::config::WindowConfig, AppHandle, Manager, State, WebviewWindow,
    WebviewWindowBuilder,
};

#[cfg(target_os = "linux")]
use glib::object::ObjectType;

#[derive(Deserialize)]
#[serde(transparent)]
pub struct WindowOptions(WindowConfig);

impl specta::Type for WindowOptions {
    fn definition(_: &mut Types) -> DataType {
        // The plugin SDK owns the structural window options type; a plain map
        // keeps the binding free of a Tauri type the frontend does not import.
        DataType::Reference(specta_typescript::define("Record<string, unknown>"))
    }
}

#[derive(Default)]
pub struct WaitingWindow(Mutex<Option<WindowConfig>>);

#[command]
#[specta::specta]
pub fn windows_prepare(
    waiting: State<'_, WaitingWindow>,
    label: String,
    options: WindowOptions,
) -> Result<(), String> {
    let WindowOptions(mut config) = options;
    config.label = label;
    *waiting.0.lock().map_err(|err| err.to_string())? = Some(config);
    Ok(())
}

#[command]
#[specta::specta]
pub fn windows_close(app: AppHandle, label: String) -> Result<(), String> {
    if label == "main" {
        return Err("Not allowed to close the main window via the Windows API".into());
    }
    let Some(window) = app.get_webview_window(&label) else {
        return Ok(());
    };
    window.close().map_err(|err| err.to_string())
}

pub fn build_main_window(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    let config = app
        .config()
        .app
        .windows
        .iter()
        .find(|window| window.label == "main")
        .cloned()
        .unwrap_or_default();

    let builder = WebviewWindowBuilder::from_config(app, &config)?;
    #[cfg(desktop)]
    let builder = child_windows::with_handlers(app, builder);
    let main = builder.build()?;
    #[cfg(desktop)]
    child_windows::close_when_destroyed(&main);
    Ok(main)
}

/// Applies the runtime identity of the main window, using the icon Tauri
/// embedded from the bundle configuration.
pub fn apply_main_window_identity(app: &AppHandle) {
    let Some(main) = app.get_webview_window("main") else {
        log::warn!("main window not found, skipping its icon");
        return;
    };

    if let Some(icon) = app.default_window_icon().cloned() {
        if let Err(err) = main.set_icon(icon) {
            log::warn!("failed to set the main window icon: {err}");
        }
    }

    #[cfg(target_os = "linux")]
    match main.gtk_window() {
        Ok(gtk_window) => {
            // GTK does not expose a safe wrapper for the deprecated wmclass
            // setter. It only takes effect before the window is realized, and
            // the main window starts hidden, so this is the right moment. On
            // Wayland the app id comes from the GLib program name instead,
            // which is set in main().
            unsafe {
                gtk::ffi::gtk_window_set_wmclass(
                    gtk_window.as_ptr().cast(),
                    b"sonarium\0".as_ptr().cast(),
                    b"Sonarium\0".as_ptr().cast(),
                );
            }
        }
        Err(err) => log::warn!("failed to set the main window WM class: {err}"),
    }
}

#[cfg(desktop)]
mod child_windows {
    use tauri::{
        utils::config::WindowConfig,
        webview::{NewWindowFeatures, NewWindowResponse, PageLoadEvent},
        AppHandle, Manager, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent, Wry,
    };

    use super::WaitingWindow;

    pub fn with_handlers<'a>(
        app: &AppHandle,
        builder: WebviewWindowBuilder<'a, Wry, AppHandle>,
    ) -> WebviewWindowBuilder<'a, Wry, AppHandle> {
        let handle = app.clone();
        builder
            .on_new_window(move |url, features| open_waiting_window(&handle, &url, features))
            .on_page_load(|main, payload| {
                if payload.event() == PageLoadEvent::Started {
                    close_child_windows(main.app_handle());
                }
                if payload.event() == PageLoadEvent::Finished && !main.is_visible().unwrap_or(false)
                {
                    // The window starts hidden so opening it does not flash an
                    // empty webview. Show it once the page has loaded even if
                    // the frontend never asks for it itself.
                    if let Err(err) = main.show() {
                        log::warn!("failed to show the main window: {err}");
                    }
                }
            })
    }

    pub fn close_when_destroyed(main: &WebviewWindow) {
        let app = main.app_handle().clone();
        main.on_window_event(move |event| {
            if let WindowEvent::Destroyed = event {
                close_child_windows(&app);
            }
        });
    }

    fn close_child_windows(app: &AppHandle) {
        for (label, window) in app.webview_windows() {
            if label == "main" {
                continue;
            }
            if let Err(err) = window.close() {
                log::error!("Failed to close window {label}: {err}");
            }
        }
    }

    fn open_waiting_window(
        app: &AppHandle,
        url: &Url,
        features: NewWindowFeatures,
    ) -> NewWindowResponse<Wry> {
        if url.path() != "/portal-window.html" {
            log::warn!("Refusing to open a window for: {url}. New windows must use the portal window template.");
            return NewWindowResponse::Deny;
        }

        let Some(config) = take_waiting(app) else {
            log::warn!(
                "Refusing to open a window for: {url}. New windows must use Nuclear's Window API."
            );
            return NewWindowResponse::Deny;
        };

        match build_waiting_window(app, config, features) {
            Ok(window) => NewWindowResponse::Create { window },
            Err(err) => {
                log::error!("Failed to open a window: {err}");
                NewWindowResponse::Deny
            }
        }
    }

    fn take_waiting(app: &AppHandle) -> Option<WindowConfig> {
        let waiting = app.state::<WaitingWindow>();
        let mut waiting = waiting.0.lock().ok()?;
        waiting.take()
    }

    fn build_waiting_window(
        app: &AppHandle,
        mut config: WindowConfig,
        features: NewWindowFeatures,
    ) -> tauri::Result<WebviewWindow> {
        config.url =
            WebviewUrl::External("about:blank".parse().expect("about:blank is a valid url"));

        WebviewWindowBuilder::from_config(app, &config)?
            .window_features(features)
            .build()
    }
}
