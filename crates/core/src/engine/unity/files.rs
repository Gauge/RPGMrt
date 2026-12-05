//! Files a Unity game may write in its own folder. Most games save in the
//! user's profile, which a rebuild keeps with the Proton folder. Some save
//! beside the program, under any name, so every file that is not part of the
//! engine is a file of its own in the copy, and a rebuild keeps each one that
//! changed since the copy was made.

use crate::game_store::UNITY_FILES;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Component, Path, PathBuf};

const VERSION: u32 = 1;

/// What each such file was when the copy was made.
#[derive(Serialize, Deserialize)]
struct Record {
    version: u32,
    /// Earlier copies only recorded the file list.
    #[serde(default)]
    data: Option<String>,
    /// Size and modification time in nanoseconds, by path with `/`.
    files: BTreeMap<String, (u64, u64)>,
}

/// Programs, which no game saves to.
const PROGRAMS: [&str; 6] = ["exe", "dll", "so", "pdb", "x86", "x86_64"];

/// Written into the game's data folder by the engine's build, and never by a
/// running game.
const BUILT: [&str; 15] = [
    "assets", "ress", "resource", "bundle", "unity3d", "bank", "mp4", "webm", "mov", "ogv", "wav",
    "ogg", "mp3", "wem", "bnk",
];

/// The live translation tools. Play puts them back.
const TOOLS: [&str; 5] = [
    "bepinex",
    "dotnet",
    "doorstop_config.ini",
    ".doorstop_version",
    "rpgt-unity.json",
];

/// A game-local Wine prefix is a save source, not part of the install.
pub(crate) fn loose_prefix(root: &Path) -> Result<bool> {
    let prefix = root.join("pfx");
    match prefix.metadata() {
        Ok(meta) if meta.is_dir() => {}
        Ok(_) => return Ok(false),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error.into()),
    }
    Ok(prefix.join("drive_c").try_exists()?
        && (prefix.join("user.reg").try_exists()? || prefix.join("system.reg").try_exists()?))
}

fn names(rel: &Path) -> Option<Vec<String>> {
    let names = rel.components().map(|part| match part {
        Component::Normal(name) => Some(name.to_string_lossy().to_lowercase()),
        _ => None,
    });
    names.collect()
}

/// Whether `rel`, from the game's folder, belongs to the game and not to RPGT
/// or the launcher.
pub(crate) fn is_games(rel: &Path) -> bool {
    names(rel).is_some_and(|names| {
        names.first().is_some_and(|first| {
            !first.starts_with(".rpgmrt")
                && !crate::game_store::written_by_rpgt(first)
                && !TOOLS.contains(&first.as_str())
                && first != crate::game_store::POLICY_FILE
        })
    })
}

/// Whether `rel` is a file of the engine's build, which a running game only
/// reads. `data` is the game's data folder.
pub(crate) fn is_built(rel: &Path, data: &str) -> bool {
    let Some(names) = names(rel) else {
        return false;
    };
    if names
        .iter()
        .any(|name| matches!(name.as_str(), "save" | "saves" | "savedata" | "savegames"))
    {
        return false;
    }
    let names: Vec<_> = names.iter().map(String::as_str).collect();
    let extension = names
        .last()
        .and_then(|name| Some(name.rsplit_once('.')?.1))
        .unwrap_or_default();
    if PROGRAMS.contains(&extension) {
        return true;
    }
    let Some((_, inner)) = names
        .split_first()
        .filter(|(first, _)| **first == data.to_lowercase())
    else {
        return false;
    };
    BUILT.contains(&extension)
        || match inner {
            [name] => {
                let level = name.strip_prefix("level").unwrap_or_default();
                matches!(*name, "app.info" | "maindata")
                    || name.starts_with("globalgamemanagers")
                    || !level.is_empty() && level.chars().all(|c| c.is_ascii_digit())
            }
            _ => inner == ["il2cpp_data", "metadata", "global-metadata.dat"],
        }
}

fn found(root: &Path, data: &str) -> Result<BTreeMap<String, (u64, u64)>> {
    let mut files = BTreeMap::new();
    let mut folders = vec![PathBuf::new()];
    let loose_prefix = loose_prefix(root)?;
    while let Some(folder) = folders.pop() {
        let path = root.join(&folder);
        for entry in fs::read_dir(&path).with_context(|| format!("reading {}", path.display()))? {
            let entry = entry?;
            let rel = folder.join(entry.file_name());
            let kind = entry.file_type()?;
            if !is_games(&rel) || (loose_prefix && rel.starts_with("pfx")) {
                continue;
            }
            if kind.is_dir() {
                folders.push(rel);
            } else if kind.is_file() && !is_built(&rel, data) {
                let meta = entry.metadata()?;
                let modified = meta.modified()?.duration_since(std::time::UNIX_EPOCH);
                let modified = modified.map_or(0, |time| time.as_nanos() as u64);
                let names: Vec<_> = rel.iter().map(|name| name.to_string_lossy()).collect();
                files.insert(names.join("/"), (meta.len(), modified));
            }
        }
    }
    Ok(files)
}

pub(super) fn record(copy: &Path) -> Result<()> {
    let data = rpgt_unity::detect(copy)?.data;
    let record = Record {
        version: VERSION,
        files: found(copy, &data)?,
        data: Some(data),
    };
    let path = copy.join(UNITY_FILES);
    crate::config::atomic_write(&path, &serde_json::to_vec(&record)?)
}

fn read_record(root: &Path) -> Result<Option<Record>> {
    crate::config::read_regular(&root.join(UNITY_FILES))?
        .map(|bytes| crate::config::parse_versioned(&bytes, "list of game files", VERSION.into()))
        .transpose()
}

pub(crate) fn recorded_data(root: &Path) -> Result<Option<String>> {
    Ok(read_record(root)?.and_then(|record| record.data))
}

/// The files the game made or changed since the copy was made.
pub(super) fn changed(root: &Path) -> Result<Vec<PathBuf>> {
    // With no list, any of these files may be a save.
    let record = read_record(root)?.unwrap_or(Record {
        version: VERSION,
        data: None,
        files: BTreeMap::new(),
    });
    let data = if let Some(data) = record.data {
        data
    } else {
        match rpgt_unity::detect(root) {
            Ok(game) => game.data,
            Err(error) => {
                let source = crate::game_store::read_source(root)?.ok_or(error)?;
                rpgt_unity::detect(&source.original)?.data
            }
        }
    };
    let changed = found(root, &data)?
        .into_iter()
        .filter(|(path, now)| record.files.get(path) != Some(now));
    Ok(changed.map(|(path, _)| path.into()).collect())
}
