//! Whether a running game failed in a way the player notices, from the logs
//! that the engine and the mod loader write. Many games log errors that harm
//! nothing, so an error alone is no failure.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

/// How long nothing may happen before a failure is reported.
const QUIET: Duration = Duration::from_secs(30);
/// Read at a time. Some games write megabytes a minute.
const CHUNK: u64 = 4 << 20;
/// Only the start of an old log is needed to rule out stale startup lines.
const OLD_LOG_PREFIX: u64 = 64 << 10;
/// Lines of an error shown in the details.
const SHOWN: usize = 8;

const STUCK: &str = "The game stopped while it was loading.";
const CRASHED: &str = "The game crashed.";
const NO_LOADER: &str = "The translation tools have not reported that they started.";
const STARTUP_FAILED: &str =
    "The translation tools failed to start. Choose Rebuild for this game to try translation again.";
const NO_TRANSLATOR: &str = "The translation tools stopped. Start the game again.";
const LEGACY_LOG: &str = "output_log.txt";

/// What the loader writes when it or XUnity gives up for the whole session.
const GAVE_UP: [&str; 6] = [
    "Error loading [XUnity Auto Translator",
    "An unexpected error occurred during plugin initialization",
    "Error occurred during the initialization of the selected translate endpoint",
    "Could not find the configured endpoint",
    "Shutting down",
    "Shutting plugin down",
];

/// How the loader begins its lines, which are in both logs.
const LEVELS: [&str; 6] = [
    "[Fatal  :",
    "[Error  :",
    "[Warning:",
    "[Message:",
    "[Info   :",
    "[Debug  :",
];

/// Kept in app state across target languages and automatic copy updates.
const CONFIRMED_FAILURE: &[u8] = b"confirmed\n";

pub(crate) struct LoaderBuild(PathBuf);

impl LoaderBuild {
    pub fn new(copy: &rpgt_unity::Game, original: &Path) -> anyhow::Result<Self> {
        use sha2::{Digest, Sha256};
        let mut hash = Sha256::new();
        hash.update(crate::workdir::unity_loader_build(copy)?);
        for package in super::tools(copy).map_err(anyhow::Error::msg)? {
            hash.update(package.sha256);
        }
        if let Some(core) = rpgt_unity::corlibs::for_game(copy) {
            hash.update(core.download.sha256);
        }
        let build = format!("{:x}", hash.finalize());
        Ok(Self(Self::directory(original)?.join(build)))
    }

    fn directory(original: &Path) -> anyhow::Result<PathBuf> {
        let game = crate::cache::game_key(original)?;
        Ok(crate::config::state_dir().join("unity-loader").join(game))
    }

    pub fn failed(&self) -> anyhow::Result<bool> {
        Ok(crate::config::read_regular(&self.0)?.as_deref() == Some(CONFIRMED_FAILURE))
    }

    pub(super) fn remember(&self) -> anyhow::Result<()> {
        if !self.failed()? {
            fs::create_dir_all(self.0.parent().expect("loader state folder"))?;
            crate::config::atomic_write(&self.0, CONFIRMED_FAILURE)?;
        }
        Ok(())
    }

    pub(crate) fn clear(original: &Path) -> anyhow::Result<()> {
        let state = crate::config::state_dir();
        let dir = Self::directory(original)?;
        if !dir.try_exists()? {
            return Ok(());
        }
        crate::platform::verify_write(&state, dir.strip_prefix(&state)?)?;
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let name = entry.file_name();
            if !name.to_str().is_some_and(|name| {
                name.len() == 64 && name.bytes().all(|byte| byte.is_ascii_hexdigit())
            }) || !entry.file_type()?.is_file()
            {
                continue;
            }
            let len = entry.metadata()?.len();
            if len != 1 && len != CONFIRMED_FAILURE.len() as u64 {
                continue;
            }
            let path = entry.path();
            crate::platform::verify_write(&state, path.strip_prefix(&state)?)?;
            if matches!(
                crate::config::read_regular(&path)?.as_deref(),
                Some(CONFIRMED_FAILURE | b"1")
            ) {
                fs::remove_file(path)?;
            }
        }
        Ok(())
    }
}

pub(crate) struct Failure {
    pub sentence: &'static str,
    /// The sentence, then what the log says.
    pub details: String,
}

pub(crate) struct Watch {
    copy: PathBuf,
    /// The company and the product, which name the folder of the game's log.
    names: Option<(String, String)>,
    started: SystemTime,
    /// Lines the game has asked for: it shows new text.
    asked: Arc<AtomicUsize>,
    game: Game,
    log: Option<Tail>,
    loader: Loader,
    loader_log: Tail,
    build: Option<LoaderBuild>,
    old_preloader_logs: Option<HashSet<PathBuf>>,
    preloader_failure: Option<PathBuf>,
    previous_logs: HashMap<PathBuf, OldLog>,
}

impl Watch {
    /// `info` is the text of the game's `app.info`.
    pub fn new(copy: &Path, info: &str, asked: Arc<AtomicUsize>) -> Self {
        let mut names = info.lines().map(|line| line.trim().to_owned());
        let mut watch = Self {
            copy: copy.to_owned(),
            names: names.next().zip(names.next()),
            started: SystemTime::now(),
            asked,
            game: Game::default(),
            log: None,
            loader: Loader::default(),
            loader_log: Tail::new(copy.join("BepInEx/LogOutput.log")),
            build: None,
            old_preloader_logs: preloader_logs(copy).ok(),
            preloader_failure: None,
            previous_logs: HashMap::new(),
        };
        watch.previous_logs = watch
            .game_logs()
            .into_iter()
            .chain(std::iter::once(watch.loader_log.path.clone()))
            .filter_map(|path| OldLog::read(&path).map(|old| (path, old)))
            .collect();
        watch.started = SystemTime::now();
        watch
    }

    pub fn track_loader(mut self, build: LoaderBuild) -> Self {
        self.build = Some(build);
        self
    }

    /// Run while the Play lease is still held. Missing logs, a quiet
    /// startup and an early exit cannot establish that the loader failed.
    pub fn finish(&mut self) {
        self.read_logs(Instant::now());
        if let Some(old) = &self.old_preloader_logs {
            if let Ok(logs) = preloader_logs(&self.copy) {
                self.preloader_failure = logs
                    .difference(old)
                    .find(|path| is_new(path, self.started))
                    .cloned();
            }
        }
        if self.confirmed_failure() {
            if let Some(build) = &self.build {
                if let Err(error) = build.remember() {
                    eprintln!(
                        "Could not remember the Unity translation startup failure: {error:#}"
                    );
                }
            }
        }
    }

    fn confirmed_failure(&self) -> bool {
        !self.loader.ready
            && self.game.asked == 0
            && (self.loader.startup_failed || self.preloader_failure.is_some())
    }

    pub fn check(&mut self) -> Option<Failure> {
        self.check_at(Instant::now())
    }

    fn read_logs(&mut self, now: Instant) -> bool {
        if self.log.is_none() {
            self.log = self
                .game_logs()
                .into_iter()
                .find(|path| is_new(path, self.started))
                .map(Tail::new);
        }
        let asked = self.asked.load(Ordering::Relaxed);
        if self.game.asked != asked {
            self.game.asked = asked;
            self.game.stuck = None;
        }
        let mut current = true;
        let loader = &mut self.loader;
        if let Some(log) = &mut self.log {
            current = log.read(self.started, &self.previous_logs, |line, fresh| {
                self.game.line(line, now);
                loader.line(line, fresh);
            });
        }
        current &= self
            .loader_log
            .read(self.started, &self.previous_logs, |line, fresh| {
                loader.line(line, fresh);
            });
        current
    }

    fn check_at(&mut self, now: Instant) -> Option<Failure> {
        let current = self.read_logs(now);
        let quiet = |since: Instant| current && now.duration_since(since) >= QUIET;

        let game_log = self.log.as_ref().map(|log| log.path.as_path());
        let (sentence, error, log) = if let Some(error) = &self.game.crash {
            (CRASHED, error.as_str(), game_log)
        } else if let Some((error, _)) = self.game.stuck.as_ref().filter(|dead| quiet(dead.1)) {
            (STUCK, error.as_str(), game_log)
        } else if let Some(error) = &self.loader.gave_up {
            (NO_TRANSLATOR, error.as_str(), Some(&*self.loader_log.path))
        } else if self.confirmed_failure() {
            let log = self
                .preloader_failure
                .as_deref()
                .unwrap_or(&self.loader_log.path);
            (STARTUP_FAILED, "", Some(log))
        } else if !self.loader.ready && self.game.asked == 0 && self.game.began.is_some_and(quiet) {
            (NO_LOADER, "", Some(&*self.loader_log.path))
        } else {
            return None;
        };
        let log = log.map(crate::platform::shown_path).unwrap_or_default();
        let details = [sentence, error.trim_end(), &log];
        Some(Failure {
            sentence,
            details: details
                .into_iter()
                .filter(|part| !part.is_empty())
                .collect::<Vec<_>>()
                .join("\n"),
        })
    }

    fn game_logs(&self) -> Vec<PathBuf> {
        let Some((company, product)) = &self.names else {
            return Vec::new();
        };
        game_log_paths(&crate::platform::unity_data(&self.copy), company, product)
    }
}

fn game_log_paths(data: &[PathBuf], company: &str, product: &str) -> Vec<PathBuf> {
    let inside = |folder: &Path, name: &str| {
        let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
        let named = entries.filter(|entry| same_name(&entry.file_name().to_string_lossy(), name));
        named.map(|entry| entry.path()).collect::<Vec<_>>()
    };
    data.iter()
        .flat_map(|data| inside(data, company))
        .flat_map(|company| inside(&company, product))
        .flat_map(|folder| ["Player.log", LEGACY_LOG].map(|name| folder.join(name)))
        .collect()
}

fn preloader_logs(copy: &Path) -> io::Result<HashSet<PathBuf>> {
    let mut logs = HashSet::new();
    for entry in fs::read_dir(copy)? {
        let entry = entry?;
        let name = entry.file_name();
        if name
            .to_str()
            .and_then(|name| name.strip_prefix("preloader_"))
            .and_then(|name| name.strip_suffix(".log"))
            .is_some_and(|suffix| !suffix.is_empty())
        {
            let metadata = fs::symlink_metadata(entry.path())?;
            if metadata.is_file() && !crate::platform::is_link(&metadata) {
                logs.insert(entry.path());
            }
        }
    }
    Ok(logs)
}

/// BepInEx can append to existing logs. An old fatal line in an appended
/// log is not evidence about today's run, even if the file was just written.
struct OldLog {
    length: u64,
    head: Vec<u8>,
}

impl OldLog {
    fn read(path: &Path) -> Option<Self> {
        let read = || -> io::Result<Self> {
            let metadata = fs::symlink_metadata(path)?;
            if !metadata.is_file() || crate::platform::is_link(&metadata) {
                return Ok(Self {
                    length: u64::MAX,
                    head: Vec::new(),
                });
            }
            let mut head = Vec::new();
            fs::File::open(path)?
                .take(OLD_LOG_PREFIX)
                .read_to_end(&mut head)?;
            Ok(Self {
                length: metadata.len(),
                head,
            })
        };
        match read() {
            Ok(old) => Some(old),
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            Err(_) => Some(Self {
                length: u64::MAX,
                head: Vec::new(),
            }),
        }
    }

    fn line_is_new(&self, offset: u64, line: &[u8]) -> bool {
        offset >= self.length
            || usize::try_from(offset)
                .ok()
                .and_then(|offset| self.head.get(offset..)?.get(..line.len()))
                .is_some_and(|old| old != line)
    }
}

/// Windows allows fewer characters in a folder than a company has in its name.
fn same_name(folder: &str, name: &str) -> bool {
    let letters = |text: &str| {
        let kept = text.chars().filter(|c| c.is_alphanumeric());
        kept.flat_map(char::to_lowercase).collect::<String>()
    };
    letters(folder) == letters(name)
}

fn is_new(log: &Path, started: SystemTime) -> bool {
    let modified = log.metadata().and_then(|log| log.modified());
    modified.is_ok_and(|modified| modified >= started)
}

/// A log that is read while the game writes it.
struct Tail {
    path: PathBuf,
    read: u64,
}

impl Tail {
    fn new(path: PathBuf) -> Self {
        Self { path, read: 0 }
    }

    /// Whether everything in the log has been read. A log from before the
    /// game started says nothing about it.
    fn read(
        &mut self,
        started: SystemTime,
        previous: &HashMap<PathBuf, OldLog>,
        mut line: impl FnMut(&str, bool),
    ) -> bool {
        if !is_new(&self.path, started) {
            return true;
        }
        let Ok(mut log) = std::fs::File::open(&self.path) else {
            return true;
        };
        if log.seek(SeekFrom::Start(self.read)).is_err() {
            return true;
        }
        let mut log = BufReader::new(log.take(CHUNK));
        let mut bytes = Vec::new();
        let mut chunk = 0;
        while let Ok(length) = log.read_until(b'\n', &mut bytes) {
            // The rest of an unfinished line comes later.
            if length == 0 || bytes.last() != Some(&b'\n') && (length as u64) < CHUNK {
                break;
            }
            let fresh = previous
                .get(&self.path)
                .is_none_or(|old| old.line_is_new(self.read + chunk, &bytes));
            chunk += length as u64;
            line(String::from_utf8_lossy(&bytes).trim_end(), fresh);
            bytes.clear();
        }
        self.read += chunk;
        chunk < CHUNK / 2
    }
}

/// The engine's log.
#[derive(Default)]
struct Game {
    asked: usize,
    /// When the first scene was loaded.
    began: Option<Instant>,
    scenes: usize,
    /// The engine names its states, so that a crash while closing can be told apart.
    states: bool,
    closing: bool,
    crash: Option<String>,
    /// The error being read, and its stack.
    error: Vec<String>,
    /// An error that ended a loading step, with nothing after it.
    stuck: Option<(String, Instant)>,
}

impl Game {
    fn line(&mut self, line: &str, now: Instant) {
        // The loader's lines say nothing about the game.
        let tools = LEVELS.iter().any(|level| line.starts_with(level));
        if line.is_empty() || self.closing || tools {
            return;
        }
        let call = line.trim_start();
        if call.starts_with("at ") || call.starts_with("--- End of") {
            if !self.error.is_empty() {
                self.error.push(line.to_owned());
            }
            // A step that Unity runs over several frames, such as loading.
            // The error ended it, and no code of the game took care of it.
            if line.contains("UnityEngine.SetupCoroutine.InvokeMoveNext") && self.scenes <= 1 {
                let shown = self.error.iter().take(SHOWN);
                let shown = shown.cloned().collect::<Vec<_>>().join("\n");
                self.stuck = (!shown.is_empty()).then_some((shown, now));
            }
            return;
        }
        if line.contains("state changed to: ShutdownInProgress") || line == "Memory Statistics:" {
            self.closing = true;
            return;
        }
        self.states |= line.starts_with("Input System module state changed to: Initialized");
        if line.starts_with("UnloadTime:") || is_unloading(line) {
            self.scenes += 1;
            self.began.get_or_insert(now);
        }
        if line.starts_with("Crash!!!") && self.states {
            self.crash = Some(line.to_owned());
        }
        self.stuck = None;
        let name = line.split(':').next().unwrap_or_default();
        self.error.clear();
        if name.ends_with("Exception") && !name.contains(' ') {
            self.error.push(line.to_owned());
        }
    }
}

/// `Unloading 12 Unused Serialized files`
fn is_unloading(line: &str) -> bool {
    line.strip_prefix("Unloading ")
        .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))
}

/// The mod loader's log.
#[derive(Default)]
struct Loader {
    ready: bool,
    startup_failed: bool,
    gave_up: Option<String>,
}

impl Loader {
    fn line(&mut self, line: &str, fresh: bool) {
        if !fresh {
            return;
        }
        self.ready |= line.contains("Chainloader startup complete");
        self.startup_failed |= line
            .strip_prefix("[Fatal  :")
            .and_then(|rest| rest.split_once(']'))
            .is_some_and(|(source, message)| {
                let message = message.trim_start();
                matches!(source.trim(), "Preloader" | "Chainloader")
                    || source.trim() == "BepInEx"
                        && (message == "Could not run preloader!"
                            || message == "Error occurred starting the game"
                            || message.starts_with("Unable to complete chainloader StaticStart:"))
            });
        let failed = line.starts_with(LEVELS[1]) && GAVE_UP.iter().any(|sign| line.contains(sign));
        if failed && self.gave_up.is_none() {
            self.gave_up = Some(line.to_owned());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOADED: &str = "\
Input System module state changed to: Initialized.
UnloadTime: 0.6 ms
";
    const DEAD: &str = "\
FormatException: Input string was not in a correct format.
  at Sample.Table.Load (System.String path) [0x00077] in <40>:0
  at Sample.Game+<Load>d__11.MoveNext () [0x001ec] in <40>:0
  at UnityEngine.SetupCoroutine.InvokeMoveNext (System.Collections.IEnumerator enumerator) [0x00026] in <c3>:0

[Debug  :XUnity.AutoTranslator] Something the tools say
";
    const READY: &str = "[Message:   BepInEx] Chainloader startup complete\n";

    /// What is reported half a minute after the game wrote these logs.
    fn reported(game: &str, loader: &str) -> Option<&'static str> {
        with(game, loader, |_, _| {})
    }

    fn with(game: &str, loader: &str, then: impl FnOnce(&Path, &Watch)) -> Option<&'static str> {
        let dir = crate::runtime::tests::TestHome::new();
        let mut watch = Watch::new(dir.path(), "Company", Arc::default());
        watch.started -= Duration::from_secs(5);
        let log = dir.path().join("Player.log");
        std::fs::write(&log, game).unwrap();
        watch.log = Some(Tail::new(log.clone()));
        std::fs::create_dir(dir.path().join("BepInEx")).unwrap();
        std::fs::write(&watch.loader_log.path, loader).unwrap();
        let now = Instant::now();
        let first = watch.check_at(now).map(|failure| failure.sentence);
        assert!(!matches!(first, Some(STUCK | NO_LOADER)), "too early");
        then(&log, &watch);
        let failure = watch.check_at(now + QUIET)?;
        assert!(failure.details.starts_with(failure.sentence));
        Some(failure.sentence)
    }

    fn add(log: &Path, text: &str) {
        use std::io::Write;
        let mut log = std::fs::File::options().append(true).open(log).unwrap();
        log.write_all(text.as_bytes()).unwrap();
    }

    #[test]
    fn a_game_that_stops_while_loading_is_reported() {
        let stuck = format!("{LOADED}{DEAD}");
        assert_eq!(reported(&stuck, READY), Some(STUCK));
        // The player closed it.
        let closed = "Input System module state changed to: ShutdownInProgress.\nCrash!!!\n";
        assert_eq!(reported(&format!("{stuck}{closed}"), READY), Some(STUCK));
    }

    #[test]
    fn an_error_alone_is_no_failure() {
        let stuck = format!("{LOADED}{DEAD}");
        assert_eq!(reported(LOADED, READY), None);
        // The game went on, at once or later.
        assert_eq!(reported(&format!("{stuck}Title\n"), READY), None);
        assert_eq!(
            with(&stuck, READY, |log, _| add(log, "UnloadTime: 1 ms\n")),
            None
        );
        // It shows new text.
        let asks = |_: &Path, watch: &Watch| {
            watch.asked.fetch_add(1, Ordering::Relaxed);
        };
        assert_eq!(with(&stuck, READY, asks), None);
        // It happened during play, or ended no loading step.
        let later = format!("{LOADED}UnloadTime: 1 ms\n{DEAD}");
        assert_eq!(reported(&later, READY), None);
        let other = format!("{LOADED}{}", DEAD.replace("SetupCoroutine", "Other"));
        assert_eq!(reported(&other, READY), None);
        // The game took care of it and wrote it down itself.
        let logged = DEAD.replace("\n\n", "\nUnityEngine.Debug:LogException(Exception)\n\n");
        assert_eq!(reported(&format!("{LOADED}{logged}"), READY), None);
    }

    #[test]
    fn a_crash_is_reported_unless_the_game_was_closing() {
        assert_eq!(
            reported(&format!("{LOADED}Crash!!!\n"), READY),
            Some(CRASHED)
        );
        let closing = "Input System module state changed to: ShutdownInProgress.\nCrash!!!\n";
        assert_eq!(reported(&format!("{LOADED}{closing}"), READY), None);
        // An engine that doesn't say when it closes.
        assert_eq!(reported("UnloadTime: 1 ms\nCrash!!!\n", READY), None);
    }

    #[test]
    fn translation_tools_that_fail_are_reported() {
        assert_eq!(
            reported(LOADED, "[Message:   BepInEx] Chainloader started\n"),
            Some(NO_LOADER)
        );
        assert_eq!(
            reported("Initialize engine version: 1\n", ""),
            None,
            "no scene yet"
        );
        let gave_up = "[Error  :XUnity.AutoTranslator] SPAM DETECTED: x. Shutting down plugin.\n";
        assert_eq!(
            reported(LOADED, &format!("{READY}{gave_up}")),
            Some(NO_TRANSLATOR)
        );
        let harmless = "[Error  :XUnity.AutoTranslator] An error occurred in the UI.\n";
        assert_eq!(reported(LOADED, &format!("{READY}{harmless}")), None);
    }

    #[test]
    fn quiet_or_aborted_starts_leave_translation_enabled() {
        for game in [
            LOADED.to_owned(),
            format!("{LOADED}Crash!!!\n"),
            format!("{LOADED}Input System module state changed to: ShutdownInProgress.\n"),
        ] {
            with(&game, "", |log, old| {
                let mut watch = Watch::new(&old.copy, "", Arc::default())
                    .track_loader(LoaderBuild(old.copy.join("failed")));
                watch.started = old.started;
                watch.log = Some(Tail::new(log.to_owned()));
                // An unreadable loader log supplies no evidence either.
                fs::remove_file(&watch.loader_log.path).unwrap();
                fs::create_dir(&watch.loader_log.path).unwrap();
                watch.finish();
                assert!(!watch.build.as_ref().unwrap().failed().unwrap());
                fs::remove_dir(&watch.loader_log.path).unwrap();
            });
        }
        assert_eq!(
            reported(LOADED, ""),
            Some("The translation tools have not reported that they started.")
        );
    }

    #[test]
    fn only_new_preloader_logs_and_current_fatal_startup_lines_are_remembered() {
        let dir = crate::runtime::tests::TestHome::new();
        let copy = dir.path();
        let old_crash = copy.join("preloader_old.log");
        let new_crash = copy.join("preloader_new.log");
        let loader_log = copy.join("BepInEx/LogOutput.log");
        let fatal = "[Fatal  : Preloader] Could not run preloader!\n";
        fs::create_dir(loader_log.parent().unwrap()).unwrap();
        fs::write(&loader_log, fatal).unwrap();
        fs::write(&old_crash, b"Old startup error").unwrap();
        let watch = |name| {
            let mut watch =
                Watch::new(copy, "", Arc::default()).track_loader(LoaderBuild(copy.join(name)));
            watch.started -= Duration::from_secs(5);
            watch
        };
        let mut stale = watch("stale");
        fs::write(&old_crash, b"Old log was touched").unwrap();
        add(
            &loader_log,
            "[Fatal  : Text plugin] Preloader was mentioned here\n",
        );
        stale.finish();
        assert!(!stale.build.as_ref().unwrap().failed().unwrap());

        let mut current = watch("current");
        add(
            &loader_log,
            "[Fatal  :   BepInEx] Error occurred starting the game\n",
        );
        current.finish();
        assert!(current.build.as_ref().unwrap().failed().unwrap());
        assert_eq!(current.check().unwrap().sentence, STARTUP_FAILED);

        let mut preloader = watch("preloader");
        fs::write(&new_crash, b"New startup error").unwrap();
        preloader.finish();
        assert!(preloader.build.as_ref().unwrap().failed().unwrap());
        assert!(preloader
            .check()
            .unwrap()
            .details
            .contains("preloader_new.log"));
    }

    #[test]
    fn the_log_is_found_by_the_games_names() {
        assert!(same_name("A_B Games", "a:b games"));
        assert!(!same_name("Game", "Game 2"));
    }

    #[test]
    fn an_older_player_reports_a_missing_loader_after_the_first_scene() {
        let dir = crate::runtime::tests::TestHome::new();
        let mut watch = Watch::new(dir.path(), "Company\nProduct", Arc::default());
        watch.started -= Duration::from_secs(5);
        let data = dir.path().join("LocalLow");
        let logs = data.join("Company/Product");
        std::fs::create_dir_all(&logs).unwrap();
        let path = logs.join(LEGACY_LOG);
        std::fs::write(
            &path,
            "Initialize engine version: 2018.3.0f1\n<RI> Input initialized.\r\r\n",
        )
        .unwrap();
        let found = game_log_paths(&[data], "Company", "Product")
            .into_iter()
            .find(|log| is_new(log, watch.started));
        assert_eq!(found.as_ref(), Some(&path));
        watch.log = found.map(Tail::new);
        let now = Instant::now();
        assert!(watch.check_at(now).is_none());
        // Unity can finish initializing input while waiting at its graphics
        // setup dialog. The loader may still start after the player clicks Play.
        assert!(watch.check_at(now + QUIET).is_none());
        add(&path, "UnloadTime: 1 ms\n");
        assert!(watch.check_at(now + QUIET).is_none());
        assert_eq!(
            watch
                .check_at(now + 2 * QUIET)
                .map(|failure| failure.sentence),
            Some(NO_LOADER)
        );
    }
}
