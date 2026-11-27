//! Game detection: engine, layout, exe, title.

use anyhow::Result;
use std::io::Read;
use std::path::{Path, PathBuf};

pub struct Game {
    pub path: PathBuf,
    pub engine: String, // "MZ" | "MV" | "unknown"
    pub exe: Option<String>,
    pub title: String,
    pub js_base: String,   // path relative to the game root
    pub data_base: String, // path relative to the game root
}

#[derive(Debug)]
pub(crate) struct UnsupportedEngine {
    pub label: &'static str,
    pub(crate) name: &'static str,
}

impl std::fmt::Display for UnsupportedEngine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "RPG Maker {} is not supported yet", self.name)
    }
}

impl std::error::Error for UnsupportedEngine {}

pub(crate) fn has_copy_marker(path: &Path) -> bool {
    // Even an older, empty or unreadable marker excludes the folder from discovery.
    path.join(crate::workdir::SOURCE_MARKER)
        .symlink_metadata()
        .is_ok()
}

pub(crate) fn is_windows_installer(path: &Path) -> Result<bool> {
    if !path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
    {
        return Ok(false);
    }

    // Self-extractors can be hundreds of MB. Inspect the executable stub and
    // the beginning of the embedded archive without opening the payload.
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(2 * 1024 * 1024)
        .read_to_end(&mut bytes)?;
    let Some(offset) = bytes.get(0x3c..0x40) else {
        return Ok(false);
    };
    let pe = u32::from_le_bytes(offset.try_into()?) as usize;
    if !bytes.starts_with(b"MZ")
        || !bytes
            .get(pe..)
            .is_some_and(|header| header.starts_with(b"PE\0\0"))
    {
        return Ok(false);
    }

    // The reference InstallShield archive exposes a CAB header after the
    // PE stub. Other installers carry their loader or archive signatures.
    let markers: &[&[u8]] = &[
        b"InstallShield",
        b"MSCF\0\0\0\0",
        b"Inno Setup Setup Data",
        b"Inno Setup Setup Loader",
        b"\xef\xbe\xad\xdeNullsoftInst",
        b"7z\xbc\xaf\x27\x1c",
        b"!@Install@!UTF-8!",
    ];
    Ok(markers
        .iter()
        .any(|marker| bytes.windows(marker.len()).any(|window| window == *marker)))
}

impl Game {
    pub fn detect(path: &str) -> Result<Game> {
        crate::engine::detect(path)
    }

    pub(crate) fn engine(&self) -> &'static dyn crate::engine::Engine {
        crate::engine::for_game(self)
    }

    pub fn assets(&self) -> Box<dyn crate::engine::AssetIndex> {
        self.engine().assets(self)
    }

    pub fn data_files(&self) -> Vec<String> {
        if self.engine().can_scan(self) {
            self.engine().data_files(self)
        } else {
            Vec::new()
        }
    }

    /// Working copy path: `<translation dir>/games/<folder name>`. The original
    /// is never written — `workdir::guard_copy` is what enforces that.
    pub fn workdir_path(&self) -> PathBuf {
        crate::workdir::workdir_path(self)
    }
}
