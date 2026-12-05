//! The seen list: every line Auto fix has queued and not yet put on screen,
//! saved as it is queued so a crash or a restart loses nothing.
//!
//! An entry leaves the list when its answer is on screen (its live row is
//! written) or when it turns out not to need translating. A line that fails
//! is kept with its tries counted: it gets one more try in a later session
//! or after a model switch, and is dropped after that.
//!
//! [`SeenList`] holds the entries; where they are kept is a [`SeenStore`].
//! In copy mode that is a file next to the coverage queue ([`FileStore`]);
//! in load-time mode it is the translation file's `seen` section
//! (`engine::mvmz::translation_file::TranslationFileStore`). Opening the
//! list in one mode carries over what the other mode's store still holds.

use super::Item;
use anyhow::Result;
use std::path::{Path, PathBuf};

/// How many times a line is asked before it is dropped from the list.
pub(crate) const MAX_TRIES: u32 = 2;

/// The file name, beside the coverage `queue.json`.
pub(crate) use crate::game_store::SEEN_FILE as FILE_NAME;

/// One queued line and how it maps to the game.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct SeenEntry {
    /// The text as seen, or the extracted line queued for its area.
    pub text: String,
    /// The extracted line the drawn text resolved to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// Drawn text that matches no extracted line.
    #[serde(default)]
    pub runtime_only: bool,
    /// The player saw it, rather than it being queued with its area.
    #[serde(default)]
    pub seen: bool,
    /// Times the model was asked and the answer failed the checks.
    #[serde(default)]
    pub tries: u32,
    /// Where the player saw it: the window kind, the scene, the speaker.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shown: Option<super::shown::Shown>,
}

impl SeenEntry {
    pub(crate) fn item(&self) -> Item {
        Item {
            text: self.text.clone(),
            source: self.source.clone(),
            runtime_only: self.runtime_only,
            seen: self.seen,
            shown: self.shown.clone(),
        }
    }

    /// The line kind as the file records it.
    pub(crate) fn mapping(&self) -> &'static str {
        if self.runtime_only {
            "runtime-only"
        } else if self.source.is_some() {
            "pattern"
        } else {
            "extracted"
        }
    }
}

/// How far the last stretch of work got before it stopped, so a paused card
/// comes back as it was.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Stretch {
    pub done: usize,
    pub total: usize,
}

/// What a store holds.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct SeenRecord {
    pub entries: Vec<SeenEntry>,
    pub stretch: Option<Stretch>,
}

/// Where a seen list is kept.
pub(crate) trait SeenStore: Send {
    fn load(&self) -> Result<SeenRecord>;
    fn save(&mut self, record: &SeenRecord) -> Result<()>;
    /// Wait until every save is on disk.
    #[cfg(any(test, feature = "gui-test-support"))]
    fn flush(&self) {}
}

/// A versioned JSON file, written atomically on every change.
pub(crate) struct FileStore {
    path: PathBuf,
}

impl FileStore {
    pub(crate) fn at(path: PathBuf) -> Self {
        Self { path }
    }

    /// The list of one game and pair, in RPGT's data folder.
    pub(crate) fn for_game(game: &Path, source: &str, target: &str) -> Result<Self> {
        Ok(Self::at(crate::game_store::pair_file(
            game, source, target, FILE_NAME,
        )?))
    }
}

impl SeenStore for FileStore {
    fn load(&self) -> Result<SeenRecord> {
        crate::game_store::read_seen(&self.path)
    }

    fn save(&mut self, record: &SeenRecord) -> Result<()> {
        crate::game_store::write_seen(&self.path, record)
    }
}

/// The store a mode uses, and the other mode's.
fn stores(
    game: &Path,
    source: &str,
    target: &str,
    load_time: bool,
) -> Result<(Box<dyn SeenStore>, Box<dyn SeenStore>)> {
    let file: Box<dyn SeenStore> = Box::new(FileStore::for_game(game, source, target)?);
    let translation: Box<dyn SeenStore> = Box::new(
        crate::engine::mvmz::translation_file::TranslationFileStore::for_game(game, source, target),
    );
    Ok(if load_time {
        (translation, file)
    } else {
        (file, translation)
    })
}

/// `record` with the lines only `old` has after its own, keeping the
/// stretch of whichever has one.
fn merged(mut record: SeenRecord, old: SeenRecord) -> SeenRecord {
    for entry in old.entries {
        if !record.entries.iter().any(|kept| kept.text == entry.text) {
            record.entries.push(entry);
        }
    }
    record.stretch = record.stretch.or(old.stretch);
    record
}

/// A list kept in memory only: previews and tests.
#[derive(Default)]
pub(crate) struct MemoryStore;

impl SeenStore for MemoryStore {
    fn load(&self) -> Result<SeenRecord> {
        Ok(SeenRecord::default())
    }

    fn save(&mut self, _: &SeenRecord) -> Result<()> {
        Ok(())
    }
}

/// A store whose saves run on a worker thread, latest record first: a save
/// returns at once, and saves queued while one is written collapse into one.
/// A failed write is returned by the next save. Dropping the store waits for
/// the last write.
pub(crate) struct Background {
    state: std::sync::Arc<(std::sync::Mutex<Pending>, std::sync::Condvar)>,
    worker: Option<std::thread::JoinHandle<()>>,
    /// Loads read the record the worker will write, not the file behind it.
    latest: Option<SeenRecord>,
    loaded: SeenRecord,
}

#[derive(Default)]
struct Pending {
    record: Option<SeenRecord>,
    error: Option<anyhow::Error>,
    writing: bool,
    closed: bool,
}

impl Background {
    pub(crate) fn new(store: Box<dyn SeenStore>) -> Self {
        let loaded = store.load().unwrap_or_default();
        let state = std::sync::Arc::new((
            std::sync::Mutex::new(Pending::default()),
            std::sync::Condvar::new(),
        ));
        let shared = state.clone();
        let worker = Some(
            std::thread::Builder::new()
                .name("seen-list writer".into())
                .spawn(move || write_loop(store, &shared))
                .expect("could not start the seen list writer"),
        );
        Self {
            state,
            worker,
            latest: None,
            loaded,
        }
    }

    #[cfg(any(test, feature = "gui-test-support"))]
    fn wait(&self) {
        let (lock, wake) = &*self.state;
        let mut pending = lock.lock().unwrap_or_else(|error| error.into_inner());
        while pending.record.is_some() || pending.writing {
            pending = wake
                .wait(pending)
                .unwrap_or_else(|error| error.into_inner());
        }
    }
}

fn write_loop(
    mut store: Box<dyn SeenStore>,
    state: &(std::sync::Mutex<Pending>, std::sync::Condvar),
) {
    let (lock, wake) = state;
    let mut pending = lock.lock().unwrap_or_else(|error| error.into_inner());
    loop {
        if let Some(record) = pending.record.take() {
            pending.writing = true;
            drop(pending);
            let result = store.save(&record);
            pending = lock.lock().unwrap_or_else(|error| error.into_inner());
            pending.writing = false;
            pending.error = result.err();
            wake.notify_all();
            continue;
        }
        if pending.closed {
            return;
        }
        pending = wake
            .wait(pending)
            .unwrap_or_else(|error| error.into_inner());
    }
}

impl SeenStore for Background {
    #[cfg(any(test, feature = "gui-test-support"))]
    fn flush(&self) {
        self.wait();
    }

    fn load(&self) -> Result<SeenRecord> {
        Ok(self.latest.clone().unwrap_or_else(|| self.loaded.clone()))
    }

    fn save(&mut self, record: &SeenRecord) -> Result<()> {
        self.latest = Some(record.clone());
        let (lock, wake) = &*self.state;
        let mut pending = lock.lock().unwrap_or_else(|error| error.into_inner());
        pending.record = Some(record.clone());
        let error = pending.error.take();
        wake.notify_all();
        match error {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }
}

impl Drop for Background {
    fn drop(&mut self) {
        {
            let (lock, wake) = &*self.state;
            let mut pending = lock.lock().unwrap_or_else(|error| error.into_inner());
            pending.closed = true;
            wake.notify_all();
        }
        let error = match self.worker.take().map(std::thread::JoinHandle::join) {
            Some(Err(_)) => Some(anyhow::anyhow!("the seen-list writer stopped unexpectedly")),
            _ => self
                .state
                .0
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .error
                .take(),
        };
        if let Some(error) = error {
            let detail = format!("Auto fix: could not save the seen list: {error:#}");
            eprintln!("{detail}");
            crate::activity::problem(
                None,
                crate::activity::Severity::Warning,
                &detail,
                "Some lines may be missing when Auto fix resumes.",
            );
        }
    }
}

/// The seen list of one game and pair.
pub struct SeenList {
    store: Box<dyn SeenStore>,
    entries: Vec<SeenEntry>,
    stretch: Option<Stretch>,
    /// What opening the list took out of it, for the session to report.
    tidied: Option<super::growth::Tidied>,
}

impl Default for SeenList {
    fn default() -> Self {
        Self {
            store: Box::new(MemoryStore),
            entries: Vec::new(),
            stretch: None,
            tidied: None,
        }
    }
}

impl SeenList {
    #[cfg(test)]
    pub(crate) fn open(store: impl SeenStore + 'static) -> Result<Self> {
        let record = store.load()?;
        Ok(Self {
            store: Box::new(store),
            entries: record.entries,
            stretch: record.stretch,
            tidied: None,
        })
    }

    /// The list of one game and pair in the store its mode uses. What the
    /// other mode's store holds moves over, so switching modes keeps it.
    pub fn for_game(game: &Path, source: &str, target: &str, load_time: bool) -> Result<Self> {
        let (active, mut other) = stores(game, source, target, load_time)?;
        let mut list = Self::carried(active, other.as_mut())?;
        // The list is saved on every change while the game plays; the game
        // page changes it on the UI thread, so the writes go to a worker.
        let store = std::mem::replace(&mut list.store, Box::new(MemoryStore));
        list.store = Box::new(Background::new(store));
        Ok(list)
    }

    /// Open `active`, moving into it whatever `other` still holds. Steps
    /// of a growing line and number variants leave the list
    /// ([`super::growth::tidy`]).
    pub(crate) fn carried(
        mut active: Box<dyn SeenStore>,
        other: &mut dyn SeenStore,
    ) -> Result<Self> {
        let mut record = active.load()?;
        let old = other.load()?;
        let moved = !old.entries.is_empty();
        if moved {
            record = merged(record, old);
        }
        let tidied = super::growth::tidy(&mut record.entries);
        if moved || tidied.is_some() {
            active.save(&record)?;
        }
        if moved {
            other.save(&SeenRecord::default())?;
        }
        Ok(Self {
            store: active,
            entries: record.entries,
            stretch: record.stretch,
            tidied,
        })
    }

    /// What opening the list took out of it, once.
    pub(crate) fn take_tidied(&mut self) -> Option<super::growth::Tidied> {
        self.tidied.take()
    }

    /// What a game and pair still has, without holding the list: the line
    /// count and the paused stretch, for the game page.
    pub fn peek(
        game: &Path,
        source: &str,
        target: &str,
        load_time: bool,
    ) -> Result<(usize, Stretch)> {
        let (active, other) = stores(game, source, target, load_time)?;
        let record = merged(active.load()?, other.load()?);
        let left = record.entries.len();
        let done = record.stretch.map_or(0, |stretch| stretch.done);
        Ok((
            left,
            Stretch {
                done,
                total: done + left,
            },
        ))
    }

    pub(crate) fn entries(&self) -> &[SeenEntry] {
        &self.entries
    }

    /// The stretch saved when work last stopped.
    pub(crate) fn stretch(&self) -> Option<Stretch> {
        self.stretch
    }

    /// Keep how far the work got, for the paused card.
    pub(crate) fn set_stretch(&mut self, stretch: Option<Stretch>) -> Result<()> {
        if self.stretch == stretch {
            return Ok(());
        }
        self.stretch = stretch;
        self.save()
    }

    fn save(&mut self) -> Result<()> {
        if self.entries.is_empty() {
            self.stretch = None;
        }
        self.store.save(&SeenRecord {
            entries: self.entries.clone(),
            stretch: self.stretch,
        })
    }

    /// Wait until every change is saved.
    #[cfg(any(test, feature = "gui-test-support"))]
    pub fn flush(&self) {
        self.store.flush();
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Record queued lines. A line already listed keeps its tries and
    /// becomes seen when the player saw it. Saves once for the lot.
    pub fn add(&mut self, items: &[Item]) -> Result<()> {
        let mut changed = false;
        for item in items {
            match self
                .entries
                .iter_mut()
                .find(|entry| entry.text == item.text)
            {
                Some(entry) => {
                    if item.seen && !entry.seen {
                        entry.seen = true;
                        changed = true;
                    }
                    if entry.source.is_none() && item.source.is_some() {
                        entry.source = item.source.clone();
                        changed = true;
                    }
                    if entry.shown.is_none() && item.shown.is_some() {
                        entry.shown = item.shown.clone();
                        changed = true;
                    }
                }
                None => {
                    self.entries.push(SeenEntry {
                        text: item.text.clone(),
                        source: item.source.clone(),
                        runtime_only: item.runtime_only,
                        seen: item.seen,
                        tries: 0,
                        shown: item.shown.clone(),
                    });
                    changed = true;
                }
            }
        }
        if changed {
            self.save()?;
        }
        Ok(())
    }

    /// A batch's outcome: lines on screen or not needing translation leave;
    /// failed lines count a try, and those out of tries leave too. Returns
    /// the lines dropped after their last try.
    pub(crate) fn settle(&mut self, done: &[String], failed: &[String]) -> Result<Vec<String>> {
        let before = self.entries.clone();
        self.entries.retain(|entry| !done.contains(&entry.text));
        let mut dropped = Vec::new();
        for entry in &mut self.entries {
            if failed.contains(&entry.text) {
                entry.tries += 1;
                if entry.tries >= MAX_TRIES {
                    dropped.push(entry.text.clone());
                }
            }
        }
        self.entries.retain(|entry| !dropped.contains(&entry.text));
        if self.entries != before {
            self.save()?;
        }
        Ok(dropped)
    }

    /// Take lines out that turned out to be steps of a longer line.
    pub(crate) fn remove(&mut self, texts: &[String]) -> Result<()> {
        let before = self.entries.len();
        self.entries.retain(|entry| !texts.contains(&entry.text));
        if self.entries.len() != before {
            self.save()?;
        }
        Ok(())
    }

    /// Empty the list ("Forget these lines").
    pub fn clear(&mut self) -> Result<()> {
        self.entries.clear();
        self.save()
    }
}
