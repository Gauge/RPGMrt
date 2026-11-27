//! What a GUI-subsystem program needs from Windows: the parent's console for
//! command-line use, message boxes for errors that happen before or instead
//! of the window, and registry strings.

use std::ffi::{OsStr, OsString};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::PathBuf;
use windows_sys::Win32::Foundation::{HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows_sys::Win32::System::Console::{
    AttachConsole, GetStdHandle, SetStdHandle, ATTACH_PARENT_PROCESS, STD_ERROR_HANDLE, STD_HANDLE,
    STD_INPUT_HANDLE, STD_OUTPUT_HANDLE,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    MessageBoxW, MB_ICONERROR, MB_OK, MB_SETFOREGROUND,
};

fn wide(text: &str) -> Vec<u16> {
    OsStr::new(text)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

fn usable(handle: HANDLE) -> bool {
    !handle.is_null() && handle != INVALID_HANDLE_VALUE
}

/// `rpgmrt.exe` is a GUI-subsystem program, so a double-click opens no
/// console window. Started from a terminal, it attaches to that console so
/// the command-line tools print there. Handles the parent redirected (a pipe
/// or a file) are kept. Returns whether output goes anywhere.
pub(crate) fn attach_console() -> bool {
    const STREAMS: [(STD_HANDLE, &str); 3] = [
        (STD_INPUT_HANDLE, "CONIN$"),
        (STD_OUTPUT_HANDLE, "CONOUT$"),
        (STD_ERROR_HANDLE, "CONOUT$"),
    ];
    // SAFETY: plain Win32 calls on this process's standard handles.
    unsafe {
        let before = STREAMS.map(|(id, _)| GetStdHandle(id));
        let attached = AttachConsole(ATTACH_PARENT_PROCESS) != 0;
        for ((id, device), old) in STREAMS.into_iter().zip(before) {
            if usable(old) {
                // AttachConsole may replace a redirected handle; keep the pipe.
                SetStdHandle(id, old);
            } else if attached {
                let name = wide(device);
                let handle = CreateFileW(
                    name.as_ptr(),
                    0x8000_0000 | 0x4000_0000, // GENERIC_READ | GENERIC_WRITE
                    FILE_SHARE_READ | FILE_SHARE_WRITE,
                    std::ptr::null(),
                    OPEN_EXISTING,
                    0,
                    std::ptr::null_mut(),
                );
                if usable(handle) {
                    SetStdHandle(id, handle);
                }
            }
        }
        attached || usable(before[1]) || usable(before[2])
    }
}

fn message_box(title: &str, text: &str, style: u32) {
    let (title, text) = (wide(title), wide(text));
    // SAFETY: both strings are NUL-terminated and outlive the call.
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            text.as_ptr(),
            title.as_ptr(),
            style | MB_OK | MB_SETFOREGROUND,
        );
    }
}

/// A modal error box; returns when it is closed.
pub(crate) fn show_error(title: &str, text: &str) {
    message_box(title, text, MB_ICONERROR);
}

/// A `REG_SZ` value, or `None` when the key or value is missing.
pub(crate) fn registry_string(
    root: windows_sys::Win32::System::Registry::HKEY,
    key: &str,
    value: &str,
) -> Option<OsString> {
    use windows_sys::Win32::System::Registry::{RegGetValueW, RRF_RT_REG_SZ};
    let (key, value) = (wide(key), wide(value));
    let mut bytes = 0u32;
    // SAFETY: the first call only measures; the second fills a buffer of that size.
    unsafe {
        if RegGetValueW(
            root,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut bytes,
        ) != 0
        {
            return None;
        }
        let mut buffer = vec![0u16; (bytes as usize).div_ceil(2)];
        if RegGetValueW(
            root,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut bytes,
        ) != 0
        {
            return None;
        }
        let len = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
        Some(OsString::from_wide(&buffer[..len]))
    }
}

/// Steam's game folder (`<SteamPath>\steamapps\common`), when Steam is
/// installed for this user and the folder exists.
pub(crate) fn steam_library() -> Option<PathBuf> {
    use windows_sys::Win32::System::Registry::HKEY_CURRENT_USER;
    let steam = registry_string(HKEY_CURRENT_USER, r"Software\Valve\Steam", "SteamPath")?;
    // Steam writes the path with forward slashes.
    let steam = PathBuf::from(steam.to_string_lossy().replace('/', "\\"));
    let common = steam.join("steamapps").join("common");
    common.is_dir().then_some(common)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_registry_value_reads_as_none() {
        use windows_sys::Win32::System::Registry::HKEY_CURRENT_USER;
        assert_eq!(
            registry_string(
                HKEY_CURRENT_USER,
                r"Software\RPGMrt-test-missing",
                "Nothing"
            ),
            None
        );
    }

    #[test]
    fn a_registry_string_reads_back() {
        use windows_sys::Win32::System::Registry::{
            RegDeleteTreeW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ,
        };
        let key = format!(r"Software\RPGMrt-test-{}", std::process::id());
        let value = wide(r"C:/Program Files (x86)/Steam");
        // SAFETY: NUL-terminated strings; the data length is in bytes.
        let status = unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                wide(&key).as_ptr(),
                wide("SteamPath").as_ptr(),
                REG_SZ,
                value.as_ptr().cast(),
                (value.len() * 2) as u32,
            )
        };
        assert_eq!(status, 0);
        let read = registry_string(HKEY_CURRENT_USER, &key, "SteamPath");
        unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, wide(&key).as_ptr()) };
        assert_eq!(
            read.as_deref(),
            Some(OsStr::new(r"C:/Program Files (x86)/Steam"))
        );
    }
}
