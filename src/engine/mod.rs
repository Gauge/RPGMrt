//! Boundary between the shared workflow and a game's storage and runtime.
//!
//! File names and extraction paths are identifiers chosen by the engine. The
//! workflow can group edits by file and track progress without knowing how an
//! engine stores a file or loads it at runtime.

#[doc(hidden)]
pub mod mvmz;

use crate::cache::TranslationCache;
use crate::detect::Game;
use crate::extract::{Extraction, ScriptLit, Seg};
use anyhow::Result;
use serde_json::{Map, Value};
use std::path::Path;

pub trait AssetIndex: Send + Sync {
    fn is_asset(&self, value: &str) -> bool;
    /// True when `value` starts the base name of a file under `img/`, so a
    /// plugin that matches image names by prefix would lose the match.
    fn is_image_prefix(&self, _value: &str) -> bool {
        false
    }
}

/// An engine's configured data reader and cross-file scan rules.
pub trait ScanCfg {
    fn classify_script_literals(&mut self);
    fn scan_file(&self, game: &Game, file: &str, ex: &mut Extraction);
    fn finish_scan(&self, game: &Game, ex: &mut Extraction);
}

pub(crate) struct FileEdits<'a> {
    pub locations: &'a [(&'a Vec<Seg>, String)],
    pub scripts: &'a [&'a ScriptLit],
    pub name_boxes: &'a [(&'a Vec<Seg>, &'a str)],
    pub names: &'a std::collections::HashMap<String, String>,
    pub escape_scopes: &'a crate::extract::EscapeScopes,
}

pub(crate) trait Engine: Sync {
    fn detect(&self, path: &str) -> Result<Game>;
    fn text_codes(&self) -> &dyn TextCodes;
    fn is_translatable(&self, text: &str) -> bool;
    fn can_scan(&self, game: &Game) -> bool;
    fn check_scan(&self, game: &Game) -> Result<()>;
    fn assets(&self, game: &Game) -> Box<dyn AssetIndex>;
    fn scan_cfg(&self, game: &Game, cfg: &Map<String, Value>) -> Result<Box<dyn ScanCfg>>;
    fn data_files(&self, game: &Game) -> Vec<String>;
    fn glossary(&self, game: &Game) -> Vec<String>;
    fn apply_file(
        &self,
        game: &Game,
        copy: &Path,
        file: &str,
        edits: FileEdits<'_>,
        cache: &TranslationCache,
        log: &mut dyn FnMut(&str),
    ) -> Result<(usize, usize, usize)>;
    fn save_roots(&self) -> &[&str];
    fn is_save_path(&self, rel: &Path) -> bool;
    fn policy_file(&self) -> &str;
    fn install_text_fit(
        &self,
        game: &Game,
        copy: &Path,
        cfg: &Map<String, Value>,
        target: &str,
        cache: Option<&TranslationCache>,
        extraction: &Extraction<'_>,
    ) -> Result<String>;
    fn observer_runtime<'a>(&self, game: &'a Game) -> &'a str;
    fn install_observer(&self, copy: &Path, runtime_dir: &str) -> Result<()>;
    fn disable_observer(&self, copy: &Path, runtime_dir: &str) -> Result<()>;
    fn disable_stale_observer(&self, copy: &Path, capture_file: &str, log: &mut dyn FnMut(&str));
}

/// Shared operations without a detected game (e.g. cache validation) use the
/// text conventions of the currently supported engine.
pub(crate) trait TextCodes: Sync {
    fn token_pattern(&self) -> &'static regex::Regex;
    fn comparison_token<'a>(&self, code: &'a str) -> std::borrow::Cow<'a, str>;
    fn could_contain_code(&self, text: &str) -> bool;
    fn is_choice_prefix(&self, code: &str) -> bool;
    fn is_movable(&self, code: &str) -> bool;
    fn is_timing(&self, code: &str) -> bool;
    fn is_position(&self, code: &str) -> bool;
}

pub(crate) fn text_codes() -> &'static dyn TextCodes {
    default_engine().text_codes()
}

/// Only MV/MZ have adapters today. Its adapter also handles the historical
/// unknown-layout result, which can be inspected but refuses to scan.
pub(crate) fn for_game(_game: &Game) -> &'static dyn Engine {
    default_engine()
}

fn default_engine() -> &'static dyn Engine {
    &mvmz::ENGINE
}

pub(crate) fn is_translatable(text: &str) -> bool {
    default_engine().is_translatable(text)
}

pub(crate) fn detect(path: &str) -> Result<Game> {
    default_engine().detect(path)
}

pub(crate) fn disable_stale_observer(copy: &Path, capture_file: &str, log: &mut dyn FnMut(&str)) {
    // Plain launches may only have a copy path and historically check both
    // MV/MZ runtime roots for a plugin left by an older capture.
    default_engine().disable_stale_observer(copy, capture_file, log);
}
