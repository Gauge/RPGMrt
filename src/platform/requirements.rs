//! What this PC has installed, for the system check (`crate::requirements`).
//!
//! Every probe here is cheap: file and environment lookups, plus one
//! `bwrap --version` on Linux. Nothing is downloaded and no game is started.

use crate::requirements::{Facts, Probe};
use std::path::Path;

/// Free bytes on the filesystem that holds `dir`, measured at the nearest
/// folder that exists: on a first start the data folder is not created yet.
fn free_space(dir: &Path) -> Result<u64, String> {
    let existing = dir
        .ancestors()
        .find(|path| path.is_dir())
        .ok_or_else(|| format!("no existing folder above {}", dir.display()))?;
    crate::platform::free_space(existing).map_err(|error| format!("{error:#}"))
}

#[cfg(target_os = "linux")]
pub(crate) fn gather(data_dir: &Path) -> Facts {
    use super::diagnostic::{bwrap_version, has_program, x11};
    use crate::requirements::Display;

    let protons = super::find_protons()
        .iter()
        .map(|path| super::proton_name(path))
        .collect();
    let bubblewrap = if !has_program("bwrap") {
        Probe::Missing
    } else {
        bwrap_version().map_or_else(
            || Probe::Unknown("bwrap --version gave no version".into()),
            Probe::Found,
        )
    };
    let wayland = ["WAYLAND_DISPLAY", "WAYLAND_SOCKET"]
        .iter()
        .any(|name| std::env::var_os(name).is_some_and(|value| !value.is_empty()));
    // Diagnostics without gamescope need the same X11 socket that
    // `diagnostic::x11` binds into the sandbox; Wayland alone is not enough.
    let display = match (x11().is_some(), wayland) {
        (true, true) => Display::Xwayland,
        (true, false) => Display::X11,
        (false, true) => Display::WaylandOnly,
        (false, false) => Display::None,
    };
    Facts {
        protons: Some(protons),
        gamescope: Some(has_program("gamescope")),
        bubblewrap: Some(bubblewrap),
        display: Some(display),
        vc_runtime: None,
        gpu_backends: None,
        free_space: free_space(data_dir),
    }
}

/// The DLLs every pinned Windows llama.cpp build imports without bundling.
/// Verified 2026-11-26 with `objdump -p` on b12627's CPU, CUDA 12.4 and
/// Vulkan ZIPs (`runtime/release.rs`): llama-server.exe, llama.dll and the
/// ggml DLLs import VCRUNTIME140.dll, VCRUNTIME140_1.dll and MSVCP140.dll.
/// The managed install puts them beside `llama-server.exe`; System32 is the
/// fallback when that copy is missing.
#[cfg(target_os = "windows")]
pub(crate) const VC_RUNTIME_DLLS: [&str; 3] =
    ["vcruntime140.dll", "vcruntime140_1.dll", "msvcp140.dll"];

/// Left in `<data>/runtime` while an install couldn't place the runtime
/// app-local and Windows didn't have it either; a later install removes it.
#[cfg(target_os = "windows")]
const VC_MISSING_MARKER: &str = ".vc-runtime-missing";

/// Record whether the last managed install lacked the runtime entirely.
#[cfg(target_os = "windows")]
pub(crate) fn note_vc_runtime_missing(data_dir: &Path, missing: bool) {
    let marker = data_dir.join("runtime").join(VC_MISSING_MARKER);
    let _ = if missing {
        std::fs::create_dir_all(data_dir.join("runtime")).and_then(|()| std::fs::write(marker, b""))
    } else {
        std::fs::remove_file(marker)
    };
}

/// Whether System32 has every DLL llama-server imports.
#[cfg(target_os = "windows")]
fn system_vc_runtime_probe() -> Result<bool, String> {
    match std::env::var_os("SystemRoot") {
        Some(root) => {
            let system = Path::new(&root).join("System32");
            Ok(VC_RUNTIME_DLLS.iter().all(|dll| system.join(dll).is_file()))
        }
        None => Err("SystemRoot is not set".to_owned()),
    }
}

#[cfg(target_os = "windows")]
pub(crate) fn system_vc_runtime() -> bool {
    system_vc_runtime_probe().unwrap_or(false)
}

/// Whether every managed llama.cpp install under `<data>/runtime` has its
/// app-local runtime. With no install yet, the first one will bring it,
/// unless the last attempt couldn't.
#[cfg(target_os = "windows")]
fn app_local_vc_runtime(data_dir: &Path) -> Result<bool, String> {
    if data_dir.join("runtime").join(VC_MISSING_MARKER).exists() {
        return Ok(false);
    }
    let entries = match std::fs::read_dir(data_dir.join("runtime")) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(true),
        Err(error) => {
            return Err(format!(
                "could not read the managed runtime folder: {error}"
            ))
        }
    };
    for entry in entries {
        let install = entry.map_err(|error| error.to_string())?.path();
        let name = install.file_name().unwrap_or_default().to_string_lossy();
        if name.starts_with("llama-")
            && install.join("llama-server.exe").is_file()
            && !VC_RUNTIME_DLLS
                .iter()
                .all(|dll| install.join(dll).is_file())
        {
            return Ok(false);
        }
    }
    Ok(true)
}

#[cfg(target_os = "windows")]
pub(crate) fn gather(data_dir: &Path) -> Facts {
    let vc_runtime = match (system_vc_runtime_probe(), app_local_vc_runtime(data_dir)) {
        (Ok(true), _) | (_, Ok(true)) => Probe::Found(()),
        (Ok(false), Ok(false)) => Probe::Missing,
        (Err(why), _) | (_, Err(why)) => Probe::Unknown(why),
    };
    Facts {
        protons: None,
        gamescope: None,
        bubblewrap: None,
        display: None,
        vc_runtime: Some(vc_runtime),
        gpu_backends: None,
        free_space: free_space(data_dir),
    }
}

#[cfg(all(test, target_os = "windows"))]
mod tests {
    use super::*;

    #[test]
    fn app_local_runtime_counts_as_installed_and_its_absence_is_the_fallback() {
        let dir = crate::platform::tests::TestDir::new();
        // No managed install yet: the first one brings the runtime.
        assert_eq!(app_local_vc_runtime(&dir.0), Ok(true));
        let install = dir.0.join("runtime").join("llama-b12627-cpu");
        std::fs::create_dir_all(&install).unwrap();
        std::fs::write(install.join("llama-server.exe"), b"MZ").unwrap();
        assert_eq!(app_local_vc_runtime(&dir.0), Ok(false));
        for dll in VC_RUNTIME_DLLS {
            std::fs::write(install.join(dll), b"MZ").unwrap();
        }
        assert_eq!(app_local_vc_runtime(&dir.0), Ok(true));
        assert!(matches!(gather(&dir.0).vc_runtime, Some(Probe::Found(()))));
    }

    #[test]
    fn a_failed_placement_counts_as_missing_until_an_install_succeeds() {
        let dir = crate::platform::tests::TestDir::new();
        note_vc_runtime_missing(&dir.0, true);
        assert_eq!(app_local_vc_runtime(&dir.0), Ok(false));
        note_vc_runtime_missing(&dir.0, false);
        assert_eq!(app_local_vc_runtime(&dir.0), Ok(true));
        // Clearing twice is harmless.
        note_vc_runtime_missing(&dir.0, false);
    }
}
