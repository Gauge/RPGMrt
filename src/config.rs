//! Configuration and data paths.
//!
//! Reads/writes `~/.rpg-translator/config.json` — the shared user config,
//! with merge-on-save semantics so keys this tool does not know about are
//! preserved, never clobbered.

use crate::{connections::Connection, keychain};
use anyhow::{Context, Result};
pub use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

const CONFIG_VERSION: u64 = 4;
pub const DEFAULT_TEXT_FIT_MIN_FONT_SIZE: i64 = 8;
const CONNECTIONS: &str = "connections";
const ACTIVE_CONNECTION: &str = "active_connection";
const KEY_WARNING: &str = "connection_key_warning";
const DEFERRED_KEY_WARNING: &str = "No system keychain is available, so the API key stays in config.json as before. It moves to the keychain once one is available";
const LEGACY_CONNECTION: [&str; 4] = ["api_url", "api_key", "model", "api_key_endpoint"];

pub const NO_ENDPOINT: &str = "no endpoint configured (select a connection in Translator)";

/// One selection applies to every game. Endpoint mode uses the active connection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Translator<'a> {
    Endpoint,
    Managed(&'a str),
}

pub const TRANSLATOR_KEY: &str = "translator";

pub fn translator(cfg: &Map<String, Value>) -> Result<Translator<'_>> {
    match cfg.get(TRANSLATOR_KEY) {
        None => {
            let legacy = get_str(cfg, "managed_model", "").trim();
            Ok(if legacy.is_empty() {
                Translator::Endpoint
            } else {
                Translator::Managed(legacy)
            })
        }
        Some(value) if value.as_str() == Some("endpoint") => Ok(Translator::Endpoint),
        Some(value) => value
            .get("managed")
            .and_then(Value::as_str)
            .filter(|id| !id.is_empty())
            .map(Translator::Managed)
            .context("invalid translator selection"),
    }
}

impl Translator<'_> {
    pub fn setting(self) -> Value {
        match self {
            Self::Endpoint => "endpoint".into(),
            Self::Managed(id) => serde_json::json!({ "managed": id }),
        }
    }
}

/// The key of the separate Improve model that 1.0.0 kept.
/// One model now does everything (owner, 2026-11-27): a leftover key is
/// ignored, never read and never migrated into the translator.
const LEGACY_IMPROVE_MODEL_KEY: &str = "improve_model";

/// What identifies the selected translator in effective settings: a change in
/// any of these is a model switch. Endpoint mode resolves the active
/// connection into the address and model, so both are compared.
pub fn translator_identity(cfg: &Map<String, Value>) -> (Value, String, String, String) {
    (
        translator(cfg)
            .map(Translator::setting)
            .unwrap_or(Value::Null),
        get_str(cfg, ACTIVE_CONNECTION, "").to_owned(),
        crate::provider::normalize_base(get_str(cfg, "api_url", "")),
        get_str(cfg, "model", "").to_owned(),
    )
}

/// The settings that select the translator, copied from `from` into `into`
/// for a run that switches model part way. Everything else in `into` (the
/// language pair the run settled, per-game options) stays as it was.
pub fn apply_translator_selection(into: &mut Map<String, Value>, from: &Map<String, Value>) {
    const KEYS: [&str; 8] = [
        TRANSLATOR_KEY,
        "managed_model",
        ACTIVE_CONNECTION,
        "api_url",
        "api_key",
        "model",
        "api_key_endpoint",
        KEY_WARNING,
    ];
    for key in KEYS {
        match from.get(key) {
            Some(value) => {
                into.insert(key.into(), value.clone());
            }
            None => {
                into.remove(key);
            }
        }
    }
}

/// Where config, cache and telemetry live.
///
/// `RPGMRT_HOME` overrides it, which keeps a run fully isolated from the
/// shared translation cache — used by the end-to-end tests, and handy for
/// trying a second endpoint without touching real work.
pub fn app_dir() -> PathBuf {
    crate::platform::app_dir()
}

pub fn config_path() -> PathBuf {
    app_dir().join("config.json")
}

pub fn cache_dir() -> PathBuf {
    app_dir().join("cache")
}

/// The model this tool asks an endpoint for unless the user names another one.
///
/// A default model is a *speed* decision, and it was measured, not guessed: on
/// one OpenAI-compatible gateway serving five aliases, a 10-string batch cost
/// 42.8 s and 1 333 completion tokens on a reasoning alias (`qwen-quality`), of
/// which 4 334 characters were the model's private reasoning text, against 1.1 s
/// and 91 tokens with zero reasoning on `gemma-4-26b-translate` — the same
/// strings, the same prompt, the same server. Every reasoning token is paid for
/// at ~24 tok/s on the user's clock, so the default is the alias that answers
/// instead of deliberating.
///
/// It is a preference, never an assumption: `provider::profile_for` only asks
/// for it when the endpoint's own model list contains it, and falls back to the
/// probed pick when it does not, so a default name can never be the reason a
/// run cannot start on somebody else's server.
pub const DEFAULT_MODEL: &str = "gemma-4-26b-translate";

/// Strings one API call carries when the config does not say otherwise.
///
/// Measured on the same gateway: 10 strings per call spent 4.3 s per string on
/// a reasoning model where 40 per call spent 2.5 s, because the fixed cost of a
/// call — the ~600-token system prompt, the glossary and the thinking pass's own
/// warm-up — is paid once per call, not once per string. A batch this big still
/// keeps the whole file's adjacency intact (`make_batches` never crosses a file
/// boundary, and `batch_chars` caps a call of long lines well before this).
pub const DEFAULT_BATCH_STRINGS: i64 = 40;

/// Endpoint-only upper bound while discovering what a service can sustain.
/// The dispatcher still starts at one and requires measured improvement.
pub(crate) const DEFAULT_PARALLEL_REQUESTS: i64 = 16;

pub fn state_dir() -> PathBuf {
    app_dir().join("state")
}

pub fn defaults() -> Map<String, Value> {
    serde_json::json!({
        "cpu_only": false,
        "library_paths": crate::library::default_library().into_iter().collect::<Vec<_>>(),
        "measure_coverage": true,
        "auto_fix_default": true,
        "keep_activity_log": true,
        "activity_keep_days": 30,
        "activity_keep_mb": 200,
        "api_url": "",
        "api_key": "",
        "endpoint_translation_only": false,
        "model": DEFAULT_MODEL,
        "source_language": "auto",
        "target_language": "English",
        "batch_strings": DEFAULT_BATCH_STRINGS,
        "batch_chars": 4500,
        "temperature": 0.3,
        "max_tokens": null,
        "timeout": 600,
        // Every request line and every response line, plus the raw body of each
        // call, into the log the window shows and the terminal prints. Off by
        // default because a response body carries the game's own text; switch it
        // on when a run is doing something that needs reading, not guessing.
        "trace_api": false,
        "no_thinking": false,
        // Reasoning is on at the hardest level by default: this tool is meant to
        // be started and left alone, and a better line is worth the extra
        // minutes. `llm.rs` sends the level only through a parameter the
        // provider probe verified, so an endpoint that cannot take one keeps its
        // own default instead of failing every batch.
        "thinking_effort": "xhigh",
        // Launch is one choice for every game, so it has to survive a restart.
        // Before these keys existed the GUI passed 1280x720 at 60 Hz as literals
        // and whatever Proton build had been picked was forgotten at the next
        // start; an empty `proton` means "the newest stable one that was found".
        "proton": "",
        "gamescope": false,
        "gamescope_fullscreen": false,
        "launch_width": 1280,
        "launch_height": 720,
        // An absent launch_refresh uses the display timing at launch.
        "translate_plugin_params": true,
        "translate_plugin_sources": false,
        // Script commands (codes 355/655): off | allowlist | review. The
        // allowlist rewrites only the literals a display sink was proven to
        // take; sinks the stock engine table cannot know go in display_sinks /
        // never_sinks or in <game>/rpgmrt-text-policy.json (sinks.rs).
        "translate_script_literals": "allowlist",
        "display_sinks": [],
        "never_sinks": [],
        // Each game is translated as it loads (the translation file beside
        // its executable, a thin working copy) or written into a full game
        // copy; this is the choice new games start with (game_mode.rs).
        // `translation_mode` ("copy" | "load_time" | "draw_time") and `working_copy`
        // ("full" | "thin") are not defaults: set by hand, they override
        // every game's own choice.
        "copy_mode_default": false,
        "text_fit_enabled": true,
        "text_backstop_enabled": true,
        "text_fit_min_font_size": DEFAULT_TEXT_FIT_MIN_FONT_SIZE,
        "text_fit_messages": false,
        "text_fit_single_line": true,
        "text_fit_multi_line": true,
        // Overrides, not settings: the plugin measures each row's cell from
        // the companion value the game right-aligns in it (textfit.rs),
        // and excludes nothing by name any more. These two
        // keys are absent from the Settings tab on purpose — they exist for
        // hand-editing the one row the learner cannot see, and a class listed
        // here wins outright over what was learned.
        "text_fit_excluded_windows": [],
        "text_fit_cell_widths": []
    })
    .as_object()
    .unwrap()
    .clone()
}

pub fn ensure_dirs() -> Result<()> {
    for d in [app_dir(), cache_dir(), state_dir()] {
        std::fs::create_dir_all(&d)?;
    }
    Ok(())
}

/// Missing stamps are version 1. Invalid stamps fail before the body is interpreted.
pub(crate) fn check_version(stamp: Option<&Value>, name: &str, current: u64) -> Result<u64> {
    let version = match stamp {
        None => 1,
        Some(value) => value
            .as_u64()
            .with_context(|| format!("invalid {name} version (expected a positive integer)"))?,
    };
    anyhow::ensure!(
        (1..=current).contains(&version),
        "unsupported {name} version {version} (supports 1 through {current})",
    );
    Ok(version)
}

pub(crate) fn parse_versioned<T: serde::de::DeserializeOwned>(
    bytes: &[u8],
    name: &str,
    current: u64,
) -> Result<T> {
    let mut object: Map<String, Value> =
        serde_json::from_slice(bytes).with_context(|| format!("could not parse {name}"))?;
    let version = check_version(object.get("version"), name, current)?;
    object.insert("version".into(), version.into());
    serde_json::from_value(Value::Object(object)).with_context(|| format!("invalid {name}"))
}

pub(crate) fn parse_json_record(
    bytes: &[u8],
    name: &str,
    current: u64,
) -> Result<(Map<String, Value>, u64)> {
    let record: Map<String, Value> = serde_json::from_slice(bytes)
        .with_context(|| format!("could not parse {name} JSON record"))?;
    let version = check_version(record.get("v"), name, current)?;
    Ok((record, version))
}

pub(crate) fn read_object(path: &Path) -> Result<Option<Map<String, Value>>> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e).with_context(|| format!("could not read {}", path.display())),
    };
    // Windows PowerShell 5 (`-Encoding utf8`) and older Notepad start the
    // file with a byte order mark, which JSON doesn't allow.
    let text = text.strip_prefix('\u{FEFF}').unwrap_or(&text);
    serde_json::from_str(text)
        .with_context(|| format!("could not parse {}", path.display()))
        .map(Some)
}

fn read_config(path: &Path) -> Result<Map<String, Value>> {
    let mut saved = read_object(path)?.unwrap_or_default();
    let version = check_version(
        saved.get("config_version"),
        &path.display().to_string(),
        CONFIG_VERSION,
    )?;
    migrate_settings(&mut saved, version);
    // Callers only receive settings, so the stamp cannot become a GUI setting.
    saved.remove("config_version");
    Ok(saved)
}

/// Upgrade settings written by an older version. The next save stamps the
/// current version.
///
/// - 3 → 4: Improve chose its judge automatically (Gemma 4 12B on Self Host).
///   Version 4 added `improve_model`; no version before 4 wrote the key, so one
///   found there is dropped. After 1.0.0 the key is ignored at every version
///   (one model does everything); a version 4 file keeps it untouched on disk.
fn migrate_settings(saved: &mut Map<String, Value>, version: u64) {
    if version < 4 {
        saved.remove(LEGACY_IMPROVE_MODEL_KEY);
    }
}

/// Defaults merged with the saved settings, with an error for unreadable files.
pub fn try_load_config() -> Result<Map<String, Value>> {
    load_config_at(&config_path())
}

/// Compatibility helper for callers that can run with default settings.
pub fn load_config() -> Map<String, Value> {
    match try_load_config() {
        Ok(cfg) => cfg,
        Err(e) => {
            eprintln!("{e:#}");
            defaults()
        }
    }
}

fn load_config_at(path: &Path) -> Result<Map<String, Value>> {
    load_config_with(path, keychain::set, keychain::get, keychain::session_only)
}

fn load_config_with(
    path: &Path,
    store: impl Fn(&Path, &str, &str) -> bool,
    get: impl Fn(&Path, &str) -> Result<Option<String>>,
    session_only: impl Fn(&Path, &str) -> bool,
) -> Result<Map<String, Value>> {
    let mut saved = read_config(path)?;
    if has_legacy_connection(&saved) {
        let _lock = lock_file(&path.with_extension("json.lock"))?;
        saved = read_config(path)?;
        migrate_connection(path, &mut saved, store)?;
    }
    effective_config(path, saved, get, session_only)
}

fn effective_config(
    path: &Path,
    mut saved: Map<String, Value>,
    get: impl Fn(&Path, &str) -> Result<Option<String>>,
    session_only: impl Fn(&Path, &str) -> bool,
) -> Result<Map<String, Value>> {
    // A stale True must not resurrect translating editor-only echoes.
    saved.remove("translate_editor_meta");
    let mut cfg = defaults();
    // Project the legacy key in memory. Other settings saves leave it alone.
    if !saved.contains_key("library_paths") {
        if let Some(path) = saved.get("library_path").and_then(Value::as_str) {
            cfg.insert("library_paths".into(), serde_json::json!([path]));
        }
    }
    let deferred = has_legacy_connection(&saved);
    let selection = translator(&saved)?.setting();
    if deferred {
        let address = crate::provider::normalize_base(get_str(&saved, "api_url", ""));
        let key_address =
            crate::provider::normalize_base(get_str(&saved, "api_key_endpoint", &address));
        if selection.as_str() != Some("endpoint") || address.is_empty() || key_address != address {
            saved.remove("api_key");
        }
    }
    cfg.extend(saved);
    cfg.insert(TRANSLATOR_KEY.into(), selection);
    apply_connection(path, &mut cfg, get, session_only)?;
    if deferred {
        eprintln!("{DEFERRED_KEY_WARNING}");
        let warning = connection_key_warning(&cfg).map_or_else(
            || DEFERRED_KEY_WARNING.to_owned(),
            |other| format!("{DEFERRED_KEY_WARNING}. {other}"),
        );
        cfg.insert(KEY_WARNING.into(), warning.into());
    }
    Ok(cfg)
}

fn has_legacy_connection(disk: &Map<String, Value>) -> bool {
    LEGACY_CONNECTION.iter().any(|key| disk.contains_key(*key))
}

fn write_config(path: &Path, disk: &Map<String, Value>) -> Result<()> {
    let mut stamped = disk.clone();
    stamped.insert("config_version".into(), CONFIG_VERSION.into());
    atomic_write(path, &serde_json::to_vec_pretty(&stamped)?)
}

fn migrate_connection(
    path: &Path,
    disk: &mut Map<String, Value>,
    store: impl Fn(&Path, &str, &str) -> bool,
) -> Result<()> {
    if !has_legacy_connection(disk) {
        return Ok(());
    }
    let address = crate::provider::normalize_base(get_str(disk, "api_url", ""));
    let model = get_str(disk, "model", "").trim().to_owned();
    let key = get_str(disk, "api_key", "").to_owned();
    let key_address = crate::provider::normalize_base(get_str(disk, "api_key_endpoint", &address));
    let mut profiles = connections(disk)?;
    let mut current = None;
    let mut credential = None;
    if !address.is_empty() {
        let id = connection_id("Imported connection", &address, &model);
        current = Some(id.clone());
        let has_key = key_address == address && !key.is_empty();
        if has_key {
            credential = Some(id.clone());
        }
        profiles.retain(|profile| profile.id != id);
        profiles.insert(
            0,
            Connection {
                id,
                name: "Imported connection".into(),
                address: address.clone(),
                model,
                price_per_million: None,
                has_key,
            },
        );
    }
    // Older URL edits could leave a key belonging to the former endpoint.
    // Preserve that credential without ever sending it to the current address.
    if !key.is_empty() && (key_address != address || current.is_none()) {
        let name = "Imported credential";
        let id = connection_id(name, &key_address, "");
        credential = Some(id.clone());
        profiles.retain(|profile| profile.id != id);
        profiles.push(Connection {
            id,
            name: name.into(),
            address: key_address.clone(),
            model: String::new(),
            price_per_million: None,
            has_key: true,
        });
    }
    // Keep the only durable copy of the key in place until the keychain accepts
    // it. A later load can retry without having to recover from a backup.
    if let Some(account) = credential {
        if !store(path, &account, &key) {
            return Ok(());
        }
    }
    let backup = path.with_extension("json.v1.bak");
    let mut previous =
        read_object(path)?.context("legacy settings disappeared during migration")?;
    // The keychain already holds the credential, so the backup only needs
    // the other legacy settings.
    previous.remove("api_key");
    if !backup.try_exists()? {
        atomic_write(&backup, &serde_json::to_vec_pretty(&previous)?)?;
    }
    anyhow::ensure!(
        read_object(&backup)?.as_ref() == Some(&previous),
        "could not verify the config backup at {}",
        backup.display(),
    );
    for key in LEGACY_CONNECTION {
        disk.remove(key);
    }
    disk.insert(CONNECTIONS.into(), serde_json::to_value(profiles)?);
    if let Some(id) = current {
        // A new connection may have been selected while migration was deferred.
        disk.entry(ACTIVE_CONNECTION).or_insert_with(|| id.into());
    }
    write_config(path, disk)
}

pub fn connections(cfg: &Map<String, Value>) -> Result<Vec<Connection>> {
    cfg.get(CONNECTIONS).map_or_else(
        || Ok(Vec::new()),
        |value| serde_json::from_value(value.clone()).context("invalid saved connections"),
    )
}

pub fn active_connection(cfg: &Map<String, Value>) -> Result<Option<Connection>> {
    let Some(id) = cfg.get(ACTIVE_CONNECTION) else {
        return Ok(None);
    };
    let id = id.as_str().context("invalid active connection")?;
    connections(cfg)?
        .into_iter()
        .find(|profile| profile.id == id)
        .context("active connection is missing")
        .map(Some)
}

pub fn connection_id(name: &str, address: &str, model: &str) -> String {
    let mut digest = Sha256::new();
    for field in [name, address, model] {
        digest.update((field.len() as u64).to_le_bytes());
        digest.update(field.as_bytes());
    }
    format!("{:x}", digest.finalize())
}

pub fn connection_key_warning(cfg: &Map<String, Value>) -> Option<&str> {
    cfg.get(KEY_WARNING).and_then(Value::as_str)
}

fn apply_connection(
    path: &Path,
    cfg: &mut Map<String, Value>,
    get: impl Fn(&Path, &str) -> Result<Option<String>>,
    session_only: impl Fn(&Path, &str) -> bool,
) -> Result<()> {
    let Some(profile) = active_connection(cfg)? else {
        return Ok(());
    };
    cfg.insert("api_url".into(), profile.address.into());
    cfg.insert("model".into(), profile.model.into());
    cfg.remove("api_key");
    cfg.remove(KEY_WARNING);
    if profile.has_key && translator(cfg)? == Translator::Endpoint {
        match get(path, &profile.id) {
            Ok(Some(key)) => {
                cfg.insert("api_key".into(), key.into());
                if session_only(path, &profile.id) {
                    cfg.insert(KEY_WARNING.into(), keychain::SESSION_ONLY.into());
                }
            }
            Ok(None) | Err(_) => {
                let warning = "The API key could not be read from the OS keychain. Re-enter it in Translator.";
                eprintln!("{warning}");
                cfg.insert(KEY_WARNING.into(), warning.into());
            }
        }
    }
    Ok(())
}

pub(crate) fn save_connection(profile: Connection, key: &str) -> Result<Map<String, Value>> {
    ensure_dirs()?;
    let path = config_path();
    update_connections_at(
        &path,
        keychain::set,
        keychain::get,
        keychain::session_only,
        |disk| save_connection_on_disk(disk, profile, key, |id, key| keychain::set(&path, id, key)),
    )
}

fn save_connection_on_disk(
    disk: &mut Map<String, Value>,
    profile: Connection,
    key: &str,
    store: impl FnOnce(&str, &str) -> bool,
) -> Result<()> {
    let mut profiles = connections(disk)?;
    let id = profile.id.clone();
    if let Some(index) = profiles.iter().position(|saved| saved.id == id) {
        // An empty field keeps an existing key on a retest of this profile.
        let mut profile = profile;
        profile.has_key |= profiles[index].has_key;
        profiles[index] = profile;
    } else {
        profiles.push(profile);
    }
    if !key.is_empty() && !store(&id, key) {
        eprintln!("{}", keychain::SESSION_ONLY);
    }
    disk.insert(CONNECTIONS.into(), serde_json::to_value(profiles)?);
    select_connection_on_disk(disk, &id)
}

pub(crate) fn select_connection(id: &str) -> Result<Map<String, Value>> {
    ensure_dirs()?;
    update_connections_at(
        &config_path(),
        keychain::set,
        keychain::get,
        keychain::session_only,
        |disk| select_connection_on_disk(disk, id),
    )
}

pub(crate) fn saved_connection_key(id: &str) -> Result<Option<String>> {
    keychain::get(&config_path(), id)
}

fn select_connection_on_disk(disk: &mut Map<String, Value>, id: &str) -> Result<()> {
    disk.insert(ACTIVE_CONNECTION.into(), id.into());
    active_connection(disk)?;
    disk.insert(TRANSLATOR_KEY.into(), Translator::Endpoint.setting());
    Ok(())
}

fn update_connections_at(
    path: &Path,
    store: impl Fn(&Path, &str, &str) -> bool,
    get: impl Fn(&Path, &str) -> Result<Option<String>>,
    session_only: impl Fn(&Path, &str) -> bool,
    update: impl FnOnce(&mut Map<String, Value>) -> Result<()>,
) -> Result<Map<String, Value>> {
    let disk = {
        let _lock = lock_file(&path.with_extension("json.lock"))?;
        let mut disk = read_config(path)?;
        migrate_connection(path, &mut disk, store)?;
        update(&mut disk)?;
        write_config(path, &disk)?;
        disk
    };
    let mut cfg = effective_config(path, disk, get, session_only)?;
    cfg.retain(|key, _| {
        [
            CONNECTIONS,
            ACTIVE_CONNECTION,
            TRANSLATOR_KEY,
            KEY_WARNING,
            "api_url",
            "model",
            "api_key",
        ]
        .contains(&key.as_str())
    });
    Ok(cfg)
}

/// Save the caller's explicit settings, preserving every other key on disk.
pub fn save_config(changes: &Map<String, Value>) -> Result<()> {
    ensure_dirs()?;
    save_config_at(&config_path(), changes)
}

fn save_config_at(path: &Path, changes: &Map<String, Value>) -> Result<()> {
    if changes.is_empty() {
        return Ok(());
    }
    anyhow::ensure!(
        !has_legacy_connection(changes),
        "save endpoint settings as a connection"
    );
    let _lock = lock_file(&path.with_extension("json.lock"))?;
    let mut disk = read_config(path)?;
    migrate_connection(path, &mut disk, keychain::set)?;
    if changes.contains_key("library_paths") {
        disk.remove("library_path");
    }
    disk.extend(changes.clone());
    write_config(path, &disk)
}

pub(crate) fn lock_file(path: &Path) -> Result<fs::File> {
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
        .with_context(|| format!("could not open {}", path.display()))?;
    lock.lock()
        .with_context(|| format!("could not lock {}", path.display()))?;
    Ok(lock)
}

/// Read a regular file, or `None` when it is absent. Links and other
/// non-regular files are refused.
pub(crate) fn read_regular(path: &Path) -> Result<Option<Vec<u8>>> {
    match fs::symlink_metadata(path) {
        Ok(meta) => anyhow::ensure!(
            meta.is_file() && !crate::platform::is_link(&meta),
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

pub(crate) fn atomic_write(path: &Path, bytes: &[u8]) -> Result<()> {
    static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);
    let (tmp, mut file) = loop {
        let id = NEXT_TEMP.fetch_add(1, Ordering::Relaxed);
        let tmp = path.with_extension(format!("json.tmp-{}-{id}", std::process::id()));
        match OpenOptions::new().write(true).create_new(true).open(&tmp) {
            Ok(file) => break (tmp, file),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e).with_context(|| format!("could not create {}", tmp.display())),
        }
    };
    file.write_all(bytes)
        .with_context(|| format!("could not write {}", tmp.display()))?;
    file.sync_all()
        .with_context(|| format!("could not sync {}", tmp.display()))?;
    drop(file);
    fs::rename(&tmp, path).with_context(|| {
        format!(
            "could not replace {} with {}",
            path.display(),
            tmp.display()
        )
    })
}

pub fn get_str<'a>(cfg: &'a Map<String, Value>, key: &str, def: &'a str) -> &'a str {
    cfg.get(key).and_then(|v| v.as_str()).unwrap_or(def)
}

pub fn get_i64(cfg: &Map<String, Value>, key: &str, def: i64) -> i64 {
    cfg.get(key).and_then(|v| v.as_i64()).unwrap_or(def)
}

pub fn get_f64(cfg: &Map<String, Value>, key: &str, def: f64) -> f64 {
    cfg.get(key).and_then(|v| v.as_f64()).unwrap_or(def)
}

pub fn get_bool(cfg: &Map<String, Value>, key: &str, def: bool) -> bool {
    cfg.get(key).and_then(|v| v.as_bool()).unwrap_or(def)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_settings_file_with_a_byte_order_mark_is_read() {
        let dir = std::env::temp_dir().join(format!("rpgmrt-config-bom-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        fs::write(&path, "\u{FEFF}{\"target_language\": \"English\"}").unwrap();
        let read = read_object(&path).unwrap().unwrap();
        assert_eq!(read["target_language"], "English");
        // A mark inside the text is still an error, not silently dropped.
        fs::write(&path, "{\"a\": 1}\u{FEFF}").unwrap();
        assert!(read_object(&path).is_err());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn migration_backs_up_settings_and_moves_the_key_to_the_mock_keychain() {
        let dir =
            std::env::temp_dir().join(format!("rpgmrt-config-translator-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("config.json");
        let legacy = serde_json::json!({
            "api_url": "http://127.0.0.1:11434/v1",
            "api_key": "synthetic-key",
            "model": "synthetic-model",
            "future_key": true,
        });
        fs::write(&path, legacy.to_string()).unwrap();
        let mock = std::cell::RefCell::new(std::collections::HashMap::new());
        let load = || {
            load_config_with(
                &path,
                |path, id, key| {
                    assert!(!path.with_extension("json.v1.bak").exists());
                    assert_eq!(
                        read_object(path).unwrap().unwrap()["api_key"],
                        "synthetic-key"
                    );
                    mock.borrow_mut().insert(id.to_owned(), key.to_owned());
                    true
                },
                |_, id| Ok(mock.borrow().get(id).cloned()),
                |_, _| false,
            )
            .unwrap()
        };
        let effective = load();
        assert_eq!(translator(&effective).unwrap(), Translator::Endpoint);
        assert_eq!(effective["api_url"], "http://127.0.0.1:11434");
        assert_eq!(effective["api_key"], "synthetic-key");
        assert_eq!(effective["model"], "synthetic-model");
        assert_eq!(effective["future_key"], true);
        let disk = read_object(&path).unwrap().unwrap();
        assert_eq!(disk["config_version"], CONFIG_VERSION);
        for key in LEGACY_CONNECTION {
            assert!(!disk.contains_key(key));
        }
        let mut expected_backup = legacy.as_object().unwrap().clone();
        expected_backup.remove("api_key");
        assert_eq!(
            read_object(&path.with_extension("json.v1.bak"))
                .unwrap()
                .unwrap(),
            expected_backup
        );

        let patch = |selection: Translator<'_>| {
            Map::from_iter([(TRANSLATOR_KEY.into(), selection.setting())])
        };
        let managed = Translator::Managed("catalogue-model");
        save_config_at(&path, &patch(managed)).unwrap();
        let effective = load();
        assert_eq!(translator(&effective).unwrap(), managed);
        assert!(!effective.contains_key("api_key"));
        save_config_at(&path, &patch(Translator::Endpoint)).unwrap();
        assert_eq!(load()["api_key"], "synthetic-key");

        fs::write(&path, r#"{"managed_model":"old-model"}"#).unwrap();
        assert_eq!(
            translator(&load()).unwrap(),
            Translator::Managed("old-model")
        );
        save_config_at(&path, &patch(Translator::Endpoint)).unwrap();
        assert_eq!(translator(&load()).unwrap(), Translator::Endpoint);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn unavailable_keychain_defers_legacy_migration_until_a_later_load() {
        let dir =
            std::env::temp_dir().join(format!("rpgmrt-config-deferred-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        let legacy = br#"{
  "api_url": "http://127.0.0.1:1234/v1",
  "api_key": "legacy-fixture-key",
  "model": "fixture-model"
}
"#;
        fs::write(&path, legacy).unwrap();
        let backup = path.with_extension("json.v1.bak");
        let cfg = load_config_with(
            &path,
            |_, _, key| {
                assert_eq!(key, "legacy-fixture-key");
                false
            },
            |_, _| Ok(Some("legacy-fixture-key".into())),
            |_, _| true,
        )
        .unwrap();
        assert_eq!(fs::read(&path).unwrap(), legacy);
        assert!(!backup.exists());
        assert_eq!(cfg["api_key"], "legacy-fixture-key");
        assert_eq!(cfg["model"], "fixture-model");
        assert_eq!(connection_key_warning(&cfg), Some("No system keychain is available, so the API key stays in config.json as before. It moves to the keychain once one is available"));

        let stored = std::cell::RefCell::new(None);
        let cfg = load_config_with(
            &path,
            |_, id, key| {
                *stored.borrow_mut() = Some((id.to_owned(), key.to_owned()));
                true
            },
            |_, id| {
                Ok(stored
                    .borrow()
                    .as_ref()
                    .filter(|(account, _)| account == id)
                    .map(|(_, key)| key.clone()))
            },
            |_, _| false,
        )
        .unwrap();
        assert_eq!(cfg["api_key"], "legacy-fixture-key");
        assert!(connection_key_warning(&cfg).is_none());
        assert_eq!(
            read_object(&path).unwrap().unwrap()["config_version"],
            CONFIG_VERSION
        );
        for file in [&path, &backup] {
            assert!(!fs::read_to_string(file)
                .unwrap()
                .contains("legacy-fixture-key"));
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn new_connection_without_a_keychain_warns_that_its_key_is_session_only() {
        let dir =
            std::env::temp_dir().join(format!("rpgmrt-config-new-key-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        let profile = Connection {
            id: "fixture-profile".into(),
            name: "Fixture connection".into(),
            address: "https://fixture.example".into(),
            model: "fixture-model".into(),
            price_per_million: None,
            has_key: true,
        };
        let session = std::cell::RefCell::new(None);
        let cfg = update_connections_at(
            &path,
            |_, _, _| panic!("no legacy key to migrate"),
            |_, id| {
                assert_eq!(id, "fixture-profile");
                Ok(session.borrow().clone())
            },
            |_, id| id == "fixture-profile",
            |disk| {
                save_connection_on_disk(disk, profile, "new-fixture-key", |id, key| {
                    assert_eq!(id, "fixture-profile");
                    *session.borrow_mut() = Some(key.to_owned());
                    false
                })
            },
        )
        .unwrap();
        assert_eq!(cfg["api_key"], "new-fixture-key");
        assert_eq!(connection_key_warning(&cfg), Some(keychain::SESSION_ONLY));
        assert!(!fs::read_to_string(&path)
            .unwrap()
            .contains("new-fixture-key"));
        assert!(!path.with_extension("json.v1.bak").exists());

        let restarted =
            load_config_with(&path, |_, _, _| false, |_, _| Ok(None), |_, _| false).unwrap();
        assert!(!restarted.contains_key("api_key"));
        assert!(active_connection(&restarted).unwrap().unwrap().has_key);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn defaults_have_the_shared_keys() {
        let d = defaults();
        assert_eq!(d["batch_strings"], DEFAULT_BATCH_STRINGS);
        assert_eq!(d["source_language"], "auto");
        assert!(d["max_tokens"].is_null());
        // The shipped model default is the measured fast alias, and it is only a
        // preference: an endpoint that does not serve it is fallen back from.
        assert_eq!(d["model"], Value::String(DEFAULT_MODEL.into()));
        // The GUI exposes no thinking control, so the default *is* the setting.
        assert_eq!(d["thinking_effort"], "xhigh");
        assert!(d.contains_key("text_fit_excluded_windows"));
        assert_eq!(d["api_url"], "");
    }

    #[test]
    fn load_returns_all_default_keys() {
        let path =
            std::env::temp_dir().join(format!("rpgmrt-no-config-{}.json", std::process::id()));
        let cfg = load_config_at(&path).unwrap();
        for k in defaults().keys() {
            assert!(cfg.contains_key(k), "missing key after load: {k}");
        }
    }
    #[test]
    fn saving_a_patch_keeps_unknown_and_explicit_keys_without_freezing_defaults() {
        let dir = std::env::temp_dir().join(format!("rpgmrt-config-patch-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        fs::write(&path, r#"{"future_key":{"keep":true},"launch_width":1280}"#).unwrap();
        let changes = serde_json::json!({"proton": "Test build", "gamescope": false});
        save_config_at(&path, changes.as_object().unwrap()).unwrap();
        let disk = read_object(&path).unwrap().unwrap();
        assert_eq!(
            Value::Object(disk),
            serde_json::json!({"future_key":{"keep":true},"launch_width":1280,
                               "proton":"Test build","gamescope":false,"config_version":CONFIG_VERSION}),
        );
        let current = load_config_at(&path).unwrap();
        assert_eq!(current["source_language"], "auto");
        assert_eq!(current["launch_width"], 1280);
        assert_eq!(current["proton"], "Test build");
        assert!(!current.contains_key("config_version"));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_leftover_improve_model_is_ignored_and_never_becomes_the_translator() {
        let dir =
            std::env::temp_dir().join(format!("rpgmrt-config-improve-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        // A version 4 file from 1.0.0 with both models set.
        let old = serde_json::json!({"config_version": 4,
            "translator": {"managed": "index-translate-2b"},
            "improve_model": {"managed": "index-translate-9b"}, "launch_width": 1280});
        fs::write(&path, old.to_string()).unwrap();
        let loaded = load_config_at(&path).unwrap();
        assert_eq!(
            translator(&loaded).unwrap(),
            Translator::Managed("index-translate-2b")
        );
        assert_eq!(loaded["launch_width"], 1280);
        // Saving other settings neither migrates the key nor fails on it.
        let changes = serde_json::json!({"gamescope": false});
        save_config_at(&path, changes.as_object().unwrap()).unwrap();
        let loaded = load_config_at(&path).unwrap();
        assert_eq!(
            translator(&loaded).unwrap(),
            Translator::Managed("index-translate-2b")
        );
        // A malformed leftover is ignored too.
        let odd = serde_json::json!({"config_version": 4, "improve_model": {"managed": ""}});
        fs::write(&path, odd.to_string()).unwrap();
        assert_eq!(
            translator(&load_config_at(&path).unwrap()).unwrap(),
            Translator::Endpoint
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_switch_copies_only_the_translator_selection() {
        let mut running = Map::from_iter([
            (TRANSLATOR_KEY.into(), Translator::Managed("a").setting()),
            ("source_language".into(), "Japanese".into()),
            ("api_url".into(), "http://old/v1".into()),
        ]);
        let chosen = Map::from_iter([
            (TRANSLATOR_KEY.into(), Translator::Endpoint.setting()),
            (ACTIVE_CONNECTION.into(), "b".into()),
            ("model".into(), "large".into()),
            ("source_language".into(), "auto".into()),
        ]);
        assert_ne!(translator_identity(&running), translator_identity(&chosen));
        apply_translator_selection(&mut running, &chosen);
        assert_eq!(translator(&running).unwrap(), Translator::Endpoint);
        assert_eq!(running["model"], "large");
        assert!(!running.contains_key("api_url"));
        assert_eq!(running["source_language"], "Japanese");
        assert_eq!(translator_identity(&running), translator_identity(&chosen));
    }

    #[test]
    fn previous_config_uses_the_new_font_default_and_keeps_explicit_sizes() {
        let dir = std::env::temp_dir().join(format!("rpgmrt-config-fit-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        for version in [1, 2] {
            fs::write(&path, format!(r#"{{"config_version":{version}}}"#)).unwrap();
            assert_eq!(load_config_at(&path).unwrap()["text_fit_min_font_size"], 8);
            let selected =
                serde_json::json!({"text_fit_min_font_size": 12, "config_version": version});
            fs::write(&path, selected.to_string()).unwrap();
            assert_eq!(load_config_at(&path).unwrap()["text_fit_min_font_size"], 12);
            let changes = serde_json::json!({"gamescope": false});
            save_config_at(&path, changes.as_object().unwrap()).unwrap();
            let saved = read_object(&path).unwrap().unwrap();
            assert_eq!(saved["text_fit_min_font_size"], 12);
            assert_eq!(saved["config_version"], CONFIG_VERSION);
        }
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn saving_cannot_overwrite_a_broken_config() {
        let dir = std::env::temp_dir().join(format!("rpgmrt-config-broken-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        fs::write(&path, "{invalid").unwrap();
        let changes = serde_json::json!({"proton": "Test build"});
        assert!(save_config_at(&path, changes.as_object().unwrap()).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "{invalid");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_future_config_is_refused_and_preserved() {
        let dir = std::env::temp_dir().join(format!("rpgmrt-config-future-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        let body = r#"{"config_version":25,"launch_width":1280}"#;
        fs::write(&path, body).unwrap();
        let expected = "version 25 (supports 1 through 4)";
        assert!(load_config_at(&path)
            .unwrap_err()
            .to_string()
            .contains(expected));
        let changes = serde_json::json!({"launch_width": 1920});
        assert!(save_config_at(&path, changes.as_object().unwrap())
            .unwrap_err()
            .to_string()
            .contains(expected));
        assert_eq!(fs::read_to_string(&path).unwrap(), body);
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn migration_never_sends_a_detached_legacy_key_to_the_new_service() {
        let dir =
            std::env::temp_dir().join(format!("rpgmrt-config-credential-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("config.json");
        let old = "http://127.0.0.1:8001";
        let new = "http://127.0.0.1:8002";
        fs::write(
            &path,
            serde_json::json!({
                "api_url": new, "api_key_endpoint": old, "api_key": "fixture-key"
            })
            .to_string(),
        )
        .unwrap();
        let deferred = load_config_with(
            &path,
            |_, _, _| false,
            |_, _| panic!("the active, different address must never read the old key"),
            |_, _| true,
        )
        .unwrap();
        assert_eq!(deferred["api_url"], new);
        assert_ne!(get_str(&deferred, "api_key", ""), "fixture-key");
        assert_eq!(
            read_object(&path).unwrap().unwrap()["api_key"],
            "fixture-key"
        );
        assert!(!path.with_extension("json.v1.bak").exists());

        let account = std::cell::RefCell::new(String::new());
        let effective = load_config_with(
            &path,
            |_, id, key| {
                assert_eq!(key, "fixture-key");
                *account.borrow_mut() = id.to_owned();
                true
            },
            |_, _| panic!("the active, different address must never read the old key"),
            |_, _| true,
        )
        .unwrap();
        assert_eq!(effective["api_url"], new);
        assert!(!effective.contains_key("api_key"));
        let profiles = connections(&effective).unwrap();
        assert_eq!(profiles.len(), 2);
        assert!(profiles
            .iter()
            .any(|p| p.id == *account.borrow() && p.address == old && p.has_key));
        for data in [path.clone(), path.with_extension("json.v1.bak")] {
            assert!(!fs::read_to_string(data).unwrap().contains("fixture-key"));
        }
        fs::remove_dir_all(dir).unwrap();
    }
}
