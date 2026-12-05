//! Portable translations. The wire format contains hashes instead of source fields.
use crate::cache::{self, Entry, Override, Provenance, TranslationCache};
use crate::config::Settings;
use crate::{config, detect::Game, extract, flow, pipeline};
use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::Path;

/// Pack format 2 adds display answers: lines that have no data
/// location (lookahead candidates, engine error-page text, other scan-only
/// lines) travel in `translations`, and answers for text the monitor saw on
/// screen travel in `runtime`. Version 1 packs still import.
const PACK_VERSION: u64 = 2;
/// The pack resource file and its policy keep their own version.
const VERSION: u64 = 1;

#[derive(Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Fingerprint {
    engine: crate::engine::EngineKind,
    title_hash: String,
    data_files: BTreeMap<String, String>,
}

fn fingerprint(game: &Game) -> Result<Fingerprint> {
    ensure!(
        crate::engine::data_for(game).can_scan(game),
        "unsupported game engine"
    );
    let mut data_files = BTreeMap::new();
    for name in game.data_files() {
        let path = game.path.join(&game.data_base).join(&name);
        let mut digest = Sha256::new();
        let mut file = File::open(&path)
            .with_context(|| format!("could not open {} for fingerprinting", path.display()))?;
        io::copy(&mut file, &mut digest)
            .with_context(|| format!("could not fingerprint {}", path.display()))?;
        data_files.insert(
            crate::rpgmaker::text_key(&name),
            format!("{:x}", digest.finalize()),
        );
    }
    ensure!(
        !data_files.is_empty(),
        "there are no game data files to fingerprint"
    );
    Ok(Fingerprint {
        engine: game.engine,
        title_hash: crate::rpgmaker::text_key(&game.title),
        data_files,
    })
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    version: u64,
    tool_version: String,
    source: String,
    target: String,
    fingerprint: Fingerprint,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct PortableEntry {
    // A null translation means "keep the original". This also represents a
    // reviewed override that intentionally suppresses a shared translation.
    t: Option<String>,
    meta: Provenance,
}

impl PortableEntry {
    fn from_entry(entry: Entry, source: &str) -> Self {
        Self {
            t: (entry.t != source).then_some(entry.t),
            meta: entry.meta,
        }
    }

    fn resolve(self, source: &str) -> Entry {
        Entry {
            t: self.t.unwrap_or_else(|| source.to_owned()),
            meta: self.meta,
        }
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct PortableOverride {
    source: String,
    entry: PortableEntry,
}

// The policy's machine-readable rules travel with the pack. Free-form notes
// and evidence may quote game text, so they cannot travel with it.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
struct Policy {
    #[serde(default = "one")]
    policy_version: u64,
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        alias = "display_sinks"
    )]
    translate: Vec<SinkName>,
    #[serde(default, skip_serializing_if = "Vec::is_empty", alias = "never_sinks")]
    never: Vec<SinkName>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    sinks: Vec<SinkRule>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    plugin_commands: Vec<CommandRule>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    display_variables: Vec<i64>,
}

fn one() -> u64 {
    1
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(untagged)]
enum SinkName {
    Plain(String),
    Named { sink: String },
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
struct SinkRule {
    sink: String,
    decision: Decision,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
enum Decision {
    Translate,
    Never,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
struct CommandRule {
    command: String,
    display_args: Vec<usize>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Character {
    pub target_name: String,
    #[serde(default)]
    pub gender: String,
    #[serde(default)]
    pub speech_style: String,
    #[serde(default)]
    pub honorifics_policy: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub addresses_others: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pronouns: Option<crate::characters::Pronouns>,
}

#[derive(Default, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Resources {
    pub glossary: BTreeMap<String, String>,
    pub character_sheet: BTreeMap<String, Character>,
    policy: Option<Policy>,
}

// Keep old scene-guide anchors when reading and merging an existing resource file.
#[derive(Clone, PartialEq, Deserialize, Serialize)]
struct LegacyPreparation {
    terms: BTreeMap<String, LegacyAnchor>,
}

#[derive(Clone, PartialEq, Deserialize, Serialize)]
struct LegacyAnchor {
    location: String,
    start: usize,
    end: usize,
}

#[derive(Clone, PartialEq, Deserialize, Serialize)]
pub struct ResourceFile {
    version: u64,
    pub(crate) resources: Resources,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    quality: Option<LegacyPreparation>,
}

pub(crate) use crate::game_store::resource_path;

pub(crate) fn read_resource_file(path: &Path) -> Result<ResourceFile> {
    let Some(object) = config::read_object(path)? else {
        return Ok(ResourceFile {
            version: VERSION,
            resources: Resources::default(),
            quality: None,
        });
    };
    config::check_version(object.get("version"), &path.display().to_string(), VERSION)?;
    let file: ResourceFile = serde_json::from_value(Value::Object(object))
        .with_context(|| format!("could not parse pack resources {}", path.display()))?;
    file.resources.validate()?;
    Ok(file)
}

pub(crate) fn save_character_resources(
    path: &Path,
    previous: &ResourceFile,
    edited: &ResourceFile,
) -> Result<()> {
    if previous == edited {
        return Ok(());
    }
    fs::create_dir_all(config::state_dir())?;
    let _lock = config::lock_file(&path.with_added_extension("lock"))?;
    ensure!(
        &read_resource_file(path)? == previous,
        "Character resources changed during editing; reload Characters and try again"
    );
    edited.resources.validate()?;
    match fs::read(path) {
        Ok(bytes) => cache::backup_bytes(path, "before-character-edit", &bytes)?,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => {
            return Err(error).with_context(|| format!("could not read {}", path.display()))
        }
    }
    config::atomic_write(path, &serde_json::to_vec_pretty(edited)?)
}

impl Resources {
    fn validate(&self) -> Result<()> {
        ensure!(
            self.glossary
                .keys()
                .chain(self.character_sheet.keys())
                .all(|key| is_hash(key)),
            "invalid source hash in the pack glossary or character sheet"
        );
        if let Some(policy) = &self.policy {
            config::check_version(Some(&policy.policy_version.into()), "pack policy", VERSION)?;
        }
        Ok(())
    }

    fn merge(&mut self, incoming: Self) -> bool {
        let before = (
            self.glossary.len(),
            self.character_sheet.len(),
            self.policy.is_some(),
        );
        for (key, value) in incoming.glossary {
            self.glossary.entry(key).or_insert(value);
        }
        let mut updated_pronouns = false;
        for (key, value) in incoming.character_sheet {
            let existing = self
                .character_sheet
                .entry(key)
                .or_insert_with(|| value.clone());
            if let Some(incoming) = value.pronouns {
                if existing
                    .pronouns
                    .as_ref()
                    .is_none_or(|old| incoming.authority > old.authority)
                {
                    existing.pronouns = Some(incoming);
                    updated_pronouns = true;
                }
            }
        }
        self.policy = self.policy.take().or(incoming.policy);
        updated_pronouns
            || before
                != (
                    self.glossary.len(),
                    self.character_sheet.len(),
                    self.policy.is_some(),
                )
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Pack {
    manifest: Manifest,
    translations: BTreeMap<String, PortableEntry>,
    overrides: BTreeMap<String, PortableOverride>,
    resources: Resources,
    /// Answers for on-screen text with no source in the game files (format
    /// 2). Only hashes travel, so they cannot be checked against their
    /// source on import; the backstop checks each one when a drawn line
    /// matches it.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    runtime: BTreeMap<String, PortableEntry>,
}

fn is_hash(key: &str) -> bool {
    key.len() == 64
        && key
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn validate_pair(source: &str, target: &str) -> Result<()> {
    for lang in [source, target] {
        ensure!(
            !flow::source_language(&Settings::default(), Some(lang)).is_empty()
                && lang.len() <= 128
                && !lang.chars().any(char::is_control),
            "invalid language in translation pack"
        );
    }
    ensure!(
        !flow::same_language(source, target),
        "the pack source and target languages are the same"
    );
    Ok(())
}

fn validate_pack_path(path: &Path) -> Result<()> {
    ensure!(
        path.extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("rpgmrt")),
        "choose a file ending in .rpgmrt"
    );
    Ok(())
}

impl Pack {
    fn read(path: &Path) -> Result<Self> {
        validate_pack_path(path)?;
        let bytes = crate::game_store::read_portable(path, "translation pack")?
            .with_context(|| format!("translation pack {} does not exist", path.display()))?;
        let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes);
        let root: serde_json::Map<String, Value> = serde_json::from_slice(bytes)
            .with_context(|| format!("could not parse {}", path.display()))?;
        let version = root
            .get("manifest")
            .and_then(|manifest| manifest.get("version"))
            .context("translation pack is missing its format version")?;
        let version = config::check_version(Some(version), "translation pack", PACK_VERSION)?;
        ensure!(
            version >= 2 || !root.contains_key("runtime"),
            "invalid translation pack: version 1 has no runtime answers"
        );
        let pack: Self =
            serde_json::from_value(Value::Object(root)).context("invalid translation pack")?;
        validate_pair(&pack.manifest.source, &pack.manifest.target)?;
        let fingerprint = &pack.manifest.fingerprint;
        ensure!(
            !pack.manifest.tool_version.trim().is_empty()
                && fingerprint.engine.is_mv_mz()
                && is_hash(&fingerprint.title_hash)
                && !fingerprint.data_files.is_empty()
                && fingerprint
                    .data_files
                    .iter()
                    .all(|(key, value)| is_hash(key) && is_hash(value)),
            "invalid translation pack manifest"
        );
        ensure!(
            pack.translations.keys().all(|key| is_hash(key))
                && pack
                    .runtime
                    .iter()
                    .all(|(key, entry)| is_hash(key) && entry.t.is_some()),
            "invalid translation source hash"
        );
        ensure!(
            pack.overrides
                .iter()
                .all(|(key, value)| is_hash(key) && is_hash(&value.source)),
            "invalid translation override hash"
        );
        pack.resources.validate()?;
        Ok(pack)
    }
}

fn game_from_original(path: &Path) -> Result<Game> {
    let game = Game::detect(path.to_str().context("game path is not valid Unicode")?)?;
    ensure!(
        !crate::detect::has_copy_marker(&game.path),
        "choose the original game folder"
    );
    Ok(game)
}

// Reuse the exact set of data paths and script literal offsets the injector
// will see. Pending imports store this scan so the confirmation applies to the
// file the user inspected even if the pack is replaced on disk meanwhile.
//
/// A located line: its location key and its source text.
type Located = (String, String);

/// The located lines, plus the display texts inject uses
/// without a data location: scan-only lines, the lookahead pass's
/// candidates and the engine error-page keys (pack format 2).
fn scan(
    game: &Game,
    cfg: &Settings,
    (source, target): (&str, &str),
) -> Result<(Vec<Located>, Vec<String>)> {
    let scan_cfg = flow::scan_cfg(cfg, game)?;
    let assets = game.assets();
    let mut ex = extract::extract(game, scan_cfg.as_ref(), assets.as_ref())?;
    let located: Vec<Located> = ex
        .locations
        .iter()
        .map(|(file, path, source)| (cache::location_key(file, path, None), source.clone()))
        .chain(ex.script_lits.iter().map(|lit| {
            (
                cache::location_key(&lit.relfile, &lit.path, Some(lit.start)),
                lit.value.clone(),
            )
        }))
        .collect();
    crate::engine::mvmz::boot_guard::add_diagnostic_candidates(game, target, &mut ex);
    let lookahead = if game.engine.caps().text_fit == crate::engine::TextFitMode::Runtime {
        crate::engine::mvmz::lookahead::candidates(
            game,
            (source, target),
            &|text| ex.seen.contains(text),
            assets.as_ref(),
        )
    } else {
        Vec::new()
    };
    let texts: std::collections::BTreeSet<&str> =
        located.iter().map(|(_, text)| text.as_str()).collect();
    let mut extra: Vec<String> = ex
        .unique
        .iter()
        .cloned()
        .chain(lookahead.into_iter().map(|candidate| candidate.text))
        .filter(|text| !texts.contains(text.as_str()))
        .collect();
    extra.sort();
    extra.dedup();
    Ok((located, extra))
}

pub fn export(game: &Path, path: &Path, cfg: &Settings, source: &str, target: &str) -> Result<()> {
    let game = game_from_original(game)?;
    ensure!(game.engine.is_mv_mz(), "pack export requires MV or MZ");
    validate_pair(source, target)?;
    validate_pack_path(path)?;
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    ensure!(
        !parent
            .canonicalize()?
            .starts_with(game.path.canonicalize()?),
        "choose a pack destination outside the original game folder"
    );

    let fingerprint = fingerprint(&game)?;
    let cache = TranslationCache::for_game(&game.path, source, target)?;
    let mut translations = BTreeMap::new();
    let mut overrides = BTreeMap::new();
    let (located, extra) = scan(&game, cfg, (source, target))?;
    for text in &extra {
        let hash = crate::rpgmaker::text_key(text);
        if let Some(entry) = cache.entry(&hash) {
            translations
                .entry(hash)
                .or_insert_with(|| PortableEntry::from_entry(entry, text));
        }
    }
    // Answers for drawn lines the monitor saw (the backstop's `seen` rows).
    // A "keep" answer needs its source to resolve, and makes no row.
    let mut runtime = BTreeMap::new();
    if game.engine.caps().text_fit == crate::engine::TextFitMode::Runtime {
        for text in crate::engine::mvmz::textfit::seen_for_backstop(&game, &cache)
            .context("could not read the screen monitor history for the pack")?
        {
            let hash = crate::rpgmaker::text_key(&text);
            if translations.contains_key(&hash) {
                continue;
            }
            if let Some(entry) = cache.entry(&hash).filter(|entry| entry.t != text) {
                runtime.insert(hash, PortableEntry::from_entry(entry, &text));
            }
        }
    }
    for (location, source) in located {
        let hash = crate::rpgmaker::text_key(&source);
        if let Some(entry) = cache.entry(&hash) {
            translations
                .entry(hash.clone())
                .or_insert_with(|| PortableEntry::from_entry(entry, &source));
        }
        if let Some(entry) = cache.location_entry(&location, &source) {
            overrides.insert(
                location,
                PortableOverride {
                    source: hash,
                    entry: PortableEntry::from_entry(entry, &source),
                },
            );
        }
    }
    let mut resources = read_resource_file(&resource_path(&game, source, target)?)?.resources;
    // The current pipeline derives its glossary from proper names. Store their
    // hashes and translated forms, while retaining any user-curated entries.
    for source in pipeline::extract_glossary(&game) {
        let hash = crate::rpgmaker::text_key(&source);
        if let Some(entry) = translations.get(&hash) {
            if let Some(text) = &entry.t {
                resources
                    .glossary
                    .entry(hash)
                    .or_insert_with(|| text.clone());
            }
        }
    }
    let policy = game.path.join(crate::engine::data_for(&game).policy_file());
    if let Some(mut object) = config::read_object(&policy)? {
        // The original reader gives the primary keys priority over their aliases.
        if object.contains_key("translate") {
            object.shift_remove("display_sinks");
        }
        if object.contains_key("never") {
            object.shift_remove("never_sinks");
        }
        resources.policy = Some(
            serde_json::from_value(Value::Object(object))
                .with_context(|| format!("could not export rules from {}", policy.display()))?,
        );
    }
    resources.validate()?;
    // Construct the portable payload from the allowed data sections. In
    // particular, working-copy files are not input.
    let mut pack = Pack {
        manifest: Manifest {
            version: PACK_VERSION,
            tool_version: env!("CARGO_PKG_VERSION").into(),
            source: source.into(),
            target: target.into(),
            fingerprint,
        },
        translations,
        overrides,
        resources,
        runtime,
    };
    for hash in pack.translations.keys() {
        pack.runtime.remove(hash);
    }
    let bytes = serde_json::to_vec(&pack)?;
    crate::game_store::check_portable_size(path, bytes.len() as u64, "translation pack")?;
    let mut file = match OpenOptions::new().write(true).create_new(true).open(path) {
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            anyhow::bail!("a file already exists at {}", path.display());
        }
        result => result.with_context(|| format!("could not create {}", path.display()))?,
    };
    file.write_all(&bytes)
        .and_then(|()| file.sync_all())
        .with_context(|| format!("could not finish writing {}", path.display()))?;
    Ok(())
}

pub struct PendingImport {
    game: Game,
    pack: Pack,
    locations: Vec<Located>,
    extra: Vec<String>,
    fingerprint: Fingerprint,
}

pub const FINGERPRINT_WARNING: &str =
    "This pack was made for a different game or version. Only matching lines and locations can be imported.";

#[derive(Debug)]
pub struct ImportReport {
    pub covered: usize,
    pub total: usize,
    pub new: usize,
    pub replaced: usize,
    pub kept: usize,
    pub skipped: usize,
}

impl std::fmt::Display for ImportReport {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "Pack covers {} of {} lines. {} new, {} replaced, {} kept.",
            self.covered, self.total, self.new, self.replaced, self.kept
        )
    }
}

impl PendingImport {
    pub fn open(game: &Path, path: &Path, cfg: &Settings) -> Result<Self> {
        let pack = Pack::read(path)?;
        let game = game_from_original(game)?;
        let fingerprint = fingerprint(&game)?;
        let pair = (pack.manifest.source.as_str(), pack.manifest.target.as_str());
        let (locations, extra) = scan(&game, cfg, pair)?;
        Ok(Self {
            game,
            pack,
            locations,
            extra,
            fingerprint,
        })
    }

    pub fn pair(&self) -> (&str, &str) {
        (&self.pack.manifest.source, &self.pack.manifest.target)
    }

    pub fn game_path(&self) -> &Path {
        &self.game.path
    }

    pub fn fingerprint_matches(&self) -> bool {
        self.fingerprint == self.pack.manifest.fingerprint
    }

    pub fn merge(self, cfg: &Settings, allow_mismatch: bool) -> Result<ImportReport> {
        let fingerprint_matches = self.fingerprint_matches();
        ensure!(
            fingerprint_matches || allow_mismatch,
            "{FINGERPRINT_WARNING}"
        );
        // Confirmations can sit open while the game is updated. Never use
        // a stale scan to register an override against a different edition.
        ensure!(
            fingerprint(&self.game)? == self.fingerprint
                && scan(&self.game, cfg, self.pair())?
                    == (self.locations.clone(), self.extra.clone()),
            "the game changed while the pack was open; open the pack again"
        );
        let save_source = fingerprint_matches
            && flow::effective_source_language(cfg, None, &self.game.path)?.is_none();
        let (source, target) = (self.pack.manifest.source, self.pack.manifest.target);
        let mut translations = self.pack.translations;
        let mut overrides = self.pack.overrides;
        let mut runtime = self.pack.runtime;
        let incoming = translations.len() + overrides.len() + runtime.len();

        let mut shared: BTreeMap<String, Entry> = BTreeMap::new();
        let mut local: BTreeMap<String, Override> = BTreeMap::new();
        let mut covered = 0;
        for (location, text) in &self.locations {
            let key = crate::rpgmaker::text_key(text);
            if let Some(entry) = translations.remove(&key) {
                let entry = entry.resolve(text);
                if crate::scriptcheck::safe_to_inject(text, &entry.t) {
                    shared.insert(key.clone(), entry);
                }
            }
            if let Some(value) = overrides.remove(location) {
                if value.source == key {
                    let entry = value.entry.resolve(text);
                    if crate::scriptcheck::safe_to_inject(text, &entry.t) {
                        local.insert(
                            location.clone(),
                            Override {
                                source: value.source,
                                entry,
                            },
                        );
                    }
                }
            }
            let answer = local
                .get(location)
                .map(|value| &value.entry)
                .or_else(|| shared.get(&key));
            if answer.is_some_and(|entry| {
                !entry.meta.partial && (entry.t != *text || entry.meta.reviewed || entry.meta.kept)
            }) {
                covered += 1;
            }
        }

        // Display answers with no data location: checked like a line.
        for text in &self.extra {
            let key = crate::rpgmaker::text_key(text);
            runtime.remove(&key);
            if let Some(entry) = translations.remove(&key) {
                let entry = entry.resolve(text);
                if crate::scriptcheck::safe_to_inject(text, &entry.t) {
                    shared.insert(key, entry);
                }
            }
        }
        // Runtime answers never stand in for a line the game files hold: such
        // a hash must arrive through the checked path above.
        for (_, text) in &self.locations {
            runtime.remove(&crate::rpgmaker::text_key(text));
        }
        for (key, entry) in runtime {
            if let Some(text) = &entry.t {
                if !text.trim().is_empty() && !text.chars().any(|ch| ch.is_control() && ch != '\n')
                {
                    shared.entry(key).or_insert(Entry {
                        t: text.clone(),
                        meta: entry.meta,
                    });
                }
            }
        }

        let path = resource_path(&self.game, &source, &target)?;
        fs::create_dir_all(config::state_dir())?;
        let _resources_lock = config::lock_file(&path.with_added_extension("lock"))?;
        let mut file = read_resource_file(&path)?;
        let changed = file.resources.merge(self.pack.resources);
        let skipped = incoming - shared.len() - local.len();
        let counts = cache::import_entries(&self.game.path, &source, &target, shared, local)?;
        if changed {
            if let Ok(bytes) = fs::read(&path) {
                cache::backup_bytes(&path, "before-pack-import", &bytes)?;
            } else if path.try_exists()? {
                anyhow::bail!("could not read {} for backup", path.display());
            }
            config::atomic_write(&path, &serde_json::to_vec(&file)?)?;
        }
        if save_source {
            flow::save_detected_source(&self.game.path, &source)?;
        }
        if covered > 0 {
            cache::note_game(&source, &target, &self.game.path)?;
        }
        Ok(ImportReport {
            covered,
            total: self.locations.len(),
            new: counts.new,
            replaced: counts.replaced,
            kept: counts.kept,
            skipped,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oversized_pack_is_rejected_before_parsing() {
        let dir = crate::platform::tests::TestDir::new();
        let path = dir.0.join("fixture.rpgmrt");
        let bytes = 256 * 1024 * 1024 + 1;
        File::create(&path).unwrap().set_len(bytes).unwrap();
        let Err(error) = Pack::read(&path) else {
            panic!("accepted an oversized pack");
        };
        assert!(error.is::<crate::game_store::PortableSize>(), "{error}");
        assert_eq!(fs::metadata(path).unwrap().len(), bytes);
    }
}
