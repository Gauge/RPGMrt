//! Isolated diagnostic launch.

use anyhow::{ensure, Result};
use std::path::Path;
use std::process::Command;

pub(crate) fn random_id() -> Result<String> {
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes)
        .map_err(|error| anyhow::anyhow!("Could not generate a diagnostic report ID: {error}"))?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

pub(crate) fn lower_priority() -> Result<()> {
    #[cfg(target_os = "linux")]
    rustix::process::nice(19).map_err(std::io::Error::from)?;
    #[cfg(target_os = "windows")]
    super::lower_thread_priority()?;
    Ok(())
}

#[cfg(target_os = "linux")]
pub use linux::needs_visible;
#[cfg(target_os = "linux")]
pub(crate) use linux::{check_worker, command, disabled_reason, has_program, secure_directory};

#[cfg(target_os = "windows")]
pub fn disabled_reason() -> Option<&'static str> {
    None
}

#[cfg(target_os = "windows")]
pub fn needs_visible() -> bool {
    true
}

#[cfg(target_os = "windows")]
pub(crate) fn secure_directory(path: &Path) -> Result<()> {
    std::fs::create_dir(path)?;
    Ok(())
}

#[cfg(target_os = "windows")]
pub(crate) fn command(home: &Path, visible: bool, _proton: Option<&Path>) -> Result<Command> {
    use std::os::windows::process::CommandExt;
    use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;
    ensure!(
        visible,
        "Windows diagnostics require a visible game window."
    );
    let mut command = Command::new(std::env::current_exe()?);
    command
        .creation_flags(CREATE_NO_WINDOW)
        .env("RPGMRT_HOME", home);
    Ok(command)
}

#[cfg(target_os = "windows")]
pub(crate) fn check_worker(visible: bool) -> Result<()> {
    ensure!(
        visible,
        "Windows diagnostics require a visible game window."
    );
    Ok(())
}

#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use anyhow::Context;
    use std::fs;
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    use std::path::PathBuf;

    pub(crate) fn has_program(name: &str) -> bool {
        std::env::var_os("PATH").is_some_and(|path| {
            std::env::split_paths(&path).any(|dir| {
                dir.join(name)
                    .metadata()
                    .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
            })
        })
    }

    pub(crate) fn x11() -> Option<(std::ffi::OsString, PathBuf)> {
        let display = std::env::var_os("DISPLAY")?;
        let number = display.to_str()?.strip_prefix(':')?.split('.').next()?;
        if number.is_empty() || !number.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        let socket = Path::new("/tmp/.X11-unix").join(format!("X{number}"));
        socket.exists().then_some((display, socket))
    }

    pub fn needs_visible() -> bool {
        !has_program("gamescope")
    }

    pub(crate) fn disabled_reason() -> Option<&'static str> {
        if !has_program("bwrap") {
            Some("Install Bubblewrap to isolate the diagnostic game.")
        } else if needs_visible() && x11().is_none() {
            Some("Install Gamescope or sign in to an X11 desktop to run diagnostics.")
        } else {
            None
        }
    }

    pub(crate) fn secure_directory(path: &Path) -> Result<()> {
        fs::DirBuilder::new().mode(0o700).create(path)?;
        Ok(())
    }

    fn radeon_devices() -> Vec<PathBuf> {
        let drm = Path::new("/sys/class/drm");
        let Ok(entries) = fs::read_dir(drm) else {
            return Vec::new();
        };
        entries
            .filter_map(|entry| {
                let entry = entry.ok()?;
                let name = entry.file_name();
                let name = name.to_str()?;
                let index = name
                    .strip_prefix("renderD")
                    .or_else(|| name.strip_prefix("card"))?;
                if !index.bytes().all(|byte| byte.is_ascii_digit()) {
                    return None;
                }
                let vendor = fs::read_to_string(entry.path().join("device/vendor")).ok()?;
                let node = Path::new("/dev/dri").join(name);
                (vendor.trim() == "0x1002" && node.exists()).then_some(node)
            })
            .collect()
    }

    /// Valve's Proton writes into its own folder on every run (`dist.lock`,
    /// the steampipe fixups, a missing default prefix). GE-Proton ships with
    /// those already applied and only reads its folder.
    pub(super) fn writes_into_install(proton: &Path) -> bool {
        proton.join("steampipe_fixups.json").exists()
            || proton.join("dist").exists()
            || !proton.join("files/share/default_pfx").is_dir()
    }

    /// The bubblewrap arguments that give the Proton install a throwaway
    /// tmpfs overlay: writes land in memory and the host folder stays
    /// read-only. The overlay must be on the resolved path, because Steam
    /// roots such as `~/.steam/steam` are symbolic links.
    pub(super) fn overlay_args(proton: &Path) -> Result<Vec<std::ffi::OsString>> {
        let dir = proton.canonicalize().with_context(|| {
            format!("Could not resolve the Proton folder {}.", proton.display())
        })?;
        Ok(vec![
            "--overlay-src".into(),
            dir.clone().into_os_string(),
            "--tmp-overlay".into(),
            dir.into_os_string(),
        ])
    }

    pub(crate) fn bwrap_version() -> Option<(u64, u64)> {
        let output = Command::new("bwrap").arg("--version").output().ok()?;
        parse_bwrap_version(&String::from_utf8_lossy(&output.stdout))
    }

    pub(super) fn parse_bwrap_version(text: &str) -> Option<(u64, u64)> {
        let mut parts = text.split_whitespace().last()?.split('.');
        Some((parts.next()?.parse().ok()?, parts.next()?.parse().ok()?))
    }

    /// Why a tmpfs overlay is unavailable here, or None when bubblewrap and
    /// the kernel both accept one on this directory.
    fn overlay_unsupported(args: &[std::ffi::OsString]) -> Option<Unsupported> {
        if bwrap_version().is_none_or(|version| version < (0, 9)) {
            return Some(Unsupported::Bubblewrap);
        }
        let probe = Command::new("bwrap")
            .args(["--die-with-parent", "--unshare-user", "--ro-bind", "/", "/"])
            .args(args)
            .args(["--", "/bin/true"])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
        (!probe.is_ok_and(|status| status.success())).then_some(Unsupported::Kernel)
    }

    #[derive(Clone, Copy, Debug)]
    pub(super) enum Unsupported {
        Bubblewrap,
        Kernel,
    }

    /// The overlay to add for this Proton, None to run it as is, or the
    /// reason diagnostics cannot run it at all.
    pub(super) fn proton_overlay(
        proton: &Path,
        unsupported: impl FnOnce(&[std::ffi::OsString]) -> Option<Unsupported>,
    ) -> Result<Option<Vec<std::ffi::OsString>>> {
        let args = overlay_args(proton)?;
        let Some(reason) = unsupported(&args) else {
            return Ok(Some(args));
        };
        if !writes_into_install(proton) {
            return Ok(None);
        }
        let name = crate::platform::proton_name(proton);
        let name = if name.starts_with("Proton") {
            format!("Valve's {name}")
        } else {
            name
        };
        let (why, remedy) = match reason {
            Unsupported::Bubblewrap => ("bubblewrap 0.9 or newer is needed", "update bubblewrap"),
            Unsupported::Kernel => (
                "the kernel refused the overlay bubblewrap needs",
                "allow unprivileged overlay mounts",
            ),
        };
        anyhow::bail!(
            "Diagnostics can't run {name} in its sandbox on this system ({why}). \
             Choose a GE-Proton build for diagnostics, or {remedy}."
        )
    }

    pub(crate) fn command(home: &Path, visible: bool, proton: Option<&Path>) -> Result<Command> {
        if let Some(reason) = disabled_reason() {
            anyhow::bail!("{reason}");
        }
        let overlay = proton
            .map(|proton| proton_overlay(proton, overlay_unsupported))
            .transpose()?
            .flatten();
        let mut command = Command::new("bwrap");
        // The filesystem is read-only except for the disposable home and private
        // temporary directories. A minimal /dev gives the game only Radeon DRM
        // devices and keeps the desktop display, D-Bus and audio sockets out.
        command.args([
            "--die-with-parent",
            "--new-session",
            "--unshare-user",
            "--unshare-pid",
            "--unshare-net",
            "--unshare-ipc",
            "--cap-drop",
            "ALL",
            "--ro-bind",
            "/",
            "/",
        ]);
        // Never bind the Proton folder read-write; it gets a disposable
        // overlay instead.
        command.args(overlay.unwrap_or_default());
        command.args([
            "--dev",
            "/dev",
            "--proc",
            "/proc",
            "--tmpfs",
            "/tmp",
            "--tmpfs",
            "/run",
            "--dir",
            "/dev/shm",
            "--dir",
            "/tmp/.X11-unix",
            "--dir",
            "/tmp/rpgt-runtime",
            "--dir",
            "/tmp/rpgt-home",
            "--dir",
            "/dev/dri",
        ]);
        let devices = radeon_devices();
        for device in &devices {
            command.arg("--dev-bind").arg(device).arg(device);
        }
        command.arg("--bind").arg(home).arg(home);
        // Keep just the launch inputs. Do not inherit desktop channels,
        // proxy settings, secrets, audio preferences or GPU overrides.
        let path = std::env::var_os("PATH").unwrap_or_default();
        let mut search: Vec<_> = std::env::split_paths(&path).collect();
        let host_home = dirs::home_dir().context("Could not locate the home directory.")?;
        if let Ok(versions) = fs::read_dir(host_home.join(".pyenv/versions")) {
            if let Some(python) = versions
                .flatten()
                .filter_map(|entry| {
                    let name = entry.file_name();
                    let bin = entry.path().join("bin");
                    (name.to_str()?.starts_with("3.13") && bin.join("python3").is_file())
                        .then_some(bin)
                })
                .max()
            {
                search.insert(0, python);
            }
        }
        command
            .env_clear()
            .env("PATH", std::env::join_paths(search)?)
            .env("HOME", "/tmp/rpgt-home")
            .env("LANG", "C.UTF-8")
            .env("XDG_RUNTIME_DIR", "/tmp/rpgt-runtime")
            .env("XDG_CACHE_HOME", "/tmp/rpgt-home/.cache")
            .env("PULSE_SERVER", "unix:/dev/null")
            .env("PIPEWIRE_REMOTE", "/dev/null")
            .env("ALSA_CONFIG_PATH", "/dev/null")
            .env("PROTON_USE_WINED3D", "1")
            .env(
                "STEAM_COMPAT_CLIENT_INSTALL_PATH",
                host_home.join(".steam/steam"),
            )
            .env(
                "STEAM_COMPAT_LIBRARY_PATHS",
                host_home.join(".steam/steam/steamapps"),
            )
            .env("RPGMRT_HOME", home);
        if visible {
            let (display, socket) =
                x11().context("A visible diagnostic requires a local X11 display.")?;
            command.arg("--ro-bind").arg(&socket).arg(&socket);
            command.env("DISPLAY", display);
            let auth = std::env::var_os("XAUTHORITY")
                .map_or_else(|| host_home.join(".Xauthority"), PathBuf::from);
            if auth.is_file() {
                command
                    .args(["--ro-bind"])
                    .arg(auth)
                    .arg("/tmp/rpgt-xauthority");
                command.env("XAUTHORITY", "/tmp/rpgt-xauthority");
            }
        }
        if devices.iter().any(|device| {
            device
                .file_name()
                .is_some_and(|name| name.to_string_lossy().starts_with("renderD"))
        }) {
            command.env("VK_LOADER_DRIVERS_SELECT", "*radeon*");
        } else {
            command
                .env("VK_LOADER_DRIVERS_SELECT", "*lvp*")
                .env("LIBGL_ALWAYS_SOFTWARE", "1");
        }
        // The profile directory must be mode 0700 for Wayland, and core dumps
        // must never outlive the private home.
        command.args(["--", "/bin/sh", "-c",
            "ulimit -c 0; chmod 1777 /tmp/.X11-unix /dev/shm && chmod 700 /tmp/rpgt-runtime && exec \"$@\"", "sh"]);
        command.arg(std::env::current_exe()?);
        Ok(command)
    }

    pub(crate) fn check_worker(_visible: bool) -> Result<()> {
        // A product explorer must be in its own mount and PID namespace as
        // well as passing the developer explorer's network check.
        super::super::require_explorer_isolation()?;
        for namespace in ["mnt", "pid", "net"] {
            let current = fs::read_link(format!("/proc/self/ns/{namespace}"))?;
            let parent = fs::read_link(format!("/proc/1/ns/{namespace}"))?;
            ensure!(
                current == parent,
                "The diagnostic process is outside its private namespace."
            );
        }
        ensure!(
            !Path::new("/run/user").exists() && !Path::new("/dev/snd").exists(),
            "The diagnostic process can access desktop services."
        );
        Ok(())
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    fn fake_proton(root: &Path, name: &str, valve: bool) -> std::path::PathBuf {
        let dir = root.join(name);
        std::fs::create_dir_all(dir.join("files/share")).unwrap();
        std::fs::write(dir.join("proton"), "#!/bin/sh").unwrap();
        std::fs::write(dir.join("filelock.py"), "").unwrap();
        if valve {
            std::fs::write(dir.join("steampipe_fixups.json"), "{}").unwrap();
        } else {
            std::fs::create_dir(dir.join("files/share/default_pfx")).unwrap();
        }
        dir
    }

    #[test]
    fn proton_overlay_is_mounted_on_the_resolved_install() {
        let temp = crate::platform::tests::TestDir::new();
        let real = temp.0.as_path().join("local/share/Steam");
        let proton = fake_proton(&real.join("steamapps/common"), "Proton 10.0", true);
        std::fs::create_dir(temp.0.as_path().join(".steam")).unwrap();
        std::os::unix::fs::symlink(&real, temp.0.as_path().join(".steam/steam")).unwrap();
        let linked = temp
            .0
            .as_path()
            .join(".steam/steam/steamapps/common/Proton 10.0");
        let canonical = proton.canonicalize().unwrap();
        let args = linux::overlay_args(&linked).unwrap();
        assert_eq!(
            args,
            [
                "--overlay-src".into(),
                canonical.clone().into_os_string(),
                "--tmp-overlay".into(),
                canonical.into_os_string(),
            ]
        );
        assert_eq!(
            linux::proton_overlay(&linked, |_| None).unwrap(),
            Some(args)
        );
    }

    #[test]
    fn without_overlays_valve_proton_fails_fast_and_ge_proton_runs_as_before() {
        let temp = crate::platform::tests::TestDir::new();
        let valve = fake_proton(temp.0.as_path(), "Proton 10.0", true);
        let ge = fake_proton(temp.0.as_path(), "GE-Proton11-12", false);
        assert!(linux::writes_into_install(&valve));
        assert!(!linux::writes_into_install(&ge));
        let error = linux::proton_overlay(&valve, |_| Some(linux::Unsupported::Bubblewrap))
            .unwrap_err()
            .to_string();
        assert_eq!(
            error,
            "Diagnostics can't run Valve's Proton 10.0 in its sandbox on this system \
             (bubblewrap 0.9 or newer is needed). Choose a GE-Proton build for diagnostics, \
             or update bubblewrap."
        );
        let error = linux::proton_overlay(&valve, |_| Some(linux::Unsupported::Kernel))
            .unwrap_err()
            .to_string();
        assert!(error.contains("the kernel refused the overlay"));
        assert_eq!(
            linux::proton_overlay(&ge, |_| Some(linux::Unsupported::Bubblewrap)).unwrap(),
            None
        );
        // A build without a default prefix writes one into its folder.
        std::fs::remove_dir(ge.join("files/share/default_pfx")).unwrap();
        assert!(linux::writes_into_install(&ge));
    }

    #[test]
    fn bubblewrap_versions_parse() {
        assert_eq!(
            linux::parse_bwrap_version("bubblewrap 0.13.1\n"),
            Some((0, 13))
        );
        assert_eq!(linux::parse_bwrap_version("bubblewrap 0.8.0"), Some((0, 8)));
        assert!(linux::parse_bwrap_version("").is_none());
        assert!(linux::parse_bwrap_version("bubblewrap 0.8.0") < Some((0, 9)));
    }
}
