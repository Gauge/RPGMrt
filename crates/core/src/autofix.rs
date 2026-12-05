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
pub(crate) mod growth;
pub(crate) mod plan;
mod play_io;
mod publish;
pub(crate) use crate::engine::mvmz::resolve;
pub mod seen;
use crate::engine::mvmz::shown;

use crate::cache::TranslationCache;
use crate::config;
use crate::config::Settings;
use crate::detect::Game;
use crate::engine::mvmz::{areas::Area, play_events};
use crate::observe::{Collector, FixSighting};
use crate::pipeline::{self, Ctl};
use anyhow::Result;
use std::collections::{BTreeMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// A trickle (less than one request's worth) waits this long after its
/// first line for more to join it.
pub(crate) const BATCH_WAIT: Duration = Duration::from_secs(2);

/// A drawn-only line that is still growing is held until it has not grown
/// for this long. The monitor reports a growing line about every 250 ms
/// (its poll) and the collector reads its feed every 300 ms, so steps of one
/// line reach Auto fix up to about 550 ms apart.
pub(crate) const SETTLE: Duration = Duration::from_millis(700);

/// A line released after it settled is still taken back while it waits,
/// when a longer step of it arrives within this time (a pause in the text).
const TAKE_BACK: Duration = Duration::from_secs(5);

/// The skip code for a number variant of a line already queued.
pub(crate) const NUMBER_VARIANT: &str = "number_variant";

/// How much one Auto fix batch carries: as many requests as the server has
/// slots, each within the model's lines and characters per request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shape {
    pub slots: usize,
    /// Lines per request.
    pub lines: usize,
    /// Characters per request.
    pub chars: usize,
}

impl Default for Shape {
    fn default() -> Self {
        Self {
            slots: 1,
            lines: 8,
            chars: 1600,
        }
    }
}

impl Shape {
    /// The shape for the selected translator: a Self Host model's profile and
    /// its server's slots (one until it is running), or a connection's batch
    /// settings and parallel requests.
    pub fn for_translator(
        cfg: &Settings,
        session: Option<&crate::runtime::ManagedSession>,
    ) -> Self {
        let count = |value: Option<i64>, default: i64| value.unwrap_or(default).max(1) as usize;
        match config::translator(cfg) {
            Ok(config::Translator::Managed(id)) => {
                let Some(profile) = crate::runtime::catalogue_model(id)
                    .ok()
                    .and_then(|entry| crate::runtime::prompt_profile(&entry.prompt_profile).ok())
                else {
                    return Self::default();
                };
                Self {
                    slots: session
                        .and_then(|session| session.active_slots(id))
                        .unwrap_or(1)
                        .max(1),
                    lines: profile.batch_strings.max(1),
                    chars: profile.batch_chars.max(1),
                }
            }
            _ => Self {
                slots: count(
                    cfg.translation.parallel_requests,
                    crate::runtime::request_defaults().endpoint_parallel_requests,
                ),
                lines: count(
                    cfg.translation.batch_strings,
                    crate::runtime::request_defaults().endpoint_batch_strings,
                ),
                chars: count(
                    cfg.translation.batch_chars,
                    crate::runtime::request_defaults().endpoint_batch_chars,
                ),
            },
        }
    }

    /// How many of `lines`, from the front, fill at most [`Shape::slots`]
    /// requests. At least one line.
    fn take(&self, lines: impl IntoIterator<Item = usize>) -> usize {
        let (mut requests, mut in_request, mut chars, mut taken) = (1, 0, 0, 0);
        for length in lines {
            if in_request > 0 && (in_request >= self.lines || chars + length > self.chars) {
                if requests == self.slots {
                    break;
                }
                requests += 1;
                in_request = 0;
                chars = 0;
            }
            in_request += 1;
            chars += length;
            taken += 1;
        }
        taken
    }

    /// Whether `lines` fill one request: a backlog, sent without a wait.
    fn one_request(&self, lines: impl IntoIterator<Item = usize>) -> bool {
        let (mut count, mut chars) = (0, 0);
        for length in lines {
            count += 1;
            chars += length;
            if count >= self.lines || chars >= self.chars {
                return true;
            }
        }
        false
    }
}

/// The config key for "Auto fix by default" (Settings → Playing games).
pub const DEFAULT_KEY: &str = "auto_fix_default";

/// One line Auto fix will ask for.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    /// The text as seen, or the extracted line queued for its area.
    pub text: String,
    /// The extracted line the screen monitor resolved a drawn text to.
    pub source: Option<String>,
    pub runtime_only: bool,
    /// The line the player saw, rather than one from its area.
    pub seen: bool,
    /// Where it was drawn, for the translator; on-screen lines only.
    pub shown: Option<shown::Shown>,
}

/// The counts the game page shows: "Auto fix: N queued · N fixed · N couldn't".
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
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
pub struct Queue {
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
    screen_done: usize,
    screen_waiting: usize,
    screen_failures: HashSet<String>,
    /// Lines offered since the last [`Queue::take_added`], for the seen list.
    added: Vec<Item>,
    /// The size of the next batch.
    shape: Shape,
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
            self.screen_waiting += 1;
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

    /// Size the next batch for the translator's slots and request limits.
    pub fn set_shape(&mut self, shape: Shape) {
        self.shape = shape;
    }

    /// One background job at a time. A backlog of one request's worth or
    /// more goes at once; a trickle waits [`BATCH_WAIT`] after its first
    /// line for more to join it.
    pub(crate) fn ready(&self, now: Instant) -> bool {
        self.in_flight.is_empty()
            && !self.pending.is_empty()
            && (self.shape.one_request(self.lengths())
                || self
                    .since
                    .is_some_and(|since| now.duration_since(since) >= BATCH_WAIT))
    }

    fn lengths(&self) -> impl Iterator<Item = usize> + '_ {
        self.pending.iter().map(|item| item.text.chars().count())
    }

    /// The next batch from the front of the queue (seen lines first): up to
    /// one request per server slot.
    pub fn take_batch(&mut self) -> Vec<Item> {
        let count = self.shape.take(self.lengths());
        self.in_flight = self.pending.drain(..count).collect();
        // The rest of a queued area goes in the next round without a wait.
        self.since = (!self.pending.is_empty()).then(|| Instant::now() - BATCH_WAIT);
        self.in_flight.clone()
    }

    /// While Translate runs, its queue does the work: extracted lines move to
    /// the front of it. Runtime-only lines wait for Auto fix's own turn.
    pub fn hand_to_translate(&mut self) -> Vec<String> {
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
    pub fn translate_ended(&mut self, now: Instant) {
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
            if self.screen_failures.remove(&item.text) {
                self.screen_done = self.screen_done.saturating_sub(1);
            }
        }
        self.offer(item, now)
    }

    /// Take a waiting line out of the queue: a longer step of it arrived.
    /// It stays offered, so it is not queued again. False when it is not
    /// waiting (a batch has it already).
    pub(crate) fn withdraw(&mut self, text: &str) -> bool {
        let Some(at) = self.pending.iter().position(|item| item.text == text) else {
            return false;
        };
        if self.pending.remove(at).is_some_and(|item| item.seen) {
            self.screen_waiting -= 1;
        }
        self.added.retain(|item| item.text != text);
        if self.pending.is_empty() {
            self.since = None;
        }
        true
    }

    fn is_waiting(&self, text: &str) -> bool {
        self.pending
            .iter()
            .chain(&self.in_flight)
            .chain(&self.handed)
            .any(|item| item.text == text)
    }

    /// The extracted lines a running Translate holds for Auto fix.
    pub fn handed(&self) -> &[Item] {
        &self.handed
    }

    /// Drop every waiting line ("Forget these lines"). A batch in flight
    /// still reports back.
    pub(crate) fn forget(&mut self) {
        for item in self.pending.drain(..).chain(self.handed.drain(..)) {
            self.screen_waiting -= usize::from(item.seen);
            self.offered.remove(&item.text);
        }
        self.since = None;
    }

    pub(crate) fn finish(&mut self, result: &BatchResult) {
        self.done += self.in_flight.len();
        for item in self.in_flight.iter().filter(|item| item.seen) {
            self.screen_done += 1;
            self.screen_waiting -= 1;
            if result.failed.contains(&item.text) {
                self.screen_failures.insert(item.text.clone());
            }
        }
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
    pub fn requeue(&mut self) {
        let lines = std::mem::take(&mut self.in_flight);
        if !lines.is_empty() && self.pending.is_empty() {
            self.since = Some(Instant::now());
        }
        for item in lines.into_iter().rev() {
            self.pending.push_front(item);
        }
    }

    /// A batch whose job failed outright: its lines stay unanswered.
    /// Returns them.
    pub(crate) fn abandon(&mut self) -> Vec<String> {
        for item in self.in_flight.iter().filter(|item| item.seen) {
            self.screen_done += 1;
            self.screen_waiting -= 1;
            self.screen_failures.insert(item.text.clone());
        }
        let lines: Vec<_> = self.in_flight.drain(..).map(|item| item.text).collect();
        self.done += lines.len();
        self.couldnt.extend(lines.iter().cloned());
        lines
    }

    pub fn counts(&self) -> Counts {
        Counts {
            queued: self.pending.len() + self.in_flight.len() + self.handed.len(),
            fixed: self.fixed,
            couldnt: self.couldnt.len(),
        }
    }
}

/// What a finished session leaves on the game page ("Last session").
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Summary {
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
pub struct Session {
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
    play_io: Option<play_io::PlayIo>,
    map: Option<usize>,
    map_place: Option<(usize, String)>,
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
    /// Drawn-only lines held while they may still grow.
    growing: Vec<Growing>,
    /// Lines released from `growing` lately, by where they were drawn.
    released: Vec<(String, String, Instant)>,
    /// The number families of drawn-only lines queued.
    families: HashSet<String>,
}

/// A drawn-only line held until it stops growing.
struct Growing {
    /// The window or draw target, scene and map it was drawn in.
    target: String,
    item: Item,
    area: Option<Area>,
    at: Instant,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Tally {
    done: usize,
    screen_done: usize,
    fixed: usize,
    couldnt: usize,
}

/// What the progress card shows for a session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Progress {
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
    pub lines_per_minute: Option<usize>,
    pub sections: pipeline::Sections,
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
pub struct Absorbed {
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
    pub fn progress_started(&self) -> Instant {
        self.started
    }
    /// Keep the events file for the session and start collecting sightings.
    /// The lines left in the seen list from earlier go first.
    pub fn start(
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
    /// even after RPGT restarts. It works through the seen list.
    pub fn resume(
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
        let mut seen = match seen::SeenList::for_game(&game.path, source, target, load_time) {
            Ok(seen) => seen,
            Err(error) => {
                log(&format!(
                    "Auto fix: could not read the seen list, so this session keeps it in memory: {error:#}"
                ));
                seen::SeenList::default()
            }
        };
        let tidied = seen.take_tidied();
        let mut session = Self::with_list(game.path.clone(), copy, source, target, seen);
        session.carried = session.seen.stretch().map_or(0, |stretch| stretch.done);
        session.queue_seen_list();
        if let Some(tidied) = tidied {
            log(&format!(
                "Auto fix: the seen list went from {} to {} lines ({} steps of a longer line, {} number variants)",
                tidied.before, tidied.after, tidied.steps, tidied.numbers
            ));
            crate::activity::emit(Some(&crate::activity::GameRef::from(game)), || {
                crate::activity::ActivityKind::Gameplay(
                    crate::activity::GameplayEvent::AutoFixSeenTidied {
                        before: tidied.before,
                        after: tidied.after,
                        steps: tidied.steps,
                        numbers: tidied.numbers,
                    },
                )
            });
        }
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
            play_io: None,
            map: None,
            map_place: None,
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
            growing: Vec::new(),
            released: Vec::new(),
            families: HashSet::new(),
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
            if item.runtime_only {
                self.families.extend(growth::number_family(&item.text));
            }
            self.queue.offer(item, now);
        }
        self.queue.take_added();
    }

    /// The game started (again): collect its signals. A session finishing
    /// lines from before carries on as a play session.
    pub fn attach(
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

    /// The workbench calls this on the start worker before handing a play
    /// session to the frame. CLI callers can still drive the feed directly.
    pub fn background_play_io(&mut self) {
        if let Some(feed) = self.events.take() {
            self.play_io = Some(play_io::PlayIo::start(
                feed,
                self.issues.take(),
                self.game.clone(),
                self.source.clone(),
                self.target.clone(),
            ));
        }
    }

    /// The game closed. The events file goes unless a Translate still runs;
    /// the lines left are finished with the game closed. Returns whether
    /// any are left.
    pub fn game_closed(&mut self, translating: bool) -> bool {
        self.release_growing(None, None, &mut Absorbed::default());
        self.record_added(&mut |_| {});
        if let Some(io) = self.play_io.take() {
            io.finish(&self.copy, translating);
        } else if self.events.take().is_some() {
            play_events::release(&self.copy, translating);
        }
        self.issues = None;
        self.map = None;
        self.map_place = None;
        self.restart_tally();
        self.queue.counts().queued > 0
    }

    pub fn playing(&self) -> bool {
        self.events.is_some() || self.play_io.is_some()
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
            screen_done: self.queue.screen_done,
            fixed: counts.fixed,
            couldnt: counts.couldnt,
        }
    }

    /// Stop asking the model. A batch out finishes first.
    pub fn stop(&mut self, log: &mut dyn FnMut(&str)) {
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

    pub fn resume_work(&mut self) {
        self.stopped = false;
        self.frozen = None;
        if self.queue.since.is_none() && !self.queue.pending.is_empty() {
            self.queue.since = Some(Instant::now() - BATCH_WAIT);
        }
    }

    /// Whether the session still has lines to do.
    pub fn has_lines(&self) -> bool {
        self.queue.counts().queued > 0 || self.running || !self.growing.is_empty()
    }

    /// A batch whose job failed outright: its lines count a try in the seen
    /// list, so they are marked failed and get one more try. Returns the
    /// lines dropped after their last try.
    pub fn abandon_batch(&mut self) -> Result<Vec<String>> {
        self.running = false;
        let lines = self.queue.abandon();
        let dropped = self.seen.settle(&[], &lines)?;
        self.dropped.extend(dropped.iter().cloned());
        Ok(dropped)
    }

    /// A batch may start now.
    pub fn ready(&self, now: Instant) -> bool {
        !self.stopped && !self.running && self.queue.ready(now)
    }

    pub fn progress(&self, now: Instant) -> Progress {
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
        let processed = tally.done.saturating_sub(self.base.done);
        let done = processed + self.carried;
        use pipeline::Section::{Area, OnScreen};
        let mut sections = pipeline::Sections::with_sections([OnScreen, Area]);
        let screen_done =
            (tally.screen_done.saturating_sub(self.base.screen_done) + self.carried).min(done);
        let screen_left = self.queue.screen_waiting;
        sections.count(OnScreen).done = screen_done;
        sections.count(OnScreen).total = screen_done + screen_left;
        sections.count(Area).done = done - screen_done;
        sections.count(Area).total = done - screen_done + left.saturating_sub(screen_left);
        let elapsed = now.saturating_duration_since(self.started);
        let speed =
            (processed > 0 && !elapsed.is_zero()).then(|| processed as f64 / elapsed.as_secs_f64());
        if !self.stopped {
            let current = self
                .queue
                .in_flight
                .first()
                .or_else(|| self.queue.pending.front())
                .or_else(|| self.queue.handed.first());
            if let Some(item) = current {
                sections.work(
                    if item.seen { OnScreen } else { Area },
                    self.areas
                        .first()
                        .map(|area| match (area, &self.map_place) {
                            (crate::autofix::Area::Map(id), Some((map, place))) if id == map => {
                                place.clone()
                            }
                            _ => area_words(area),
                        }),
                    speed,
                );
            }
        }
        Progress {
            done,
            total: done + left,
            fixed: tally.fixed.saturating_sub(self.base.fixed),
            couldnt: tally.couldnt.saturating_sub(self.base.couldnt),
            left,
            finishing: !self.playing(),
            stopped: self.stopped,
            lines_per_minute: speed.map(|speed| (speed * 60.0).round() as usize),
            sections,
        }
    }

    /// A batch came back: lines on screen or not needing translation leave
    /// the seen list, failed lines count a try. Returns the lines dropped
    /// after their last try.
    pub fn finish_batch(&mut self, result: &BatchResult) -> Result<Vec<String>> {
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
    pub fn retry_failed(&mut self) -> usize {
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
    pub fn forget(&mut self) -> Result<()> {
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
    pub fn preview(game: PathBuf, queued: usize, fixed: usize, couldnt: usize) -> Self {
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
    pub fn preview_state(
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
            screen_done: 0,
            fixed: base.1,
            couldnt: base.2,
        };
        self.started = Instant::now()
            .checked_sub(elapsed)
            .unwrap_or_else(Instant::now);
        self.areas = areas.to_vec();
        self.frozen = stopped.then(|| self.live_progress(Instant::now()));
    }

    /// Preview helper: finished screen work and a named map.
    #[cfg(debug_assertions)]
    pub fn preview_place(&mut self, id: usize, name: &str, screen_done: usize) {
        self.map_place = Some((id, name.to_owned()));
        self.queue.screen_done = screen_done;
    }

    /// Preview helper: lines seen after the card was staged.
    #[cfg(debug_assertions)]
    pub fn preview_offer(&mut self, count: usize) {
        let now = Instant::now();
        for n in 0..count {
            self.queue
                .offer(area_item(format!("preview later {n}")), now);
        }
        self.queue.take_added();
    }

    /// Preview helper: lines a running Translate holds for Auto fix.
    #[cfg(debug_assertions)]
    pub fn preview_handed(&mut self) {
        self.queue.hand_to_translate();
    }

    /// Read the new signals and queue each line, then its area.
    pub fn absorb(
        &mut self,
        collector: &Collector,
        now: Instant,
        log: &mut dyn FnMut(&str),
    ) -> Absorbed {
        let mut absorbed = Absorbed::default();
        // Operations the load-time plugin skipped go to the issue log.
        if (self.issues.is_some() || self.play_io.as_ref().is_some_and(|io| io.has_issues))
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
        let events = if let Some(io) = &mut self.play_io {
            let (events, place) = io.poll(log);
            if place.is_some() {
                self.map_place = place;
            }
            events
        } else {
            self.events
                .as_mut()
                .map(play_events::Feed::read)
                .unwrap_or_default()
        };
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
                    let target = format!("message|{:?}", self.map);
                    self.take_in(
                        Some(collector),
                        &target,
                        Item {
                            text,
                            source: None,
                            runtime_only,
                            seen: true,
                            shown: Some(shown::Shown {
                                kind: Some("message".into()),
                                ..shown::Shown::default()
                            }),
                        },
                        area,
                        now,
                        &mut absorbed,
                        log,
                    );
                }
                play_events::Event::NotRedrawn { text, draw } => {
                    absorbed.not_redrawn += 1;
                    self.record_not_redrawn(&text, &draw, log);
                }
            }
        }
        let sightings = if self.play_io.is_some() {
            collector.try_take_fixes()
        } else {
            collector.take_fixes()
        };
        self.take_sightings(Some(collector), sightings, now, &mut absorbed, log);
        absorbed
    }

    /// [`Session::absorb`], then the held lines as if they had settled:
    /// tests that do not exercise growing lines.
    #[cfg(test)]
    pub(crate) fn absorb_settled(
        &mut self,
        collector: &Collector,
        log: &mut dyn FnMut(&str),
    ) -> Absorbed {
        let now = Instant::now();
        let mut absorbed = self.absorb(collector, now, log);
        self.release_growing(Some(collector), None, &mut absorbed);
        self.record_added(log);
        absorbed
    }

    /// Queue the monitor's sightings. Drawn-only lines are held while they
    /// grow ([`SETTLE`]); the ones that settled are queued here.
    pub(crate) fn take_sightings(
        &mut self,
        collector: Option<&Collector>,
        sightings: Vec<FixSighting>,
        now: Instant,
        absorbed: &mut Absorbed,
        log: &mut dyn FnMut(&str),
    ) {
        for sighting in sightings {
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
            // Where it was drawn: the window or draw owner, without the
            // position, which moves as centred text grows.
            let owner = sighting.whence.split(" at ").next().unwrap_or_default();
            let target = format!("{owner}|{:?}|{:?}", sighting.scene, sighting.map);
            let item = Item {
                text,
                source,
                runtime_only: sighting.runtime_only,
                seen: true,
                shown: shown::Shown::of(
                    &sighting.whence,
                    sighting.scene.as_deref(),
                    sighting.speaker.as_deref(),
                ),
            };
            self.take_in(collector, &target, item, area, now, absorbed, log);
        }
        self.release_growing(collector, Some(now), absorbed);
        self.record_added(log);
    }

    /// One seen line. A drawn-only line is held while it may grow; a line
    /// that grows a held one replaces it, and one that grows a line released
    /// lately takes that line back from the queue.
    #[allow(clippy::too_many_arguments)]
    fn take_in(
        &mut self,
        collector: Option<&Collector>,
        target: &str,
        item: Item,
        area: Option<Area>,
        now: Instant,
        absorbed: &mut Absorbed,
        log: &mut dyn FnMut(&str),
    ) {
        // The held steps this line completes are not lines of their own.
        self.growing
            .retain(|held| held.target != target || !growth::grown(&held.item.text, &item.text));
        let earlier: Vec<String> = self
            .released
            .iter()
            .filter(|(at, text, when)| {
                at == target
                    && now.saturating_duration_since(*when) <= TAKE_BACK
                    && growth::grown(text, &item.text)
            })
            .map(|(_, text, _)| text.clone())
            .collect();
        if !earlier.is_empty() {
            let withdrawn: Vec<String> = earlier
                .into_iter()
                .filter(|text| self.queue.withdraw(text))
                .collect();
            self.released
                .retain(|(_, text, _)| !withdrawn.contains(text));
            for text in &withdrawn {
                if let Some(family) = growth::number_family(text) {
                    self.families.remove(&family);
                }
            }
            if let Err(error) = self.seen.remove(&withdrawn) {
                log(&format!(
                    "Auto fix: could not save the seen list: {error:#}"
                ));
            }
        }
        if !item.runtime_only || self.queue.offered.contains(&item.text) {
            self.offer_seen(collector, item, area, now, absorbed);
            return;
        }
        if self
            .growing
            .iter()
            .any(|held| held.target == target && held.item.text == item.text)
        {
            return;
        }
        self.growing.push(Growing {
            target: target.to_owned(),
            item,
            area,
            at: now,
        });
    }

    /// Queue the held lines that stopped growing by `now`, or all of them.
    fn release_growing(
        &mut self,
        collector: Option<&Collector>,
        now: Option<Instant>,
        absorbed: &mut Absorbed,
    ) {
        let settled =
            |held: &Growing| now.is_none_or(|now| now.saturating_duration_since(held.at) >= SETTLE);
        let (ready, waiting): (Vec<_>, Vec<_>) = std::mem::take(&mut self.growing)
            .into_iter()
            .partition(settled);
        self.growing = waiting;
        let stamp = now.unwrap_or_else(Instant::now);
        self.released
            .retain(|(_, _, when)| stamp.saturating_duration_since(*when) <= TAKE_BACK);
        for held in ready {
            let text = held.item.text.clone();
            if self.offer_seen(collector, held.item, held.area, stamp, absorbed) {
                self.released.push((held.target, text, stamp));
            }
        }
    }

    /// How a batch would take a reported line, once the session's scan is
    /// read; `None` before that.
    fn line_kind(&self, text: &str) -> Option<plan::Kind> {
        let scan = self.scan.current()?;
        let backstop = true;
        let planner = plan::Planner::new(&scan, &[], (&self.source, &self.target), backstop);
        Some(planner.kind(text))
    }

    /// Queue a seen line, then its area. A drawn-only line in the number
    /// family of one already queued is not: that line's numeric row covers
    /// it. Returns whether the line was queued.
    fn offer_seen(
        &mut self,
        collector: Option<&Collector>,
        item: Item,
        area: Option<Area>,
        now: Instant,
        absorbed: &mut Absorbed,
    ) -> bool {
        let runtime_only = item.runtime_only;
        let family = runtime_only
            .then(|| growth::number_family(&item.text))
            .flatten();
        if let Some(family) = &family {
            if self.families.contains(family) && !self.queue.offered.contains(&item.text) {
                self.queue.offered.insert(item.text);
                self.queue.skip(NUMBER_VARIANT);
                absorbed.skipped += 1;
                return false;
            }
        }
        if !self.queue.offer(item, now) {
            return false;
        }
        self.families.extend(family);
        absorbed.seen += 1;
        absorbed.runtime_only += usize::from(runtime_only);
        if let Some(area) = area {
            self.note_area(&area);
            for text in collector.map(|c| c.area_pending(&area)).unwrap_or_default() {
                absorbed.area += usize::from(self.queue.offer(area_item(text), now));
            }
        }
        true
    }

    fn record_not_redrawn(&mut self, text: &str, draw: &str, log: &mut dyn FnMut(&str)) {
        if let Some(io) = &self.play_io {
            io.not_redrawn(text, draw, self.map);
        } else if let Some(issues) = &mut self.issues {
            if let Err(error) = issues.not_redrawn(text, draw, self.map) {
                log(&format!(
                    "Auto fix: could not write the issue log: {error:#}"
                ));
                self.issues = None;
            }
        }
    }

    fn record_issue(&mut self, sighting: &FixSighting, log: &mut dyn FnMut(&str)) {
        if let Some(io) = &self.play_io {
            io.runtime_only(sighting);
        } else if let Some(issues) = &mut self.issues {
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
    pub fn end(mut self, translating: bool, log: &mut dyn FnMut(&str)) -> Summary {
        self.release_growing(None, None, &mut Absorbed::default());
        self.record_added(log);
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
        shown: None,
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
pub struct BatchResult {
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
    /// Requests sent to the model, re-asks included.
    pub requests: usize,
    /// The most requests in flight at once.
    pub slots: usize,
}

/// Translate one batch through the normal pipeline and checks, then put
/// every answered line on screen. `ctl` carries the working copy as its live
/// copy, and the session's scan.
#[allow(clippy::too_many_arguments)]
pub fn run_batch(
    game: &Game,
    cfg: &Settings,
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
    let plan::Selected {
        planned,
        ask,
        retried,
        skipped,
        not_needed,
    } = planner.select(items, &cache, &locations, &failures);
    drop(locations);
    drop(cache);
    let mut result = BatchResult {
        asked: ask.len(),
        retried,
        skipped,
        not_needed,
        ..BatchResult::default()
    };
    let live_from = ctl
        .live_copy
        .as_ref()
        .map(|copy| crate::game_store::LiveCursor::at_end(copy));
    let mut sent = HashSet::new();
    if !ask.is_empty() {
        // Where the player saw each line, for its prompt.
        let mut shown = std::collections::HashMap::new();
        for (item, _, line) in &planned {
            if let Some(place) = &item.shown {
                shown.entry(line.clone()).or_insert_with(|| place.clone());
            }
        }
        ctl.set_shown(shown);
        let asking = Instant::now();
        // One model does everything: lines that failed before are asked
        // again with the selected model, alongside the new ones.
        let stats = crate::flow::translate_set(game, &chosen, pair, &ask, log, &ctl, session);
        ctl.set_shown(std::collections::HashMap::new());
        let stats = stats?;
        result.translate_seconds = asking.elapsed().as_secs_f64();
        if let Some(summary) = &stats.summary {
            result.requests = summary.calls.saturating_sub(summary.preflight_calls);
            result.slots = summary.parallelism;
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
    publish::Fixes {
        game,
        cfg: &chosen,
        ctl: &ctl,
        extraction: &scan.ex,
        planner: &planner,
    }
    .run(
        &cache,
        &locations,
        &planned,
        live_from,
        &sent,
        &mut result,
        log,
    )?;
    result.seconds = started.elapsed().as_secs_f64();
    Ok(result)
}

/// Why Auto fix starts off on this PC, or `None`. The low hardware tier (no
/// dedicated GPU, or one with up to 4 GB) cannot run a game and a Self Host model together.
pub fn hardware_reason(
    cfg: &Settings,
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
pub fn prewarm(
    cfg: &Settings,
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
pub fn enabled_for(
    cfg: &Settings,
    game_key: &str,
    translated: bool,
    hardware_blocked: bool,
) -> bool {
    if let Some(choice) = cfg.game(game_key).and_then(|game| game.auto_fix) {
        return choice;
    }
    cfg.playing.auto_fix_default.unwrap_or(true) && translated && !hardware_blocked
}

#[cfg(test)]
mod tests;
