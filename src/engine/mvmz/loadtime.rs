//! Load-time translation: the translation file beside the game's launch
//! executable, and the plugin that applies it as each data file loads.
//!
//! The operations are not a second injector. `inject` runs the existing
//! injector with its `data/*.json` results captured in memory
//! (`data::capture_data_files`), and this module records how each captured
//! file differs from the original as `set` and `splice` operations. Labels
//! (terms, types, database names, map display names, the game title) and
//! names the game's own scripts compare are not operations: they stay
//! original in memory and the plugin swaps them when they are drawn.
//! Plugin parameters and plugin text files are in `loadtime_plugins`.
//! The file format is documented in `docs/translation-file.md`.

use super::{data, layout, loadtime_plugins, plugins, textfit};
use crate::cache::TranslationCache;
use crate::detect::Game;
use anyhow::{bail, Context, Result};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub(crate) const FORMAT_VERSION: u64 = 1;
pub(crate) const PLUGIN_NAME: &str = "RPGMrtLoadTime";
const PLUGIN_FILE: &str = "RPGMrtLoadTime.js";
/// The same script, installed first in the plugin list: it rewrites the
/// stored plugin parameters and hooks the file loaders before any other
/// plugin runs. The entry after text fit then adds the data and draw hooks.
pub(crate) const EARLY_NAME: &str = "RPGMrtLoadTimeEarly";
const EARLY_FILE: &str = "RPGMrtLoadTimeEarly.js";
pub(crate) const PLUGIN_SOURCE: &str = include_str!("../../../assets/RPGMrtLoadTime.js");
const PLUGIN_DESCRIPTION: &str = "RPGMrt load-time translation";
/// The plugin's local log in the working copy: operation mismatches and
/// per-file timing. It holds locations and hashes, never game text.
pub(crate) const LOG_FILE: &str = "rpgmrt-loadtime.jsonl";

/// `copy` writes translations into the working copy's files; `load_time`
/// keeps them in the translation file and applies them as data loads;
/// `draw_time` keeps them in the same file but applies every one only where
/// text reaches the screen, so the game's memory keeps every original value.
/// Each game has its own (`game_mode`); `translation_mode` in the settings
/// overrides it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TranslationMode {
    Copy,
    LoadTime,
    DrawTime,
}

impl TranslationMode {
    /// `translation_mode` when it is set by hand or by `--mode`.
    pub fn explicit(cfg: &Map<String, Value>) -> Result<Option<Self>> {
        match cfg.get("translation_mode") {
            None | Some(Value::Null) => Ok(None),
            Some(Value::String(mode)) => Self::parse(mode).map(Some),
            Some(other) => bail!(
                "translation_mode must be \"copy\", \"load_time\" or \"draw_time\", not {other}"
            ),
        }
    }

    pub fn parse(mode: &str) -> Result<Self> {
        match mode {
            "copy" => Ok(Self::Copy),
            "load_time" => Ok(Self::LoadTime),
            "draw_time" => Ok(Self::DrawTime),
            other => bail!(
                "translation_mode must be \"copy\", \"load_time\" or \"draw_time\", not {other:?}"
            ),
        }
    }

    /// The setting's value for this mode.
    pub fn name(self) -> &'static str {
        match self {
            Self::Copy => "copy",
            Self::LoadTime => "load_time",
            Self::DrawTime => "draw_time",
        }
    }

    /// Whether the game runs from the translation file with a thin copy
    /// whose data files stay original (load-time and draw-time).
    pub fn uses_file(self) -> bool {
        self != Self::Copy
    }
}

// ---------------------------------------------------------------------------
// The `was` hash
// ---------------------------------------------------------------------------

/// A hash of a value's canonical form, computed identically by the plugin:
/// object keys sorted by UTF-16 code units, numbers as JavaScript prints
/// them, strings as their UTF-16 code units. Two 32-bit hashes (FNV-1a and
/// djb2-xor) side by side, as 16 hex digits.
pub(crate) fn was_hash(value: &Value) -> String {
    let mut text = String::new();
    canonical(value, &mut text);
    let (mut fnv, mut djb) = (0x811c_9dc5_u32, 5381_u32);
    for unit in text.encode_utf16() {
        fnv = (fnv ^ u32::from(unit)).wrapping_mul(0x0100_0193);
        djb = djb.wrapping_mul(33) ^ u32::from(unit);
    }
    format!("{fnv:08x}{djb:08x}")
}

fn canonical(value: &Value, out: &mut String) {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(flag) => out.push_str(if *flag { "true" } else { "false" }),
        Value::Number(number) => {
            if let Some(int) = number.as_i64() {
                out.push_str(&int.to_string());
            } else if let Some(int) = number.as_u64() {
                out.push_str(&int.to_string());
            } else {
                let float = number.as_f64().unwrap_or(f64::NAN);
                if float == 0.0 {
                    out.push('0');
                } else if float.fract() == 0.0 && float.abs() < 1e21 {
                    out.push_str(&format!("{float:.0}"));
                } else {
                    // Matches JavaScript for ordinary fractions; a value JS
                    // prints with an exponent hashes differently, and its
                    // operation is skipped rather than misapplied.
                    out.push_str(&format!("{float}"));
                }
            }
        }
        Value::String(text) => {
            out.push('"');
            for ch in text.chars() {
                if matches!(ch, '"' | '\\') {
                    out.push('\\');
                }
                out.push(ch);
            }
            out.push('"');
        }
        Value::Array(items) => {
            out.push('[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                canonical(item, out);
            }
            out.push(']');
        }
        Value::Object(object) => {
            let mut keys: Vec<&String> = object.keys().collect();
            keys.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
            out.push('{');
            for (index, key) in keys.into_iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                canonical(&Value::String(key.clone()), out);
                out.push(':');
                canonical(&object[key], out);
            }
            out.push('}');
        }
    }
}

// ---------------------------------------------------------------------------
// Operations
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Op {
    Set {
        at: Vec<String>,
        was: String,
        to: Value,
    },
    Splice {
        at: Vec<String>,
        index: usize,
        remove: usize,
        was: String,
        insert: Vec<Value>,
    },
}

pub(crate) fn pointer(segments: &[String]) -> String {
    segments
        .iter()
        .map(|segment| format!("/{}", segment.replace('~', "~0").replace('/', "~1")))
        .collect()
}

#[cfg(test)]
fn parse_pointer(text: &str) -> Option<Vec<String>> {
    if text.is_empty() {
        return Some(Vec::new());
    }
    let rest = text.strip_prefix('/')?;
    Some(
        rest.split('/')
            .map(|segment| segment.replace("~1", "/").replace("~0", "~"))
            .collect(),
    )
}

impl Op {
    pub(crate) fn to_json(&self) -> Value {
        match self {
            Op::Set { at, was, to } => {
                json!({"op": "set", "at": pointer(at), "was": was, "to": to})
            }
            Op::Splice {
                at,
                index,
                remove,
                was,
                insert,
            } => json!({
                "op": "splice", "at": pointer(at), "index": index, "remove": remove,
                "was": was, "insert": insert
            }),
        }
    }

    #[cfg(test)]
    pub(crate) fn from_json(value: &Value) -> Option<Self> {
        let at = parse_pointer(value["at"].as_str()?)?;
        let was = value["was"].as_str()?.to_owned();
        match value["op"].as_str()? {
            "set" => Some(Op::Set {
                at,
                was,
                to: value.get("to")?.clone(),
            }),
            "splice" => Some(Op::Splice {
                at,
                was,
                index: usize::try_from(value["index"].as_u64()?).ok()?,
                remove: usize::try_from(value["remove"].as_u64()?).ok()?,
                insert: value["insert"].as_array()?.clone(),
            }),
            _ => None,
        }
    }
}

/// The operations that turn `original` into `translated`. A same-length
/// array or same-keyed object is compared member by member; a list whose
/// length changed (a message block that gained or lost `401` lines) becomes
/// one splice over the span between its first and last differing command,
/// guarded by the hash of the whole original list.
pub(crate) fn diff(original: &Value, translated: &Value) -> Vec<Op> {
    let mut ops = Vec::new();
    walk(original, translated, &mut Vec::new(), &mut ops);
    ops
}

fn walk(original: &Value, translated: &Value, at: &mut Vec<String>, ops: &mut Vec<Op>) {
    if original == translated {
        return;
    }
    match (original, translated) {
        (Value::Object(a), Value::Object(b))
            if a.len() == b.len() && a.keys().all(|key| b.contains_key(key)) =>
        {
            for (key, value) in a {
                at.push(key.clone());
                walk(value, &b[key], at, ops);
                at.pop();
            }
        }
        (Value::Array(a), Value::Array(b)) if a.len() == b.len() => {
            for (index, (x, y)) in a.iter().zip(b).enumerate() {
                at.push(index.to_string());
                walk(x, y, at, ops);
                at.pop();
            }
        }
        (Value::Array(a), Value::Array(b)) => {
            let prefix = a.iter().zip(b).take_while(|(x, y)| x == y).count();
            let room = a.len().min(b.len()) - prefix;
            let suffix = a
                .iter()
                .rev()
                .zip(b.iter().rev())
                .take(room)
                .take_while(|(x, y)| x == y)
                .count();
            let remove = a.len() - prefix - suffix;
            ops.push(Op::Splice {
                at: at.clone(),
                index: prefix,
                remove,
                // The whole list: an insertion has no removed items to
                // vouch for its position.
                was: was_hash(original),
                insert: b[prefix..b.len() - suffix].to_vec(),
            });
        }
        _ => ops.push(Op::Set {
            at: at.clone(),
            was: was_hash(original),
            to: translated.clone(),
        }),
    }
}

fn resolve_mut<'a>(root: &'a mut Value, at: &[String]) -> Option<&'a mut Value> {
    let mut current = root;
    for segment in at {
        current = match current {
            Value::Object(object) => object.get_mut(segment)?,
            Value::Array(items) => {
                if segment.is_empty() || (segment.len() > 1 && segment.starts_with('0')) {
                    return None;
                }
                items.get_mut(segment.parse::<usize>().ok()?)?
            }
            _ => return None,
        };
    }
    Some(current)
}

/// Apply operations the way the plugin does: an operation whose original no
/// longer matches its `was` hash is skipped. Returns (applied, skipped).
pub(crate) fn apply_ops(root: &mut Value, ops: &[Op]) -> (usize, Vec<usize>) {
    let mut applied = 0;
    let mut skipped = Vec::new();
    for (number, op) in ops.iter().enumerate() {
        let done = match op {
            Op::Set { at, was, to } => match resolve_mut(root, at) {
                Some(target) if was_hash(target) == *was => {
                    *target = to.clone();
                    true
                }
                _ => false,
            },
            Op::Splice {
                at,
                index,
                remove,
                was,
                insert,
            } => match resolve_mut(root, at) {
                Some(target)
                    if was_hash(target) == *was
                        && target
                            .as_array()
                            .is_some_and(|items| index + remove <= items.len()) =>
                {
                    let items = target.as_array_mut().expect("checked array");
                    items.splice(*index..index + remove, insert.iter().cloned());
                    true
                }
                _ => false,
            },
        };
        if done {
            applied += 1;
        } else {
            skipped.push(number);
        }
    }
    (applied, skipped)
}

// ---------------------------------------------------------------------------
// Labels
// ---------------------------------------------------------------------------

const DATABASE_NAMES: &[&str] = &[
    "Actors.json",
    "Classes.json",
    "Skills.json",
    "Items.json",
    "Weapons.json",
    "Armors.json",
    "Enemies.json",
    "States.json",
];

fn is_map_file(file: &str) -> bool {
    file.strip_prefix("Map")
        .and_then(|rest| rest.strip_suffix(".json"))
        .is_some_and(|digits| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
}

/// A field drawn as a label: it stays original in memory and is swapped
/// when drawn (see "Labels" in `docs/translation-file.md`).
pub(crate) fn is_label_field(file: &str, at: &[String]) -> bool {
    let at: Vec<&str> = at.iter().map(String::as_str).collect();
    match (file, at.as_slice()) {
        ("System.json", ["gameTitle" | "currencyUnit"]) => true,
        (
            "System.json",
            ["elements" | "skillTypes" | "weaponTypes" | "armorTypes" | "equipTypes", _],
        ) => true,
        ("System.json", ["terms", "basic" | "commands" | "params", _]) => true,
        ("Actors.json", [_, "name" | "nickname"]) => true,
        (file, [_, "name"]) if DATABASE_NAMES.contains(&file) => true,
        (file, ["displayName"]) if is_map_file(file) => true,
        _ => false,
    }
}

#[derive(Default, Debug)]
pub(crate) struct Labels {
    pub rows: BTreeMap<String, (String, Vec<String>)>,
    /// The same original label with different answers at two locations:
    /// the first answer is drawn everywhere.
    pub conflicts: usize,
}

impl Labels {
    pub(super) fn add(&mut self, original: &str, to: &str, location: String) {
        let row = self
            .rows
            .entry(original.to_owned())
            .or_insert_with(|| (to.to_owned(), Vec::new()));
        if row.0 != to {
            self.conflicts += 1;
        }
        if !row.1.contains(&location) {
            row.1.push(location);
        }
    }

    pub(crate) fn to_json(&self) -> Value {
        Value::Object(
            self.rows
                .iter()
                .map(|(original, (to, locations))| {
                    (original.clone(), json!({"to": to, "where": locations}))
                })
                .collect(),
        )
    }
}

fn value_at<'a>(root: &'a Value, at: &[String]) -> Option<&'a Value> {
    let mut current = root;
    for segment in at {
        current = match current {
            Value::Object(object) => object.get(segment)?,
            Value::Array(items) => items.get(segment.parse::<usize>().ok()?)?,
            _ => return None,
        };
    }
    Some(current)
}

/// The operations for one file and the labels moved out of them.
pub(crate) fn file_ops(
    file: &str,
    original: &Value,
    translated: &Value,
    labels: &mut Labels,
) -> Vec<Op> {
    diff(original, translated)
        .into_iter()
        .filter(|op| {
            let Op::Set { at, to, .. } = op else {
                return true;
            };
            if !is_label_field(file, at) {
                return true;
            }
            if let (Some(Value::String(source)), Value::String(answer)) =
                (value_at(original, at), to)
            {
                labels.add(source, answer, format!("{file}:{}", pointer(at)));
            }
            false
        })
        .collect()
}

/// Database names and terms the game's scripts compare: never written, so
/// never an operation, and drawn translated like any other label.
pub(crate) fn compared_names(
    game: &Game,
    ex: &crate::extract::Extraction<'_>,
    cache: &TranslationCache,
    labels: &mut Labels,
) {
    if ex.backstop_names.is_empty() {
        return;
    }
    let mut files = DATABASE_NAMES.to_vec();
    files.push("System.json");
    for file in files {
        let Ok((data, None)) = data::load_data_file(&layout::data_path(game, file)) else {
            continue;
        };
        let mut found = Vec::new();
        find_strings(&data, &mut Vec::new(), &mut |at, text| {
            if ex.backstop_names.contains(text) {
                found.push((at.to_vec(), text.to_owned()));
            }
        });
        for (at, source) in found {
            let Some(answer) = cache.get(&source) else {
                continue;
            };
            if answer != source && crate::scriptcheck::safe_to_inject(&source, answer) {
                labels.add(&source, answer, format!("{file}:{}", pointer(&at)));
            }
        }
    }
}

fn find_strings(value: &Value, at: &mut Vec<String>, found: &mut dyn FnMut(&[String], &str)) {
    match value {
        Value::String(text) => found(at, text),
        Value::Array(items) => {
            for (index, item) in items.iter().enumerate() {
                at.push(index.to_string());
                find_strings(item, at, found);
                at.pop();
            }
        }
        Value::Object(object) => {
            for (key, item) in object {
                at.push(key.clone());
                find_strings(item, at, found);
                at.pop();
            }
        }
        _ => {}
    }
}

/// Choice texts (`102`) that the game may compare or build from labels.
/// Translated at load time all the same; these are reported for review.
fn choice_notes(
    file: &str,
    original: &Value,
    ex: &crate::extract::Extraction<'_>,
    labels: &Labels,
) -> Vec<String> {
    let mut notes = Vec::new();
    find_choices(original, &mut Vec::new(), &mut |at, choice| {
        let reason = if ex.script_literals.contains(choice) {
            Some("matches a string a Script command uses")
        } else if labels.rows.contains_key(choice) {
            Some("is also a label")
        } else {
            None
        };
        if let Some(reason) = reason {
            notes.push(format!("{file}:{} {reason}", pointer(at)));
        }
    });
    notes
}

fn find_choices(value: &Value, at: &mut Vec<String>, found: &mut dyn FnMut(&[String], &str)) {
    match value {
        Value::Object(object) => {
            if object.get("code").and_then(Value::as_i64) == Some(102) {
                if let Some(Value::Array(choices)) =
                    object.get("parameters").and_then(|params| params.get(0))
                {
                    for (index, choice) in choices.iter().enumerate() {
                        if let Value::String(text) = choice {
                            at.extend(["parameters".into(), "0".into(), index.to_string()]);
                            found(at, text);
                            at.truncate(at.len() - 3);
                        }
                    }
                }
                return;
            }
            for (key, item) in object {
                at.push(key.clone());
                find_choices(item, at, found);
                at.pop();
            }
        }
        Value::Array(items) => {
            for (index, item) in items.iter().enumerate() {
                at.push(index.to_string());
                find_choices(item, at, found);
                at.pop();
            }
        }
        _ => {}
    }
}

// ---------------------------------------------------------------------------
// The translation file
// ---------------------------------------------------------------------------

pub(crate) fn file_name(source: &str, target: &str) -> String {
    let slug = |language: &str| -> String {
        crate::lang::canonical_lang_key(language)
            .chars()
            .map(|ch| {
                if ch.is_ascii_alphanumeric() {
                    ch.to_ascii_lowercase()
                } else {
                    '_'
                }
            })
            .collect()
    };
    format!("rpgmrt-translation.{}-{}.json", slug(source), slug(target))
}

/// The folder holding the game's launch executable, in the original game.
pub(crate) fn translation_dir(game: &Game) -> PathBuf {
    game.exe
        .as_deref()
        .and_then(|exe| game.path.join(exe).parent().map(Path::to_path_buf))
        .unwrap_or_else(|| game.path.clone())
}

pub(crate) struct Built {
    pub json: Value,
    pub operations: usize,
    pub labels: usize,
    pub label_conflicts: usize,
    pub choice_notes: Vec<String>,
}

/// One captured file's operations, checked: replayed on the original they
/// must reproduce the injected file, labels aside. Labels found join `labels`.
pub(crate) fn file_entry(
    game: &Game,
    file: &str,
    translated: &Value,
    labels: &mut Labels,
) -> Result<(Value, Vec<Op>)> {
    let (original, _) = data::load_data_file(&layout::data_path(game, file))
        .with_context(|| format!("reading the original {file}"))?;
    let ops = file_ops(file, &original, translated, labels);
    let mut expected = translated.clone();
    for op in diff(&original, translated) {
        if let Op::Set { at, .. } = &op {
            if is_label_field(file, at) {
                if let (Some(target), Some(source)) =
                    (resolve_mut(&mut expected, at), value_at(&original, at))
                {
                    *target = source.clone();
                }
            }
        }
    }
    let mut replayed = original.clone();
    let (_, skipped) = apply_ops(&mut replayed, &ops);
    anyhow::ensure!(
        skipped.is_empty() && replayed == expected,
        "the operations for {file} do not reproduce the injected file"
    );
    Ok((original, ops))
}

/// The first 16 hex digits of the SHA-256 of the original `System.json`.
pub(crate) fn fingerprint(game: &Game) -> String {
    std::fs::read(layout::data_path(game, "System.json"))
        .map(|bytes| {
            use sha2::Digest;
            let digest = sha2::Sha256::digest(&bytes);
            digest[..8]
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>()
        })
        .unwrap_or_default()
}

/// Build the translation file from the injector's captured data files.
pub(crate) fn build(
    game: &Game,
    ex: &crate::extract::Extraction<'_>,
    cache: &TranslationCache,
    captured: &data::Captured,
    seen: Vec<Value>,
) -> Result<Built> {
    let mut labels = Labels::default();
    let mut files = Map::new();
    let mut operations = 0;
    let mut choice_notes_all = Vec::new();
    for (file, translated) in &captured.data {
        let (original, ops) = file_entry(game, file, translated, &mut labels)?;
        choice_notes_all.extend(choice_notes(file, &original, ex, &labels));
        if !ops.is_empty() {
            operations += ops.len();
            files.insert(
                format!("data/{file}"),
                Value::Array(ops.iter().map(Op::to_json).collect()),
            );
        }
    }
    if let Some(translated) = &captured.plugins {
        let original = plugins::read(game).context("reading the original plugin list")?;
        let ops = loadtime_plugins::param_ops(&original, translated, &mut labels)?;
        if !ops.is_empty() {
            operations += ops.len();
            files.insert(loadtime_plugins::PLUGINS_KEY.to_owned(), Value::Array(ops));
        }
    }
    for (file, capture) in &captured.texts {
        let ops = loadtime_plugins::text_ops(file, capture, &mut labels)?;
        if !ops.is_empty() {
            operations += ops.len();
            files.insert(format!("data/{file}"), Value::Array(ops));
        }
    }
    compared_names(game, ex, cache, &mut labels);
    let json = json!({
        "v": FORMAT_VERSION,
        "game": {"engine": game.engine, "fingerprint": fingerprint(game)},
        "pair": {"source": cache.source_lang, "target": cache.target_lang},
        "files": files,
        "labels": labels.to_json(),
        "drawn": [],
        "seen": seen,
    });
    Ok(Built {
        json,
        operations,
        labels: labels.rows.len(),
        label_conflicts: labels.conflicts,
        choice_notes: choice_notes_all,
    })
}

pub(crate) struct Written {
    pub path: PathBuf,
    /// Set when the game folder could not be written and the file went to
    /// the working copy instead: one line for the game page.
    pub notice: Option<String>,
    pub bytes: usize,
}

/// Write `bytes` as `name` in `dir`, atomically, keeping the previous
/// version as `<name>.bak`. Unchanged content is left alone.
pub(crate) fn write_with_backup(dir: &Path, name: &str, bytes: &[u8]) -> Result<PathBuf> {
    let path = dir.join(name);
    match std::fs::read(&path) {
        Ok(previous) if previous == bytes => {
            record_written(&path, bytes);
            return Ok(path);
        }
        Ok(previous) => {
            crate::config::atomic_write(&dir.join(format!("{name}.bak")), &previous)?;
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error).with_context(|| format!("reading {}", path.display())),
    }
    crate::config::atomic_write(&path, bytes)?;
    record_written(&path, bytes);
    Ok(path)
}

/// Where RPGMrt remembers what it last wrote to a translation file, so a file
/// it didn't write (copied in from another player) can be taken in.
fn written_record(path: &Path) -> PathBuf {
    let path = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    crate::config::state_dir()
        .join("translation-files")
        .join(format!(
            "{}.sha256",
            crate::rpgmaker::text_key(&path.to_string_lossy())
        ))
}

fn digest(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    format!("{:x}", Sha256::digest(bytes))
}

fn record_written(path: &Path, bytes: &[u8]) {
    let record = written_record(path);
    let saved = record
        .parent()
        .map(std::fs::create_dir_all)
        .transpose()
        .and_then(|_| std::fs::write(&record, digest(bytes)));
    if let Err(error) = saved {
        eprintln!(
            "could not record the translation file {}: {error}",
            path.display()
        );
    }
}

/// Whether RPGMrt wrote the translation file at `path` as it is now.
pub(crate) fn written_by_rpgmrt(path: &Path) -> bool {
    let Ok(bytes) = std::fs::read(path) else {
        return false;
    };
    std::fs::read_to_string(written_record(path)).is_ok_and(|saved| saved.trim() == digest(&bytes))
}

/// The one file RPGMrt writes into the original game folder, beside its
/// launch executable. When that folder is not writable, the working copy's
/// root holds it instead.
pub(crate) fn write(game: &Game, copy: &Path, name: &str, bytes: &[u8]) -> Result<Written> {
    let dir = translation_dir(game);
    match write_with_backup(&dir, name, bytes) {
        Ok(path) => Ok(Written {
            path,
            notice: None,
            bytes: bytes.len(),
        }),
        Err(error) => {
            crate::workdir::guard_copy(copy, &game.path)?;
            crate::platform::verify_write(copy, Path::new(name))?;
            let path = write_with_backup(copy, name, bytes)?;
            Ok(Written {
                notice: Some(format!(
                    "The game folder can't be written ({}), so the translation file is kept in the working copy",
                    error.root_cause()
                )),
                path,
                bytes: bytes.len(),
            })
        }
    }
}

/// Translate and Inject in load-time mode: build the translation file from
/// the captured data files, write it beside the game's launch executable and
/// install the plugin that reads it. Returns the game-page notice, if any.
pub(crate) fn publish(
    game: &Game,
    copy: &Path,
    ex: &crate::extract::Extraction<'_>,
    cache: &TranslationCache,
    captured: &data::Captured,
    mode: TranslationMode,
    log: &mut dyn FnMut(&str),
) -> Result<Option<String>> {
    write_file(game, copy, ex, cache, captured, Some(mode), log)
}

/// Write the translation file beside the launch executable, and in
/// load-time or draw-time mode (`install_plugin`) install the plugin that
/// applies it. A game copy gets the file too: it is the shareable
/// translation in every mode.
pub(crate) fn write_file(
    game: &Game,
    copy: &Path,
    ex: &crate::extract::Extraction<'_>,
    cache: &TranslationCache,
    captured: &data::Captured,
    install_plugin: Option<TranslationMode>,
    log: &mut dyn FnMut(&str),
) -> Result<Option<String>> {
    let started = std::time::Instant::now();
    let tag = match install_plugin {
        Some(TranslationMode::DrawTime) => "draw-time",
        Some(_) => "load-time",
        None => "translation file",
    };
    if let Err(error) = super::translation_file::report_mismatches(&game.path, copy) {
        log(&format!(
            "  {tag}: could not write the issue log: {error:#}"
        ));
    }
    let seen = take_mismatches(copy);
    let queued = seen.len();
    let built = build(game, ex, cache, captured, seen)?;
    let written = super::translation_file::rebuild(
        game,
        copy,
        &cache.source_lang,
        &cache.target_lang,
        built.json.clone(),
    )?;
    if queued > 0 {
        // Kept in `seen`; this Translate regenerated their operations.
        let _ = std::fs::remove_file(copy.join(LOG_FILE));
        super::translation_file::forget_reported(copy);
    }
    if let Some(mode) = install_plugin {
        install(
            game,
            copy,
            &written.path,
            &source_ranges(&cache.source_lang, &cache.target_lang),
            mode,
        )?;
    }
    log(&format!(
        "  {tag}: {} operation(s) in {} file(s), {} label(s), {} KB, {:.0} ms: {}",
        built.operations,
        built.json["files"].as_object().map_or(0, Map::len),
        built.labels,
        written.bytes.div_ceil(1024),
        started.elapsed().as_secs_f64() * 1000.0,
        written.path.display()
    ));
    if built.label_conflicts > 0 {
        log(&format!(
            "  {tag}: {} label(s) have different answers at different locations; the first is drawn",
            built.label_conflicts
        ));
    }
    if queued > 0 {
        log(&format!(
            "  {tag}: {queued} operation(s) no longer matched the game last session and were regenerated"
        ));
    }
    for note in &built.choice_notes {
        log(&format!("  {tag}: review choice {note}"));
    }
    if let Some(notice) = &written.notice {
        log(&format!("  {tag}: {notice}"));
    }
    Ok(written.notice)
}

/// Mismatches the plugin logged in earlier sessions, as `seen` entries
/// queued for this Translate. The caller clears the log once they are kept.
pub(crate) fn take_mismatches(copy: &Path) -> Vec<Value> {
    let log = copy.join(LOG_FILE);
    let Ok(raw) = std::fs::read_to_string(&log) else {
        return Vec::new();
    };
    let mut seen: Vec<Value> = Vec::new();
    for line in raw.lines() {
        let Ok(row) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if row["kind"] != "mismatch" {
            continue;
        }
        let (Some(file), Some(at)) = (row["file"].as_str(), row["at"].as_str()) else {
            continue;
        };
        let location = format!("{file}:{at}");
        if !seen.iter().any(|entry| entry["where"] == location.as_str()) {
            seen.push(json!({"where": location, "state": "queued", "tries": 1}));
        }
    }
    seen
}

/// Code points of the source language's own scripts that the target does
/// not use: where a drawn label may be a source-language span.
pub(crate) fn source_ranges(source: &str, target: &str) -> Vec<[u32; 2]> {
    let Some(src) = crate::scriptcheck::primary_scripts(source) else {
        return Vec::new();
    };
    let tgt = crate::scriptcheck::lang_scripts(target).unwrap_or(&[]);
    let wanted: Vec<&str> = src.iter().copied().filter(|s| !tgt.contains(s)).collect();
    let mut ranges: Vec<[u32; 2]> = Vec::new();
    for code in 0..=0x3_FFFF_u32 {
        let Some(ch) = char::from_u32(code) else {
            continue;
        };
        if crate::scriptcheck::char_script(ch).is_some_and(|script| wanted.contains(&script)) {
            match ranges.last_mut() {
                Some(last) if last[1] + 1 == code => last[1] = code,
                _ => ranges.push([code, code]),
            }
        }
    }
    ranges
}

// ---------------------------------------------------------------------------
// The plugin
// ---------------------------------------------------------------------------

fn strip(entries: &[Value]) -> Vec<Value> {
    entries
        .iter()
        .filter(|entry| entry["name"] != PLUGIN_NAME && entry["name"] != EARLY_NAME)
        .cloned()
        .collect()
}

/// Install the plugin right after text fit (and the screen observer, when
/// present), so its draw-time label swap wraps their hooks: text fit
/// measures, and the observer records, the translated label. The same
/// script goes first in the list too (after the boot guard), so plugin
/// parameters are translated before any other plugin reads them.
///
/// `mode` is the plugin's `mode` parameter: in draw-time mode it changes
/// nothing in memory and applies every translation where text is drawn.
pub(crate) fn install(
    game: &Game,
    copy: &Path,
    file: &Path,
    ranges: &[[u32; 2]],
    mode: TranslationMode,
) -> Result<()> {
    crate::workdir::guard_copy(copy, &game.path)?;
    let js = Path::new(&game.js_base);
    let list = js.join("plugins.js");
    let script = js.join("plugins").join(PLUGIN_FILE);
    let early = js.join("plugins").join(EARLY_FILE);
    crate::platform::verify_write(copy, &list)?;
    crate::platform::verify_write(copy, &script)?;
    crate::platform::verify_write(copy, &early)?;
    let raw = std::fs::read_to_string(copy.join(&list)).context("reading the plugin list")?;
    let (header, body, tail) = plugins::split(&raw).context("unrecognized plugins.js format")?;
    let entries: Vec<Value> = serde_json::from_str(&body)?;
    let mut updated = strip(&entries);
    let position = updated
        .iter()
        .rposition(|entry| {
            entry["name"] == textfit::PLUGIN_NAME || entry["name"] == super::observer::PLUGIN_NAME
        })
        .map_or(updated.len(), |index| index + 1);
    let file_name = file
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default();
    let parameters = json!({
        "file": file.to_string_lossy(),
        "name": file_name,
        "ranges": serde_json::to_string(ranges)?,
        "mode": mode.name(),
    });
    updated.insert(
        position,
        json!({
            "name": PLUGIN_NAME, "status": true, "description": PLUGIN_DESCRIPTION,
            "parameters": parameters,
        }),
    );
    let first = updated
        .iter()
        .position(|entry| entry["name"] == super::boot_guard::NAME)
        .map_or(0, |index| index + 1);
    updated.insert(
        first,
        json!({
            "name": EARLY_NAME, "status": true, "description": PLUGIN_DESCRIPTION,
            "parameters": parameters,
        }),
    );
    std::fs::create_dir_all(copy.join(js).join("plugins"))?;
    for script in [&script, &early] {
        if crate::config::read_regular(&copy.join(script))?.as_deref()
            != Some(PLUGIN_SOURCE.as_bytes())
        {
            crate::config::atomic_write(&copy.join(script), PLUGIN_SOURCE.as_bytes())?;
        }
    }
    if updated != entries {
        let output = format!("{header}{}{tail}", data::dump_plugins_js(&updated));
        crate::config::atomic_write(&copy.join(&list), output.as_bytes())?;
    }
    Ok(())
}

/// Copy mode: remove a load-time install left by an earlier run.
pub(crate) fn uninstall(game: &Game, copy: &Path) -> Result<()> {
    crate::workdir::guard_copy(copy, &game.path)?;
    let js = Path::new(&game.js_base);
    let list = copy.join(js.join("plugins.js"));
    if let Ok(raw) = std::fs::read_to_string(&list) {
        if let Some((header, body, tail)) = plugins::split(&raw) {
            let entries: Vec<Value> = serde_json::from_str(&body)?;
            let kept = strip(&entries);
            if kept.len() != entries.len() {
                let output = format!("{header}{}{tail}", data::dump_plugins_js(&kept));
                crate::config::atomic_write(&list, output.as_bytes())?;
            }
        }
    }
    for file in [PLUGIN_FILE, EARLY_FILE] {
        match std::fs::remove_file(copy.join(js.join("plugins").join(file))) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
    }
    Ok(())
}

/// Keep the copy's `data/*.json`, plugin parameters and plugin text files
/// identical to the original: load-time mode never edits them, and a copy
/// made in copy mode may hold translations. Returns how many files were
/// restored.
pub(crate) fn restore_data_files(game: &Game, copy: &Path) -> Result<usize> {
    crate::workdir::guard_copy(copy, &game.path)?;
    let original_dir = layout::data_path(game, "");
    let Ok(entries) = std::fs::read_dir(&original_dir) else {
        return Ok(0);
    };
    let mut restored = 0;
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        if !name.ends_with(".json") || !entry.file_type()?.is_file() {
            continue;
        }
        let relative = format!("{}/{name}", game.data_base);
        let original = std::fs::read(entry.path())?;
        let target = copy.join(&relative);
        if std::fs::read(&target).ok().as_deref() != Some(original.as_slice()) {
            data::write_bytes(copy, &relative, &original)?;
            restored += 1;
        }
    }
    Ok(restored + loadtime_plugins::restore_copy(game, copy)?)
}

/// Play without a fresh inject: reinstall after text fit was reinstalled,
/// pointing at the translation file an earlier Translate wrote.
pub(crate) fn install_for_play(
    game: &Game,
    copy: &Path,
    cfg: &Map<String, Value>,
    source: Option<&str>,
    target: &str,
) -> Result<Option<String>> {
    TranslationMode::explicit(cfg)?;
    let mode = crate::game_mode::mode(cfg, game);
    if !mode.uses_file() {
        return Ok(None);
    }
    let Some(source) = source else {
        return Ok(None);
    };
    let name = file_name(source, target);
    let file = [translation_dir(game).join(&name), copy.join(&name)]
        .into_iter()
        .find(|path| path.is_file());
    let file = match file {
        Some(file) => file,
        // Live answers need a file to arrive in before the first Inject.
        None => {
            let empty =
                super::translation_file::skeleton(&game.engine, &fingerprint(game), source, target);
            write(game, copy, &name, &serde_json::to_vec(&empty)?)?.path
        }
    };
    install(game, copy, &file, &source_ranges(source, target), mode)?;
    let tag = if mode == TranslationMode::DrawTime {
        "draw-time"
    } else {
        "load-time"
    };
    Ok(Some(format!("{tag}: installed for {}", file.display())))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Scratch(PathBuf);

    impl Scratch {
        fn new(tag: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("rpgmrt-lt-{tag}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn s(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| (*item).to_owned()).collect()
    }

    #[test]
    fn hash_is_canonical_and_matches_the_plugin_reference() {
        // Key order and number spelling do not change the hash.
        let a: Value = serde_json::from_str(r#"{"b":1.0,"a":[true,null,"x\"y"]}"#).unwrap();
        let b: Value = serde_json::from_str(r#"{"a":[true,null,"x\"y"],"b":1}"#).unwrap();
        assert_eq!(was_hash(&a), was_hash(&b));
        assert_ne!(was_hash(&json!("a")), was_hash(&json!("b")));
        // The same reference value is asserted in tests/loadtime_runtime.js.
        assert_eq!(was_hash(&json!("Hello")), "06414eeb824b58c7");
        assert_eq!(
            was_hash(&json!({"code": 401, "parameters": ["é"]})),
            "d429404ee4eec7c2"
        );
    }

    #[test]
    fn set_operations_round_trip_with_escaped_pointers() {
        let original = json!({"a/b": {"~c": ["x", "y"]}, "n": 3});
        let translated = json!({"a/b": {"~c": ["x", "Y"]}, "n": 3});
        let ops = diff(&original, &translated);
        assert_eq!(ops.len(), 1);
        let json = ops[0].to_json();
        assert_eq!(json["at"], "/a~1b/~0c/1");
        assert_eq!(Op::from_json(&json).as_ref(), Some(&ops[0]));
        let mut replay = original.clone();
        assert_eq!(apply_ops(&mut replay, &ops), (1, vec![]));
        assert_eq!(replay, translated);
    }

    #[test]
    fn a_message_block_with_more_lines_becomes_one_splice() {
        let line = |text: &str| json!({"code": 401, "indent": 0, "parameters": [text]});
        let original = json!({"events": [null, {"pages": [{"list": [
            {"code": 101, "indent": 0, "parameters": ["", 0, 0, 2]},
            line("one"), line("two"),
            {"code": 0, "indent": 0, "parameters": []}
        ]}]}]});
        let mut translated = original.clone();
        let list = translated["events"][1]["pages"][0]["list"]
            .as_array_mut()
            .unwrap();
        list.splice(1..3, [line("First"), line("second"), line("third")]);
        let ops = diff(&original, &translated);
        assert_eq!(ops.len(), 1);
        let Op::Splice {
            at,
            index,
            remove,
            insert,
            ..
        } = &ops[0]
        else {
            panic!("expected a splice, got {ops:?}");
        };
        assert_eq!(pointer(at), "/events/1/pages/0/list");
        assert_eq!((*index, *remove, insert.len()), (1, 2, 3));
        let mut replay = original.clone();
        assert_eq!(apply_ops(&mut replay, &ops), (1, vec![]));
        assert_eq!(replay, translated);
        assert_eq!(Op::from_json(&ops[0].to_json()).as_ref(), Some(&ops[0]));
    }

    #[test]
    fn an_operation_whose_original_changed_is_skipped() {
        let original = json!(["one", "two", ["a", "b"]]);
        let translated = json!(["One", "two", ["a", "b", "c"]]);
        let ops = diff(&original, &translated);
        assert_eq!(ops.len(), 2);
        // The game was updated: both originals differ from what was hashed.
        let mut updated = json!(["uno", "two", ["a", "B"]]);
        let (applied, skipped) = apply_ops(&mut updated, &ops);
        assert_eq!((applied, skipped), (0, vec![0, 1]));
        assert_eq!(updated, json!(["uno", "two", ["a", "B"]]));
    }

    #[test]
    fn labels_are_classified_by_file_and_field() {
        assert!(is_label_field(
            "System.json",
            &s(&["terms", "commands", "0"])
        ));
        assert!(is_label_field("System.json", &s(&["gameTitle"])));
        assert!(is_label_field("System.json", &s(&["elements", "1"])));
        assert!(!is_label_field(
            "System.json",
            &s(&["terms", "messages", "obtainItem"])
        ));
        assert!(is_label_field("Items.json", &s(&["3", "name"])));
        assert!(!is_label_field("Items.json", &s(&["3", "description"])));
        assert!(is_label_field("Actors.json", &s(&["1", "nickname"])));
        assert!(!is_label_field("Actors.json", &s(&["1", "profile"])));
        assert!(is_label_field("Map012.json", &s(&["displayName"])));
        assert!(!is_label_field("MapInfos.json", &s(&["2", "name"])));
        assert!(!is_label_field("Troops.json", &s(&["2", "name"])));
    }

    #[test]
    fn label_sets_leave_the_operations_and_join_the_labels() {
        let original = json!([null, {"name": "Herb", "description": "Heals"}]);
        let translated = json!([null, {"name": "HERB", "description": "HEALS"}]);
        let mut labels = Labels::default();
        let ops = file_ops("Items.json", &original, &translated, &mut labels);
        assert_eq!(ops.len(), 1);
        assert_eq!(ops[0].to_json()["at"], "/1/description");
        assert_eq!(
            labels.rows.get("Herb"),
            Some(&("HERB".to_owned(), vec!["Items.json:/1/name".to_owned()]))
        );
    }

    #[test]
    fn written_atomically_with_one_backup() {
        let dir = Scratch::new("backup");
        let name = file_name("Japanese", "English");
        assert!(name.starts_with("rpgmrt-translation.") && name.ends_with(".json"));
        let path = write_with_backup(dir.path(), &name, b"{\"v\":1,\"n\":1}").unwrap();
        assert!(!dir.path().join(format!("{name}.bak")).exists());
        write_with_backup(dir.path(), &name, b"{\"v\":1,\"n\":2}").unwrap();
        write_with_backup(dir.path(), &name, b"{\"v\":1,\"n\":3}").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"{\"v\":1,\"n\":3}");
        assert_eq!(
            std::fs::read(dir.path().join(format!("{name}.bak"))).unwrap(),
            b"{\"v\":1,\"n\":2}"
        );
        // Unchanged content keeps the backup as it was.
        write_with_backup(dir.path(), &name, b"{\"v\":1,\"n\":3}").unwrap();
        assert_eq!(
            std::fs::read(dir.path().join(format!("{name}.bak"))).unwrap(),
            b"{\"v\":1,\"n\":2}"
        );
        let mut names: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        assert_eq!(names, [name.clone(), format!("{name}.bak")]);
    }

    #[test]
    fn mode_parses_only_its_three_names() {
        let cfg = |value: Value| {
            json!({"translation_mode": value})
                .as_object()
                .unwrap()
                .clone()
        };
        assert_eq!(TranslationMode::explicit(&Map::new()).unwrap(), None);
        assert_eq!(
            TranslationMode::explicit(&cfg(json!("load_time"))).unwrap(),
            Some(TranslationMode::LoadTime)
        );
        assert_eq!(
            TranslationMode::explicit(&cfg(json!("copy"))).unwrap(),
            Some(TranslationMode::Copy)
        );
        assert_eq!(
            TranslationMode::explicit(&cfg(json!("draw_time"))).unwrap(),
            Some(TranslationMode::DrawTime)
        );
        for mode in [
            TranslationMode::Copy,
            TranslationMode::LoadTime,
            TranslationMode::DrawTime,
        ] {
            assert_eq!(TranslationMode::parse(mode.name()).unwrap(), mode);
        }
        assert!(!TranslationMode::Copy.uses_file());
        assert!(TranslationMode::DrawTime.uses_file());
        assert!(TranslationMode::explicit(&cfg(json!("thin"))).is_err());
        assert!(TranslationMode::explicit(&cfg(json!(true))).is_err());
    }

    #[test]
    fn source_ranges_cover_the_source_scripts_the_target_lacks() {
        let ranges = source_ranges("Japanese", "English");
        let inside = |ch: char| {
            ranges
                .iter()
                .any(|[lo, hi]| (*lo..=*hi).contains(&(ch as u32)))
        };
        assert!(inside('あ') && inside('カ') && inside('漢'));
        assert!(!inside('A') && !inside('ー') && !inside('!'));
        assert!(source_ranges("French", "English").is_empty());
    }

    #[test]
    fn mismatches_become_queued_seen_entries() {
        let dir = Scratch::new("mismatch");
        std::fs::write(
            dir.path().join(LOG_FILE),
            concat!(
                "{\"v\":1,\"kind\":\"timing\",\"file\":\"data/Map001.json\",\"ms\":1}\n",
                "{\"v\":1,\"kind\":\"mismatch\",\"file\":\"data/Map001.json\",\"at\":\"/events/1\"}\n",
                "{\"v\":1,\"kind\":\"mismatch\",\"file\":\"data/Map001.json\",\"at\":\"/events/1\"}\n",
            ),
        )
        .unwrap();
        assert_eq!(
            take_mismatches(dir.path()),
            [json!({"where": "data/Map001.json:/events/1", "state": "queued", "tries": 1})]
        );
    }
}
