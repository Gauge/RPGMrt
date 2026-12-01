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

pub mod explain;
pub(crate) mod plan;
pub(crate) mod resolve;
pub(crate) mod seen;

use crate::cache::TranslationCache;
use crate::config::{self, Map, Value};
use crate::detect::Game;
use crate::engine::mvmz::{areas::Area, play_events};
use crate::observe::{Collector, FixSighting};
use crate::pipeline::{self, Ctl};
use anyhow::Result;
use std::collections::{BTreeMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;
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
    /// The text as seen, or the extracted line queued for its area.
    pub text: String,
    /// The extracted line the screen monitor resolved a drawn text to.
    pub source: Option<String>,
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

/// Lines Auto fix saw but did not ask, by reason code ([`plan::Skip`] and
/// the batch's own reasons). Never part of "couldn't".
pub(crate) type Skipped = BTreeMap<String, usize>;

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
    /// Lines not asked this session, by reason.
    skipped: Skipped,
    /// Lines that left the queue: answered, failed or not needed.
    done: usize,
    /// Lines offered since the last [`Queue::take_added`], for the seen list.
    added: Vec<Item>,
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
        self.added.push(item.clone());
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
        let texts = extracted
            .iter()
            .map(|item| item.source.clone().unwrap_or_else(|| item.text.clone()))
            .collect();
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

    /// The lines offered since the last call, for the seen list.
    pub(crate) fn take_added(&mut self) -> Vec<Item> {
        std::mem::take(&mut self.added)
    }

    /// Offer a line that failed earlier this session once more (after a
    /// model switch). False when it is already waiting.
    pub(crate) fn retry(&mut self, item: Item, now: Instant) -> bool {
        if self.is_waiting(&item.text) {
            return false;
        }
        self.offered.remove(&item.text);
        if let Some(at) = self.couldnt.iter().position(|text| *text == item.text) {
            self.couldnt.remove(at);
            self.done = self.done.saturating_sub(1);
        }
        self.offer(item, now)
    }

    fn is_waiting(&self, text: &str) -> bool {
        self.pending
            .iter()
            .chain(&self.in_flight)
            .chain(&self.handed)
            .any(|item| item.text == text)
    }

    /// The extracted lines a running Translate holds for Auto fix.
    pub(crate) fn handed(&self) -> &[Item] {
        &self.handed
    }

    /// Drop every waiting line ("Forget these lines"). A batch in flight
    /// still reports back.
    pub(crate) fn forget(&mut self) {
        for item in self.pending.drain(..).chain(self.handed.drain(..)) {
            self.offered.remove(&item.text);
        }
        self.since = None;
    }

    pub(crate) fn finish(&mut self, result: &BatchResult) {
        self.done += self.in_flight.len();
        self.in_flight.clear();
        self.fixed += result.fixed.len();
        self.couldnt.extend(result.failed.iter().cloned());
        self.skip_all(&result.skipped);
    }

    /// Count lines that are not asked.
    pub(crate) fn skip(&mut self, reason: &str) {
        *self.skipped.entry(reason.to_owned()).or_default() += 1;
    }

    fn skip_all(&mut self, skipped: &Skipped) {
        for (reason, count) in skipped {
            *self.skipped.entry(reason.clone()).or_default() += count;
        }
    }

    pub(crate) fn skipped(&self) -> &Skipped {
        &self.skipped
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
        self.done += lines.len();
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
    /// Lines seen but not asked, by reason.
    pub skipped: Skipped,
    /// Lines still in the seen list when the session ended; the next
    /// session asks them first.
    pub left: usize,
    /// Lines dropped from the seen list after their last try.
    pub dropped: Vec<String>,
    /// The session ended by finishing its lines with the game closed.
    pub finished: bool,
}

/// One Auto fix run: a play session, the lines it finishes after the game
/// closes, or a Continue with the game closed.
pub(crate) struct Session {
    pub game: PathBuf,
    pub copy: PathBuf,
    pub source: String,
    pub target: String,
    pub queue: Queue,
    /// Every queued line not yet on screen, saved as it is queued.
    pub seen: seen::SeenList,
    /// The game's scan, read once for the session and reused by each batch.
    pub scan: Arc<pipeline::scan_memo::ScanMemo>,
    /// The game's signals; none while the game is closed.
    events: Option<play_events::Feed>,
    map: Option<usize>,
    issues: Option<crate::diagnostics::PlayIssues>,
    /// A batch that started is waiting for its result.
    pub running: bool,
    /// Stop was pressed: no new requests until Continue.
    pub stopped: bool,
    /// When this stretch of work began, and the counts it began from: the
    /// card counts from here, and a closed game starts a new stretch.
    started: Instant,
    base: Tally,
    /// The maps and menus the latest lines came from, newest first.
    areas: Vec<Area>,
    /// Lines dropped after their last try.
    dropped: Vec<String>,
    /// Lines an earlier stretch did before it stopped (a Continue after the
    /// game closed carries on from there).
    carried: usize,
    /// The card as it was when Stop was pressed: it stays still while
    /// stopped, though the monitor keeps adding lines.
    frozen: Option<Progress>,
    /// When the load-time plugin's log was last read for mismatches.
    mismatches_read: Option<Instant>,
    /// The issue-log read of the load-time log, run on a worker so the game
    /// page never waits on it: whether one runs, and its last error.
    mismatches: Arc<std::sync::Mutex<Mismatches>>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Tally {
    done: usize,
    fixed: usize,
    couldnt: usize,
}

/// What the progress card shows for a session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Progress {
    /// Lines done in this stretch, of `total` (done plus waiting).
    pub done: usize,
    pub total: usize,
    pub fixed: usize,
    pub couldnt: usize,
    /// Lines waiting in the queue.
    pub left: usize,
    /// The game is closed: the seen lines are being finished.
    pub finishing: bool,
    pub stopped: bool,
    pub elapsed: Duration,
    /// Where the latest lines came from, as words ("this map and the item menu").
    pub areas: String,
}

impl Progress {
    /// "about 2 min left", once a line is done.
    pub(crate) fn estimate(&self) -> Option<String> {
        if self.done == 0 || self.stopped || self.left == 0 {
            return None;
        }
        let per_line = self.elapsed.as_secs_f64() / self.done as f64;
        let minutes = (per_line * self.left as f64 / 60.0).ceil().max(1.0) as u64;
        Some(format!("about {minutes} min left"))
    }
}

/// How the card names an area.
pub(crate) fn area_words(area: &Area) -> String {
    match area {
        Area::Map(_) => "this map".into(),
        Area::Scene(scene) => match scene.as_str() {
            "Scene_Item" => "the item menu".into(),
            "Scene_Skill" => "the skill menu".into(),
            "Scene_Equip" => "the equipment menu".into(),
            "Scene_Status" => "the status menu".into(),
            "Scene_Options" => "the options".into(),
            "Scene_Save" | "Scene_Load" => "the save menu".into(),
            "Scene_Shop" => "the shop".into(),
            "Scene_Battle" => "the battle".into(),
            "Scene_Menu" => "the main menu".into(),
            "Scene_Title" => "the title screen".into(),
            "Scene_GameEnd" => "the game end menu".into(),
            _ => "a menu".into(),
        },
    }
}

/// The background read of the load-time log's mismatches.
#[derive(Default)]
struct Mismatches {
    running: bool,
    error: Option<String>,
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
    /// Reported lines that cannot be asked (not in the source language).
    pub skipped: usize,
}

impl Session {
    /// Keep the events file for the session and start collecting sightings.
    /// The lines left in the seen list from earlier go first.
    pub(crate) fn start(
        game: &Game,
        copy: &Path,
        (source, target): (&str, &str),
        load_time: bool,
        collector: &Collector,
        log: &mut dyn FnMut(&str),
    ) -> Result<Self> {
        let mut session = Self::closed(game, copy, source, target, load_time, log);
        session.attach(game, collector, log)?;
        Ok(session)
    }

    /// A session with the game closed: Continue after the game has gone,
    /// even after RPGMrt restarts. It works through the seen list.
    pub(crate) fn resume(
        game: &Game,
        copy: &Path,
        (source, target): (&str, &str),
        load_time: bool,
        log: &mut dyn FnMut(&str),
    ) -> Self {
        Self::closed(game, copy, source, target, load_time, log)
    }

    fn closed(
        game: &Game,
        copy: &Path,
        source: &str,
        target: &str,
        load_time: bool,
        log: &mut dyn FnMut(&str),
    ) -> Self {
        let seen = match seen::SeenList::for_game(&game.path, source, target, load_time) {
            Ok(seen) => seen,
            Err(error) => {
                log(&format!(
                    "Auto fix: could not read the seen list, so this session keeps it in memory: {error:#}"
                ));
                seen::SeenList::default()
            }
        };
        let mut session = Self::with_list(game.path.clone(), copy, source, target, seen);
        session.carried = session.seen.stretch().map_or(0, |stretch| stretch.done);
        session.queue_seen_list();
        session
    }

    fn with_list(
        game: PathBuf,
        copy: &Path,
        source: &str,
        target: &str,
        seen: seen::SeenList,
    ) -> Self {
        Self {
            game,
            copy: copy.to_path_buf(),
            source: source.to_owned(),
            target: target.to_owned(),
            queue: Queue::default(),
            seen,
            scan: Arc::default(),
            events: None,
            map: None,
            issues: None,
            running: false,
            stopped: false,
            started: Instant::now(),
            base: Tally::default(),
            areas: Vec::new(),
            dropped: Vec::new(),
            carried: 0,
            frozen: None,
            mismatches_read: None,
            mismatches: Arc::default(),
        }
    }

    /// A session over a given seen list, with no game files: tests.
    #[cfg(test)]
    pub(crate) fn over(game: PathBuf, copy: &Path, seen: seen::SeenList) -> Self {
        let mut session = Self::with_list(game, copy, "Japanese", "English", seen);
        session.carried = session.seen.stretch().map_or(0, |stretch| stretch.done);
        session.queue_seen_list();
        session
    }

    /// Queue what the seen list still holds, ahead of anything new.
    fn queue_seen_list(&mut self) {
        let now = Instant::now() - BATCH_WAIT;
        let items: Vec<_> = self
            .seen
            .entries()
            .iter()
            .map(seen::SeenEntry::item)
            .collect();
        for item in items {
            self.queue.offer(item, now);
        }
        self.queue.take_added();
    }

    /// The game started (again): collect its signals. A session finishing
    /// lines from before carries on as a play session.
    pub(crate) fn attach(
        &mut self,
        game: &Game,
        collector: &Collector,
        log: &mut dyn FnMut(&str),
    ) -> Result<()> {
        play_events::hold(game, &self.copy)?;
        collector.start_fixes();
        // The screen monitor read the game when it started; that scan serves
        // the session's batches until the files change.
        collector.seed_scan(&self.scan);
        self.issues = match crate::diagnostics::PlayIssues::for_game(&game.path, &self.copy) {
            Ok(issues) => Some(issues),
            Err(error) => {
                log(&format!(
                    "Auto fix: runtime-only lines will not be recorded in the issue log: {error:#}"
                ));
                None
            }
        };
        self.events = Some(play_events::Feed::new(&self.copy));
        self.restart_tally();
        Ok(())
    }

    /// The game closed. The events file goes unless a Translate still runs;
    /// the lines left are finished with the game closed. Returns whether
    /// any are left.
    pub(crate) fn game_closed(&mut self, translating: bool) -> bool {
        if self.events.take().is_some() {
            play_events::release(&self.copy, translating);
        }
        self.issues = None;
        self.map = None;
        self.restart_tally();
        self.queue.counts().queued > 0
    }

    pub(crate) fn playing(&self) -> bool {
        self.events.is_some()
    }

    fn restart_tally(&mut self) {
        self.started = Instant::now();
        self.base = self.tally();
        self.carried = 0;
        if self.frozen.is_some() {
            self.frozen = Some(self.live_progress(Instant::now()));
        }
    }

    fn tally(&self) -> Tally {
        let counts = self.queue.counts();
        Tally {
            done: self.queue.done,
            fixed: counts.fixed,
            couldnt: counts.couldnt,
        }
    }

    /// Stop asking the model. A batch out finishes first.
    pub(crate) fn stop(&mut self, log: &mut dyn FnMut(&str)) {
        self.stopped = true;
        let progress = self.live_progress(Instant::now());
        self.save_stretch(&progress, log);
        self.frozen = Some(progress);
    }

    fn save_stretch(&mut self, progress: &Progress, log: &mut dyn FnMut(&str)) {
        let stretch = seen::Stretch {
            done: progress.done,
            total: progress.total,
        };
        if let Err(error) = self.seen.set_stretch(Some(stretch)) {
            log(&format!(
                "Auto fix: could not save the seen list: {error:#}"
            ));
        }
    }

    pub(crate) fn resume_work(&mut self) {
        self.stopped = false;
        self.frozen = None;
        if self.queue.since.is_none() && !self.queue.pending.is_empty() {
            self.queue.since = Some(Instant::now() - BATCH_WAIT);
        }
    }

    /// Whether the session still has lines to do.
    pub(crate) fn has_lines(&self) -> bool {
        self.queue.counts().queued > 0 || self.running
    }

    /// A batch may start now.
    pub(crate) fn ready(&self, now: Instant) -> bool {
        !self.stopped && !self.running && self.queue.ready(now)
    }

    pub(crate) fn progress(&self, now: Instant) -> Progress {
        match &self.frozen {
            Some(frozen) => Progress {
                finishing: !self.playing(),
                ..frozen.clone()
            },
            None => self.live_progress(now),
        }
    }

    fn live_progress(&self, now: Instant) -> Progress {
        let tally = self.tally();
        let left = self.queue.counts().queued;
        let done = tally.done.saturating_sub(self.base.done) + self.carried;
        let areas = match self.areas.as_slice() {
            [] => String::new(),
            [one] => area_words(one),
            [first, second, ..] => format!("{} and {}", area_words(first), area_words(second)),
        };
        Progress {
            done,
            total: done + left,
            fixed: tally.fixed.saturating_sub(self.base.fixed),
            couldnt: tally.couldnt.saturating_sub(self.base.couldnt),
            left,
            finishing: !self.playing(),
            stopped: self.stopped,
            elapsed: now.duration_since(self.started),
            areas,
        }
    }

    /// A batch came back: lines on screen or not needing translation leave
    /// the seen list, failed lines count a try. Returns the lines dropped
    /// after their last try.
    pub(crate) fn finish_batch(&mut self, result: &BatchResult) -> Result<Vec<String>> {
        self.running = false;
        self.queue.finish(result);
        let done: Vec<_> = result
            .fixed
            .iter()
            .chain(&result.not_needed)
            .cloned()
            .collect();
        let dropped = self.seen.settle(&done, &result.failed)?;
        self.dropped.extend(dropped.iter().cloned());
        if self.frozen.is_some() {
            // The batch that was out when Stop was pressed has landed.
            self.frozen = Some(self.live_progress(Instant::now()));
        }
        Ok(dropped)
    }

    /// The model changed: lines that failed once get their one more try now.
    pub(crate) fn retry_failed(&mut self) -> usize {
        let now = Instant::now();
        let failed: Vec<_> = self
            .seen
            .entries()
            .iter()
            .filter(|entry| entry.tries > 0)
            .map(seen::SeenEntry::item)
            .collect();
        let mut queued = 0;
        for item in failed {
            queued += usize::from(self.queue.retry(item, now));
        }
        self.queue.take_added();
        queued
    }

    /// "Forget these lines": empty the seen list and the queue.
    pub(crate) fn forget(&mut self) -> Result<()> {
        self.queue.forget();
        self.seen.clear()
    }

    /// Save the lines queued since the last call.
    fn record_added(&mut self, log: &mut dyn FnMut(&str)) {
        let added = self.queue.take_added();
        if added.is_empty() {
            return;
        }
        if let Err(error) = self.seen.add(&added) {
            log(&format!(
                "Auto fix: could not save the seen list: {error:#}"
            ));
        }
    }

    fn note_area(&mut self, area: &Area) {
        self.areas.retain(|known| known != area);
        self.areas.insert(0, area.clone());
        self.areas.truncate(2);
    }

    /// A session with counts only, no files: the review screenshots and the
    /// game page's tests both need to see a queue without playing a game.
    #[cfg(debug_assertions)]
    pub(crate) fn preview(game: PathBuf, queued: usize, fixed: usize, couldnt: usize) -> Self {
        let mut session = Self::with_list(
            game,
            Path::new(""),
            "Japanese",
            "English",
            seen::SeenList::default(),
        );
        let now = Instant::now();
        for n in 0..queued {
            session.queue.offer(area_item(format!("preview {n}")), now);
        }
        session.queue.take_added();
        session.queue.fixed = fixed;
        session.queue.couldnt = (0..couldnt)
            .map(|n| format!("preview failed {n}"))
            .collect();
        session.queue.done = fixed + couldnt;
        session.events = Some(play_events::Feed::new(Path::new("")));
        session
    }

    /// Preview helpers: the screenshots stage each card state.
    #[cfg(debug_assertions)]
    pub(crate) fn preview_state(
        &mut self,
        finishing: bool,
        stopped: bool,
        base: (usize, usize, usize),
        elapsed: Duration,
        areas: &[Area],
    ) {
        if finishing {
            self.events = None;
        }
        self.stopped = stopped;
        self.base = Tally {
            done: base.0,
            fixed: base.1,
            couldnt: base.2,
        };
        self.started = Instant::now()
            .checked_sub(elapsed)
            .unwrap_or_else(Instant::now);
        self.areas = areas.to_vec();
        self.frozen = stopped.then(|| self.live_progress(Instant::now()));
    }

    /// Preview helper: lines seen after the card was staged.
    #[cfg(debug_assertions)]
    pub(crate) fn preview_offer(&mut self, count: usize) {
        let now = Instant::now();
        for n in 0..count {
            self.queue
                .offer(area_item(format!("preview later {n}")), now);
        }
        self.queue.take_added();
    }

    /// Preview helper: lines a running Translate holds for Auto fix.
    #[cfg(debug_assertions)]
    pub(crate) fn preview_handed(&mut self) {
        self.queue.hand_to_translate();
    }

    /// Read the new signals and queue each line, then its area.
    pub(crate) fn absorb(
        &mut self,
        collector: &Collector,
        now: Instant,
        log: &mut dyn FnMut(&str),
    ) -> Absorbed {
        let mut absorbed = Absorbed::default();
        // Operations the load-time plugin skipped go to the issue log.
        if self.issues.is_some()
            && self
                .mismatches_read
                .is_none_or(|at| now.saturating_duration_since(at) >= Duration::from_secs(5))
        {
            self.mismatches_read = Some(now);
            let mut state = self
                .mismatches
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            if let Some(error) = state.error.take() {
                log(&format!("Auto fix: could not write the issue log: {error}"));
            }
            if !state.running {
                state.running = true;
                let shared = self.mismatches.clone();
                let (game, copy) = (self.game.clone(), self.copy.clone());
                let spawned = std::thread::Builder::new()
                    .name("issue log reader".into())
                    .spawn(move || {
                        let result =
                            crate::engine::mvmz::translation_file::report_mismatches(&game, &copy);
                        let mut state = shared.lock().unwrap_or_else(|error| error.into_inner());
                        state.running = false;
                        if let Err(error) = result {
                            state.error = Some(format!("{error:#}"));
                        }
                    });
                if spawned.is_err() {
                    state.running = false;
                }
            }
        }
        let events = self
            .events
            .as_mut()
            .map(play_events::Feed::read)
            .unwrap_or_default();
        for event in events {
            match event {
                play_events::Event::Map(id) => {
                    self.map = Some(id);
                    absorbed.map = Some(id);
                    self.note_area(&Area::Map(id));
                    for text in collector.map_pending(id) {
                        absorbed.area += usize::from(self.queue.offer(area_item(text), now));
                    }
                }
                play_events::Event::Line(text) => {
                    // The plugin reports every message line drawn without a
                    // live row, translated ones included.
                    let runtime_only = match self.line_kind(&text) {
                        Some(plan::Kind::Skip(skip)) => {
                            if self.queue.offered.insert(text) {
                                self.queue.skip(skip.code());
                                absorbed.skipped += 1;
                            }
                            continue;
                        }
                        Some(plan::Kind::Runtime(_)) => true,
                        _ => false,
                    };
                    let area = self.map.map(Area::Map);
                    self.offer_seen(
                        collector,
                        text,
                        None,
                        runtime_only,
                        area,
                        now,
                        &mut absorbed,
                    );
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
            let (text, source) = match sighting.drawn.clone() {
                Some(drawn) => (drawn, Some(sighting.text.clone())),
                None => (sighting.text.clone(), None),
            };
            self.offer_seen(
                collector,
                text,
                source,
                sighting.runtime_only,
                area,
                now,
                &mut absorbed,
            );
        }
        self.record_added(log);
        absorbed
    }

    /// How a batch would take a reported line, once the session's scan is
    /// read; `None` before that.
    fn line_kind(&self, text: &str) -> Option<plan::Kind> {
        let scan = self.scan.current()?;
        let backstop = true;
        let planner = plan::Planner::new(&scan, &[], (&self.source, &self.target), backstop);
        Some(planner.kind(text))
    }

    #[allow(clippy::too_many_arguments)]
    fn offer_seen(
        &mut self,
        collector: &Collector,
        text: String,
        source: Option<String>,
        runtime_only: bool,
        area: Option<Area>,
        now: Instant,
        absorbed: &mut Absorbed,
    ) {
        let item = Item {
            text,
            source,
            runtime_only,
            seen: true,
        };
        if !self.queue.offer(item, now) {
            return;
        }
        absorbed.seen += 1;
        absorbed.runtime_only += usize::from(runtime_only);
        if let Some(area) = area {
            self.note_area(&area);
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
    /// What is still queued stays in the seen list for the next session.
    pub(crate) fn end(mut self, translating: bool, log: &mut dyn FnMut(&str)) -> Summary {
        let finished = !self.playing() && !self.stopped && !self.has_lines();
        let progress = self.progress(Instant::now());
        if !self.seen.is_empty() {
            self.save_stretch(&progress, log);
        }
        self.game_closed(translating);
        let counts = self.queue.counts();
        Summary {
            fixed: counts.fixed,
            skipped: self.queue.skipped().clone(),
            couldnt: self.queue.couldnt,
            left: self.seen.len().max(counts.queued),
            dropped: self.dropped,
            finished,
        }
    }
}

fn area_item(text: String) -> Item {
    Item {
        text,
        source: None,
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

/// The result of one batch, for the session and the Activity entry.
#[derive(Debug, Default)]
pub(crate) struct BatchResult {
    /// Lines answered whose live rows are in the live table: on screen.
    pub fixed: Vec<String>,
    /// Lines asked whose answers failed the checks.
    pub failed: Vec<String>,
    /// Lines not asked, or answered with no row to show them, by reason.
    pub skipped: Skipped,
    /// Lines that need nothing more: not to be translated, kept as the
    /// original on purpose, or answered with no row to show. They leave the
    /// seen list with the fixed ones.
    pub not_needed: Vec<String>,
    /// Distinct sources sent to the model.
    pub asked: usize,
    /// Lines that had failed before and were asked again.
    pub retried: usize,
    pub seconds: f64,
    /// The part of `seconds` spent in the translation run (model included).
    pub translate_seconds: f64,
}

/// Why an answered line is not counted as fixed.
const NO_LIVE_ROW: &str = "no_live_row";
const NO_LIVE_TABLE: &str = "no_live_table";
/// The answer keeps the original on purpose (a name the glossary keeps).
const KEPT_ORIGINAL: &str = "kept_original";
/// A line handed to the translation run that it did not send. Never
/// expected: the planner and the pipeline select the same lines.
const NOT_SENT: &str = "not_sent";

/// The rows a live table holds, as their JSON text.
fn live_table_rows(copy: &Path, from: u64) -> (u64, HashSet<String>) {
    use std::io::{Read, Seek};
    let path = copy.join(crate::engine::mvmz::textfit::LIVE_TABLE);
    let Ok(mut file) = std::fs::File::open(&path) else {
        return (0, HashSet::new());
    };
    let length = file.metadata().map_or(0, |meta| meta.len());
    let mut bytes = Vec::new();
    if from <= length && file.seek(std::io::SeekFrom::Start(from)).is_ok() {
        let _ = file.read_to_end(&mut bytes);
    }
    let rows = String::from_utf8_lossy(&bytes)
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .map(|row| row.to_string())
        .collect();
    (length, rows)
}

/// Translate one batch through the normal pipeline and checks, then put
/// every answered line on screen. `ctl` carries the working copy as its live
/// copy, and the session's scan.
#[allow(clippy::too_many_arguments)]
pub(crate) fn run_batch(
    game: &Game,
    cfg: &Map<String, Value>,
    (source, target): (&str, &str),
    items: &[Item],
    ctl: &Ctl,
    session: Option<crate::flow::TranslationSession<'_>>,
    log: &mut dyn FnMut(&str),
) -> Result<BatchResult> {
    let started = Instant::now();
    let pair = (source, target);
    let mut ctl = ctl.clone();
    let memo = ctl.scan.get_or_insert_with(Arc::default).clone();
    let mut chosen = cfg.clone();
    chosen.insert("source_language".into(), source.into());
    chosen.insert("target_language".into(), target.into());
    let (scan, reused) = pipeline::session_scan(game, &chosen, &ctl, &memo)?;
    if !reused {
        log("Auto fix: read the game for this play session");
    }
    let lookahead = pipeline::session_lookahead(game, &chosen, &scan, pair);
    let backstop = crate::engine::mvmz::textfit::backstop_enabled(&chosen);
    let planner = plan::Planner::new(&scan, lookahead, pair, backstop);
    let cache = TranslationCache::for_game(&game.path, source, target)?;
    let failures = pipeline::editor_outcomes::load(&game.path, source, target)?;
    let locations = plan::locations(game, &scan, &cache, pair);
    let mut result = BatchResult::default();
    let mut planned = Vec::new();
    let mut ask = HashSet::new();
    let mut retried = HashSet::new();
    for item in items {
        let kind = planner.kind_of(item);
        if let plan::Kind::Skip(skip) = kind {
            *result.skipped.entry(skip.code().into()).or_default() += 1;
            result.not_needed.push(item.text.clone());
            continue;
        }
        let line = kind
            .source()
            .expect("a planned line has a source")
            .to_owned();
        match planner.state(&kind, &cache, &locations, &failures) {
            plan::State::Answered => {}
            plan::State::Retry => {
                retried.insert(line.clone());
                ask.insert(line.clone());
            }
            plan::State::Fresh => {
                ask.insert(line.clone());
            }
        }
        planned.push((item, kind, line));
    }
    drop(locations);
    drop(cache);
    result.asked = ask.len();
    result.retried = retried.len();
    let live_from = ctl
        .live_copy
        .as_ref()
        .map_or(0, |copy| live_table_rows(copy, u64::MAX).0);
    let mut sent = HashSet::new();
    if !ask.is_empty() {
        let asking = Instant::now();
        // One model does everything: lines that failed before are asked
        // again with the selected model, alongside the new ones.
        let stats = crate::flow::translate_set(game, &chosen, pair, &ask, log, &ctl, session)?;
        result.translate_seconds = asking.elapsed().as_secs_f64();
        if let Some(summary) = &stats.summary {
            log(&format!(
                "Auto fix: {} requests in {:.2} s ({:.2} s starting the model, {:.2} s checking it)",
                summary.calls + summary.preflight_calls,
                summary.seconds,
                summary.connect_seconds,
                summary.preflight_seconds
            ));
        }
        sent.extend(stats.failed);
        sent.extend(stats.partial);
        sent.extend(stats.refused);
    }
    let cache = TranslationCache::for_game(&game.path, source, target)?;
    let locations = plan::locations(game, &scan, &cache, pair);
    // Rows the translation run published already are not written twice.
    let mut written = ctl
        .live_copy
        .as_ref()
        .map(|copy| live_table_rows(copy, live_from).1)
        .unwrap_or_default();
    let mut rows = Vec::new();
    for (item, kind, line) in &planned {
        if planner.answered(kind, &cache, &locations) {
            let answer = cache
                .get_with_meta(line)
                .map(|(answer, _)| answer.to_owned())
                .unwrap_or_default();
            let line_rows = plan::rows_for(kind, &answer);
            let reason = if answer.trim() == line.trim() {
                Some(KEPT_ORIGINAL)
            } else if line_rows.is_empty() {
                Some(NO_LIVE_ROW)
            } else if ctl.live_copy.is_none() {
                Some(NO_LIVE_TABLE)
            } else {
                None
            };
            if let Some(reason) = reason {
                *result.skipped.entry(reason.into()).or_default() += 1;
                if reason != NO_LIVE_TABLE {
                    result.not_needed.push(item.text.clone());
                }
                continue;
            }
            for row in line_rows {
                if written.insert(row.to_string()) {
                    rows.push(row);
                }
            }
            result.fixed.push(item.text.clone());
        } else if sent.contains(line) {
            result.failed.push(item.text.clone());
        } else {
            *result.skipped.entry(NOT_SENT.into()).or_default() += 1;
        }
    }
    if let Some(copy) = &ctl.live_copy {
        let answered = planned
            .iter()
            .filter(|(item, _, _)| result.fixed.contains(&item.text))
            .map(|(_, _, line)| line.as_str())
            .collect();
        crate::engine::mvmz::translation_file::publish_live(
            game, &chosen, copy, &scan.ex, &cache, &answered, &rows, log,
        )?;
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
