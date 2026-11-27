//! Per-original-game storage for JavaScript explicitly supplied by the user.

use crate::{cache, config, platform};
use anyhow::{ensure, Context, Result};
use boa_ast::scope::Scope;
use boa_interner::Interner;
use boa_parser::{Parser, Source};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const MANIFEST: &str = "patches.json";
const LOCK: &str = "patches.json.lock";
const VERSION: u64 = 1;

#[derive(Deserialize, Serialize)]
pub struct PatchList {
    version: u64,
    pub enabled: bool,
    pub files: Vec<String>,
}

pub struct Store {
    dir: PathBuf,
}

impl Store {
    pub fn for_game(original: &Path) -> Result<Self> {
        let original = original.canonicalize()?;
        ensure!(
            !crate::detect::has_copy_marker(&original),
            "choose the original game folder"
        );
        let home = std::path::absolute(config::app_dir())?;
        let patches = home.join("patches");
        let dir = patches.join(cache::game_key(&original)?);
        // The store may not exist yet, including when its parent would
        // place it inside an existing game.
        for ancestor in dir.ancestors() {
            match ancestor.canonicalize() {
                Ok(resolved) => {
                    ensure!(
                        !resolved.starts_with(&original),
                        "the patch store must be outside the original game folder"
                    );
                    break;
                }
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(error.into()),
            }
        }
        // Reject links in the store even when listing. The manifest is the
        // user's opt-in and must come from this app directory.
        for path in [&patches, &dir] {
            match fs::symlink_metadata(path) {
                Ok(meta) => ensure!(
                    meta.is_dir() && !platform::is_link(&meta),
                    "expected a patch directory at {}",
                    path.display()
                ),
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(error.into()),
            }
        }
        Ok(Self { dir })
    }

    pub fn directory(&self) -> &Path {
        &self.dir
    }

    pub fn list(&self) -> Result<PatchList> {
        let path = self.dir.join(MANIFEST);
        match read_regular(&path)? {
            Some(bytes) => config::parse_versioned(&bytes, MANIFEST, VERSION)
                .with_context(|| format!("reading {}", path.display())),
            None => Ok(PatchList {
                version: VERSION,
                enabled: false,
                files: Vec::new(),
            }),
        }
    }

    pub fn set_enabled(&self, enabled: bool) -> Result<()> {
        let _lock = self.edit_lock()?;
        let mut list = self.list()?;
        list.enabled = enabled;
        self.save(&list)
    }

    pub fn add(&self, source: &Path) -> Result<()> {
        let name = source
            .file_name()
            .and_then(|name| name.to_str())
            .context("the patch must have a JavaScript file name")?;
        validate_name(name)?;
        let bytes = fs::read(source).with_context(|| format!("reading {}", source.display()))?;
        validate_script(name, &bytes)?;
        let _lock = self.edit_lock()?;
        let mut list = self.list()?;
        ensure!(
            !list
                .files
                .iter()
                .any(|file| file.eq_ignore_ascii_case(name)),
            "a patch named {name} is already listed"
        );
        let destination = self.dir.join(name);
        let previous = read_regular(&destination)?;
        ensure!(
            previous.as_ref().is_none_or(|previous| *previous == bytes),
            "a different patch file already exists at {}",
            destination.display()
        );
        platform::verify_write(&self.dir, Path::new(name))?;
        if previous.is_none() {
            config::atomic_write(&destination, &bytes)?;
        }
        // If saving the list fails, the file stays intact. Repeating --add
        // with identical bytes can register it once the manifest is writable.
        list.files.push(name.to_owned());
        self.save(&list)
    }

    pub fn remove(&self, name: &str) -> Result<()> {
        validate_name(name)?;
        let _lock = self.edit_lock()?;
        let mut list = self.list()?;
        let position = list
            .files
            .iter()
            .position(|file| file == name)
            .with_context(|| format!("no patch named {name}"))?;
        let path = self.dir.join(name);
        let archived = if read_regular(&path)?.is_some() {
            let backup = self.backup_directory()?.join(name);
            fs::rename(&path, &backup)
                .with_context(|| format!("could not preserve {name} at {}", backup.display()))?;
            Some(backup)
        } else {
            None
        };
        list.files.remove(position);
        if let Err(error) = self.save(&list) {
            if let Some(backup) = archived {
                fs::rename(&backup, &path).with_context(|| {
                    format!(
                        "{error:#}. Could not restore {name} from {}",
                        backup.display()
                    )
                })?;
            }
            return Err(error);
        }
        Ok(())
    }

    // Keep an installer on a single snapshot across manifest and script reads,
    // and serialize installs for an existing store across CLI and GUI processes.
    pub(crate) fn lock_if_present(&self) -> Result<Option<fs::File>> {
        if !self.dir.is_dir() {
            return Ok(None);
        }
        platform::verify_write(&self.dir, Path::new(LOCK))?;
        config::lock_file(&self.dir.join(LOCK)).map(Some)
    }

    pub(crate) fn script(&self, name: &str) -> Result<Vec<u8>> {
        validate_name(name)?;
        let path = self.dir.join(name);
        let bytes = read_regular(&path)?.with_context(|| format!("missing local patch {name}"))?;
        validate_script(name, &bytes)?;
        Ok(bytes)
    }

    fn edit_lock(&self) -> Result<fs::File> {
        fs::create_dir_all(&self.dir)?;
        self.lock_if_present()?.context("patch store disappeared")
    }

    fn save(&self, list: &PatchList) -> Result<()> {
        platform::verify_write(&self.dir, Path::new(MANIFEST))?;
        let bytes = serde_json::to_vec_pretty(list)?;
        config::atomic_write(&self.dir.join(MANIFEST), &bytes)
    }

    fn backup_directory(&self) -> Result<PathBuf> {
        let stamp = chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default();
        for index in 0u64.. {
            let dir = self.dir.join(format!(".removed-{stamp}-{index}"));
            match fs::create_dir(&dir) {
                Ok(()) => return Ok(dir),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error).context("creating a patch backup directory"),
            }
        }
        unreachable!()
    }
}

pub(crate) fn validate_name(name: &str) -> Result<&str> {
    let stem = name
        .strip_suffix(".js")
        .filter(|stem| {
            !stem.is_empty()
                && name.len() <= 180
                && !stem.starts_with('.')
                && !stem.ends_with([' ', '.'])
                && !stem
                    .chars()
                    .any(|ch| ch.is_control() || "/\\:<>|\"?*#%".contains(ch))
        })
        .context("use a portable .js file name")?;
    let first = stem
        .split('.')
        .next()
        .unwrap_or(stem)
        .trim_end()
        .to_ascii_uppercase();
    ensure!(
        !matches!(first.as_str(), "CON" | "PRN" | "AUX" | "NUL")
            && !["COM", "LPT"].into_iter().any(|prefix| {
                first.strip_prefix(prefix).is_some_and(|tail| {
                    matches!(
                        tail,
                        "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
                    )
                })
            }),
        "use a portable .js file name"
    );
    Ok(stem)
}

pub(crate) fn read_regular(path: &Path) -> Result<Option<Vec<u8>>> {
    match fs::symlink_metadata(path) {
        Ok(meta) => ensure!(
            meta.is_file() && !platform::is_link(&meta),
            "expected a regular file at {}",
            path.display()
        ),
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error).with_context(|| format!("checking {}", path.display())),
    }
    fs::read(path)
        .map(Some)
        .with_context(|| format!("reading {}", path.display()))
}

fn validate_script(name: &str, bytes: &[u8]) -> Result<()> {
    let script = std::str::from_utf8(bytes).with_context(|| format!("{name} is not UTF-8"))?;
    Parser::new(Source::from_bytes(script))
        .parse_script(&Scope::default(), &mut Interner::default())
        .map_err(|error| anyhow::anyhow!("{name}: JavaScript syntax error: {error}"))?;
    Ok(())
}
