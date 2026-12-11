// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(target_os = "linux")]
mod appimage_wayland;

fn main() {
    #[cfg(target_os = "linux")]
    appimage_wayland::preload_host_wayland_client();

    let _ = fix_path_env::fix_all_vars();

    #[cfg(target_os = "macos")]
    fix_macos_temp_dir();

    #[cfg(target_os = "linux")]
    apply_linux_workarounds();

    #[cfg(target_os = "linux")]
    set_desktop_identity();

    #[cfg(target_os = "linux")]
    set_audio_stream_identity();

    app_lib::run();
}

// The Wayland app id is how the shell and the taskbar associate a window with
// its desktop entry, and GTK/GLib derive it from the process program name, so
// it must be set before GTK starts. The value matches the desktop entry
// shipped as com.sonarium.desktop.
#[cfg(target_os = "linux")]
fn set_desktop_identity() {
    glib::set_prgname(Some("com.sonarium.desktop"));
}

#[cfg(target_os = "linux")]
fn set_audio_stream_identity() {
    glib::set_application_name("Sonarium");

    let icon = std::env::var("FLATPAK_ID").unwrap_or_else(|_| "com.sonarium.desktop".to_string());
    // WirePlumber keys `stream-properties` by `application.name="Nuclear"` across both
    // GStreamer `music` and `webaudio` roles. Without `state.restore-props=false`, mute or
    // volume states saved from one `<audio>` pipeline leak onto newly created Web Audio
    // `AudioContext` (`webaudio`) sinks—permanently muting or double-attenuating playback
    // while `currentTime` keeps advancing. Keep `state.restore-target` enabled so user sink
    // selection (e.g. EasyEffects / Bluetooth headphones) is still remembered.
    match std::env::var("PULSE_PROP") {
        Ok(existing) => {
            if !existing.contains("state.restore-props") {
                let updated = if existing.trim().is_empty() {
                    format!("application.icon_name={icon} state.restore-props=false")
                } else {
                    format!("{existing} state.restore-props=false")
                };
                unsafe {
                    std::env::set_var("PULSE_PROP", updated);
                }
            }
        }
        Err(_) => unsafe {
            std::env::set_var(
                "PULSE_PROP",
                format!("application.icon_name={icon} state.restore-props=false"),
            );
        },
    }
}

// macOS GUI apps don't inherit TMPDIR from the login session. It's set per-user
// by launchd, not by the shell, so fix_path_env can't pick it up. confstr with
// _CS_DARWIN_USER_TEMP_DIR returns the correct value.
#[cfg(target_os = "macos")]
fn fix_macos_temp_dir() {
    if std::env::var("TMPDIR").is_ok() {
        return;
    }
    let mut buf = [0u8; 4096];
    let len = unsafe {
        libc::confstr(
            libc::_CS_DARWIN_USER_TEMP_DIR,
            buf.as_mut_ptr() as *mut _,
            buf.len(),
        )
    };
    if len > 0 && len <= buf.len() {
        if let Ok(path) = std::str::from_utf8(&buf[..len - 1]) {
            unsafe { std::env::set_var("TMPDIR", path) };
        }
    }
}

#[cfg(target_os = "linux")]
fn apply_linux_workarounds() {
    // Fix for WebKitGTK GPU rendering failures on various Linux systems including
    // Steam Deck, NVIDIA GPUs, and W**land compositors.
    //
    // WEBKIT_DISABLE_DMABUF_RENDERER: Fixes "Could not create default EGL display:
    // EGL_BAD_PARAMETER" and blank screens on NVIDIA.
    // See: https://github.com/tauri-apps/tauri/issues/9394
    //
    // WEBKIT_DISABLE_COMPOSITING_MODE: Fixes "Failed to get GBM device" errors
    // and crashes on resize with NVIDIA/Steam Deck.
    // See: https://github.com/tauri-apps/tauri/issues/11994
    if std::env::var("WEBKIT_DISABLE_DMABUF_RENDERER").is_err() {
        unsafe {
            std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
        }
    }
    if std::env::var("WEBKIT_DISABLE_COMPOSITING_MODE").is_err() {
        unsafe {
            std::env::set_var("WEBKIT_DISABLE_COMPOSITING_MODE", "1");
        }
    }

    // Route WebKitGTK's audio through pulsesink so PULSE_LATENCY_MSEC applies.
    if std::env::var("GST_PLUGIN_FEATURE_RANK").is_err() {
        unsafe {
            std::env::set_var("GST_PLUGIN_FEATURE_RANK", "pipewiresink:NONE");
        }
    }

    // Request high-latency audio streams. Web Audio's low-latency request
    // forces the PipeWire quantum down below what Bluetooth A2DP can service,
    // killing playback: https://github.com/nukeop/nuclear/discussions/1980
    if std::env::var("PULSE_LATENCY_MSEC").is_err() {
        unsafe {
            std::env::set_var("PULSE_LATENCY_MSEC", "60");
        }
    }
    if std::env::var("PIPEWIRE_LATENCY").is_err() {
        unsafe {
            std::env::set_var("PIPEWIRE_LATENCY", "1024/48000");
        }
    }

    // Prefer native Wayland, then fall back to X11/XWayland. WebKitGTK's Wayland
    // backend reports a negative devicePixelRatio and an absurd font size on
    // some KDE Wayland setups, which lays the React tree out offscreen and
    // leaves a blank window; X11 (via XWayland) renders correctly there.
    // GDK_BACKEND=wayland,x11 lets GDK try Wayland first and drop to XWayland
    // when no compositor is reachable, while x11 skips Wayland entirely when
    // the session has none. An explicitly set GDK_BACKEND is always respected,
    // and SONARIUM_FORCE_X11=1 pins the app to X11 as an escape hatch for
    // compositors that still misbehave. KDE Wayland is pinned to X11 for the
    // same reason; SONARIUM_FORCE_WAYLAND=1 overrides that.
    if std::env::var_os("GDK_BACKEND").is_none() {
        let force_x11 = std::env::var("SONARIUM_FORCE_X11").is_ok_and(|value| value == "1");
        let force_wayland = std::env::var("SONARIUM_FORCE_WAYLAND").is_ok_and(|value| value == "1");
        // KDE Wayland still hits the WebKitGTK fractional-scale bug, so pin it
        // to XWayland unless the user explicitly asks for Wayland.
        let kde_wayland = std::env::var("XDG_CURRENT_DESKTOP")
            .map(|value| value.to_ascii_uppercase().contains("KDE"))
            .unwrap_or(false);
        let backend = if force_wayland {
            "wayland,x11"
        } else if force_x11 || kde_wayland || !wayland_session_available() {
            "x11"
        } else {
            "wayland,x11"
        };
        unsafe {
            std::env::set_var("GDK_BACKEND", backend);
        }
    }

    apply_appimage_fontconfig_workaround();
}

// A Wayland session counts only when its socket exists. Stale WAYLAND_DISPLAY
// values (or a compositor that died) should not hide a working X11 session.
// XDG_SESSION_TYPE is the secondary signal for setups that do not export
// WAYLAND_DISPLAY to child processes.
#[cfg(target_os = "linux")]
fn wayland_session_available() -> bool {
    if let Some(display) = std::env::var_os("WAYLAND_DISPLAY").filter(|value| !value.is_empty()) {
        let display = std::path::Path::new(&display);
        let socket = if display.is_absolute() {
            Some(display.to_path_buf())
        } else {
            std::env::var_os("XDG_RUNTIME_DIR")
                .filter(|dir| !dir.is_empty())
                .map(|dir| std::path::Path::new(&dir).join(display))
        };
        if socket.is_some_and(|socket| socket.exists()) {
            return true;
        }
    }

    std::env::var("XDG_SESSION_TYPE").is_ok_and(|session_type| session_type == "wayland")
}

#[cfg(target_os = "linux")]
fn apply_appimage_fontconfig_workaround() {
    // Ubuntu 22.04's bundled WebKitGTK/Skia inside the AppImage aborts with SIGABRT
    // in colrv1_configure_skpaint when rendering COLRv1 color emoji fonts shipped on
    // newer distros (Fedora 43/44, Bazzite, Nobara, etc.). Reject COLRv1 fonts via a
    // Fontconfig wrapper so Fontconfig falls back to bitmap/CBDT emoji fonts (e.g. Twemoji).
    if std::env::var_os("APPIMAGE").is_none() || std::env::var_os("FONTCONFIG_FILE").is_some() {
        return;
    }

    let base_dir = std::env::var_os("XDG_RUNTIME_DIR")
        .filter(|dir| !dir.is_empty())
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);

    let uid = unsafe { libc::geteuid() };
    let conf_path = base_dir.join(format!("nuclear-appimage-fontconfig-{uid}.conf"));

    const FONTCONFIG_XML: &str = r#"<?xml version="1.0"?>
<!DOCTYPE fontconfig SYSTEM "urn:fontconfig:fonts.dtd">
<fontconfig>
  <include ignore_missing="yes">/etc/fonts/fonts.conf</include>
  <selectfont>
    <rejectfont>
      <glob>*COLRv1*</glob>
      <glob>*colrv1*</glob>
    </rejectfont>
  </selectfont>
</fontconfig>
"#;

    if std::fs::write(&conf_path, FONTCONFIG_XML).is_ok() {
        unsafe {
            std::env::set_var("FONTCONFIG_FILE", &conf_path);
        }
    }
}
