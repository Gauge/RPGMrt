use std::{
    collections::{BTreeMap, HashMap},
    path::PathBuf,
};

use anyhow::{Context, Result};
use unicode_normalization::UnicodeNormalization;

use crate::{
    cache::{self, EditSnapshot, Entry, Pass, Provenance, TranslationCache},
    codes::EscapeBoundaries,
    detect::Game,
    engine::{Group, SceneIndex},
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
    pub(super) const GUI_VALUES: [Self; 3] = [Self::All, Self::Failed, Self::Partly];

    pub fn from_arg(value: &str) -> Result<Self> {
        match value {
            "failed" => Ok(Self::Failed),
            "partly" => Ok(Self::Partly),
            "unreviewed" => Ok(Self::Unreviewed),
            "reviewed" => Ok(Self::Reviewed),
            _ => anyhow::bail!("Unknown editor filter: {value}"),
        }
    }

    pub(super) fn chip_label(self, count: usize) -> String {
        let key = match self {
            Self::All => "editor-filter-all",
            Self::Failed => "editor-filter-failed",
            Self::Partly => "editor-filter-partly",
            Self::Unreviewed => "editor-filter-unreviewed",
            Self::Reviewed => "editor-filter-reviewed",
        };
        crate::gui::i18n::tr_args(
            key,
            &[("count", crate::gui::i18n::format_count(count).into())],
        )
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

    pub(super) fn translation_source_label(&self) -> String {
        let Some(answer) = self.answer.as_ref() else {
            return crate::gui::i18n::tr("editor-detail-translation-source-none");
        };
        if let Some(model) = answer
            .meta
            .model
            .as_deref()
            .filter(|model| !model.is_empty())
        {
            return crate::gui::i18n::tr_args(
                "editor-detail-translation-source-model",
                &[("model", model.into())],
            );
        }
        let key = match answer.meta.pass {
            Pass::Fast => "editor-detail-translation-source-translated",
            Pass::Quality | Pass::Improved => "editor-detail-translation-source-improved",
            Pass::Manual => "editor-detail-translation-source-manual",
            Pass::Imported => "editor-detail-translation-source-imported",
        };
        crate::gui::i18n::tr(key)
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
}

pub(super) struct Filtered {
    pub(super) rows: Vec<usize>,
    pub(super) counts: [usize; 3],
    next: usize,
    needle: String,
}

impl Filtered {
    pub(super) fn new(query: &Query) -> Self {
        Self {
            rows: Vec::new(),
            counts: [0; 3],
            next: 0,
            needle: fold(query.search.trim()),
        }
    }

    pub(super) fn step(&mut self, model: &EditorModel, query: &Query, budget: usize) -> bool {
        let end = self.next.saturating_add(budget).min(model.rows.len());
        for i in self.next..end {
            let row = &model.rows[i];
            for (filter, count) in Filter::GUI_VALUES.into_iter().zip(&mut self.counts) {
                *count += usize::from(filter.matches(row));
            }
            if !(row.original_folded.contains(&self.needle)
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
    pub(super) source: String,
    pub(super) target: String,
    pub(super) keep_terms: Vec<String>,
    pub(super) uses: HashMap<String, Vec<usize>>,
}

impl EditorModel {
    pub fn open(
        game: &Game,
        cfg: &crate::config::Settings,
        source: String,
        target: String,
    ) -> Result<Self> {
        anyhow::ensure!(
            crate::engine::can_scan(game),
            "{}",
            crate::gui::i18n::tr("editor-error-cannot-scan")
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
                    status: LineStatus::Pending,
                    invalid_keep: false,
                    source_hash,
                    location_hash,
                    snapshot,
                    answer: None,
                    place: loc.place,
                    detail: loc.detail,
                    location: loc.pointer,
                };
                row.show_snapshot((&source, &target), &keep_terms);
                rows.push(row);
            }
        }
        let mut model = Self {
            rows,
            game: game.path.clone(),
            source,
            target,
            keep_terms: keep_terms.into_iter().map(str::to_owned).collect(),
            uses: HashMap::new(),
        };
        model.index_uses();
        Ok(model)
    }

    pub(super) fn index_uses(&mut self) {
        self.uses.clear();
        for (i, row) in self.rows.iter().enumerate() {
            self.uses
                .entry(row.source_hash.clone())
                .or_default()
                .push(i);
        }
    }

    pub fn filtered(&self, status: Filter, search: &str) -> Vec<&Row> {
        let query = Query {
            status,
            search: search.into(),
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
        "Enter a translation before saving."
    );
    let mut meta = Provenance::new(Pass::Manual, None, reviewed);
    meta.partial = matches!(
        crate::scriptcheck::completeness(&boundaries.separated(original, text), pair.0, pair.1),
        "partial" | "untranslated"
    );
    Ok(Entry::new(text, meta))
}

struct Location {
    place: String,
    detail: String,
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
            Some(name) if !name.is_empty() => crate::gui::i18n::tr_args(
                "editor-place-map-named",
                &[("id", id.into()), ("name", name.into())],
            ),
            _ => crate::gui::i18n::tr_args("editor-place-map", &[("id", id.into())]),
        };
        let detail = match list {
            Some(_) => {
                let event = index(1);
                let page = index(3) + 1;
                match speaker.as_deref() {
                    Some(speaker) => crate::gui::i18n::tr_args(
                        "editor-detail-event-page-speaker",
                        &[
                            ("event", event.into()),
                            ("page", page.into()),
                            ("speaker", speaker.into()),
                        ],
                    ),
                    None => crate::gui::i18n::tr_args(
                        "editor-detail-event-page",
                        &[("event", event.into()), ("page", page.into())],
                    ),
                }
            }
            None => field_labels(path),
        };
        (place, detail)
    } else if let Some(list) = list {
        let place_key = if basename == "Troops" {
            "editor-place-troop"
        } else {
            "editor-place-common-event"
        };
        let place = crate::gui::i18n::tr_args(place_key, &[("id", index(0).into())]);
        let number = index(list + 1) + 1;
        let detail = match speaker.as_deref() {
            Some(speaker) => crate::gui::i18n::tr_args(
                "editor-detail-command-speaker",
                &[("number", number.into()), ("speaker", speaker.into())],
            ),
            None => {
                crate::gui::i18n::tr_args("editor-detail-command", &[("number", number.into())])
            }
        };
        (place, detail)
    } else if plugin {
        (
            crate::gui::i18n::tr("editor-place-plugins"),
            field_labels(path),
        )
    } else if basename == "System" || file.contains("rpg_") || file.contains("rmmz_") {
        (
            crate::gui::i18n::tr("editor-place-menus-and-terms"),
            field_labels(path),
        )
    } else {
        (
            crate::gui::i18n::tr("editor-place-database"),
            format!("{basename} · {}", field_labels(path)),
        )
    };
    Location {
        place,
        detail,
        pointer,
    }
}

fn field_labels(path: &[Seg]) -> String {
    path.iter()
        .map(|seg| match seg {
            Seg::Key(key) => key.clone(),
            Seg::Idx(i) => i.to_string(),
            Seg::Json => "JSON".into(),
            Seg::Word(i) => {
                crate::gui::i18n::tr_args("editor-field-word", &[("index", (*i).into())])
            }
            Seg::CommentTag(_, name) => crate::gui::i18n::tr_args(
                "editor-field-comment-tag",
                &[("name", name.as_str().into())],
            ),
        })
        .collect::<Vec<_>>()
        .join(" · ")
}

#[cfg(any(debug_assertions, test))]
impl Row {
    pub(in crate::gui) fn preview(
        location: (&str, &str, &str),
        original: &str,
        answer: Option<Entry>,
        outcome: Option<Outcome>,
    ) -> Self {
        let (place, detail, pointer) = location;
        let source_hash = text_key(original);
        let mut snapshot = EditSnapshot::default();
        if let Some(entry) = answer {
            snapshot.replace(&source_hash, false, entry);
        }
        let mut row = Self {
            place: place.into(),
            detail: detail.into(),
            location: pointer.into(),
            location_hash: text_key(pointer),
            source_hash,
            original: original.into(),
            boundaries: EscapeBoundaries::default(),
            answer: None,
            outcome,
            status: LineStatus::Pending,
            invalid_keep: false,
            snapshot,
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
            Row::preview(("Map 1", "Event 1 · page 1", ""), original, answer, outcome)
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
            source: "German".into(),
            target: "English".into(),
            keep_terms: Vec::new(),
            uses: HashMap::new(),
        };
        let query = Query {
            search: "DOOR".into(),
            status: Filter::Failed,
        };
        let mut result = Filtered::new(&query);
        assert!(!result.step(&model, &query, 2));
        assert!(result.step(&model, &query, 2));
        assert_eq!(result.rows, [0]);
        assert_eq!(result.counts, [4, 1, 1]);
        let query = Query {
            search: "DOOR".into(),
            status: Filter::Partly,
        };
        let mut result = Filtered::new(&query);
        assert!(result.step(&model, &query, usize::MAX));
        assert_eq!(result.rows, [3]);
        assert_eq!(result.counts, [4, 1, 1]);
    }

    #[test]
    fn filtering_sixty_thousand_loaded_rows_is_fast() {
        let rows = (0..60_000)
            .map(|i| {
                Row::preview(
                    ("Map 1", "Event 1 · page 1", ""),
                    &format!("扉を開けてください。 Action {i:05}"),
                    None,
                    None,
                )
            })
            .collect();
        let model = EditorModel {
            rows,
            game: PathBuf::new(),
            source: "Japanese".into(),
            target: "English".into(),
            keep_terms: Vec::new(),
            uses: HashMap::new(),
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
        let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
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
        println!("Open an already scanned 60,000-line game: {elapsed:?}");
        // Shared CI machines run unoptimised test builds several times slower.
        let budget = if cfg!(debug_assertions) { 30 } else { 10 };
        assert!(
            elapsed < std::time::Duration::from_secs(budget),
            "{elapsed:?}"
        );
    }
}
