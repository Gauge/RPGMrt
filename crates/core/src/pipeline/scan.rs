//! Game adapter scans and input from the play-session feeds.

use super::{scan_memo, Ctl};
use crate::config::Settings;
use crate::detect::Game;
use crate::engine::mvmz::textfit;
use crate::engine::{scan_cfg, AssetIndex, EngineKind, ScanCfg, TextFitMode};
use crate::extract::{self, Extraction};
use crate::observe;
use crate::telemetry::{log_error, log_pipeline_event};
use serde_json::json;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;
use std::time::Instant;

pub(crate) struct Scan<'a> {
    pub game: &'a Game,
    pub ctl: &'a Ctl,
}

pub(super) struct Scanned<'a> {
    pub ex: Extraction<'a>,
    pub memo: Option<Arc<scan_memo::Scan>>,
}

pub(super) struct Sources {
    pub queued: BTreeSet<String>,
    pub draws: BTreeSet<String>,
    pub replayed_draws: bool,
    pub runtime: BTreeSet<String>,
    pub lookahead: Vec<String>,
    pub lookahead_set: BTreeSet<String>,
    pub lookahead_files: HashMap<String, String>,
    pub lookahead_params: BTreeSet<String>,
}

impl Scan<'_> {
    pub(crate) fn read<'a>(
        &self,
        scancfg: &dyn ScanCfg,
        assets: &'a dyn AssetIndex,
    ) -> anyhow::Result<Extraction<'a>> {
        extract::extract_with_progress(
            self.game,
            scancfg,
            assets,
            Some(&mut |st| {
                self.ctl.set_progress(st.done, st.total);
            }),
        )
    }

    pub(super) fn run<'a>(
        &self,
        cfg: &Settings,
        scancfg: &dyn ScanCfg,
        assets: &'a dyn AssetIndex,
        memo: Option<&scan_memo::ScanMemo>,
        log: &mut dyn FnMut(&str),
    ) -> anyhow::Result<Scanned<'a>> {
        // Auto fix reuses the play session's scan: the original game does not
        // change while it is played.
        let mut memo_scan = None;
        let ex = match memo {
            Some(memo) => {
                // The batch checked the session's scan against the files just now.
                let (scan, reused) = match memo.current() {
                    Some(scan) => (scan, true),
                    None => session_scan(self.game, cfg, self.ctl, memo)?,
                };
                if reused {
                    log("Scan reused from this play session");
                }
                let ex = scan.ex.detached();
                memo_scan = Some(scan);
                ex
            }
            None => extract_logged(self.game, scancfg, assets, self.ctl)?,
        };
        Ok(Scanned {
            ex,
            memo: memo_scan,
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn sources(
        &self,
        cfg: &Settings,
        ex: &mut Extraction<'_>,
        assets: &dyn AssetIndex,
        memo_scan: Option<&scan_memo::Scan>,
        (src, tgt): (&str, &str),
        only: Option<&HashSet<String>>,
        log: &mut dyn FnMut(&str),
    ) -> anyhow::Result<Sources> {
        let g = self.game;
        crate::engine::mvmz::boot_guard::add_diagnostic_candidates(g, tgt, ex);
        let backstop_enabled = textfit::backstop_enabled(cfg);
        let queued = observe::queued(&g.path, src, tgt)?;
        let mut draws = BTreeSet::new();
        let mut replayed_draws = false;
        if backstop_enabled && !src.is_empty() {
            match observe::drawn_sightings(g, src, tgt) {
                Ok(sightings) => {
                    draws = sightings;
                    replayed_draws = true;
                }
                Err(error) => log(&format!(
                    "Screen monitor history could not be read: {error:#}"
                )),
            }
        }
        let extracted: HashSet<_> = ex.unique.iter().map(String::as_str).collect();
        let runtime: BTreeSet<_> = draws
            .iter()
            .filter(|text| {
                !extracted.contains(text.as_str())
                    && observe::runtime_display(text)
                    && observe::runtime_source_language(text, src, tgt)
            })
            .cloned()
            .collect();
        if !runtime.is_empty() {
            log(&format!(
                "Screen monitor: {} runtime-only source strings",
                runtime.len()
            ));
        }
        // The lookahead pass: source-language text in the game's own
        // code, asked after the data and answered as backstop rows. The code
        // is never edited.
        let mut lookahead_files: HashMap<String, String> = HashMap::new();
        let mut lookahead_params = BTreeSet::new();
        let engine_has_runtime_text_fit = g.engine.caps().text_fit == TextFitMode::Runtime;
        let lookahead: Vec<String> =
            if backstop_enabled && !src.is_empty() && engine_has_runtime_text_fit {
                let found: Vec<_> = match memo_scan {
                    // The session's candidates exclude extracted lines only;
                    // this run's runtime-only lines leave them here.
                    Some(scan) => session_lookahead(g, cfg, scan, (src, tgt))
                        .iter()
                        .filter(|candidate| !runtime.contains(&candidate.text))
                        .cloned()
                        .collect(),
                    None => crate::engine::mvmz::lookahead::candidates(
                        g,
                        (src, tgt),
                        &|text| extracted.contains(text) || runtime.contains(text),
                        assets,
                    ),
                };
                let patterns = found.iter().filter(|c| c.pattern).count();
                if !found.is_empty() {
                    log(&format!(
                        "Plugin text: {} lookahead candidates ({patterns} patterns)",
                        found.len()
                    ));
                }
                found
                    .into_iter()
                    .map(|c| {
                        if c.source == crate::engine::mvmz::lookahead::Source::Parameter {
                            lookahead_params.insert(c.text.clone());
                        }
                        if let Some(file) = c.file {
                            lookahead_files.insert(c.text.clone(), file);
                        }
                        c.text
                    })
                    .collect()
            } else {
                Vec::new()
            };
        let lookahead_set: BTreeSet<String> = lookahead.iter().cloned().collect();
        // Auto fix asks for runtime-only lines the monitor saw in this
        // play session, which may not be in the saved history yet.
        let mut runtime = runtime;
        if let Some(only) = only.filter(|_| backstop_enabled) {
            runtime.extend(
                only.iter()
                    .filter(|text| {
                        !extracted.contains(text.as_str())
                            && !lookahead_set.contains(text.as_str())
                            && observe::runtime_display(text)
                            && observe::runtime_source_language(text, src, tgt)
                    })
                    .cloned(),
            );
        }
        Ok(Sources {
            queued,
            draws,
            replayed_draws,
            runtime,
            lookahead,
            lookahead_set,
            lookahead_files,
            lookahead_params,
        })
    }
}

fn extract_logged<'a>(
    g: &Game,
    scancfg: &dyn ScanCfg,
    assets: &'a dyn crate::engine::AssetIndex,
    ctl: &Ctl,
) -> anyhow::Result<Extraction<'a>> {
    let t0 = Instant::now();
    let gpath = g.path.display().to_string();
    match (Scan { game: g, ctl }).read(scancfg, assets) {
        Ok(ex) => {
            log_pipeline_event(
                "game_extract",
                Some(&gpath),
                Some(&g.title),
                Some(EngineKind::as_str(g.engine)),
                Some(json!({"total_count": ex.total(), "unique_count": ex.unique.len()})),
                Some(t0.elapsed().as_secs_f64()),
                true,
                None,
            );
            Ok(ex)
        }
        Err(e) => {
            log_pipeline_event(
                "game_extract",
                Some(&gpath),
                Some(&g.title),
                Some(EngineKind::as_str(g.engine)),
                None,
                Some(t0.elapsed().as_secs_f64()),
                false,
                Some(&e.to_string()),
            );
            log_error(
                "ExtractionError",
                &e.to_string(),
                Some(&gpath),
                Some(&g.title),
                "extract",
                None,
            );
            Err(e)
        }
    }
}

/// The play session's scan, read once and reused by each Auto fix batch.
pub(crate) fn session_scan(
    g: &Game,
    cfg: &Settings,
    ctl: &Ctl,
    memo: &scan_memo::ScanMemo,
) -> anyhow::Result<(std::sync::Arc<scan_memo::Scan>, bool)> {
    memo.get_or_scan(g, cfg, || {
        // The scan settings load the game's plugins; only a new scan needs them.
        let scancfg = scan_cfg(cfg, g)?;
        let assets = g.assets();
        extract_logged(g, scancfg.as_ref(), assets.as_ref(), ctl).map(|ex| ex.detached())
    })
}

/// The lookahead candidates of a session's scan that are not extracted
/// lines, computed once. Empty where the backstop does not run.
pub(crate) fn session_lookahead<'a>(
    g: &Game,
    cfg: &Settings,
    scan: &'a scan_memo::Scan,
    (src, tgt): (&str, &str),
) -> &'a [crate::engine::mvmz::lookahead::Candidate] {
    if !crate::engine::mvmz::textfit::backstop_enabled(cfg)
        || src.is_empty()
        || g.engine.caps().text_fit != TextFitMode::Runtime
    {
        return &[];
    }
    scan.lookahead(|| {
        let mut ex = scan.ex.detached();
        crate::engine::mvmz::boot_guard::add_diagnostic_candidates(g, tgt, &mut ex);
        let extracted: HashSet<_> = ex.unique.iter().map(String::as_str).collect();
        let assets = g.assets();
        crate::engine::mvmz::lookahead::candidates(
            g,
            (src, tgt),
            &|text| extracted.contains(text),
            assets.as_ref(),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::tests::TestHome;

    #[test]
    fn adapter_scan_keeps_positions_and_deduplicates_source_text() {
        let home = TestHome::new();
        let root = home.path();
        std::fs::create_dir(root.join("js")).unwrap();
        std::fs::create_dir(root.join("data")).unwrap();
        std::fs::write(root.join("js/rmmz_core.js"), "// engine stub").unwrap();
        let command = json!({"code": 401, "parameters": ["鍵を探してください。"]});
        let map = json!({"events": [null, {"pages": [{"list": [command.clone(), command]}]}]});
        std::fs::write(root.join("data/Map001.json"), map.to_string()).unwrap();
        let game = Game::detect(root.to_str().unwrap()).unwrap();
        let cfg = Settings::default();
        let options = scan_cfg(&cfg, &game).unwrap();
        let ctl = Ctl::default();
        let assets = game.assets();
        let ex = Scan {
            game: &game,
            ctl: &ctl,
        }
        .read(options.as_ref(), assets.as_ref())
        .unwrap();
        assert_eq!(ex.unique, ["鍵を探してください。"]);
        assert_eq!(ex.locations.len(), 2);
        let progress = ctl.snapshot();
        assert!(progress.total > 0);
        assert_eq!(progress.done, progress.total);
    }
}
