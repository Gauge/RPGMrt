use std::{
    collections::{BTreeMap, HashMap},
    path::{Path, PathBuf},
};

use anyhow::{Context, Result};
use unicode_normalization::UnicodeNormalization;

use crate::{
    cache::{self, EditSnapshot, Entry, Pass, Provenance, TranslationCache},
    codes::EscapeBoundaries,
    detect::Game,
    engine::mvmz::scenes::{Group, SceneIndex},
    extract::{self, Seg},
    flow,
    pipeline::editor_outcomes::{self, Outcome, Status},
    rpgmaker::text_key,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Filter {
    #[default]
    All,
    Failed,
    Partly,
    Unreviewed,
    Reviewed,
}

impl Filter {
    pub(super) const VALUES: [Self; 5] = [
        Self::All,
        Self::Failed,
        Self::Partly,
        Self::Unreviewed,
        Self::Reviewed,
    ];

    pub fn from_arg(value: &str) -> Result<Self> {
        match value {
            "failed" => Ok(Self::Failed),
            "partly" => Ok(Self::Partly),
            "unreviewed" => Ok(Self::Unreviewed),
            "reviewed" => Ok(Self::Reviewed),
            _ => anyhow::bail!("Unknown editor filter: {value}"),
        }
    }

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Failed => "Failed",
            Self::Partly => "Partly",
            Self::Unreviewed => "Not reviewed",
            Self::Reviewed => "Reviewed",
        }
    }

    fn matches(self, row: &Row) -> bool {
        match self {
            Self::All => true,
            Self::Failed => row.status() == LineStatus::Failed,
            Self::Partly => row.status() == LineStatus::Partly,
            Self::Unreviewed => !row.reviewed(),
            Self::Reviewed => row.reviewed(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Where {
    #[default]
    Everywhere,
    Dialogue,
    Database,
    Menus,
    Plugins,
    Script,
}

impl Where {
    pub(super) const VALUES: [Self; 6] = [
        Self::Everywhere,
        Self::Dialogue,
        Self::Database,
        Self::Menus,
        Self::Plugins,
        Self::Script,
    ];

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Everywhere => "Everywhere",
            Self::Dialogue => "Dialogue",
            Self::Database => "Database",
            Self::Menus => "Menus and terms",
            Self::Plugins => "Plugins",
            Self::Script => "Script",
        }
    }
}

pub(super) const fn pass_label(pass: Pass) -> &'static str {
    match pass {
        Pass::Fast => "Translated",
        Pass::Quality | Pass::Improved => "Improved",
        Pass::Manual => "Manual",
        Pass::Imported => "Imported",
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LineStatus {
    Pending,
    Failed,
    Partly,
    Translated,
    Kept,
    Reviewed,
}

pub struct Row {
    pub(super) where_kind: Where,
    pub(super) place: String,
    pub(super) detail: String,
    pub location: String,
    pub location_hash: String,
    pub source_hash: String,
    pub original: String,
    pub(super) boundaries: EscapeBoundaries,
    pub answer: Option<Entry>,
    pub(super) outcome: Option<Outcome>,
    pub(super) snapshot: EditSnapshot,
    status: LineStatus,
    invalid_keep: bool,
    activity_reason: Option<String>,
    scene: Option<String>,
    original_folded: String,
    answer_folded: String,
}

impl Row {
    fn reviewed(&self) -> bool {
        self.answer
            .as_ref()
            .is_some_and(|answer| answer.meta.reviewed)
    }

    pub(super) fn status(&self) -> LineStatus {
        self.status
    }

    fn compute_status(&self) -> LineStatus {
        if let Some(answer) = &self.answer {
            if answer.meta.reviewed {
                return LineStatus::Reviewed;
            }
            if answer.meta.kept {
                return if self.invalid_keep {
                    LineStatus::Failed
                } else {
                    LineStatus::Kept
                };
            }
            if answer.meta.partial {
                return LineStatus::Partly;
            }
        }
        match self.problem().map(|e| e.status) {
            Some(Status::Failed) => LineStatus::Failed,
            Some(Status::Partial) => LineStatus::Partly,
            None if self.answer.is_some() => LineStatus::Translated,
            None => LineStatus::Pending,
        }
    }

    pub(super) fn pass(&self) -> Option<Pass> {
        self.answer
            .as_ref()
            .map(|answer| match answer.meta.pass {
                Pass::Quality => Pass::Improved,
                pass => pass,
            })
            .or_else(|| (self.status == LineStatus::Failed).then_some(Pass::Fast))
    }

    pub fn status_label(&self) -> &'static str {
        match self.status() {
            LineStatus::Pending => "pending",
            LineStatus::Failed => "failed",
            LineStatus::Partly => "partly",
            LineStatus::Translated => "translated",
            LineStatus::Kept => "kept",
            LineStatus::Reviewed => "reviewed",
        }
    }

    pub(super) fn problem(&self) -> Option<&Outcome> {
        let outcome = self.outcome.as_ref()?;
        let newer_answer = self.answer.as_ref().is_some_and(|answer| {
            answer
                .meta
                .time
                .as_ref()
                .and_then(|stamp| chrono::DateTime::parse_from_rfc3339(stamp).ok())
                .is_some_and(|time| time.timestamp_millis() > outcome.time)
        });
        (!newer_answer).then_some(outcome)
    }

    pub(super) fn failure_reason(&self) -> Option<&str> {
        if self.invalid_keep {
            return Some("The model returned translatable source unchanged.");
        }
        let problem = self.problem()?;
        Some(self.activity_reason.as_deref().unwrap_or(&problem.reason))
    }

    fn show_snapshot(&mut self, pair: (&str, &str), terms: &[&str]) {
        self.answer = self.snapshot.entry(&self.source_hash);
        self.invalid_keep = self.answer.as_ref().is_some_and(|answer| {
            answer.meta.kept
                && !answer.meta.reviewed
                && answer.meta.pass != Pass::Manual
                && (answer.t != self.original
                    || !crate::scriptcheck::can_keep_unchanged(
                        &self.original,
                        pair.0,
                        pair.1,
                        terms,
                    ))
        });
        self.status = self.compute_status();
        self.answer_folded = self
            .answer
            .as_ref()
            .map_or_else(String::new, |answer| fold(&answer.t));
    }
}

fn fold(value: &str) -> String {
    value
        .nfkc()
        .flat_map(char::to_lowercase)
        .map(|c| if c == 'ς' { 'σ' } else { c })
        .collect::<String>()
        .replace('ß', "ss")
}

#[derive(Clone, Default, PartialEq, Eq)]
pub(super) struct Query {
    pub(super) search: String,
    pub(super) status: Filter,
    pub(super) where_kind: Where,
    pub(super) pass: Option<Pass>,
}

pub(super) struct Filtered {
    pub(super) rows: Vec<usize>,
    pub(super) counts: [usize; 5],
    next: usize,
    needle: String,
}

impl Filtered {
    pub(super) fn new(query: &Query) -> Self {
        Self {
            rows: Vec::new(),
            counts: [0; 5],
            next: 0,
            needle: fold(query.search.trim()),
        }
    }

    pub(super) fn step(&mut self, model: &EditorModel, query: &Query, budget: usize) -> bool {
        let end = self.next.saturating_add(budget).min(model.rows.len());
        for i in self.next..end {
            let row = &model.rows[i];
            for (filter, count) in Filter::VALUES.into_iter().zip(&mut self.counts) {
                *count += usize::from(filter.matches(row));
            }
            if query.where_kind != Where::Everywhere && query.where_kind != row.where_kind
                || query.pass.is_some_and(|pass| row.pass() != Some(pass))
                || !(row.original_folded.contains(&self.needle)
                    || row.answer_folded.contains(&self.needle))
            {
                continue;
            }
            if query.status.matches(row) {
                self.rows.push(i);
            }
        }
        self.next = end;
        end == model.rows.len()
    }
}

#[derive(Clone)]
pub(super) struct EditTarget {
    pub(super) game: PathBuf,
    pub(super) source: String,
    pub(super) target: String,
    pub(super) source_hash: String,
    pub(super) location_hash: String,
    pub(super) original: String,
}

impl EditTarget {
    pub(super) fn write(
        &self,
        before: &EditSnapshot,
        after: &EditSnapshot,
        local: bool,
    ) -> Result<()> {
        cache::edit_update(
            &self.game,
            (&self.source, &self.target),
            (&self.source_hash, &self.location_hash),
            before,
            after,
            local,
        )
    }
}

type ScannedLocation = (Vec<Seg>, Option<usize>, String);

pub(in crate::gui) struct Sources(
    BTreeMap<String, Vec<ScannedLocation>>,
    extract::EscapeScopes,
);

impl Sources {
    pub(in crate::gui) fn remember(ex: extract::Extraction<'_>) -> Self {
        let mut grouped = BTreeMap::<String, Vec<_>>::new();
        for (file, path, text) in ex.locations {
            grouped.entry(file).or_default().push((path, None, text));
        }
        for lit in ex.script_lits {
            grouped
                .entry(lit.relfile)
                .or_default()
                .push((lit.path, Some(lit.start), lit.value));
        }
        for locations in grouped.values_mut() {
            if locations.iter().any(|(_, offset, _)| offset.is_some()) {
                // Script literals were scanned separately. Put them back at
                // their command position using typed numeric path indices.
                locations.sort_by(|(a, ao, _), (b, bo, _)| a.cmp(b).then_with(|| ao.cmp(bo)));
            }
        }
        Self(grouped, ex.escape_scopes)
    }
}

pub struct EditorModel {
    pub rows: Vec<Row>,
    pub(super) game: PathBuf,
    pub(super) title: String,
    pub(super) source: String,
    pub(super) target: String,
    pub(super) keep_terms: Vec<String>,
    pub(super) uses: HashMap<String, Vec<usize>>,
    pub(super) scenes: HashMap<String, Vec<usize>>,
}

impl EditorModel {
    pub fn open(
        game: &Game,
        cfg: &crate::config::Settings,
        source: String,
        target: String,
    ) -> Result<Self> {
        anyhow::ensure!(
            crate::engine::data_for(game).can_scan(game),
            "This game cannot be scanned."
        );
        let cfg = flow::scan_cfg(cfg, game)?;
        let assets = game.assets();
        let ex = extract::extract(game, cfg.as_ref(), assets.as_ref())?;
        Self::from_scan(game, source, target, &Sources::remember(ex))
    }

    pub(super) fn from_scan(
        game: &Game,
        source: String,
        target: String,
        scan: &Sources,
    ) -> Result<Self> {
        let cache = TranslationCache::for_game(&game.path, &source, &target)?;
        let resources = crate::characters::keep_resources(game, (&source, &target))?;
        let keep_terms = crate::characters::kept_names(&resources);
        let outcomes = editor_outcomes::load(&game.path, &source, &target)?;
        let activity = failure_activity(&game.path, &outcomes);
        let mut scenes = SceneIndex::new(game)?;
        let mut rows = Vec::new();
        for (file, positions) in &scan.0 {
            for (path, offset, text) in positions {
                let group = scenes.classify(file, path)?;
                let loc = describe(game, file, path, *offset, group);
                let location_hash = cache::location_key(file, path, *offset);
                let source_hash = text_key(text);
                let snapshot = cache.edit_snapshot(&source_hash, &location_hash);
                let mut row = Row {
                    original_folded: fold(text),
                    answer_folded: String::new(),
                    original: text.clone(),
                    boundaries: scan.1.for_source(text).clone(),
                    outcome: outcomes.get(&source_hash).cloned(),
                    activity_reason: activity.get(&source_hash).cloned(),
                    status: LineStatus::Pending,
                    invalid_keep: false,
                    source_hash,
                    location_hash,
                    snapshot,
                    answer: None,
                    where_kind: loc.kind,
                    place: loc.place,
                    detail: loc.detail,
                    scene: loc.scene,
                    location: loc.pointer,
                };
                row.show_snapshot((&source, &target), &keep_terms);
                rows.push(row);
            }
        }
        let mut model = Self {
            rows,
            game: game.path.clone(),
            title: game.title.clone(),
            source,
            target,
            keep_terms: keep_terms.into_iter().map(str::to_owned).collect(),
            uses: HashMap::new(),
            scenes: HashMap::new(),
        };
        model.index_uses();
        Ok(model)
    }

    pub(super) fn index_uses(&mut self) {
        self.uses.clear();
        self.scenes.clear();
        for (i, row) in self.rows.iter().enumerate() {
            self.uses
                .entry(row.source_hash.clone())
                .or_default()
                .push(i);
            if let Some(scene) = &row.scene {
                self.scenes.entry(scene.clone()).or_default().push(i);
            }
        }
    }

    pub fn filtered(&self, status: Filter, search: &str) -> Vec<&Row> {
        let query = Query {
            status,
            search: search.into(),
            ..Query::default()
        };
        let mut result = Filtered::new(&query);
        result.step(self, &query, usize::MAX);
        result.rows.into_iter().map(|i| &self.rows[i]).collect()
    }

    pub(super) fn target(&self, i: usize) -> EditTarget {
        let row = &self.rows[i];
        EditTarget {
            game: self.game.clone(),
            source: self.source.clone(),
            target: self.target.clone(),
            location_hash: row.location_hash.clone(),
            source_hash: row.source_hash.clone(),
            original: row.original.clone(),
        }
    }

    pub fn set(&self, selector: &str, text: &str, only_here: bool, reviewed: bool) -> Result<()> {
        let i = self
            .rows
            .iter()
            .position(|row| row.location == selector || row.location_hash == selector);
        let i = match i {
            Some(i) => i,
            None => {
                let positions = self
                    .uses
                    .get(selector)
                    .context("No extracted line matches that location or hash.")?;
                anyhow::ensure!(!only_here || positions.len() == 1, "Several lines share that source hash. Pass a location or a location hash with --only-here.");
                positions[0]
            }
        };
        let row = &self.rows[i];
        let before = &row.snapshot;
        let mut after = before.clone();
        after.replace(
            &row.source_hash,
            only_here,
            manual(
                &row.boundaries,
                &row.original,
                text,
                reviewed,
                (&self.source, &self.target),
            )?,
        );
        self.target(i).write(before, &after, only_here)
    }

    pub(super) fn apply(&mut self, i: usize, change: &EditSnapshot, local: bool) {
        let terms: Vec<_> = self.keep_terms.iter().map(String::as_str).collect();
        let pair = (self.source.as_str(), self.target.as_str());
        if local {
            let row = &mut self.rows[i];
            row.snapshot.local.clone_from(&change.local);
            row.show_snapshot(pair, &terms);
        } else {
            for &i in &self.uses[&self.rows[i].source_hash] {
                let row = &mut self.rows[i];
                row.snapshot.shared.clone_from(&change.shared);
                row.show_snapshot(pair, &terms);
            }
        }
    }

    pub(super) fn scene(&self, selected: usize) -> Vec<usize> {
        let Some(scene) = &self.rows[selected].scene else {
            return vec![selected];
        };
        let positions = &self.scenes[scene];
        let at = positions
            .binary_search(&selected)
            .expect("selected row belongs to scene");
        positions[at.saturating_sub(2)..(at + 3).min(positions.len())].to_vec()
    }
}

pub(super) fn manual(
    boundaries: &EscapeBoundaries,
    original: &str,
    text: &str,
    reviewed: bool,
    pair: (&str, &str),
) -> Result<Entry> {
    anyhow::ensure!(
        boundaries.raw_ok(original, text),
        "Codes must match the original before this change can save."
    );
    anyhow::ensure!(
        !text.trim().is_empty(),
        "Enter a translation or choose Keep original."
    );
    let mut meta = Provenance::new(Pass::Manual, None, reviewed);
    meta.partial = matches!(
        crate::scriptcheck::completeness(&boundaries.separated(original, text), pair.0, pair.1),
        "partial" | "untranslated"
    );
    Ok(Entry::new(text, meta))
}

// Activity can name the specific rejection (for example a missing code)
// while the versioned record stays free of prompts and response bodies.
fn failure_activity(game: &Path, outcomes: &BTreeMap<String, Outcome>) -> HashMap<String, String> {
    use crate::activity::{ActivityKind, Filter, TranslationResult};
    let mut reasons = HashMap::new();
    if outcomes.is_empty() {
        return reasons;
    }
    if let Some(log) = crate::activity::session() {
        let filter = Filter {
            category: None,
            game: Some(game),
            text: "",
        };
        for event in log.query(&filter) {
            let (source, detail, specific) = match &event.kind {
                ActivityKind::Problem(problem) => match &problem.line {
                    Some(line) => (&line.source, &problem.detail, true),
                    None => continue,
                },
                ActivityKind::Translation(line) => match &line.result {
                    TranslationResult::Failed { reason } => (&line.source, reason, false),
                    _ => continue,
                },
                _ => continue,
            };
            let key = text_key(source);
            if outcomes.get(&key).is_some_and(|outcome| {
                outcome.status == Status::Failed
                    && (0..=120_000).contains(&(outcome.time - event.time))
            }) {
                if specific {
                    reasons.insert(key, detail.clone());
                } else {
                    reasons.entry(key).or_insert_with(|| detail.clone());
                }
            }
        }
    }
    reasons
}

struct Location {
    kind: Where,
    place: String,
    detail: String,
    scene: Option<String>,
    pointer: String,
}

fn describe(
    game: &Game,
    file: &str,
    path: &[Seg],
    offset: Option<usize>,
    group: Group,
) -> Location {
    let basename = std::path::Path::new(file)
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or(file);
    let map = basename
        .strip_prefix("Map")
        .and_then(|id| id.parse::<usize>().ok());
    let list = path
        .iter()
        .position(|seg| matches!(seg, Seg::Key(key) if key == "list"));
    let plugin = file == "plugins.js" || file.contains("/plugins/");
    let mounted_file = if file == "plugins.js" {
        format!("{}/plugins.js", game.js_base)
    } else if file.contains('/') || matches!(file, "package.json" | "index.html") {
        file.to_owned()
    } else {
        format!("{}/{file}", game.data_base)
    };
    let mut pointer = format!("{mounted_file}#{}", extract::format_location(path, None));
    if let Some(offset) = offset {
        pointer.push_str(&format!("@{offset}"));
    }
    let speaker = group.speaker.and_then(|speaker| speaker.name);
    let index = |i| match path.get(i) {
        Some(Seg::Idx(idx)) => *idx,
        _ => 0,
    };
    let (place, detail) = if let Some(id) = map {
        let place = match group.context.map.as_deref() {
            Some(name) if !name.is_empty() => format!("Map {id} · {name}"),
            _ => format!("Map {id}"),
        };
        let detail = match list {
            Some(_) => {
                let mut detail = format!("Event {} · page {}", index(1), index(3) + 1);
                if let Some(speaker) = speaker.as_deref() {
                    detail.push_str(&format!(" · {speaker}"));
                }
                detail
            }
            None => field_labels(path),
        };
        (place, detail)
    } else if let Some(list) = list {
        let category = if basename == "Troops" {
            "Troop"
        } else {
            "Common event"
        };
        let place = format!("{category} {}", index(0));
        let mut detail = format!("Command {}", index(list + 1) + 1);
        if let Some(speaker) = speaker.as_deref() {
            detail.push_str(&format!(" · {speaker}"));
        }
        (place, detail)
    } else if plugin {
        ("Plugins".into(), field_labels(path))
    } else if basename == "System" || file.contains("rpg_") || file.contains("rmmz_") {
        ("Menus and terms".into(), field_labels(path))
    } else {
        (
            "Database".into(),
            format!("{basename} · {}", field_labels(path)),
        )
    };
    let kind = if plugin
        || group
            .command_code
            .is_some_and(|code| matches!(code, 356 | 357))
    {
        Where::Plugins
    } else if offset.is_some() {
        Where::Script
    } else if list.is_some() {
        Where::Dialogue
    } else if place == "Menus and terms" {
        Where::Menus
    } else {
        Where::Database
    };
    let scene = list.map(|_| group.key);
    Location {
        kind,
        place,
        detail,
        scene,
        pointer,
    }
}

fn field_labels(path: &[Seg]) -> String {
    path.iter()
        .map(|seg| match seg {
            Seg::Key(key) => key.clone(),
            Seg::Idx(i) => i.to_string(),
            Seg::Json => "JSON".into(),
            Seg::Word(i) => format!("word {i}"),
            Seg::CommentTag(_, name) => format!("comment tag {name}"),
        })
        .collect::<Vec<_>>()
        .join(" · ")
}

#[cfg(any(debug_assertions, test))]
impl Row {
    pub(super) fn preview(
        where_kind: Where,
        location: (&str, &str, &str),
        original: &str,
        answer: Option<Entry>,
        outcome: Option<Outcome>,
        page: Option<usize>,
    ) -> Self {
        let (place, detail, pointer) = location;
        let source_hash = text_key(original);
        let mut snapshot = EditSnapshot::default();
        if let Some(entry) = answer {
            snapshot.replace(&source_hash, false, entry);
        }
        let mut row = Self {
            where_kind,
            place: place.into(),
            detail: detail.into(),
            location: pointer.into(),
            location_hash: text_key(pointer),
            source_hash,
            original: original.into(),
            boundaries: EscapeBoundaries::default(),
            answer: None,
            outcome,
            activity_reason: None,
            status: LineStatus::Pending,
            invalid_keep: false,
            snapshot,
            scene: page.map(|page| format!("{place}/{page}")),
            original_folded: fold(original),
            answer_folded: String::new(),
        };
        row.show_snapshot(("", ""), &[]);
        row
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editor_filters_incrementally_and_counts_statuses_across_the_scan() {
        let row = |original, answer, outcome| {
            Row::preview(
                Where::Dialogue,
                ("Map 1", "Event 1 · page 1", ""),
                original,
                answer,
                outcome,
                None,
            )
        };
        let rows = vec![
            row(
                "Closed door",
                None,
                Some(Outcome {
                    status: Status::Failed,
                    reason: "No answer".into(),
                    time: 0,
                }),
            ),
            row(
                "Straße",
                Some(Entry::new(
                    "Door",
                    Provenance::new(Pass::Manual, None, true),
                )),
                None,
            ),
            row("Window", None, None),
            row(
                "Front door",
                None,
                Some(Outcome {
                    status: Status::Partial,
                    reason: "Source text remains".into(),
                    time: 0,
                }),
            ),
        ];
        let model = EditorModel {
            rows,
            game: PathBuf::new(),
            title: String::new(),
            source: "German".into(),
            target: "English".into(),
            keep_terms: Vec::new(),
            uses: HashMap::new(),
            scenes: HashMap::new(),
        };
        let query = Query {
            search: "DOOR".into(),
            status: Filter::Failed,
            ..Query::default()
        };
        let mut result = Filtered::new(&query);
        assert!(!result.step(&model, &query, 2));
        assert!(result.step(&model, &query, 2));
        assert_eq!(result.rows, [0]);
        assert_eq!(result.counts, [4, 1, 1, 3, 1]);
        let query = Query {
            pass: Some(Pass::Manual),
            status: Filter::Reviewed,
            ..query
        };
        let mut result = Filtered::new(&query);
        assert!(result.step(&model, &query, usize::MAX));
        assert_eq!(result.rows, [1]);
        assert_eq!(result.counts, [4, 1, 1, 3, 1]);
    }

    #[test]
    fn filtering_sixty_thousand_loaded_rows_is_fast() {
        let rows = (0..60_000)
            .map(|i| {
                Row::preview(
                    Where::Dialogue,
                    ("Map 1", "Event 1 · page 1", ""),
                    &format!("扉を開けてください。 Action {i:05}"),
                    None,
                    None,
                    None,
                )
            })
            .collect();
        let model = EditorModel {
            rows,
            game: PathBuf::new(),
            title: String::new(),
            source: "Japanese".into(),
            target: "English".into(),
            keep_terms: Vec::new(),
            uses: HashMap::new(),
            scenes: HashMap::new(),
        };
        let query = Query {
            search: "ACTION 59999".into(),
            ..Query::default()
        };
        let start = std::time::Instant::now();
        let mut result = Filtered::new(&query);
        assert!(result.step(&model, &query, usize::MAX));
        let elapsed = start.elapsed();
        assert_eq!(result.rows, [59_999]);
        println!("Filter 60,000 loaded rows: {elapsed:?}");
        assert!(elapsed < std::time::Duration::from_secs(1), "{elapsed:?}");
    }
}

#[cfg(test)]
mod timing {
    use super::*;

    #[test]
    fn opening_a_retained_sixty_thousand_line_scan_builds_the_editor_index() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("editor-scan-timing-{}", std::process::id()));
        std::fs::create_dir_all(root.join("data")).unwrap();
        let commands: Vec<_> = (0..60_000)
            .map(|i| serde_json::json!({"code":401,"parameters":[format!("扉を開けてください。 Action {i:05}")]}))
            .collect();
        let map = serde_json::json!({"events":[null,{"pages":[{"list":commands}]}]});
        std::fs::write(
            root.join("data/Map001.json"),
            serde_json::to_vec(&map).unwrap(),
        )
        .unwrap();
        let sources = Sources(
            BTreeMap::from([(
                "Map001.json".into(),
                commands
                    .into_iter()
                    .enumerate()
                    .map(|(i, command)| {
                        use Seg::{Idx, Key};
                        let path = vec![
                            Key("events".into()),
                            Idx(1),
                            Key("pages".into()),
                            Idx(0),
                            Key("list".into()),
                            Idx(i),
                            Key("parameters".into()),
                            Idx(0),
                        ];
                        (
                            path,
                            None,
                            command["parameters"][0].as_str().unwrap().to_owned(),
                        )
                    })
                    .collect(),
            )]),
            Default::default(),
        );
        let game = Game {
            path: root.clone(),
            engine: crate::engine::EngineKind::Mz,
            exe: None,
            title: "Synthetic".into(),
            data_base: "data".into(),
            js_base: "js".into(),
        };
        let start = std::time::Instant::now();
        let model =
            EditorModel::from_scan(&game, "Japanese".into(), "Editor timing".into(), &sources)
                .unwrap();
        let elapsed = start.elapsed();
        std::fs::remove_dir_all(root).unwrap();
        assert_eq!(model.rows.len(), 60_000);
        assert_eq!(model.scene(1), [0, 1, 2, 3]);
        println!("Open an already scanned 60,000-line game: {elapsed:?}");
        // Shared CI machines run unoptimised test builds several times slower.
        let budget = if cfg!(debug_assertions) { 30 } else { 10 };
        assert!(
            elapsed < std::time::Duration::from_secs(budget),
            "{elapsed:?}"
        );
    }
}
