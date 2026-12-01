//! How each game is translated: load-time translation with a thin working
//! copy (the default), "translate on screen only" (draw-time: the same
//! translation file and thin copy, every translation applied only where text
//! reaches the screen), or "Write translations into a game copy", a full
//! copy with the translations written into its files.
//!
//! The choice is per game, kept in the settings by game key. A game without a
//! choice takes one of:
//! - its existing working copy: a copy whose data files hold translations
//!   written by an earlier version is copy mode, so nothing changes under a
//!   player mid-game; a copy with the load-time plugin is load-time mode;
//! - the Settings → Playing games default ("Write new games into a game
//!   copy", off).
//!
//! Engines other than MV/MZ are always translated in a game copy.
//!
//! `translation_mode` and `working_copy` set by hand (or by the command
//! line's `--mode`) still win over the per-game choice.
//!
//! Switching a translated game rebuilds the working copy from what RPGMrt
//! keeps anyway (the original, the cache and the translation file), and keeps
//! saves. The only thing a switch could lose is a data file in a game copy
//! that was changed outside RPGMrt; [`outside_changes`] finds those by
//! comparing with what Inject last wrote, and [`switch`] backs them up first.

use crate::config::{self, Map, Value};
use crate::detect::Game;
use crate::engine::mvmz::loadtime::{self, TranslationMode};
use crate::workdir::{self, Layout};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// "Write new games into a game copy" (Settings → Playing games).
pub const DEFAULT_KEY: &str = "copy_mode_default";
/// Per-game choices by game key: true is a game copy, false load-time.
pub const GAMES_KEY: &str = "copy_mode_games";
/// Games translated on screen only, by game key (true). A game copy choice
/// in `GAMES_KEY` wins over it.
pub const DRAW_TIME_KEY: &str = "draw_time_games";

/// What the copy's data files held when Inject last wrote them, in copy mode.
pub(crate) const WRITTEN: &str = ".rpgmrt-written.json";
const WRITTEN_VERSION: u64 = 1;
/// Data files changed outside RPGMrt go here before a switch replaces them.
pub(crate) const BACKUP_DIR: &str = ".rpgmrt-backup";

/// Whether the engine can be translated as it loads.
pub fn supports_load_time(engine: &str) -> bool {
    matches!(engine, "MV" | "MZ")
}

/// The game's recorded choice, if it has one.
pub fn recorded(cfg: &Map<String, Value>, game: &Path) -> Option<bool> {
    let key = crate::cache::game_key(game).ok()?;
    cfg.get(GAMES_KEY)?.get(&key)?.as_bool()
}

/// The settings change that records `copy` for this game.
pub fn record(cfg: &Map<String, Value>, game: &Path, copy: bool) -> Result<Value> {
    let key = crate::cache::game_key(game)?;
    let mut games = cfg
        .get(GAMES_KEY)
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    games.insert(key, copy.into());
    Ok(Value::Object(games))
}

/// Whether the game's recorded choice is "translate on screen only".
pub fn recorded_draw_time(cfg: &Map<String, Value>, game: &Path) -> bool {
    crate::cache::game_key(game).ok().is_some_and(|key| {
        cfg.get(DRAW_TIME_KEY)
            .and_then(|games| games.get(&key))
            .and_then(Value::as_bool)
            .unwrap_or(false)
    })
}

/// The settings changes that record `mode` for this game: both per-game
/// maps, as a key → value list for `config::save_config`.
pub fn record_mode(
    cfg: &Map<String, Value>,
    game: &Path,
    mode: TranslationMode,
) -> Result<Map<String, Value>> {
    let key = crate::cache::game_key(game)?;
    let mut draw = cfg
        .get(DRAW_TIME_KEY)
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    if mode == TranslationMode::DrawTime {
        draw.insert(key, true.into());
    } else {
        draw.remove(&key);
    }
    let mut changes = Map::new();
    changes.insert(
        GAMES_KEY.into(),
        record(cfg, game, mode == TranslationMode::Copy)?,
    );
    changes.insert(DRAW_TIME_KEY.into(), Value::Object(draw));
    Ok(changes)
}

/// [`record_mode`] for a mode named as in the settings (`copy`, `load_time`,
/// `draw_time`).
pub fn record_mode_named(
    cfg: &Map<String, Value>,
    game: &Path,
    mode: &str,
) -> Result<Map<String, Value>> {
    record_mode(cfg, game, TranslationMode::parse(mode)?)
}

/// The settings default for a game that has no choice and no copy.
pub fn default_copy(cfg: &Map<String, Value>) -> bool {
    config::get_bool(cfg, DEFAULT_KEY, false)
}

/// What an existing working copy says about its mode: `Some(false)` when the
/// load-time plugin is installed, `Some(true)` when its data files hold
/// translations (an earlier version's copy mode), else nothing.
pub fn existing_mode(game: &Game, target: &str) -> Option<bool> {
    let copy = workdir::copy_path_for(&game.path, target);
    if !workdir::has_target_copy(&copy, &game.path, target) {
        return None;
    }
    if load_time_installed(game, &copy) {
        return Some(false);
    }
    data_files(game)
        .ok()?
        .iter()
        .any(|name| {
            let ours = std::fs::read(copy.join(&game.data_base).join(name)).ok();
            ours.is_some() && ours != std::fs::read(game.path.join(&game.data_base).join(name)).ok()
        })
        .then_some(true)
}

/// Whether the copy's installed plugin runs in draw-time mode.
fn draw_time_installed(game: &Game, copy: &Path) -> bool {
    std::fs::read_to_string(copy.join(&game.js_base).join("plugins.js")).is_ok_and(|text| {
        text.contains(&format!("\"{}\"", loadtime::PLUGIN_NAME)) && text.contains("\"draw_time\"")
    })
}

fn load_time_installed(game: &Game, copy: &Path) -> bool {
    std::fs::read_to_string(copy.join(&game.js_base).join("plugins.js")).is_ok_and(|text| {
        text.contains(&format!("\"{}\"", loadtime::PLUGIN_NAME))
            || text.contains(&format!("\"{}\"", loadtime::EARLY_NAME))
    })
}

/// Whether this game can be translated as it loads: an MV/MZ game with a
/// plugin list for RPGMrt's plugin to join.
pub fn can_load_time(game: &Game) -> bool {
    supports_load_time(&game.engine) && game.path.join(&game.js_base).join("plugins.js").is_file()
}

/// Whether `translation_mode` is set in the settings, overriding every game.
pub fn set_by_hand(cfg: &Map<String, Value>) -> Result<bool> {
    Ok(TranslationMode::explicit(cfg)?.is_some())
}

/// Whether this game is written into a game copy.
pub fn wants_copy(cfg: &Map<String, Value>, game: &Game) -> bool {
    if !can_load_time(game) {
        return true;
    }
    if let Ok(Some(mode)) = TranslationMode::explicit(cfg) {
        return mode == TranslationMode::Copy;
    }
    if let Some(choice) = recorded(cfg, &game.path) {
        return choice;
    }
    existing_mode(game, &crate::flow::target_language(cfg)).unwrap_or_else(|| default_copy(cfg))
}

/// The translation mode this game runs in. Between the two modes that use
/// the translation file: `translation_mode` set by hand, else the game's
/// recorded choice, else what a copy without a recorded choice has
/// installed, else load-time.
pub fn mode(cfg: &Map<String, Value>, game: &Game) -> TranslationMode {
    if wants_copy(cfg, game) {
        return TranslationMode::Copy;
    }
    if let Ok(Some(mode)) = TranslationMode::explicit(cfg) {
        return mode;
    }
    if recorded_draw_time(cfg, &game.path) {
        return TranslationMode::DrawTime;
    }
    if recorded(cfg, &game.path).is_none() {
        let copy = workdir::copy_path_for(&game.path, &crate::flow::target_language(cfg));
        if workdir::has_target_copy(&copy, &game.path, &crate::flow::target_language(cfg))
            && draw_time_installed(game, &copy)
        {
            return TranslationMode::DrawTime;
        }
    }
    TranslationMode::LoadTime
}

/// The layout a new or rebuilt working copy of this game gets: thin for
/// load-time translation, full for a game copy, unless `working_copy` is set.
pub fn layout(cfg: &Map<String, Value>, game: &Game) -> Layout {
    match cfg.get("working_copy").and_then(Value::as_str) {
        Some(value) => Layout::from_setting(value),
        None if mode(cfg, game).uses_file() => Layout::Thin,
        None => Layout::Full,
    }
}

/// Settings with this game's mode written in, for a job on this game.
pub fn apply(cfg: &mut Map<String, Value>, game: &Game) {
    let mode = mode(cfg, game);
    let layout = layout(cfg, game);
    cfg.insert("translation_mode".into(), mode.name().into());
    cfg.insert(
        "working_copy".into(),
        match layout {
            Layout::Thin => "thin",
            Layout::Full => "full",
        }
        .into(),
    );
}

/// The names of the original's data files, under its data folder.
fn data_files(game: &Game) -> Result<Vec<String>> {
    let dir = game.path.join(&game.data_base);
    let mut names = Vec::new();
    let entries = match std::fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(names),
        Err(error) => return Err(error).with_context(|| format!("reading {}", dir.display())),
    };
    for entry in entries {
        let entry = entry?;
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if name.ends_with(".json") && entry.file_type()?.is_file() {
            names.push(name);
        }
    }
    names.sort();
    Ok(names)
}

fn hash(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    format!("{:x}", Sha256::digest(bytes))
}

#[derive(Serialize, Deserialize, Default)]
struct Written {
    v: u64,
    /// Data file name (under the data folder) → hash of what Inject wrote.
    files: BTreeMap<String, String>,
}

fn read_written(copy: &Path) -> Option<Written> {
    let bytes = std::fs::read(copy.join(WRITTEN)).ok()?;
    let (record, _) =
        config::parse_json_record(&bytes, "written-files record", WRITTEN_VERSION).ok()?;
    serde_json::from_value(Value::Object(record)).ok()
}

/// After a copy-mode Inject: remember what the copy's data files hold. The
/// files Inject visited are what it wrote; any other file keeps its earlier
/// record only while it still matches, so a change made outside RPGMrt is
/// never taken for RPGMrt's own.
pub(crate) fn record_written(game: &Game, copy: &Path, visited: &BTreeSet<String>) -> Result<()> {
    let before = read_written(copy).unwrap_or_default();
    let mut files = BTreeMap::new();
    for name in data_files(game)? {
        let Ok(ours) = std::fs::read(copy.join(&game.data_base).join(&name)) else {
            continue;
        };
        let now = hash(&ours);
        if visited.contains(&name) || before.files.get(&name) == Some(&now) {
            files.insert(name, now);
        }
    }
    let record = Written {
        v: WRITTEN_VERSION,
        files,
    };
    config::atomic_write(&copy.join(WRITTEN), &serde_json::to_vec(&record)?)
}

/// Load-time mode keeps the copy's data files original: nothing to remember.
pub(crate) fn forget_written(copy: &Path) -> Result<()> {
    match std::fs::remove_file(copy.join(WRITTEN)) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}

/// Data files in the copy that differ from the original, as paths from the
/// game root, split by whether RPGMrt wrote them.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Changes {
    /// Changed outside RPGMrt: a switch to load-time translation asks first.
    pub outside: Vec<String>,
    /// No record of what Inject wrote (a copy from an older version): backed
    /// up without asking, because RPGMrt can't tell.
    pub unrecorded: Vec<String>,
}

/// The copy's data files that a switch to load-time translation would
/// replace and that RPGMrt can't account for.
pub fn outside_changes(game: &Game, copy: &Path) -> Result<Changes> {
    let record = read_written(copy);
    let mut changes = Changes::default();
    for name in data_files(game)? {
        let Ok(ours) = std::fs::read(copy.join(&game.data_base).join(&name)) else {
            continue;
        };
        let original = std::fs::read(game.path.join(&game.data_base).join(&name))?;
        if ours == original {
            continue;
        }
        let shown = Path::new(&game.data_base)
            .join(&name)
            .to_string_lossy()
            .replace('\\', "/");
        match &record {
            Some(record) if record.files.get(&name) == Some(&hash(&ours)) => {}
            Some(_) => changes.outside.push(shown),
            None => changes.unrecorded.push(shown),
        }
    }
    Ok(changes)
}

/// Copy the named files (paths from the game root) into
/// `<copy>/.rpgmrt-backup/data-<timestamp>/`, keeping their paths.
pub(crate) fn back_up(copy: &Path, files: &[String]) -> Result<Option<PathBuf>> {
    if files.is_empty() {
        return Ok(None);
    }
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
    let mut dir = copy.join(BACKUP_DIR).join(format!("data-{stamp}"));
    let mut n = 1;
    while dir.exists() {
        n += 1;
        dir = copy.join(BACKUP_DIR).join(format!("data-{stamp}-{n}"));
    }
    for file in files {
        let to = dir.join(file);
        std::fs::create_dir_all(to.parent().context("a backed-up file has a folder")?)?;
        std::fs::copy(copy.join(file), &to)
            .with_context(|| format!("backing up {} to {}", file, to.display()))?;
    }
    Ok(Some(dir))
}

/// Which way a switch goes, for the hint under the action row.
pub fn switch_hint(to_copy: bool) -> &'static str {
    if to_copy {
        "Writing translations into the game copy…"
    } else {
        "Switching to load-time translation…"
    }
}

/// What a switch did.
#[derive(Debug, Default)]
pub struct Switched {
    pub backup: Option<PathBuf>,
    pub notice: Option<String>,
    pub copy: PathBuf,
}

/// Switch a game that has a working copy to the other mode. `cfg` holds the
/// game's settings; `source` is its source language, when known. The
/// working copy's saves are never touched.
///
/// - To a game copy: the copy becomes a full copy (every hard-linked file
///   gets its own inode), then Inject writes the data files, plugin
///   parameters and plugin text files, and removes the load-time plugin.
/// - To load-time translation: data files changed outside RPGMrt are backed
///   up, the data files go back to the original's (cloned where the file
///   system can), the read-only assets are linked again, then Inject writes
///   the translation file and installs the load-time plugin.
pub fn switch(
    game: &Game,
    cfg: &Map<String, Value>,
    to_copy: bool,
    source: Option<&str>,
    log: &mut dyn FnMut(&str),
    ctl: &crate::pipeline::Ctl,
) -> Result<Switched> {
    anyhow::ensure!(
        can_load_time(game) || to_copy,
        "This game is always translated in a game copy."
    );
    let target = crate::flow::target_language(cfg);
    let file_mode = match TranslationMode::explicit(cfg) {
        Ok(Some(TranslationMode::DrawTime)) => TranslationMode::DrawTime,
        _ if recorded_draw_time(cfg, &game.path) => TranslationMode::DrawTime,
        _ => TranslationMode::LoadTime,
    };
    let mut cfg = cfg.clone();
    cfg.insert(
        "translation_mode".into(),
        if to_copy { "copy" } else { file_mode.name() }.into(),
    );
    cfg.insert(
        "working_copy".into(),
        if to_copy { "full" } else { "thin" }.into(),
    );
    ctl.stage(crate::flow::PREPARING_COPY);
    let copy = workdir::prepare_with_mode(game, &target, &target, workdir::CopyMode::Reuse, log)?;
    let mut done = Switched {
        copy: copy.clone(),
        ..Default::default()
    };
    let layout = if to_copy { Layout::Full } else { Layout::Thin };
    if !to_copy {
        let changes = outside_changes(game, &copy)?;
        let mut files = changes.outside;
        files.extend(changes.unrecorded);
        done.backup = back_up(&copy, &files)?;
        if let Some(dir) = &done.backup {
            log(&format!(
                "backed up {} data file(s) changed outside RPGMrt to {}",
                files.len(),
                dir.display()
            ));
        }
        let restored = workdir::restore_data_shared(game, &copy)?;
        if restored > 0 {
            log(&format!("  put back {restored} original data file(s)"));
        }
    }
    let counts = workdir::relayout(game, &copy, layout, !to_copy, &mut |done, total| {
        ctl.set_progress(done as usize, total as usize);
    })?;
    log(&format!(
        "  working copy is now {}: {} cloned, {} linked, {} copied",
        if to_copy { "a full copy" } else { "thin" },
        counts.cloned,
        counts.linked,
        counts.copied
    ));
    if let Some(source) = source.filter(|source| !source.is_empty()) {
        let report = crate::flow::inject_game_with_mode(
            game,
            &cfg,
            source,
            &target,
            workdir::CopyMode::Reuse,
            log,
            ctl,
        )?;
        done.notice = report.notice;
    } else if supports_load_time(&game.engine) {
        // Nothing translated yet: the copy only needs the right plugins.
        if to_copy {
            loadtime::uninstall(game, &copy)?;
        } else {
            loadtime::restore_data_files(game, &copy)?;
        }
    }
    if !to_copy {
        forget_written(&copy)?;
    }
    ctl.set_progress(1, 1);
    Ok(done)
}

#[cfg(test)]
mod tests;
