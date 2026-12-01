//! One scan of a game per play session.
//!
//! Auto fix runs a small batch every few seconds while the game is played.
//! Each batch goes through the normal pipeline, which starts by reading every
//! data file and plugin of the original game. That scan does not change while
//! the game runs, so a [`ScanMemo`] keeps the first one and hands a copy to
//! every later batch. A fingerprint of the files the scan reads (and of the
//! settings that steer it) decides when it must be read again.

use crate::detect::Game;
use crate::engine::mvmz::lookahead::Candidate;
use crate::extract::Extraction;
use serde_json::{Map, Value};
use std::hash::{Hash, Hasher};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

/// The settings [`crate::engine::mvmz`]'s scan reads, besides the pair.
const SCAN_KEYS: &[&str] = &[
    "translate_plugin_sources",
    "translate_plugin_params",
    "translate_script_literals",
    "display_sinks",
    "never_sinks",
    "plugin_commands",
    "display_variables",
];

/// Folders whose files no scan reads: images, sound, video, fonts, saves.
const SKIPPED_DIRS: &[&str] = &[
    "img", "audio", "movies", "fonts", "effects", "locales", "save", "icon",
];

/// Files a scan can read: data, plugins and the text files plugins load.
const SCANNED_EXTENSIONS: &[&str] = &[
    "json", "js", "txt", "csv", "tsv", "yaml", "yml", "xml", "ini",
];

/// One finished scan.
pub(crate) struct Scan {
    fingerprint: u64,
    pub(crate) ex: Extraction<'static>,
    /// The lookahead candidates that are not extracted lines, for the pair
    /// in the fingerprint. Computed on first use.
    lookahead: OnceLock<Vec<Candidate>>,
    /// Drawn text back to the extracted line it came from.
    pub(crate) resolver: crate::autofix::resolve::Resolver,
    /// Each location's scene group, read on first use.
    groups: OnceLock<Vec<crate::engine::mvmz::scenes::Group>>,
}

impl Scan {
    pub(crate) fn new(fingerprint: u64, ex: Extraction<'static>) -> Self {
        Self {
            fingerprint,
            resolver: crate::autofix::resolve::Resolver::new(ex.unique.iter().map(String::as_str)),
            ex,
            lookahead: OnceLock::new(),
            groups: OnceLock::new(),
        }
    }

    pub(crate) fn groups(
        &self,
        game: &Game,
    ) -> anyhow::Result<&[crate::engine::mvmz::scenes::Group]> {
        if let Some(groups) = self.groups.get() {
            return Ok(groups);
        }
        let groups = crate::improve::scene::groups(game, &self.ex)?;
        Ok(self.groups.get_or_init(|| groups))
    }

    pub(crate) fn lookahead(&self, compute: impl FnOnce() -> Vec<Candidate>) -> &[Candidate] {
        self.lookahead.get_or_init(compute)
    }
}

/// The scan a play session reuses. Shared by the session's batches.
///
/// `scan` is only held to swap or clone the `Arc`, never while the game is
/// read: the game page asks for [`ScanMemo::current`] on the UI thread while a
/// batch may be scanning on a worker. `building` keeps two workers from
/// scanning at once.
#[derive(Default)]
pub(crate) struct ScanMemo {
    scan: Mutex<Option<Arc<Scan>>>,
    building: Mutex<()>,
    extractions: AtomicUsize,
}

impl ScanMemo {
    /// The session's scan, or a new one when the files or settings changed.
    /// Returns the scan and whether it was reused.
    pub(crate) fn get_or_scan(
        &self,
        game: &Game,
        cfg: &Map<String, Value>,
        scan: impl FnOnce() -> anyhow::Result<Extraction<'static>>,
    ) -> anyhow::Result<(Arc<Scan>, bool)> {
        let _building = self
            .building
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let fingerprint = fingerprint(game, cfg);
        if let Some(scan) = self
            .current()
            .filter(|scan| scan.fingerprint == fingerprint)
        {
            return Ok((scan, true));
        }
        let ex = scan()?;
        self.extractions.fetch_add(1, Ordering::Relaxed);
        let scan = Arc::new(Scan::new(fingerprint, ex));
        *self.scan.lock().unwrap_or_else(|error| error.into_inner()) = Some(scan.clone());
        Ok((scan, false))
    }

    /// Start from a scan made elsewhere this session (the screen monitor's).
    pub(crate) fn seed(&self, scan: Arc<Scan>) {
        let mut held = self.scan.lock().unwrap_or_else(|error| error.into_inner());
        if held.is_none() {
            *held = Some(scan);
        }
    }

    /// The session's scan, if one was made. Never reads the game and never
    /// waits for a scan in progress: safe on the UI thread.
    pub(crate) fn current(&self) -> Option<Arc<Scan>> {
        self.scan
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone()
    }

    /// How many times this memo read the game.
    #[cfg(test)]
    pub(crate) fn extractions(&self) -> usize {
        self.extractions.load(Ordering::Relaxed)
    }
}

/// Files RPGMrt itself writes into a game folder: the translation file and
/// its backup, its plugins, logs, live tables and monitor feeds. None of them
/// is game data a scan reads, and they change while the game is played.
fn written_by_rpgmrt(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.starts_with("rpgmrt")
        || lower.starts_with(".rpgmrt")
        || lower.starts_with("translatortextfit")
        || lower.ends_with(".bak")
}

thread_local! {
    static WALKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// How many folder walks this thread has made: tests assert the UI thread
/// makes none.
#[cfg(test)]
pub(crate) fn walks_on_this_thread() -> usize {
    WALKS.with(std::cell::Cell::get)
}

/// The scan's inputs: every file it can read, by size and modification time,
/// the settings above and the language pair. Files RPGMrt writes are left
/// out, so its own writes during play never make the scan stale.
pub(crate) fn fingerprint(game: &Game, cfg: &Map<String, Value>) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    for key in SCAN_KEYS
        .iter()
        .chain(&["source_language", "target_language"])
    {
        key.hash(&mut hasher);
        cfg.get(*key).map(Value::to_string).hash(&mut hasher);
    }
    let mut files = Vec::new();
    walk(&game.path, &game.path, &mut files);
    files.sort();
    files.hash(&mut hasher);
    // A source detected and saved later also changes the scan.
    crate::flow::game_source_language(cfg, None, &game.path)
        .ok()
        .flatten()
        .hash(&mut hasher);
    hasher.finish()
}

fn walk(root: &Path, dir: &Path, out: &mut Vec<(String, u64, u128)>) {
    WALKS.with(|walks| walks.set(walks.get() + 1));
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if written_by_rpgmrt(&name) {
            continue;
        }
        if kind.is_dir() {
            if !SKIPPED_DIRS
                .iter()
                .any(|skip| name.eq_ignore_ascii_case(skip))
            {
                walk(root, &path, out);
            }
            continue;
        }
        let scanned = path
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| {
                SCANNED_EXTENSIONS
                    .iter()
                    .any(|known| extension.eq_ignore_ascii_case(known))
            });
        if !scanned {
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        let modified = meta
            .modified()
            .ok()
            .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |time| time.as_nanos());
        let relative = path.strip_prefix(root).unwrap_or(&path);
        out.push((
            relative.to_string_lossy().into_owned(),
            meta.len(),
            modified,
        ));
    }
}

/// The scan settings of a run whose scan the session already holds: the
/// run never reads the game, so nothing loads the plugins for it.
pub(crate) struct Reused;

impl crate::engine::ScanCfg for Reused {
    fn classify_script_literals(&mut self) {}
    fn scan_file(&self, _game: &Game, _file: &str, _ex: &mut Extraction) {}
    fn finish_scan(&self, _game: &Game, _ex: &mut Extraction) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    struct NoAssets;
    impl crate::engine::AssetIndex for NoAssets {
        fn is_asset(&self, _value: &str) -> bool {
            false
        }
    }
    static NO_ASSETS: NoAssets = NoAssets;

    fn empty() -> Extraction<'static> {
        Extraction::new(&NO_ASSETS)
    }

    fn fixture(name: &str) -> Game {
        let root =
            std::env::temp_dir().join(format!("rpgmrt-scan-memo-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("data")).unwrap();
        std::fs::create_dir_all(root.join("js/plugins")).unwrap();
        std::fs::write(root.join("js/rmmz_core.js"), "// synthetic MZ core").unwrap();
        std::fs::write(root.join("js/plugins.js"), "var $plugins = [];").unwrap();
        std::fs::write(root.join("data/Map001.json"), r#"{"events":[]}"#).unwrap();
        Game::detect(root.to_str().unwrap()).unwrap()
    }

    #[test]
    fn files_rpgmrt_writes_during_play_keep_the_session_scan() {
        let game = fixture("writes");
        let cfg = Map::new();
        let memo = ScanMemo::default();
        let (_, reused) = memo.get_or_scan(&game, &cfg, || Ok(empty())).unwrap();
        assert!(!reused);
        // The translation file, its backup, the live table, the monitor feed
        // and RPGMrt's own plugins, written beside the game while it plays.
        for name in [
            "rpgmrt-translation.japanese-english.json",
            "rpgmrt-translation.japanese-english.json.bak",
            "rpgmrt-live.jsonl",
            "rpgmrt-observe.jsonl",
            ".rpgmrt-observe-active",
            "js/plugins/TranslatorTextFit.js",
            "js/plugins/RPGMrtLoadTime.js",
        ] {
            std::fs::write(game.path.join(name), "{}").unwrap();
        }
        std::fs::create_dir_all(game.path.join("save")).unwrap();
        std::fs::write(game.path.join("save/file1.rpgsave"), "x").unwrap();
        // A live write rewrites the translation file again.
        std::thread::sleep(Duration::from_millis(20));
        std::fs::write(
            game.path.join("rpgmrt-translation.japanese-english.json"),
            r#"{"live": [1]}"#,
        )
        .unwrap();
        let (_, reused) = memo.get_or_scan(&game, &cfg, || Ok(empty())).unwrap();
        assert!(reused, "a live write must not make the scan stale");
        assert_eq!(memo.extractions(), 1);
        // A changed data file still does.
        std::fs::write(game.path.join("data/Map001.json"), r#"{"events":[null]}"#).unwrap();
        let (_, reused) = memo.get_or_scan(&game, &cfg, || Ok(empty())).unwrap();
        assert!(!reused);
        assert_eq!(memo.extractions(), 2);
        let _ = std::fs::remove_dir_all(&game.path);
    }

    #[test]
    fn the_ui_side_never_walks_or_waits_for_a_scan() {
        let game = fixture("current");
        let cfg = Map::new();
        let memo = Arc::new(ScanMemo::default());
        memo.get_or_scan(&game, &cfg, || Ok(empty())).unwrap();
        // A data file changes; the next batch's scan is slow.
        std::fs::write(game.path.join("data/Map001.json"), r#"{"events":[null]}"#).unwrap();
        let (started_tx, started) = std::sync::mpsc::channel();
        let (release, release_rx) = std::sync::mpsc::channel::<()>();
        let worker = {
            let (memo, cfg) = (memo.clone(), cfg.clone());
            let path = game.path.to_str().unwrap().to_owned();
            std::thread::spawn(move || {
                let game = Game::detect(&path).unwrap();
                memo.get_or_scan(&game, &cfg, || {
                    started_tx.send(()).unwrap();
                    release_rx.recv().unwrap();
                    Ok(empty())
                })
                .unwrap();
            })
        };
        started.recv().unwrap();
        // The UI side, on a thread of its own so a wait fails the test
        // instead of hanging it.
        let (done_tx, done) = std::sync::mpsc::channel();
        {
            let memo = memo.clone();
            std::thread::spawn(move || {
                let at = Instant::now();
                let served = (0..100).all(|_| memo.current().is_some());
                done_tx
                    .send((served, walks_on_this_thread(), at.elapsed()))
                    .unwrap();
            });
        }
        let outcome = done.recv_timeout(Duration::from_secs(5));
        release.send(()).unwrap();
        let (served, walks, took) = outcome.expect("current() waited for the scan");
        assert!(served, "the earlier scan serves meanwhile");
        assert_eq!(walks, 0, "current() walked the game");
        assert!(took < Duration::from_millis(500), "{took:?}");
        worker.join().unwrap();
        assert_eq!(memo.extractions(), 2);
        let _ = std::fs::remove_dir_all(&game.path);
    }
}
