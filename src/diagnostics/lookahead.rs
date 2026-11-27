//! The lookahead pass's measurement, read from a finished diagnostics batch.
//!
//! - **Covered:** the runtime-only sightings a table built from today's
//!   lookahead candidates would replace (exact line, or a pattern's anchors).
//! - **Never drawn:** the candidates no draw in the run matched.
//!
//! It prints numbers and the batch's game labels only, never game text.

use super::runlog;
use crate::config::{Map, Value};
use crate::engine::mvmz::lookahead;
use anyhow::Result;
use std::path::Path;

#[derive(Default)]
struct Row {
    sightings: u64,
    covered: u64,
    distinct: usize,
    covered_distinct: usize,
    candidates: usize,
    patterns: usize,
    never_drawn: usize,
    /// Uncovered sightings of one ASCII word, which the identifier rule skips.
    identifier: u64,
    /// Uncovered sightings of marker pieces (`⟦…`, `…⟧`): a marker-mode
    /// artifact of character-by-character drawing, not source text.
    marker: u64,
}

impl Row {
    fn add(&mut self, other: &Row) {
        self.sightings += other.sightings;
        self.covered += other.covered;
        self.distinct += other.distinct;
        self.covered_distinct += other.covered_distinct;
        self.candidates += other.candidates;
        self.patterns += other.patterns;
        self.never_drawn += other.never_drawn;
        self.identifier += other.identifier;
        self.marker += other.marker;
    }

    fn line(&self, label: &str) -> String {
        format!(
            "| {label} | {} | {} | {} | {} / {} | {} | {} | {} | {} | {} |",
            self.sightings,
            self.covered,
            share(self.covered as f64, self.sightings as f64),
            self.covered_distinct,
            self.distinct,
            self.candidates,
            self.patterns,
            share(self.never_drawn as f64, self.candidates as f64),
            self.identifier,
            self.marker,
        )
    }
}

fn share(part: f64, whole: f64) -> String {
    if whole == 0.0 {
        "–".into()
    } else {
        format!("{:.1}%", 100.0 * part / whole)
    }
}

fn measure(dir: &Path, cfg: &Map<String, Value>) -> Result<Option<Row>> {
    let run = runlog::sightings(dir, cfg)?;
    let Some(source) = run.source.filter(|source| !source.is_empty()) else {
        return Ok(None);
    };
    let game = &run.game;
    let scan = crate::flow::scan_cfg(cfg, game)?;
    let assets = game.assets();
    let ex = crate::extract::extract(game, scan.as_ref(), assets.as_ref())?;
    let candidates = lookahead::candidates(
        game,
        (&source, &run.target),
        &|text| ex.seen.contains(text),
        assets.as_ref(),
    );
    let mut row = Row {
        candidates: candidates.len(),
        patterns: candidates.iter().filter(|c| c.pattern).count(),
        ..Row::default()
    };
    let mut texts = std::collections::BTreeMap::<&str, u64>::new();
    for (text, count) in &run.runtime_only {
        *texts.entry(text.as_str()).or_default() += count;
    }
    row.distinct = texts.len();
    for (text, count) in texts {
        row.sightings += count;
        if candidates.iter().any(|candidate| candidate.covers(text)) {
            row.covered += count;
            row.covered_distinct += 1;
        } else if text.contains(['⟦', '⟧']) {
            row.marker += count;
        } else if crate::jslex::ascii_identifier(text.trim()) {
            row.identifier += count;
        }
    }
    row.never_drawn = candidates
        .iter()
        .filter(|candidate| !run.drawn.iter().any(|drawn| candidate.covers(drawn)))
        .count();
    Ok(Some(row))
}

/// `rpgmrt lookahead-measure <batch folder>`: one table row per game.
pub(crate) fn measure_cli(batch: &Path, cfg: &Map<String, Value>) -> Result<()> {
    let games = super::batch::read_games(batch)?;
    let mut labels: Vec<_> = games.keys().cloned().collect();
    // "Sample Title B" before "Sample Title AA", as the batch tables list them.
    labels.sort_by_key(|label| (label.len(), label.clone()));
    println!(
        "| Game | Runtime-only sightings | Covered | Share | Distinct covered | \
         Candidates | Patterns | Never drawn | Uncovered: one ASCII word | \
         Uncovered: marker pieces |"
    );
    println!("|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|");
    let mut total = Row::default();
    for label in labels {
        let Some(run) = games[&label]["run"].as_str() else {
            continue;
        };
        let dir = batch
            .parent()
            .map(|parent| parent.join(run))
            .filter(|dir| dir.join("run.json").is_file())
            .map_or_else(|| runlog::find_run(run), Ok)?;
        match measure(&dir, cfg) {
            Ok(Some(row)) => {
                println!("{}", row.line(&label));
                total.add(&row);
            }
            Ok(None) => println!("| {label} | no source language | | | | | | | | |"),
            Err(error) => println!("| {label} | could not be read: {error:#} | | | | | | | | |"),
        }
    }
    println!("{}", total.line("**All games**"));
    Ok(())
}
