//! Metadata fingerprints keep Play's check independent of the size of assets.

use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use crate::engine::unity::files::{is_built, is_games};

pub(super) const FILE: &str = ".rpgmrt-unity-build.json";
const VERSION: u32 = 2;

#[derive(Serialize, Deserialize)]
struct Record {
    version: u32,
    original: String,
    copy: String,
    #[serde(default)]
    shipped: BTreeSet<String>,
}

#[derive(PartialEq, Eq)]
struct FileStamp {
    size: u64,
    modified: std::time::SystemTime,
    identity: u64,
}

type Files = BTreeMap<PathBuf, FileStamp>;

pub(super) struct Build {
    data: String,
    files: Files,
}

fn identity(meta: &fs::Metadata) -> u64 {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        // A btrfs subvolume can get a different device number on remount.
        meta.ino()
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        meta.creation_time()
    }
}

fn files(root: &Path, data: &str, expected: Option<&Files>) -> Result<Files> {
    let mut files = Files::new();
    let mut pending = vec![PathBuf::new()];
    let loose_prefix = crate::engine::unity::files::loose_prefix(root)?;
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(root.join(&dir))? {
            let entry = entry?;
            let name = entry.file_name();
            let rel = dir.join(&name);
            if !is_games(&rel) || (loose_prefix && rel.starts_with("pfx")) {
                continue;
            }
            let kind = entry.file_type()?;
            if kind.is_dir() {
                // Windows junctions may report a directory file type.
                #[cfg(windows)]
                if crate::platform::is_link(&entry.metadata()?) {
                    continue;
                }
                pending.push(rel);
            } else if kind.is_file()
                && is_built(&rel, data)
                && expected.is_none_or(|expected| expected.contains_key(&rel))
            {
                let meta = entry.metadata()?;
                if !crate::platform::is_link(&meta) {
                    files.insert(
                        rel,
                        FileStamp {
                            size: meta.len(),
                            modified: meta.modified()?,
                            identity: identity(&meta),
                        },
                    );
                }
            }
        }
    }
    Ok(files)
}

fn digest(files: &Files) -> String {
    let mut hash = Sha256::new();
    for (path, stamp) in files {
        let path = path.as_os_str().as_encoded_bytes();
        hash.update((path.len() as u64).to_le_bytes());
        hash.update(path);
        hash.update(stamp.size.to_le_bytes());
        let time = stamp.modified.duration_since(std::time::UNIX_EPOCH);
        hash.update([u8::from(time.is_err())]);
        hash.update(
            time.unwrap_or_else(|error| error.duration())
                .as_nanos()
                .to_le_bytes(),
        );
        hash.update(stamp.identity.to_le_bytes());
    }
    format!("{:x}", hash.finalize())
}

fn read_record(copy: &Path) -> Result<Option<Record>> {
    crate::config::read_regular(&copy.join(FILE))?
        .map(|bytes| {
            crate::config::parse_versioned(&bytes, "Unity working copy build", VERSION.into())
        })
        .transpose()
}

pub(crate) fn loader_build(game: &rpgt_unity::Game) -> Result<String> {
    if let Some(record) = read_record(&game.root)? {
        return Ok(record.original);
    }
    // Diagnostic copies can predate the build record.
    let mut files = files(&game.root, &game.data, None)?;
    files.remove(Path::new("winhttp.dll"));
    Ok(digest(&files))
}

fn path_key(path: &Path) -> String {
    format!("{:x}", Sha256::digest(path.as_os_str().as_encoded_bytes()))
}

/// Keep downloaded assets when the new release has nothing at that path.
pub(super) fn extras(copy: &Path, original: &Path, data: &str) -> Result<Vec<PathBuf>> {
    let data = crate::engine::unity::files::recorded_data(copy)?.unwrap_or_else(|| data.to_owned());
    let record = read_record(copy)?;
    let mut extras = Vec::new();
    for path in files(copy, &data, None)?
        .into_keys()
        .filter(|path| path.starts_with(&data))
    {
        if record
            .as_ref()
            .is_some_and(|before| before.shipped.contains(&path_key(&path)))
            || super::stage_path_exists(original, &path)?
        {
            continue;
        }
        if path
            .ancestors()
            .filter_map(|part| Some((part.parent()?, part.file_name()?)))
            .any(|(parent, name)| super::unicode_names::is_our_alias(copy, original, parent, name))
        {
            continue;
        }
        extras.push(path);
    }
    Ok(extras)
}

impl Build {
    pub(super) fn check_player(&self, copy: &Path) -> Result<()> {
        // Some players embed Unity. If this copy used a separate player
        // library, its disappearance is evidence of a partial install.
        for name in ["UnityPlayer.dll", "UnityPlayer.so"] {
            ensure!(
                !copy.join(name).try_exists()?
                    || self
                        .files
                        .keys()
                        .any(|path| path.as_os_str().eq_ignore_ascii_case(name)),
                "The original Unity player library is missing."
            );
        }
        Ok(())
    }

    pub(super) fn read(original: &Path) -> Result<Self> {
        crate::platform::steam::check_update(original)?;
        let game = rpgt_unity::detect(original)
            .context("The original Unity game is incomplete or unavailable.")?;
        let files = files(original, &game.data, None)?;
        let data = Path::new(&game.data);
        let has = |rel: &Path| files.get(rel).is_some_and(|stamp| stamp.size != 0);
        let has_code = match game.backend {
            rpgt_unity::Backend::Mono => {
                let managed = data.join("Managed");
                files.iter().any(|(path, stamp)| {
                    path.starts_with(&managed)
                        && path
                            .extension()
                            .is_some_and(|ext| ext.eq_ignore_ascii_case("dll"))
                        && stamp.size != 0
                })
            }
            rpgt_unity::Backend::Il2Cpp { metadata } => metadata.is_some(),
        };
        ensure!(
            game.bits.is_some()
                && has(Path::new(&game.program))
                && has_code
                && ["globalgamemanagers", "data.unity3d", "mainData"]
                    .iter()
                    .any(|name| has(&data.join(name))),
            "The original Unity game is incomplete."
        );
        Ok(Self {
            data: game.data,
            files,
        })
    }

    pub(super) fn current(&self, copy: &Path) -> Result<bool> {
        let Some(record) = read_record(copy)? else {
            return Ok(false);
        };
        Ok(record.version == VERSION
            && record.original == digest(&self.files)
            && record.copy == digest(&files(copy, &self.data, Some(&self.files))?))
    }

    pub(super) fn record(self, original: &Path, copy: &Path) -> Result<()> {
        let after = Self::read(original)?;
        ensure!(
            after.data == self.data && after.files == self.files,
            "The original game changed while RPGT was copying it."
        );
        let copy_files = files(copy, &self.data, Some(&self.files))?;
        // The copy builder checks file placement. RPGT may then strip
        // third-party injector files before recording the finished tree.
        let record = Record {
            version: VERSION,
            original: digest(&self.files),
            copy: digest(&copy_files),
            shipped: self.files.keys().map(|path| path_key(path)).collect(),
        };
        crate::config::atomic_write(&copy.join(FILE), &serde_json::to_vec(&record)?)
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::MetadataExt;

    #[test]
    fn a_unix_stamp_uses_the_inode_without_the_mount_device() {
        let temp = crate::platform::tests::TestDir::new();
        let file = temp.0.join("build-file");
        fs::write(&file, b"").unwrap();
        let metadata = fs::metadata(&file).unwrap();
        assert_eq!(identity(&metadata), metadata.ino());
    }
}
