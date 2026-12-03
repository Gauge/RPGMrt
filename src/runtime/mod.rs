//! Managed local inference. The catalogue supplies pinned downloads, and a
//! job owns the server handle for as long as it needs its loopback endpoint.

mod catalogue;
pub(crate) mod ct2;
mod download;
mod gguf;
mod hardware;
mod platform;
mod release;
mod server;
pub mod speed;
mod translator;
#[cfg(target_os = "linux")]
mod unpack;
pub mod user_model;

pub use catalogue::{
    catalogue_models, ensure_supported, pair_chrf, parse_prompt_profiles, preflight_samples,
    prompt_profile, synthetic_reference, test_connection_pair, test_managed_pair,
    BenchmarkEvidence, CatalogueEntry, Fit, HardwareMatch, LanguagePair, Licence,
    LicenceAcceptance, ManagedModel, NativeRequest, OutputConstraint, PairEvidence,
    PairMeasurement, PairRating, PromptProfile, ReasoningOff, Tier, GENERIC_PROFILE,
    TESTED_LANGUAGES,
};
pub(crate) use catalogue::{endpoint_prompt_profile, endpoint_translation_only};
pub use download::{
    Download, DownloadProgress, DownloadStore, ModelState, Storage, VerifiedDownload,
};
pub use gguf::{GgufInfo, ThinkingSwitch};
pub use hardware::cpu_only;
pub(crate) use hardware::{pci_bus, translation_preference, uuid_hex};
pub use hardware::{Backend, Device, DeviceKind, Gpu, Hardware};
pub use release::{Build, ReleasePlatform, LLAMA_CPP_TAG};
pub(crate) use server::ManagedCapacity;
pub use server::{Server, ServerConfig};
pub use translator::{catalogue_model, recommendation, recommendation_for_pair, ManagedSession};

pub(crate) fn interface_ipv4() -> std::io::Result<Vec<std::net::Ipv4Addr>> {
    platform::interface_ipv4()
}

pub(crate) use catalogue::request_defaults;
pub use catalogue::{
    CodeMarkers, ContextPlacement, ImproveLayout, Instructions, RequestAnswer, RequestInput,
    RequestLayout, RequestServer, SingleContext, SingleInput,
};

#[cfg(test)]
pub(crate) use gguf::synthetic as gguf_fixture;

#[cfg(test)]
pub(crate) mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU64, Ordering};

    pub(crate) struct TestHome(PathBuf);

    impl TestHome {
        pub(crate) fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            loop {
                let dir = std::env::temp_dir().join(format!(
                    "rpgmrt-runtime-test-{}-{}",
                    std::process::id(),
                    NEXT.fetch_add(1, Ordering::Relaxed),
                ));
                match fs::create_dir(&dir) {
                    Ok(()) => return Self(dir.canonicalize().unwrap()),
                    Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                    Err(error) => panic!("failed to create test home: {error}"),
                }
            }
        }

        pub(crate) fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TestHome {
        fn drop(&mut self) {
            if let Err(error) = fs::remove_dir_all(&self.0) {
                eprintln!("Could not delete test home: {error}");
            }
        }
    }
}
