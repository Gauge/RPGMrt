//! Auto fix: while a game is played,
//! translate the untranslated text the player sees, and the rest of its area,
//! and swap the answers in live.
//!
//! Signals: the TranslatorTextFit plugin's `line` and `map` rows
//! ([`play_events`]), kept for the whole session, and the screen monitor's
//! untranslated sightings ([`observe::FixSighting`]), including runtime-only
//! draws that match no extracted line.
//!
//! [`Session`] owns the queue and is driven by the game page: it reads the
//! signals, says when a batch is ready, and takes the batch's result.
//! [`run_batch`] does the translation on a worker, through the normal
//! pipeline and validator. Answers reach the screen through the live table
//! (extracted lines as today; runtime-only lines as backstop rows) and the
//! working copy on the next inject.

use crate::cache::TranslationCache;
use crate::config::{self, Map, Value};
use crate::detect::Game;
use crate::engine::mvmz::{areas::Area, play_events};
use crate::observe::{Collector, FixSighting};
use crate::pipeline::{self, Ctl};
use anyhow::Result;
use std::collections::{HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// A batch goes this long after its first line, or at [`BATCH_LINES`].
pub(crate) const BATCH_WAIT: Duration = Duration::from_secs(2);
pub(crate) const BATCH_LINES: usize = 8;

/// The config key for "Auto fix by default" (Settings → Playing games).
pub(crate) const DEFAULT_KEY: &str = "auto_fix_default";
/// Per-game choices, by game key.
pub(crate) const GAMES_KEY: &str = "auto_fix_games";

/// One line Auto fix will ask for.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Item {
    pub text: String,
    pub runtime_only: bool,
    /// The line the player saw, rather than one from its area.
    pub seen: bool,
}

/// The counts the game page shows: "Auto fix: N queued · N fixed · N couldn't".
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Counts {
    pub queued: usize,
    pub fixed: usize,
    pub couldnt: usize,
}

/// The queue of one play session. Each line is offered once per session; a
/// line that failed is not asked again in the same session.
#[derive(Default)]
pub(crate) struct Queue {
    offered: HashSet<String>,
    pending: VecDeque<Item>,
    in_flight: Vec<Item>,
    /// Extracted lines a running Translate was asked to move forward.
    handed: Vec<Item>,
    since: Option<Instant>,
    fixed: usize,
    couldnt: Vec<String>,
}

impl Queue {
    /// Offer one line. The line the player saw goes ahead of area lines
    /// queued earlier, and a seen line already waiting as part of an area
    /// moves up. Returns false when it was already offered (and, for a seen
    /// line, already seen).
    pub(crate) fn offer(&mut self, item: Item, now: Instant) -> bool {
        if !self.offered.insert(item.text.clone()) {
            let waiting = self
                .pending
                .iter()
                .position(|queued| queued.text == item.text && !queued.seen);
            match waiting.filter(|_| item.seen) {
                Some(at) => {
                    self.pending.remove(at);
                }
                None => return false,
            }
        }
        if self.pending.is_empty() {
            self.since = Some(now);
        }
        if item.seen {
            let at = self
                .pending
                .iter()
                .position(|queued| !queued.seen)
                .unwrap_or(self.pending.len());
            self.pending.insert(at, item);
        } else {
            self.pending.push_back(item);
        }
        true
    }

    /// One background job at a time; a batch is ready at [`BATCH_LINES`]
    /// lines or [`BATCH_WAIT`] after its first.
    pub(crate) fn ready(&self, now: Instant) -> bool {
        self.in_flight.is_empty()
            && !self.pending.is_empty()
            && (self.pending.len() >= BATCH_LINES
                || self
                    .since
                    .is_some_and(|since| now.duration_since(since) >= BATCH_WAIT))
    }

    pub(crate) fn take_batch(&mut self) -> Vec<Item> {
        let count = self.pending.len().min(BATCH_LINES);
        self.in_flight = self.pending.drain(..count).collect();
        // The rest of a queued area goes in the next round without a wait.
        self.since = (!self.pending.is_empty()).then(|| Instant::now() - BATCH_WAIT);
        self.in_flight.clone()
    }

    /// While Translate runs, its queue does the work: extracted lines move to
    /// the front of it. Runtime-only lines wait for Auto fix's own turn.
    pub(crate) fn hand_to_translate(&mut self) -> Vec<String> {
        let (extracted, runtime): (Vec<_>, Vec<_>) =
            self.pending.drain(..).partition(|item| !item.runtime_only);
        self.pending = runtime.into();
        if self.pending.is_empty() {
            self.since = None;
        }
        let texts = extracted.iter().map(|item| item.text.clone()).collect();
        self.handed.extend(extracted);
        texts
    }

    /// Translate ended: what it did not answer comes back to Auto fix, which
    /// counts lines the cache now answers as fixed without asking again.
    pub(crate) fn translate_ended(&mut self, now: Instant) {
        let handed = std::mem::take(&mut self.handed);
        if !handed.is_empty() && self.pending.is_empty() {
            self.since = Some(now - BATCH_WAIT);
        }
        for item in handed.into_iter().rev() {
            self.pending.push_front(item);
        }
    }

    pub(crate) fn finish(&mut self, fixed: &[String], failed: &[String]) {
        self.in_flight.clear();
        self.fixed += fixed.len();
        self.couldnt.extend(failed.iter().cloned());
    }

    /// A batch that could not start goes back to the front of the queue.
    pub(crate) fn requeue(&mut self) {
        let lines = std::mem::take(&mut self.in_flight);
        if !lines.is_empty() && self.pending.is_empty() {
            self.since = Some(Instant::now());
        }
        for item in lines.into_iter().rev() {
            self.pending.push_front(item);
        }
    }

    /// A batch whose job failed outright: its lines stay unanswered.
    pub(crate) fn abandon(&mut self) {
        let lines: Vec<_> = self.in_flight.drain(..).map(|item| item.text).collect();
        self.couldnt.extend(lines);
    }

    pub(crate) fn counts(&self) -> Counts {
        Counts {
            queued: self.pending.len() + self.in_flight.len() + self.handed.len(),
            fixed: self.fixed,
            couldnt: self.couldnt.len(),
        }
    }
}

/// What a finished session leaves on the game page ("Last session").
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Summary {
    pub fixed: usize,
    pub couldnt: Vec<String>,
    /// Lines still waiting when the game closed; the next Translate asks them.
    pub left: usize,
}

/// One play session with Auto fix on.
pub(crate) struct Session {
    pub game: PathBuf,
    pub copy: PathBuf,
    pub source: String,
    pub target: String,
    pub queue: Queue,
    events: play_events::Feed,
    map: Option<usize>,
    issues: Option<crate::diagnostics::PlayIssues>,
    /// A batch that started is waiting for its result.
    pub running: bool,
}

/// What [`Session::absorb`] took in, for the log.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Absorbed {
    pub seen: usize,
    pub area: usize,
    pub runtime_only: usize,
    pub map: Option<usize>,
    /// Answers that arrived for text the plugin could not redraw.
    pub not_redrawn: usize,
}

impl Session {
    /// Keep the events file for the session and start collecting sightings.
    pub(crate) fn start(
        game: &Game,
        copy: &Path,
        source: &str,
        target: &str,
        collector: &Collector,
        log: &mut dyn FnMut(&str),
    ) -> Result<Self> {
        play_events::hold(game, copy)?;
        collector.start_fixes();
        let issues = match crate::diagnostics::PlayIssues::for_game(&game.path, copy) {
            Ok(issues) => Some(issues),
            Err(error) => {
                log(&format!(
                    "Auto fix: runtime-only lines will not be recorded in the issue log: {error:#}"
                ));
                None
            }
        };
        Ok(Self {
            game: game.path.clone(),
            copy: copy.to_path_buf(),
            source: source.to_owned(),
            target: target.to_owned(),
            queue: Queue::default(),
            events: play_events::Feed::new(copy),
            map: None,
            issues,
            running: false,
        })
    }

    /// A session with counts only, no files: the review screenshots and the
    /// game page's tests both need to see a queue without playing a game.
    #[cfg(debug_assertions)]
    pub(crate) fn preview(game: PathBuf, queued: usize, fixed: usize, couldnt: usize) -> Self {
        let mut queue = Queue::default();
        let now = Instant::now();
        for n in 0..queued {
            queue.offer(area_item(format!("preview {n}")), now);
        }
        queue.fixed = fixed;
        queue.couldnt = (0..couldnt)
            .map(|n| format!("preview failed {n}"))
            .collect();
        Self {
            game,
            copy: PathBuf::new(),
            source: "Japanese".into(),
            target: "English".into(),
            queue,
            events: play_events::Feed::new(Path::new("")),
            map: None,
            issues: None,
            running: false,
        }
    }

    /// Read the new signals and queue each line, then its area.
    pub(crate) fn absorb(
        &mut self,
        collector: &Collector,
        now: Instant,
        log: &mut dyn FnMut(&str),
    ) -> Absorbed {
        let mut absorbed = Absorbed::default();
        for event in self.events.read() {
            match event {
                play_events::Event::Map(id) => {
                    self.map = Some(id);
                    absorbed.map = Some(id);
                    for text in collector.map_pending(id) {
                        absorbed.area += usize::from(self.queue.offer(area_item(text), now));
                    }
                }
                play_events::Event::Line(text) => {
                    let area = self.map.map(Area::Map);
                    self.offer_seen(collector, text, false, area, now, &mut absorbed);
                }
                play_events::Event::NotRedrawn { text, draw } => {
                    absorbed.not_redrawn += 1;
                    self.record_not_redrawn(&text, &draw, log);
                }
            }
        }
        for sighting in collector.take_fixes() {
            let area = match (sighting.scene.as_deref(), sighting.map) {
                (Some("Scene_Map") | None, Some(map)) => Some(Area::Map(map)),
                (Some(scene), _) if scene != "Scene_Map" => Some(Area::Scene(scene.to_owned())),
                _ => self.map.map(Area::Map),
            };
            if sighting.runtime_only && !self.queue.offered.contains(&sighting.text) {
                self.record_issue(&sighting, log);
            }
            let text = sighting.text.clone();
            self.offer_seen(
                collector,
                text,
                sighting.runtime_only,
                area,
                now,
                &mut absorbed,
            );
        }
        absorbed
    }

    fn offer_seen(
        &mut self,
        collector: &Collector,
        text: String,
        runtime_only: bool,
        area: Option<Area>,
        now: Instant,
        absorbed: &mut Absorbed,
    ) {
        let item = Item {
            text,
            runtime_only,
            seen: true,
        };
        if !self.queue.offer(item, now) {
            return;
        }
        absorbed.seen += 1;
        absorbed.runtime_only += usize::from(runtime_only);
        if let Some(area) = area {
            for text in collector.area_pending(&area) {
                absorbed.area += usize::from(self.queue.offer(area_item(text), now));
            }
        }
    }

    fn record_not_redrawn(&mut self, text: &str, draw: &str, log: &mut dyn FnMut(&str)) {
        if let Some(issues) = &mut self.issues {
            if let Err(error) = issues.not_redrawn(text, draw, self.map) {
                log(&format!(
                    "Auto fix: could not write the issue log: {error:#}"
                ));
                self.issues = None;
            }
        }
    }

    fn record_issue(&mut self, sighting: &FixSighting, log: &mut dyn FnMut(&str)) {
        if let Some(issues) = &mut self.issues {
            if let Err(error) = issues.runtime_only(sighting) {
                log(&format!(
                    "Auto fix: could not write the issue log: {error:#}"
                ));
                self.issues = None;
            }
        }
    }

    /// End the session; the events file goes unless a Translate still runs.
    pub(crate) fn end(self, translating: bool) -> Summary {
        play_events::release(&self.copy, translating);
        let counts = self.queue.counts();
        Summary {
            fixed: counts.fixed,
            couldnt: self.queue.couldnt,
            left: counts.queued,
        }
    }
}

fn area_item(text: String) -> Item {
    Item {
        text,
        runtime_only: false,
        seen: false,
    }
}

/// A line already tried: the cache holds an unusable or partial answer, or
/// the last run recorded a failure for it.
pub(crate) fn tried(
    cache: &TranslationCache,
    failures: &std::collections::BTreeMap<String, pipeline::editor_outcomes::Outcome>,
    text: &str,
) -> bool {
    cache.get_with_meta(text).is_some() || failures.contains_key(&crate::rpgmaker::text_key(text))
}

/// The lines of a batch: answered already, new, or failed before. Both of
/// the last two go to the selected model; the split only counts retries.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Split {
    /// Already answered by the cache (Translate or the editor got there).
    pub answered: Vec<String>,
    /// Never tried.
    pub fresh: Vec<String>,
    /// Failed before: retried with the same selected model.
    pub retry: Vec<String>,
}

pub(crate) fn split(
    cache: &TranslationCache,
    failures: &std::collections::BTreeMap<String, pipeline::editor_outcomes::Outcome>,
    texts: &[String],
) -> Split {
    let mut out = Split::default();
    for text in texts {
        let (usable, reviewed) = pipeline::assess(cache.get_with_meta(text), text);
        let list = if usable || reviewed {
            &mut out.answered
        } else if tried(cache, failures, text) {
            &mut out.retry
        } else {
            &mut out.fresh
        };
        list.push(text.clone());
    }
    out
}

/// The result of one batch, for the session and the Activity entry.
#[derive(Debug, Default)]
pub(crate) struct BatchResult {
    pub fixed: Vec<String>,
    pub failed: Vec<String>,
    /// Lines that had failed before and were asked again.
    pub retried: usize,
    pub seconds: f64,
}

/// Translate one batch through the normal pipeline and checks. `ctl` carries
/// the working copy as its live copy, so accepted answers reach the live
/// table as soon as each request is checked.
#[allow(clippy::too_many_arguments)]
pub(crate) fn run_batch(
    game: &Game,
    cfg: &Map<String, Value>,
    (source, target): (&str, &str),
    texts: &[String],
    ctl: &Ctl,
    session: Option<crate::flow::TranslationSession<'_>>,
    log: &mut dyn FnMut(&str),
) -> Result<BatchResult> {
    let started = Instant::now();
    let cache = TranslationCache::for_game(&game.path, source, target)?;
    let failures = pipeline::editor_outcomes::load(&game.path, source, target)?;
    let split = split(&cache, &failures, texts);
    drop(cache);
    let pair = (source, target);
    let mut result = BatchResult {
        retried: split.retry.len(),
        ..BatchResult::default()
    };
    // One model does everything: lines that failed before are asked again
    // with the selected model, alongside the new ones.
    let ask: HashSet<String> = split.fresh.iter().chain(&split.retry).cloned().collect();
    if !ask.is_empty() {
        crate::flow::translate_set(game, cfg, pair, &ask, log, ctl, session)?;
    }
    let cache = TranslationCache::for_game(&game.path, source, target)?;
    for text in texts {
        let (usable, reviewed) = pipeline::assess(cache.get_with_meta(text), text);
        if usable || reviewed {
            result.fixed.push(text.clone());
        } else {
            result.failed.push(text.clone());
        }
    }
    result.seconds = started.elapsed().as_secs_f64();
    Ok(result)
}

/// Why Auto fix starts off on this PC, or `None`. The low hardware tier (no
/// dedicated GPU, or one with up to 4 GB) cannot run a game and a Self Host model together.
pub(crate) fn hardware_reason(
    cfg: &Map<String, Value>,
    hardware: Option<&crate::runtime::Hardware>,
) -> Option<&'static str> {
    if !matches!(config::translator(cfg), Ok(config::Translator::Managed(_))) {
        return None;
    }
    let hardware = hardware?;
    let device = hardware.select(crate::runtime::cpu_only(cfg));
    let gpu = device.gpu_index.and_then(|index| hardware.gpus.get(index));
    let low = match gpu {
        Some(gpu) => {
            gpu.kind != crate::runtime::DeviceKind::Discrete
                || gpu.vram_bytes.is_none_or(|bytes| bytes <= 4 << 30)
        }
        None => true,
    };
    low.then_some(
        "This PC can't run the game and the translation model together, so Auto fix starts \
         off. Untranslated text you see is queued for the next Translate.",
    )
}

/// Start the Self Host translator now, so a session's first fix does not
/// wait for the model to load (about 20 s on the desktop). Only when the
/// translator is Self Host and this PC can run the game and the model
/// together ([`hardware_reason`]). Returns the model it warmed, if any.
pub(crate) fn prewarm(
    cfg: &Map<String, Value>,
    (session, hardware): crate::flow::TranslationSession<'_>,
    log: &mut dyn FnMut(&str),
    ctl: &Ctl,
) -> Result<Option<String>> {
    let Ok(config::Translator::Managed(id)) = config::translator(cfg) else {
        return Ok(None);
    };
    if hardware_reason(cfg, Some(hardware)).is_some() {
        return Ok(None);
    }
    let hardware = &hardware.clone().with_preference(cfg);
    crate::flow::ensure_managed_model(cfg, (session, hardware), id, log, ctl)?;
    Ok(Some(crate::flow::translator_name(cfg)))
}

/// Whether Auto fix is on for a game: its own remembered choice, else on for
/// a game with any translation unless the setting or the hardware says no.
pub(crate) fn enabled_for(
    cfg: &Map<String, Value>,
    game_key: &str,
    translated: bool,
    hardware_blocked: bool,
) -> bool {
    if let Some(choice) = cfg
        .get(GAMES_KEY)
        .and_then(|games| games.get(game_key))
        .and_then(Value::as_bool)
    {
        return choice;
    }
    config::get_bool(cfg, DEFAULT_KEY, true) && translated && !hardware_blocked
}

#[cfg(test)]
mod tests;
