//! Read-only, bounded scan of text shipped with a Unity desktop player.
//! See `assets/README.md` for scope and integration.

mod bracketed;
mod containers;
mod format;
mod managed;
mod strings;

pub(crate) use managed::{has_get_pe_kind, image_has_get_pe_kind};

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Source {
    TextAssetPlain,
    TextAssetScript,
    TextAssetCsv,
    TextAssetJson,
    TextAssetLocale,
    Ugui,
    TextMeshPro,
    ScriptField,
    UnityLocalization,
    I2Localization,
}

/// A file relative to the supplied folder and, for bundles, its internal entry.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FileLocation {
    pub file: PathBuf,
    pub entry: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Origin {
    pub file: Arc<FileLocation>,
    pub object_id: i64,
    /// Serialized field path or TextAsset position.
    pub field: String,
    pub source: Source,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub text: String,
    pub origins: Vec<Origin>,
}

impl Line {
    /// The text to translate when a game expands literal control escapes.
    /// Use the shipped text as another lookup key when it differs.
    pub fn display_text(&self) -> std::borrow::Cow<'_, str> {
        display_text(&self.text)
    }

    /// The first tier in which this exact key occurred, from UI to plain text.
    pub fn priority(&self) -> Option<u8> {
        self.origins
            .iter()
            .map(|origin| source_tier(origin.source))
            .min()
    }
}

/// A Unity string as rendered when the game expands its control escapes.
pub fn display_text(text: &str) -> std::borrow::Cow<'_, str> {
    strings::display_text(text)
}

/// Fingerprint the container and managed assembly inputs without decoding
/// assets. Use on a worker to validate a prior extraction.
pub fn input_stamp(root: &Path) -> std::io::Result<String> {
    containers::input_stamp(root)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum IssueKind {
    Io,
    InvalidData,
    Unsupported,
    Limit,
    NoContainers,
    MissingScript,
    MissingTextField,
    MissingManagedSchema,
    SourceLocaleUnavailable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum PlainArtifact {
    WordList,
    Log,
    SourceCode,
    LicenseMetadata,
    Animation,
}

#[derive(Debug, Default)]
pub struct DisplayStats {
    pub found: usize,
    pub decoded: usize,
    pub rejected: usize,
    pub retained: usize,
    pub failed: BTreeMap<IssueKind, usize>,
}

#[derive(Debug, Default)]
pub struct Report {
    /// The first occurrence in the highest available tier determines order.
    /// Each unchanged string appears once.
    pub lines: Vec<Line>,
    /// Each value is the number of failures of that kind in this file.
    pub issues: BTreeMap<Arc<FileLocation>, BTreeMap<IssueKind, usize>>,
    pub serialized_files: usize,
    /// Identified UGUI and TMP components, including empty or rejected labels.
    pub display: BTreeMap<Source, DisplayStats>,
    /// Whole-text asset rejections by structure, counted as files and lines.
    pub plain_artifacts: BTreeMap<PlainArtifact, (usize, usize)>,
    /// Declared tags available in recognized text tables. Useful when matching
    /// an independently determined game source language.
    pub locales: BTreeSet<String>,
    /// Some text could not be retained at its priority.
    pub output_limited: bool,
}

impl Report {
    /// All candidates in display priority and input order within each tier.
    pub fn pretranslation_lines(&self) -> impl Iterator<Item = &Line> {
        self.lines.iter()
    }

    /// An input or output bound prevented the reader from going further.
    pub fn hit_limit(&self) -> bool {
        self.issues
            .values()
            .any(|kinds| kinds.contains_key(&IssueKind::Limit))
    }
}

fn source_tier(source: Source) -> u8 {
    match source {
        Source::Ugui | Source::TextMeshPro => 0,
        Source::UnityLocalization | Source::I2Localization => 1,
        Source::TextAssetCsv
        | Source::TextAssetJson
        | Source::TextAssetScript
        | Source::TextAssetLocale => 2,
        Source::ScriptField => 3,
        Source::TextAssetPlain => 4,
    }
}

/// Resolve a recognized locale code or display name to the caller's
/// canonical language identity. Return `None` for an unknown label.
pub type LocaleKey<'a> = &'a dyn Fn(&str) -> Option<String>;

#[derive(Clone, Copy)]
pub struct Options<'a> {
    /// The game's source locale, configured or identified by the caller.
    /// Multilingual tables are skipped when the source cannot be selected.
    pub source_locale: Option<&'a str>,
    /// Optional recognition for named CSV columns and JSON locales.
    pub locale_key: Option<LocaleKey<'a>>,
    /// A stable language-agnostic prose check on display text. The
    /// caller can also apply its source-language policy here.
    pub is_translatable: &'a dyn Fn(&str) -> bool,
}

/// Scan a game folder (or its player data folder), without opening any file
/// for writing. Failed files or objects are reported while the scan continues.
#[must_use]
pub fn read_game(root: &Path, options: Options<'_>) -> Report {
    read_game_until(root, options, &|| false)
}

/// Like [`read_game`], returning a partial report when the caller cancels.
/// Callers should discard that report if cancellation was requested.
pub fn read_game_until(root: &Path, options: Options<'_>, cancelled: &dyn Fn() -> bool) -> Report {
    let mut scan = Scan {
        options,
        cancelled,
        lines: HashMap::new(),
        rejected: HashSet::new(),
        report: Report::default(),
        remaining: OUTPUT_BYTES_BY_TIER,
        next_order: 0,
    };
    containers::scan_game(root, &mut scan);
    let mut ordered = scan
        .lines
        .into_iter()
        .map(|(text, entry)| {
            (
                (entry.tier, entry.order),
                Line {
                    text,
                    origins: entry.origins,
                },
            )
        })
        .collect::<Vec<_>>();
    ordered.sort_unstable_by_key(|(order, _)| *order);
    scan.report.lines = ordered.into_iter().map(|(_, line)| line).collect();
    scan.report
}

const MIB: usize = 1024 * 1024;
// Reserve the budget before reading files, which can interleave sources in
// any order. Plain TextAssets and script fields cannot exhaust the UI budget.
const OUTPUT_BYTES_BY_TIER: [usize; 5] = [16 * MIB, 12 * MIB, 24 * MIB, 48 * MIB, 112 * MIB];
const MAX_ORIGINS: usize = 3;
const MAX_LINE_BYTES: usize = 32 * 1024;
const MAX_FIELD_BYTES: usize = 4096;

struct Retained {
    order: usize,
    tier: usize,
    origins: Vec<Origin>,
}

struct Scan<'a> {
    options: Options<'a>,
    cancelled: &'a dyn Fn() -> bool,
    lines: HashMap<String, Retained>,
    rejected: HashSet<String>,
    report: Report,
    remaining: [usize; 5],
    next_order: usize,
}

impl Scan<'_> {
    fn issue(&mut self, file: &Arc<FileLocation>, kind: IssueKind) {
        *self
            .report
            .issues
            .entry(file.clone())
            .or_default()
            .entry(kind)
            .or_default() += 1;
    }

    fn add(
        &mut self,
        file: &Arc<FileLocation>,
        object_id: i64,
        field: &str,
        source: Source,
        text: &str,
    ) -> Result<bool, IssueKind> {
        if text.len() > MAX_LINE_BYTES || field.len() > MAX_FIELD_BYTES {
            self.issue(file, IssueKind::Limit);
            return Err(IssueKind::Limit);
        }
        if !strings::candidate(text, source) || self.rejected.contains(text) {
            return Ok(false);
        }
        let known = self.lines.contains_key(text);
        if !known && !(self.options.is_translatable)(&strings::display_text(text)) {
            if text.len() <= 512 && self.rejected.len() < 4096 {
                self.rejected.insert(text.to_owned());
            }
            return Ok(false);
        }
        let tier = usize::from(source_tier(source));
        let previous = self.lines.get(text);
        let promote = previous.is_some_and(|entry| entry.tier > tier);
        if previous.is_some_and(|entry| {
            (!promote && entry.origins.len() == MAX_ORIGINS)
                || entry.origins.iter().any(|origin| {
                    origin.file == *file
                        && origin.object_id == object_id
                        && origin.field == field
                        && origin.source == source
                })
        }) {
            return Ok(true);
        }
        // Also cover the standalone JSON snapshot's escaped representation.
        let line_cost =
            128 + text.len() + text.bytes().filter(|b| b"\"\\\n\r\t".contains(b)).count();
        let origin_cost = 128 + field.len();
        let cost = origin_cost + if !known || promote { line_cost } else { 0 };
        if cost > self.remaining[tier] {
            if previous.is_some() && !promote {
                return Ok(true);
            }
            self.report.output_limited = true;
            self.issue(file, IssueKind::Limit);
            return Err(IssueKind::Limit);
        }
        let origin = Origin {
            file: file.clone(),
            object_id,
            field: field.to_owned(),
            source,
        };
        match self.lines.get_mut(text) {
            Some(entry) => {
                if promote {
                    self.remaining[entry.tier] += line_cost;
                    entry.order = self.next_order;
                    entry.tier = tier;
                    if entry.origins.len() == MAX_ORIGINS {
                        if let Some(old) = entry.origins.pop() {
                            self.remaining[usize::from(source_tier(old.source))] +=
                                128 + old.field.len();
                        }
                    }
                }
                entry.origins.push(origin);
            }
            None => {
                self.lines.insert(
                    text.to_owned(),
                    Retained {
                        order: self.next_order,
                        tier,
                        origins: vec![origin],
                    },
                );
            }
        }
        self.next_order += 1;
        self.remaining[tier] -= cost;
        Ok(true)
    }
}

#[cfg(test)]
mod tests;
