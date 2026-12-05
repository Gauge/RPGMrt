//! Non-blocking native file/folder picker via `rfd` (XDG Desktop Portal on
//! Linux, native COM dialog on Windows).

use std::path::PathBuf;

/// Whether a native file picker can be opened on this machine.
///
/// On Windows, the native COM dialog is always available. On Linux, `rfd` uses
/// the XDG Desktop Portal over the session D-Bus; if no session bus or portal
/// service is running (e.g. headless sessions or minimal WMs), fall back to
/// the manual path input field.
pub(super) fn detect_available() -> bool {
    #[cfg(target_os = "windows")]
    {
        true
    }
    #[cfg(target_os = "linux")]
    {
        linux_portal_available()
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        false
    }
}

#[cfg(target_os = "linux")]
#[allow(
    clippy::disallowed_methods,
    reason = "Called on a background worker thread by App::probe_picker"
)]
fn linux_portal_available() -> bool {
    let has_bus = std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_some_and(|v| !v.is_empty())
        || std::env::var_os("XDG_RUNTIME_DIR")
            .is_some_and(|dir| PathBuf::from(dir).join("bus").exists());
    if !has_bus {
        return false;
    }
    if let Ok(output) = std::process::Command::new("busctl")
        .args(["--user", "status", "org.freedesktop.portal.Desktop"])
        .output()
    {
        return output.status.success();
    }
    if let Ok(output) = std::process::Command::new("gdbus")
        .args([
            "call",
            "--session",
            "--dest",
            "org.freedesktop.DBus",
            "--object-path",
            "/org/freedesktop/DBus",
            "--method",
            "org.freedesktop.DBus.NameHasOwner",
            "org.freedesktop.portal.Desktop",
        ])
        .output()
    {
        return output.status.success() && String::from_utf8_lossy(&output.stdout).contains("true");
    }
    false
}

/// Open the native folder picker for a game library folder. Run on a worker
/// thread so the UI stays responsive while the dialog is open.
pub(super) fn pick_folder() -> Option<PathBuf> {
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    {
        rfd::FileDialog::new()
            .set_title(super::i18n::tr("picker-game-folder-title"))
            .pick_folder()
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        None
    }
}

/// Open the native file picker for a `.gguf` model file. Run on a worker
/// thread so the UI stays responsive while the dialog is open.
pub(super) fn pick_gguf_file() -> Option<PathBuf> {
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    {
        rfd::FileDialog::new()
            .set_title(super::i18n::tr("picker-gguf-file-title"))
            .add_filter(super::i18n::tr("picker-gguf-filter-label"), &["gguf"])
            .pick_file()
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        None
    }
}
