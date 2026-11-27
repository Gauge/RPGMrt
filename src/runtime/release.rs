use super::{Backend, Download, DownloadProgress};
use anyhow::Result;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};

pub const LLAMA_CPP_TAG: &str = "b12627";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReleasePlatform {
    LinuxX64,
    WindowsX64,
}

#[derive(Clone, Copy, Debug)]
pub struct Build {
    platform: ReleasePlatform,
    backend: Backend,
    archive: Download,
    companion: Option<Download>,
    /// The Visual C++ runtime installed beside `llama-server.exe`.
    vc_runtime: Option<Download>,
}

impl Build {
    pub fn for_device(backend: Backend) -> Result<Self> {
        let platform = if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
            ReleasePlatform::LinuxX64
        } else if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
            ReleasePlatform::WindowsX64
        } else {
            anyhow::bail!("no managed llama.cpp build for this platform");
        };
        Ok(Self::pinned(platform, backend))
    }

    pub fn pinned(platform: ReleasePlatform, backend: Backend) -> Self {
        use Backend::{Cpu, Cuda, Vulkan};
        use ReleasePlatform::{LinuxX64, WindowsX64};
        let (archive, companion) = match (platform, backend) {
            (LinuxX64, Cpu) => (LINUX_CPU, None),
            (LinuxX64, Cuda) => (LINUX_CUDA, Some(LINUX_CUDART)),
            (LinuxX64, Vulkan) => (LINUX_VULKAN, None),
            (WindowsX64, Cpu) => (WINDOWS_CPU, None),
            (WindowsX64, Cuda) => (WINDOWS_CUDA, Some(WINDOWS_CUDART)),
            (WindowsX64, Vulkan) => (WINDOWS_VULKAN, None),
        };
        Self {
            platform,
            backend,
            archive,
            companion,
            vc_runtime: (platform == WindowsX64).then_some(WINDOWS_VC_RUNTIME),
        }
    }

    pub fn vc_runtime(&self) -> Option<Download> {
        self.vc_runtime
    }

    pub fn archive(&self) -> Download {
        self.archive
    }

    pub fn companion(&self) -> Option<Download> {
        self.companion
    }

    pub fn server_file_name(&self) -> &'static str {
        match self.platform {
            ReleasePlatform::LinuxX64 => "llama-server",
            ReleasePlatform::WindowsX64 => "llama-server.exe",
        }
    }

    /// Verify the pinned archives and publish a fully extracted host build.
    pub fn install(
        &self,
        app_dir: &Path,
        progress: impl FnMut(DownloadProgress) -> ControlFlow<()>,
    ) -> Result<PathBuf> {
        #[cfg(target_os = "linux")]
        if self.platform == ReleasePlatform::LinuxX64 && cfg!(target_arch = "x86_64") {
            return self.install_host(app_dir, progress);
        }
        #[cfg(target_os = "windows")]
        if self.platform == ReleasePlatform::WindowsX64 && cfg!(target_arch = "x86_64") {
            return self.install_host(app_dir, progress);
        }
        let _ = (app_dir, progress);
        anyhow::bail!(
            "installation of the {:?} {} managed runtime is not supported yet",
            self.platform,
            self.backend
        )
    }
}

/// `install.json` is compared byte for byte with the pinned build's record
/// (version 1). Any other record, a newer version included, is refused, so a
/// newer RPGMrt's install is never run as this build.
fn check_install_record(found: &[u8], manifest: &[u8], system_manifest: &[u8]) -> Result<()> {
    anyhow::ensure!(
        found == manifest || found == system_manifest,
        "installed runtime does not match the pinned build"
    );
    Ok(())
}

impl Build {
    fn install_host(
        &self,
        app_dir: &Path,
        mut progress: impl FnMut(DownloadProgress) -> ControlFlow<()>,
    ) -> Result<PathBuf> {
        use super::download::{lock, managed_directory};
        use super::{DownloadStore, Storage};
        use anyhow::{ensure, Context};
        use std::fs;

        let runtime = managed_directory(app_dir, Storage::Runtime)?;
        let store = DownloadStore::new(app_dir);
        let _install_lock = lock(&runtime.join(".install.lock"))?;
        let kind = match self.backend {
            Backend::Cpu => "cpu",
            Backend::Cuda => "cuda",
            Backend::Vulkan => "vulkan",
        };
        let install = runtime.join(format!("llama-{LLAMA_CPP_TAG}-{kind}"));
        let mut manifest = serde_json::json!({
            "version": 1,
            "archive_sha256": self.archive.sha256,
            "companion_sha256": self.companion.map(|asset| asset.sha256),
        });
        // A Windows install made before the runtime was bundled has the same
        // record without this field; it is rebuilt from its verified archives.
        let earlier = serde_json::to_vec(&manifest)?;
        if let Some(asset) = self.vc_runtime {
            manifest["vc_runtime_sha256"] = asset.sha256.into();
        }
        // An install that relies on the runtime Windows has in System32,
        // because the app-local copy couldn't be placed.
        let mut system_manifest = manifest.clone();
        system_manifest["vc_runtime"] = "system".into();
        let system_manifest = serde_json::to_vec(&system_manifest)?;
        let manifest = serde_json::to_vec(&manifest)?;
        if install.try_exists()? && self.vc_runtime.is_some() {
            let found = fs::read(install.join("install.json"))
                .context("reading managed runtime installation record")?;
            // Rebuilt: an install from before the runtime was bundled, and
            // one that relied on Windows' copy after Windows lost it.
            if found == earlier || (found == system_manifest && !system_vc_runtime()) {
                fs::remove_dir_all(&install)
                    .context("replacing a managed runtime without its Visual C++ runtime")?;
            }
        }
        if install.try_exists()? {
            ensure!(
                fs::symlink_metadata(&install)?.is_dir() && install.canonicalize()? == install,
                "managed build is not a real directory"
            );
            let found = fs::read(install.join("install.json"))
                .context("reading managed runtime installation record")?;
            check_install_record(&found, &manifest, &system_manifest)?;
            #[cfg(target_os = "windows")]
            if !install
                .join(self.server_file_name())
                .try_exists()
                .context(crate::platform::windows::runtime::SERVER_BLOCKED)?
            {
                // Only a directory with this build's pinned record is eligible
                // for repair. Its verified archives are reused by the store.
                fs::remove_dir_all(&install)
                    .context(crate::platform::windows::runtime::SERVER_BLOCKED)?;
            } else {
                // An install that brought its own runtime keeps all three
                // DLLs: one quarantined or deleted is placed again.
                if found == manifest {
                    if let Some(asset) = self.vc_runtime {
                        restore_vc_runtime(app_dir, &install, || {
                            store
                                .download(Storage::Runtime, asset, &mut progress)
                                .map(|verified| verified.path().to_owned())
                        })?;
                    }
                }
                return self.checked_server(&install);
            }
            #[cfg(target_os = "linux")]
            return self.checked_server(&install);
        }

        let archive = store.download(Storage::Runtime, self.archive, &mut progress)?;
        let companion = self
            .companion
            .map(|asset| store.download(Storage::Runtime, asset, &mut progress))
            .transpose()?;
        let mut uses_system_vc = false;
        let vc_runtime = match self
            .vc_runtime
            .map(|asset| store.download(Storage::Runtime, asset, &mut progress))
            .transpose()
        {
            Ok(verified) => verified,
            Err(error) => {
                vc_runtime_fallback(app_dir, error, system_vc_runtime())?;
                uses_system_vc = true;
                None
            }
        };
        let stage = runtime.join(format!(".llama-{LLAMA_CPP_TAG}-{kind}.part"));
        match fs::remove_dir_all(&stage) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e).context("clearing interrupted runtime install"),
        }
        create_install_stage(&stage)?;
        let outcome = (|| {
            extract(archive.path(), &stage, &format!("llama-{LLAMA_CPP_TAG}"))?;
            if let (Some(verified), Some(asset)) = (companion, self.companion) {
                let wrapper = asset
                    .file_name
                    .strip_suffix(".tar.gz")
                    .or_else(|| asset.file_name.strip_suffix(".zip"))
                    .context("invalid CUDA archive name")?;
                extract(verified.path(), &stage, wrapper)?;
            }
            if let Some(verified) = &vc_runtime {
                #[cfg(target_os = "windows")]
                if let Err(error) = install_vc_runtime(verified.path(), &stage) {
                    for (name, _) in VC_RUNTIME_DLLS {
                        let _ = fs::remove_file(stage.join(name));
                    }
                    vc_runtime_fallback(app_dir, error, system_vc_runtime())?;
                    uses_system_vc = true;
                }
                #[cfg(not(target_os = "windows"))]
                let _ = verified;
            }
            self.checked_server(&stage)?;
            let record = if uses_system_vc {
                &system_manifest
            } else {
                &manifest
            };
            crate::config::atomic_write(&stage.join("install.json"), record)?;
            ensure!(
                !install.exists(),
                "managed build appeared during its installation"
            );
            fs::rename(&stage, &install)?;
            self.checked_server(&install)
        })();
        if let Err(error) = outcome {
            match fs::remove_dir_all(&stage) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => {
                    return Err(error).context(format!(
                        "also failed to remove interrupted runtime install: {e}"
                    ))
                }
            }
            return Err(error);
        }
        #[cfg(target_os = "windows")]
        crate::platform::requirements::note_vc_runtime_missing(app_dir, false);
        outcome
    }
}

/// Whether Windows has the Visual C++ runtime in System32.
fn system_vc_runtime() -> bool {
    #[cfg(target_os = "windows")]
    return crate::platform::requirements::system_vc_runtime();
    #[cfg(not(target_os = "windows"))]
    false
}

/// The app-local Visual C++ runtime couldn't be downloaded or placed. With
/// the runtime in System32 the install goes on without it; otherwise the
/// user is asked to install Microsoft's redistributable. A cancel stays a
/// cancel.
fn vc_runtime_fallback(app_dir: &Path, error: anyhow::Error, on_system: bool) -> Result<()> {
    if error
        .chain()
        .any(|cause| cause.to_string() == "download cancelled")
    {
        return Err(error);
    }
    if on_system {
        return Ok(());
    }
    #[cfg(target_os = "windows")]
    crate::platform::requirements::note_vc_runtime_missing(app_dir, true);
    #[cfg(not(target_os = "windows"))]
    let _ = app_dir;
    crate::requirements::request_vc_prompt();
    Err(error.context(format!(
        "{} RPGMrt couldn't download it for you. Install it from Microsoft ({}), then try again.",
        crate::requirements::VC_REDIST_NEEDED,
        crate::requirements::VC_REDIST_URL
    )))
}

impl Build {
    fn checked_server(&self, directory: &Path) -> Result<PathBuf> {
        use anyhow::ensure;
        use std::fs;
        ensure!(
            fs::symlink_metadata(directory)?.is_dir() && directory.canonicalize()? == directory,
            "managed build is not a real directory"
        );
        let path = directory.join(self.server_file_name());
        let metadata = fs::symlink_metadata(&path);
        #[cfg(target_os = "windows")]
        let metadata = {
            use anyhow::Context;
            let _ = crate::platform::windows::runtime::open_managed(&path, false, false)
                .context(crate::platform::windows::runtime::SERVER_BLOCKED)?;
            metadata.context(crate::platform::windows::runtime::SERVER_BLOCKED)?
        };
        #[cfg(target_os = "linux")]
        let metadata = {
            use std::os::unix::fs::PermissionsExt;
            let metadata = metadata?;
            ensure!(
                metadata.permissions().mode() & 0o100 != 0,
                "managed build lacks an executable llama-server"
            );
            metadata
        };
        ensure!(
            metadata.is_file(),
            "managed build lacks a regular llama-server executable"
        );
        Ok(path)
    }
}

#[cfg(target_os = "linux")]
fn create_install_stage(path: &Path) -> Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    Ok(std::fs::DirBuilder::new().mode(0o700).create(path)?)
}

#[cfg(target_os = "windows")]
fn create_install_stage(path: &Path) -> Result<()> {
    Ok(std::fs::create_dir(path)?)
}

#[cfg(target_os = "linux")]
use super::unpack::extract;

/// Copy the Visual C++ runtime DLLs out of Microsoft's redistributable
/// payload into the install, beside `llama-server.exe` (app-local
/// deployment). The payload's SHA-256 was verified by the download store and
/// each DLL is checked against its own pin before it is written.
#[cfg(target_os = "windows")]
fn install_vc_runtime(payload: &Path, stage: &Path) -> Result<()> {
    place_vc_dlls(payload, stage, &VC_RUNTIME_DLLS)
}

/// Write each pinned DLL that `dir` lacks from the payload. A DLL already
/// there is left alone; each one is written beside its final name first, so
/// an interrupted write never leaves a truncated DLL.
#[cfg(target_os = "windows")]
fn place_vc_dlls(payload: &Path, dir: &Path, pins: &[(&str, &str)]) -> Result<()> {
    use anyhow::{ensure, Context};
    use sha2::{Digest, Sha256};
    use std::io::{Read, Write};
    let mut archive = zip::ZipArchive::new(std::fs::File::open(payload)?)?;
    for &(name, sha256) in pins {
        let destination = dir.join(name);
        if destination.try_exists()? {
            continue;
        }
        let mut member = archive
            .by_name(&format!("{VC_RUNTIME_FOLDER}{name}"))
            .with_context(|| format!("the Visual C++ runtime payload lacks {name}"))?;
        let mut bytes = Vec::new();
        member.read_to_end(&mut bytes)?;
        ensure!(
            format!("{:x}", Sha256::digest(&bytes)) == sha256,
            "{name} in the Visual C++ runtime payload does not match its pin"
        );
        let part = dir.join(format!("{name}.part"));
        let _ = std::fs::remove_file(&part);
        let written = std::fs::File::options()
            .write(true)
            .create_new(true)
            .open(&part)
            .and_then(|mut file| {
                file.write_all(&bytes)?;
                file.sync_all()
            })
            .and_then(|()| std::fs::rename(&part, &destination));
        if let Err(error) = written {
            let _ = std::fs::remove_file(&part);
            return Err(error)
                .with_context(|| format!("installing {name} beside llama-server.exe"));
        }
    }
    Ok(())
}

/// Place again any Visual C++ DLL missing from a current managed install,
/// from the verified payload (`payload` downloads it or takes it from the
/// store). If it can't be had, Self Host goes on with Windows' copy or asks
/// for the redistributable, as on a first install.
#[cfg(target_os = "windows")]
fn restore_vc_runtime(
    app_dir: &Path,
    install: &Path,
    payload: impl FnOnce() -> Result<PathBuf>,
) -> Result<()> {
    restore_vc_dlls(
        app_dir,
        install,
        &VC_RUNTIME_DLLS,
        payload,
        system_vc_runtime(),
    )
}

#[cfg(target_os = "windows")]
fn restore_vc_dlls(
    app_dir: &Path,
    install: &Path,
    pins: &[(&str, &str)],
    payload: impl FnOnce() -> Result<PathBuf>,
    on_system: bool,
) -> Result<()> {
    let mut missing = Vec::new();
    for (name, _) in pins {
        if !install.join(name).try_exists()? {
            missing.push(*name);
        }
    }
    if missing.is_empty() {
        return Ok(());
    }
    match payload().and_then(|payload| place_vc_dlls(&payload, install, pins)) {
        Ok(()) => {
            eprintln!(
                "Placed {} again beside llama-server.exe.",
                missing.join(", ")
            );
            crate::platform::requirements::note_vc_runtime_missing(app_dir, false);
            Ok(())
        }
        Err(error) => vc_runtime_fallback(app_dir, error, on_system),
    }
}

#[cfg(target_os = "windows")]
fn extract(archive: &Path, stage: &Path, wrapper: &str) -> Result<()> {
    use anyhow::{ensure, Context};
    use std::fs::{self, File};
    use std::path::Component;
    let mut archive = zip::ZipArchive::new(File::open(archive)?)?;
    for index in 0..archive.len() {
        let mut member = archive.by_index(index)?;
        let member_path = member.enclosed_name().context("unsafe managed ZIP path")?;
        let path = member_path.strip_prefix(wrapper).unwrap_or(&member_path);
        ensure!(!member.is_symlink(), "link in managed runtime ZIP");
        for component in path.components() {
            let Component::Normal(name) = component else {
                anyhow::bail!("invalid path in managed runtime ZIP");
            };
            let name = name.to_string_lossy();
            ensure!(
                !name.contains([':', '\\']) && !name.ends_with(['.', ' ']),
                "invalid Windows path in managed runtime ZIP: {name}"
            );
        }
        let destination = stage.join(path);
        if member.is_dir() {
            fs::create_dir_all(destination)?;
        } else {
            ensure!(
                !path.as_os_str().is_empty(),
                "missing file name in managed runtime ZIP"
            );
            fs::create_dir_all(destination.parent().context("ZIP entry has no parent")?)?;
            let mut file = File::options()
                .write(true)
                .create_new(true)
                .open(&destination)?;
            std::io::copy(&mut member, &mut file)?;
        }
    }
    Ok(())
}

/// Microsoft Visual C++ 2015-2022 runtime 14.44 (Visual Studio 17.14), x64:
/// the redistributable payload Visual Studio's own installer downloads,
/// from the 17.14 release channel manifest. Its URL is content-addressed by
/// the SHA-256. See docs/local-hosting.md, "Visual C++ runtime".
const WINDOWS_VC_RUNTIME: Download = Download {
    file_name: "Microsoft.VC.14.44.17.14.CRT.Redist.X64.base.vsix",
    url: "https://download.visualstudio.microsoft.com/download/pr/45d3b8dd-bced-4b37-9974-142f748d710c/4aaf54db0bfc9435f7c3660e1a00237a4b556042bfeea64bde44c2e0194e6ee5/Microsoft.VC.14.44.17.14.CRT.Redist.X64.base.vsix",
    bytes: 3_224_191,
    sha256: "4aaf54db0bfc9435f7c3660e1a00237a4b556042bfeea64bde44c2e0194e6ee5",
};

/// The redistributable folder inside the payload. `debug_nonredist` is
/// never used: Microsoft forbids distributing it.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
const VC_RUNTIME_FOLDER: &str = "Contents/VC/Redist/MSVC/14.44.35112/x64/Microsoft.VC143.CRT/";

/// The DLLs every pinned b12627 Windows build imports without bundling
/// (`objdump -p`, 2026-11-26), with their SHA-256 in the payload.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
const VC_RUNTIME_DLLS: [(&str, &str); 3] = [
    (
        "vcruntime140.dll",
        "d5e4d9a3e835fa679450145d6a7d94e36573a509317111904d9b3712c30d9066",
    ),
    (
        "vcruntime140_1.dll",
        "1f2d41c4aa5db0bc33ebf7b66d72943a817d7ce6cbe880502a9403823633093f",
    ),
    (
        "msvcp140.dll",
        "0f885b509a685d2bbfa652fed26b5fb31d88fbdab0a978c641d1c7b8aa460aa9",
    ),
];

const LINUX_CPU: Download = Download {
    file_name: "llama-b12627-bin-ubuntu-x64.tar.gz",
    url: "https://github.com/ggml-org/llama.cpp/releases/download/b12627/llama-b12627-bin-ubuntu-x64.tar.gz",
    bytes: 23_226_300,
    sha256: "7a00a31eb63c4a5411d74517e7967f386d8b7da077ea0a7bedacb89c664c28b2",
};

const LINUX_CUDA: Download = Download {
    file_name: "llama-b12627-bin-ubuntu-cuda-12.8-x64.tar.gz",
    url: "https://github.com/ggml-org/llama.cpp/releases/download/b12627/llama-b12627-bin-ubuntu-cuda-12.8-x64.tar.gz",
    bytes: 220_083_974,
    sha256: "5d007ea69b6cba02a31525ac9d47c1cd9bae8649b31cee9ba7c8d66b78070afb",
};

const LINUX_CUDART: Download = Download {
    file_name: "cudart-llama-b12627-bin-ubuntu-cuda-12.8-x64.tar.gz",
    url: "https://github.com/ggml-org/llama.cpp/releases/download/b12627/cudart-llama-b12627-bin-ubuntu-cuda-12.8-x64.tar.gz",
    bytes: 594_371_876,
    sha256: "77ab970d496524a264cb71f290cf9ccfa38590a0af52ba6d94351b70462d3e71",
};

const LINUX_VULKAN: Download = Download {
    file_name: "llama-b12627-bin-ubuntu-vulkan-x64.tar.gz",
    url: "https://github.com/ggml-org/llama.cpp/releases/download/b12627/llama-b12627-bin-ubuntu-vulkan-x64.tar.gz",
    bytes: 36_902_202,
    sha256: "d406f8b0cc707997884fb96109825e2004484abacbf5a48cd137aadbac62cc8b",
};

const WINDOWS_CPU: Download = Download {
    file_name: "llama-b12627-bin-win-cpu-x64.zip",
    url: "https://github.com/ggml-org/llama.cpp/releases/download/b12627/llama-b12627-bin-win-cpu-x64.zip",
    bytes: 25_038_108,
    sha256: "323bad725d5bb5317af225974372456f91b92201f0d860cf16b73fa858f23972",
};

const WINDOWS_CUDA: Download = Download {
    file_name: "llama-b12627-bin-win-cuda-12.4-x64.zip",
    url: "https://github.com/ggml-org/llama.cpp/releases/download/b12627/llama-b12627-bin-win-cuda-12.4-x64.zip",
    bytes: 357_973_520,
    sha256: "e511b880eec1d22015b170f31f7cec46d5098d59e1160c4a4e5a2647f89f8b29",
};

const WINDOWS_CUDART: Download = Download {
    file_name: "cudart-llama-bin-win-cuda-12.4-x64.zip",
    url: "https://github.com/ggml-org/llama.cpp/releases/download/b12627/cudart-llama-bin-win-cuda-12.4-x64.zip",
    bytes: 391_443_627,
    sha256: "8c79a9b226de4b3cacfd1f83d24f962d0773be79f1e7b75c6af4ded7e32ae1d6",
};

const WINDOWS_VULKAN: Download = Download {
    file_name: "llama-b12627-bin-win-vulkan-x64.zip",
    url: "https://github.com/ggml-org/llama.cpp/releases/download/b12627/llama-b12627-bin-win-vulkan-x64.zip",
    bytes: 38_874_227,
    sha256: "4e89c02cff0bb1eafcad6ac38b38abd992b54ce5b9add6ba3306d91b827cbf7f",
};

#[cfg(all(test, target_os = "linux", target_arch = "x86_64"))]
mod tests {
    use super::*;
    use crate::runtime::tests::TestHome;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn executable_without_installation_record_is_not_reused() {
        let home = TestHome::new();
        let runtime = home
            .path()
            .join(format!("runtime/llama-{LLAMA_CPP_TAG}-cpu"));
        fs::create_dir_all(&runtime).unwrap();
        let server = runtime.join("llama-server");
        fs::write(&server, "synthetic unverified executable").unwrap();
        fs::set_permissions(&server, fs::Permissions::from_mode(0o700)).unwrap();
        let error = Build::pinned(ReleasePlatform::LinuxX64, Backend::Cpu)
            .install(home.path(), |_| ControlFlow::Continue(()))
            .unwrap_err();
        assert!(error.to_string().contains("installation record"));
    }
}

#[cfg(test)]
mod pin_tests {
    use super::*;

    /// The runtime's `install.json` (version 1) is accepted in
    /// both of its current shapes; a newer version is refused.
    #[test]
    fn the_install_record_accepts_version_one_and_refuses_a_newer_one() {
        let record = |version: u64, system: bool| {
            let mut value = serde_json::json!({"version": version,
                "archive_sha256": "a", "companion_sha256": null});
            if system {
                value["vc_runtime"] = "system".into();
            }
            serde_json::to_vec(&value).unwrap()
        };
        let (manifest, system) = (record(1, false), record(1, true));
        check_install_record(&manifest, &manifest, &system).unwrap();
        check_install_record(&system, &manifest, &system).unwrap();
        let error = check_install_record(&record(2, false), &manifest, &system).unwrap_err();
        assert!(error
            .to_string()
            .contains("does not match the pinned build"));
    }

    #[test]
    fn a_missing_vc_runtime_asks_for_the_redistributable_unless_windows_has_it() {
        let dir = std::env::temp_dir().join(format!("rpgmrt-vc-fallback-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let offline = || anyhow::anyhow!("could not resolve download.visualstudio.microsoft.com");
        let _ = crate::requirements::take_vc_prompt();
        // Windows has it in System32: the install goes on, no prompt.
        vc_runtime_fallback(&dir, offline(), true).unwrap();
        assert!(!crate::requirements::take_vc_prompt());
        // A cancel stays a cancel.
        let cancel = anyhow::anyhow!("download cancelled").context("downloading the payload");
        let error = vc_runtime_fallback(&dir, cancel, false).unwrap_err();
        assert!(!format!("{error:#}").contains("Redistributable"));
        assert!(!crate::requirements::take_vc_prompt());
        // Neither: the prompt, with the reason kept.
        let error = vc_runtime_fallback(&dir, offline(), false).unwrap_err();
        let text = format!("{error:#}");
        assert!(
            text.starts_with(crate::requirements::VC_REDIST_NEEDED),
            "{text}"
        );
        assert!(text.contains(crate::requirements::VC_REDIST_URL), "{text}");
        assert!(text.contains("could not resolve"), "{text}");
        assert!(crate::requirements::take_vc_prompt());
        #[cfg(windows)]
        assert!(dir.join("runtime/.vc-runtime-missing").is_file());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn windows_cpu_cuda_and_vulkan_have_pinned_archives_and_exe_names() {
        for (backend, label) in [
            (Backend::Cpu, "cpu"),
            (Backend::Cuda, "cuda"),
            (Backend::Vulkan, "vulkan"),
        ] {
            let build = Build::pinned(ReleasePlatform::WindowsX64, backend);
            assert_eq!(build.server_file_name(), "llama-server.exe");
            assert!(build
                .archive()
                .file_name
                .contains(&format!("-win-{label}-")));
            assert_eq!(build.companion().is_some(), backend == Backend::Cuda);
            let vc = build
                .vc_runtime()
                .expect("every Windows build brings the VC++ runtime");
            assert!(vc
                .url
                .starts_with("https://download.visualstudio.microsoft.com/download/pr/"));
            assert!(vc.url.contains(vc.sha256) && vc.url.ends_with(vc.file_name));
            crate::runtime::download::check_pin(vc.file_name, vc.url, vc.bytes, vc.sha256).unwrap();
            for asset in std::iter::once(build.archive()).chain(build.companion()) {
                assert!(asset.bytes > 0);
                assert!(asset.url.contains(&format!("/download/{LLAMA_CPP_TAG}/")));
                assert!(asset.url.ends_with(asset.file_name));
                assert!(asset.file_name.ends_with(".zip"));
                assert_eq!(asset.sha256.len(), 64);
                assert!(asset.sha256.bytes().all(|b| b.is_ascii_hexdigit()));
            }
        }
    }

    #[test]
    fn linux_builds_bring_no_visual_cpp_runtime() {
        for backend in [Backend::Cpu, Backend::Cuda, Backend::Vulkan] {
            assert!(Build::pinned(ReleasePlatform::LinuxX64, backend)
                .vc_runtime()
                .is_none());
        }
        assert!(VC_RUNTIME_FOLDER.contains("/x64/Microsoft.VC143.CRT/"));
        assert!(!VC_RUNTIME_FOLDER.contains("debug_nonredist"));
    }

    #[cfg(windows)]
    fn vc_payload(path: &std::path::Path, dlls: &[(&str, &[u8])]) {
        use std::io::Write;
        let mut zip = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        for (name, bytes) in dlls {
            zip.start_file(
                format!("{VC_RUNTIME_FOLDER}{name}"),
                zip::write::SimpleFileOptions::default(),
            )
            .unwrap();
            zip.write_all(bytes).unwrap();
        }
        zip.finish().unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn windows_vc_runtime_is_installed_beside_the_server_only_when_pinned() {
        use crate::platform::tests::TestDir;
        let dir = TestDir::new();
        let payload = dir.0.join("payload.vsix");
        let stage = dir.0.join("stage");
        std::fs::create_dir(&stage).unwrap();
        // Synthetic bytes cannot match Microsoft's pins, so they are refused
        // before anything is written.
        vc_payload(
            &payload,
            &VC_RUNTIME_DLLS.map(|(name, _)| (name, b"synthetic".as_slice())),
        );
        let error = install_vc_runtime(&payload, &stage).unwrap_err();
        assert!(
            error.to_string().contains("does not match its pin"),
            "{error:#}"
        );
        assert_eq!(std::fs::read_dir(&stage).unwrap().count(), 0);
        // A payload without the DLL names the missing file.
        vc_payload(&payload, &[]);
        let error = install_vc_runtime(&payload, &stage).unwrap_err();
        assert!(
            error.to_string().contains("lacks vcruntime140.dll"),
            "{error:#}"
        );
    }

    /// A DLL missing from a current install is placed again,
    /// the others untouched; offline, the redistributable prompt.
    #[cfg(windows)]
    #[test]
    fn a_missing_vc_dll_is_placed_again_or_the_prompt_shown_offline() {
        use crate::platform::tests::TestDir;
        use sha2::{Digest, Sha256};
        let dir = TestDir::new();
        let payload = dir.0.join("payload.vsix");
        let install = dir.0.join("install");
        std::fs::create_dir(&install).unwrap();
        let names = VC_RUNTIME_DLLS.map(|(name, _)| name);
        let hashes = names.map(|name| format!("{:x}", Sha256::digest(name.as_bytes())));
        let pins: Vec<(&str, &str)> = names
            .iter()
            .zip(&hashes)
            .map(|(name, hash)| (*name, hash.as_str()))
            .collect();
        vc_payload(&payload, &names.map(|name| (name, name.as_bytes())));
        std::fs::write(install.join(names[0]), b"kept").unwrap();
        std::fs::write(install.join(names[2]), b"kept").unwrap();
        let _ = crate::requirements::take_vc_prompt();
        restore_vc_dlls(&dir.0, &install, &pins, || Ok(payload.clone()), false).unwrap();
        assert_eq!(
            std::fs::read(install.join(names[1])).unwrap(),
            names[1].as_bytes()
        );
        assert_eq!(std::fs::read(install.join(names[0])).unwrap(), b"kept");
        assert!(!install.join(format!("{}.part", names[1])).exists());
        // Nothing missing: no download is attempted.
        restore_vc_dlls(&dir.0, &install, &pins, || unreachable!(), false).unwrap();
        // Offline with the DLL gone again: the offline prompt.
        std::fs::remove_file(install.join(names[1])).unwrap();
        let offline = || anyhow::bail!("could not resolve download.visualstudio.microsoft.com");
        let error = restore_vc_dlls(&dir.0, &install, &pins, offline, false).unwrap_err();
        assert!(format!("{error:#}").starts_with(crate::requirements::VC_REDIST_NEEDED));
        assert!(crate::requirements::take_vc_prompt());
        // Offline, but Windows has the runtime: Self Host goes on.
        restore_vc_dlls(&dir.0, &install, &pins, offline, true).unwrap();
        assert!(!crate::requirements::take_vc_prompt());
    }

    /// Opt-in: install the real payload and load the DLLs app-local.
    /// RPGMRT_VC_PAYLOAD=<downloaded .vsix> tools/windows-gate.sh -- --ignored real_vc_runtime
    #[cfg(windows)]
    #[test]
    #[ignore = "needs the downloaded Microsoft payload"]
    fn real_vc_runtime_payload_installs_and_loads_app_local() {
        use crate::platform::tests::TestDir;
        let payload = std::path::PathBuf::from(std::env::var_os("RPGMRT_VC_PAYLOAD").unwrap());
        let dir = TestDir::new();
        let stage = dir.0.join("stage");
        std::fs::create_dir(&stage).unwrap();
        install_vc_runtime(&payload, &stage).unwrap();
        for (name, _) in VC_RUNTIME_DLLS {
            // A full path loads this copy, not one from System32.
            let library = unsafe { libloading::Library::new(stage.join(name)) };
            library.unwrap_or_else(|error| panic!("{name}: {error}"));
        }
    }

    #[cfg(windows)]
    #[test]
    fn windows_runtime_zip_extracts_a_synthetic_server_safely() {
        use crate::platform::tests::TestDir;
        use std::io::Write;
        let dir = TestDir::new();
        let archive = dir.0.join("runtime.zip");
        let stage = dir.0.join("stage");
        std::fs::create_dir(&stage).unwrap();
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&archive).unwrap());
        zip.start_file(
            "llama-fixture/llama-server.exe",
            zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated),
        )
        .unwrap();
        zip.write_all(b"synthetic executable").unwrap();
        zip.finish().unwrap();
        extract(&archive, &stage, "llama-fixture").unwrap();
        assert_eq!(
            std::fs::read(stage.join("llama-server.exe")).unwrap(),
            b"synthetic executable"
        );
        assert!(
            extract(&archive, &stage, "llama-fixture").is_err(),
            "must never overwrite a ZIP entry"
        );
    }
}
