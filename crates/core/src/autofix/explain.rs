//! `rpgt autofix-explain`: what Auto fix does with a play session's
//! untranslated sightings, stage by stage, in counts and reason codes only.
//!
//! It replays the session's saved screen monitor feed through the monitor's
//! own mapping ([`crate::observe::replay_fixes`]), then the same queue,
//! planner ([`plan::Planner`]) and live rows ([`publish::rows_for`]) a batch
//! uses, against the cache and working copy as they are now. No game text is
//! printed, so the output can be shared from a machine whose game stays
//! there.

use super::{plan, publish, Item, Queue};
use crate::cache::TranslationCache;
use crate::detect::Game;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::io::Write;
use std::time::Instant;

/// Counts per stage, by reason code.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Explanation {
    pub session: String,
    /// Distinct strings the monitor judged untranslated.
    pub untranslated: usize,
    /// Distinct lines Auto fix would queue from them.
    pub queued: usize,
    pub mapping: BTreeMap<&'static str, usize>,
    pub answer: BTreeMap<&'static str, usize>,
    pub outcome: BTreeMap<&'static str, usize>,
    /// The live rows answered lines need, by kind.
    pub rows: BTreeMap<String, usize>,
    /// Queued lines by the window or scene class that drew them.
    pub windows: BTreeMap<String, usize>,
    /// Untranslated runtime text the monitor did not hand to Auto fix, by
    /// window class and reason.
    pub dropped: BTreeMap<(String, &'static str), usize>,
}

fn class_name(whence: &str) -> String {
    crate::observe::window_class(whence)
}

pub(crate) fn explain(
    game: &Game,
    cfg: &crate::config::Settings,
    session: &str,
) -> anyhow::Result<Explanation> {
    let source =
        crate::flow::effective_source_language(cfg, None, &game.path)?.ok_or_else(|| {
            anyhow::anyhow!("This game has no source language yet. Translate it first.")
        })?;
    let target = crate::flow::target_language(cfg);
    let pair = (source.as_str(), target.as_str());
    let feed = crate::observe::coverage_feed(&game.path, pair.0, pair.1, session)?;
    let mut chosen = cfg.clone();
    chosen.insert("source_language".into(), source.as_str().into());
    chosen.insert("target_language".into(), target.as_str().into());
    let (replay, scan) = crate::observe::replay_fixes(game, &chosen, pair, &feed)?;
    let mut out = Explanation {
        session: feed
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_default(),
        untranslated: replay.untranslated,
        dropped: replay.dropped,
        ..Explanation::default()
    };
    let memo = crate::pipeline::scan_memo::ScanMemo::default();
    if let Some(scan) = scan {
        memo.seed(scan);
    }
    let (scan, _) =
        crate::pipeline::session_scan(game, &chosen, &crate::pipeline::Ctl::default(), &memo)?;
    // The session's queue: each line once.
    let mut queue = Queue::default();
    let now = Instant::now();
    let mut items = Vec::new();
    for sighting in replay.fixes {
        let (text, source) = match sighting.drawn {
            Some(drawn) => (drawn, Some(sighting.text)),
            None => (sighting.text, None),
        };
        let item = Item {
            text,
            source,
            runtime_only: sighting.runtime_only,
            seen: true,
            shown: super::shown::Shown::of(
                &sighting.whence,
                sighting.scene.as_deref(),
                sighting.speaker.as_deref(),
            ),
        };
        if queue.offer(item.clone(), now) {
            *out.windows.entry(class_name(&sighting.whence)).or_default() += 1;
            items.push(item);
        }
    }
    out.queued = items.len();
    let lookahead = crate::pipeline::session_lookahead(game, &chosen, &scan, pair);
    let backstop = crate::engine::mvmz::textfit::backstop_enabled(&chosen);
    let planner = plan::Planner::new(&scan, lookahead, pair, backstop);
    let cache = TranslationCache::for_game(&game.path, pair.0, pair.1)?;
    let failures = crate::pipeline::editor_outcomes::load(&game.path, pair.0, pair.1)?;
    let locations = plan::locations(game, &scan, &cache, pair);
    let live: HashSet<String> =
        std::fs::read_to_string(game.workdir_path().join(crate::game_store::LIVE_TABLE))
            .unwrap_or_default()
            .lines()
            .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
            .map(|row| row.to_string())
            .collect();
    let mut asked = BTreeSet::new();
    for item in &items {
        let kind = planner.kind_of(item);
        *out.mapping.entry(kind.code()).or_default() += 1;
        let Some(source) = kind.source() else {
            *out.outcome.entry("not_counted").or_default() += 1;
            continue;
        };
        let outcome = match planner.state(&kind, &cache, &locations, &failures) {
            plan::State::Answered => {
                let answer = cache
                    .get_with_meta(source)
                    .map(|(answer, _)| answer.to_owned())
                    .unwrap_or_default();
                let rows = publish::rows_for(&kind, &answer);
                for row in &rows {
                    let shape = row
                        .as_object()
                        .and_then(|row| row.keys().find(|key| *key != "v"))
                        .cloned()
                        .unwrap_or_default();
                    *out.rows.entry(shape).or_default() += 1;
                }
                if rows.is_empty() {
                    *out.answer.entry("answered_no_row_fits").or_default() += 1;
                    "not_counted"
                } else if rows.iter().all(|row| live.contains(&row.to_string())) {
                    *out.answer.entry("answered_live_row").or_default() += 1;
                    "row_already_live"
                } else {
                    *out.answer.entry("answered_no_live_row").or_default() += 1;
                    "would_publish"
                }
            }
            plan::State::Fresh => {
                *out.answer.entry("never_tried").or_default() += 1;
                asked.insert(source.to_owned());
                "would_ask"
            }
            plan::State::Retry => {
                *out.answer.entry("failed_before").or_default() += 1;
                asked.insert(source.to_owned());
                "would_ask"
            }
        };
        *out.outcome.entry(outcome).or_default() += 1;
    }
    out.outcome.insert("distinct_sources_asked", asked.len());
    Ok(out)
}

/// Print an explanation: stage, reason code, count.
pub(crate) fn print(explanation: &Explanation, out: &mut dyn Write) -> std::io::Result<()> {
    writeln!(out, "session {}", explanation.session)?;
    writeln!(out, "monitor untranslated {}", explanation.untranslated)?;
    writeln!(out, "queue lines {}", explanation.queued)?;
    for ((class, reason), count) in &explanation.dropped {
        writeln!(out, "dropped {class} {reason} {count}")?;
    }
    let stages: [(&str, Vec<(String, usize)>); 5] = [
        ("window", explanation.windows.clone().into_iter().collect()),
        ("mapping", owned(&explanation.mapping)),
        ("answer", owned(&explanation.answer)),
        ("rows", explanation.rows.clone().into_iter().collect()),
        ("outcome", owned(&explanation.outcome)),
    ];
    for (stage, counts) in stages {
        for (code, count) in counts {
            writeln!(out, "{stage} {code} {count}")?;
        }
    }
    Ok(())
}

fn owned(counts: &BTreeMap<&'static str, usize>) -> Vec<(String, usize)> {
    counts
        .iter()
        .map(|(code, count)| ((*code).to_owned(), *count))
        .collect()
}

/// `rpgt autofix-explain <game> [--session latest|SESSION]`.
pub fn run(path: &str, session: &str) -> anyhow::Result<()> {
    let game = Game::detect(path)?;
    let cfg = crate::config::try_load_config()?;
    let explanation = explain(&game, &cfg, session)?;
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    print(&explanation, &mut out)?;
    out.flush()?;
    Ok(())
}
