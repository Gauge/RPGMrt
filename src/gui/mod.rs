//! Workbench for choosing, translating and playing games.

mod activity_drawer;
pub mod editor;
mod first_run;
mod frame_time;
mod game_page;
mod jobs;
mod library_panel;
mod own_models;
mod platform;
mod progress;
#[cfg(all(debug_assertions, not(test)))]
mod screenshots;
mod settings;
mod shell;
mod system_check;
pub use shell::run;
#[cfg(test)]
#[allow(dead_code)]
#[path = "../../tests/support/mod.rs"]
pub(crate) mod test_server;
mod theme;
mod translator;
mod widgets;
mod window_state;

use self::platform::reveal_path;
use self::widgets::*;
use crate::cache;
use crate::config::{self};
use crate::flow;
use crate::library::{self, Entry};
use crate::llm;
use crate::observe;
use crate::pipeline::{self, Ctl};
use crate::provider;
use crate::runner;
use crate::workdir;
use serde_json::{Map, Value};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};

/// The kinds of work a worker thread can be doing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum JobKind {
    Scan,
    Translate,
    /// One Auto fix batch while the game runs.
    AutoFix,
    Inject,
    Rebuild,
    Launch,
    Diagnose,
    ClearCache,
    Probe,
    /// Ask only for the model list — cheaper than a probe, and the Settings menu
    /// needs it on its own.
    Models,
    Download,
    /// Check and add a GGUF file of the user's own.
    AddModel,
    /// Switch a game between load-time translation and a game copy.
    Switch,
}

impl JobKind {
    fn label(self) -> &'static str {
        match self {
            JobKind::Scan => "Scanning",
            JobKind::Translate => "Translating",
            JobKind::AutoFix => "Auto fix",
            JobKind::Inject => "Applying translations",
            JobKind::Rebuild => "Rebuilding working copy",
            JobKind::Launch => "Launching",
            JobKind::Diagnose => "Running diagnostics",
            JobKind::ClearCache => "Clearing the cache",
            JobKind::Probe => "Checking the endpoint",
            JobKind::Models => "Listing models",
            JobKind::Download => "Downloading a model",
            JobKind::AddModel => "Checking a model file",
            JobKind::Switch => "Switching how the game is translated",
        }
    }

    /// Whether a running job can be stopped part way. Launching cannot be
    /// unwound once the process is up, and the rest take seconds.
    fn stoppable(self) -> bool {
        matches!(self, JobKind::Scan | JobKind::Translate)
    }

    /// What a finished job is called in the log, so a run reads the same
    /// whatever the button that started it was labelled.
    fn past(self) -> &'static str {
        match self {
            JobKind::Scan => "scan",
            JobKind::Translate => "translate",
            JobKind::AutoFix => "auto fix",
            JobKind::Inject => "inject",
            JobKind::Rebuild => "working copy",
            JobKind::Launch => "launch",
            JobKind::Diagnose => "diagnostics",
            JobKind::ClearCache => "cache",
            JobKind::Probe => "endpoint",
            JobKind::Models => "models",
            JobKind::Download => "download",
            JobKind::AddModel => "model file check",
            JobKind::Switch => "switch",
        }
    }
}

enum Msg {
    Line(String),
    Done(JobKind, Result<String, String>),
    Library(Vec<Entry>),
    LibraryProgress(usize, usize),
    LibraryDone(Result<(), String>),
    EntryProgress(Box<Entry>),
    DataSize(Result<u64, String>),
    Hardware(std::sync::Arc<crate::runtime::Hardware>),
    Local(Vec<translator::LocalService>),
    ConnectionSaved(Map<String, Value>),
    ConnectionSelected(Map<String, Value>),
    EndpointReady,
    NetworkScan(Result<Vec<translator::LocalService>, String>, bool),
    Speed(usize),
    /// The lines a finished Translate left untranslated, for the report.
    Untranslated(PairKey, Vec<String>),
    Scan(ScanInfo),
    /// Inject's one-line game-page notice for a game, or none.
    TranslationNotice(PathBuf, Option<String>),
    TranslationReady(Box<flow::PendingInjection>),
    AutoFix(Box<Result<crate::autofix::BatchResult, String>>),
    /// How many of the lines Auto fix handed to a running Translate it has
    /// answered.
    HandedDone(PathBuf, usize),
    DiagnosticProgress(crate::diagnostics::Stage),
    DiagnosticFinished(crate::diagnostics::Finished),
    DiagnosticReveal(PathBuf, Result<(), String>),
    Launched {
        process: runner::RunningGame,
        game: String,
        path: PathBuf,
        watch: Option<Box<WatchLaunch>>,
    },
    /// What the endpoint at `base` offered when it was listed. Carries the base it
    /// describes, because a model list belongs to one endpoint and nothing else.
    Models {
        base: String,
        models: Vec<String>,
    },
}

/// What a scan found, in the shape the Game tab shows.
#[derive(Clone, Default)]
pub struct ScanInfo {
    positions: Option<std::sync::Arc<editor::Sources>>,
    pub source: Option<String>,
    pub target: String,
    pub translated_title: Option<String>,
    pub path: PathBuf,
    pub unique: usize,
    pub cached: usize,
    pub pending: usize,
    /// Script literals this tool could not prove are display text, so it left
    /// them exactly as the author wrote them — the most interesting number a scan
    /// produces, and the one that used to be dropped before it reached here.
    pub refused: usize,
    pub tokens: crate::connections::TokenEstimate,
}

/// Library filter.
#[derive(PartialEq, Eq, Clone, Copy)]
pub enum Group {
    All,
    Translated,
    Todo,
}

#[derive(PartialEq, Eq, Clone, Copy)]
enum Tab {
    Library,
    Translator,
    Settings,
}

/// The game this window launched. The runner reaps the child on exit.
struct Running {
    game: String,
    path: PathBuf,
    process: runner::RunningGame,
    next_report: std::time::Instant,
}

struct WatchLaunch {
    /// Auto fix's choice for this launch, decided when Play was pressed.
    auto_fix: bool,
    capture: observe::Capture,
    /// The collector, started on the launch worker: starting it reads the
    /// whole game, which the window must not wait for.
    session: Result<observe::Session, String>,
    src: String,
    tgt: String,
}

struct WatchState {
    path: PathBuf,
    session: observe::Session,
    capture: observe::Capture,
    key: PairKey,
}

struct AutoFixState {
    session: crate::autofix::Session,
}

struct GameJob {
    kind: JobKind,
    ctl: Ctl,
    started: std::time::Instant,
    progress: progress::RunProgress,
    diagnostic: Option<game_page::DiagnosticProgress>,
    messages: Receiver<Msg>,
}

pub struct App {
    cfg: Map<String, Value>,
    entries: Vec<Entry>,
    filter: String,
    group: Group,
    selected: Option<usize>,
    scan: Option<ScanInfo>,
    tab: Tab,

    // Settings and shared-cache operations are serialized across the app.
    // Game operations hold one slot per original path.
    game_jobs: std::collections::HashMap<PathBuf, GameJob>,
    launch_jobs: std::collections::HashMap<PathBuf, GameJob>,
    pending_injections: std::collections::HashMap<PathBuf, flow::PendingInjection>,
    /// The last Inject's notice per game (the translation file kept in the
    /// working copy because the game folder can't be written).
    translation_notices: std::collections::HashMap<PathBuf, String>,
    /// Games switching mode: the choice before the switch, put back if the
    /// switch fails.
    switching: std::collections::HashMap<PathBuf, bool>,
    /// Play was pressed during a switch: start the game when it ends.
    play_after_switch: std::collections::HashSet<PathBuf>,
    /// Games whose mode was looked up from their working copy this session.
    mode_checked: std::collections::HashSet<PathBuf>,
    /// Switching to load-time translation would replace data files changed
    /// outside RPGMrt: the game and those files, until the player answers.
    confirm_switch: Option<(PathBuf, Vec<String>)>,
    retry_injections: std::collections::HashMap<PathBuf, flow::PendingInjection>,
    game_errors: std::collections::HashMap<PathBuf, (String, JobKind)>,
    diagnostic_reports: std::collections::HashMap<PathBuf, game_page::DiagnosticReport>,
    diagnostic_warning: Option<game_page::DiagnosticWarning>,
    translate_turn: std::sync::Arc<std::sync::Mutex<()>>,

    job: Option<JobKind>,
    /// The phase the running job is in: a Translate run injects when it has
    /// translated, and the bar should say so rather than lie about the phase.
    phase: JobKind,
    ctl: Option<Ctl>,
    cancel: Option<Box<dyn Fn() + Send + Sync>>,
    started: Option<std::time::Instant>,
    run_progress: progress::RunProgress,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,

    // The game that is playing, and the screen-text feed that goes with it.
    running: Vec<Running>,
    boot_reports: std::collections::HashMap<PathBuf, runner::BootReport>,
    monitor: bool,
    again: bool,
    watch: Option<WatchState>,
    /// The Auto fix session of the watched game.
    auto_fix: Option<AutoFixState>,
    /// The last session's summary per game ("Last session").
    auto_fix_last: std::collections::HashMap<PathBuf, crate::autofix::Summary>,
    /// "Forget these lines" waits for its confirmation.
    confirm_forget: bool,
    /// Games whose Translate was stopped together with Auto fix: Continue
    /// starts both again.
    stopped_translate: std::collections::HashSet<PathBuf>,
    /// The handed lines a running Translate has answered, and when that was
    /// last counted (a count is out while the time is set and the count old).
    handed_done: Option<(PathBuf, usize)>,
    handed_check: Option<std::time::Instant>,

    /// The window geometry worth saving.
    window: window_state::Tracker,

    // Output.
    activity: activity_drawer::Drawer,
    error: Option<(String, JobKind)>,
    confirm_clear: bool,
    editor: Option<editor::Editor>,
    editor_undo: std::collections::HashMap<PairKey, editor::UndoHistory>,

    // Settings widgets, mirroring the config file.
    folder_input: String,
    library_dirty: bool,
    library_progress: Option<(usize, usize)>,
    library_error: Option<String>,
    library_ctl: Option<Ctl>,
    settings_error: Option<String>,
    data_size: Option<Result<u64, String>>,
    first_run: Option<first_run::Step>,
    system: system_check::SystemCheck,
    translator: translator::TranslatorPage,
    confirm_rebuild: bool,
    replace_saves: bool,
    error_details: bool,
    /// The lines each game's last Translate left untranslated.
    untranslated: std::collections::HashMap<PairKey, Vec<String>>,
    pairs: std::collections::HashMap<PathBuf, (String, String)>,
    api_url: String,
    api_key: String,
    model: String,
    /// The models the endpoint at `models_at` offers, as they were last listed.
    /// Empty means *never listed*, which is not the same claim as an endpoint that
    /// serves nothing — the menu says so differently.
    models: Vec<String>,
    /// Which endpoint [`models`] describes. A list belongs to one server: leaving
    /// another server's models in the menu after the URL is edited would be an
    /// invitation to pick a name this endpoint has never heard of.
    models_at: String,
    /// The text typed into the model menu's filter box. Kept on the window rather
    /// than in the widget so a pick can clear it: a fragment typed to find one model
    /// should not be quietly hiding most of the list tomorrow.
    model_filter: String,
    source: String,
    target: String,
    #[cfg(target_os = "linux")]
    protons: Vec<String>,
    proton: String,
    gamescope: bool,
    gamescope_fullscreen: bool,
    fit_enabled: bool,
    fit_min_font: String,
    tracer: bool,
    frame_times: frame_time::FrameTimes,
    #[cfg(all(debug_assertions, not(test)))]
    screenshot: Option<screenshots::Capture>,
}

/// The timestamp every log line carries. A run that failed at 03:00 in the
/// morning is only findable if the lines know when they happened.
fn clock() -> String {
    chrono::Local::now().format("%H:%M:%S").to_string()
}

/// The window before a config, a font or a library has been seen. A person
/// opening the tool on a fresh machine is in exactly this state, so both tabs
/// have to draw from it — and a test can build it, which is how that is checked
/// without a display.
impl Default for App {
    fn default() -> Self {
        let (tx, rx) = channel();
        App {
            cfg: config::defaults(),
            entries: Vec::new(),
            filter: String::new(),
            group: Group::All,
            selected: None,
            scan: None,
            tab: Tab::Library,
            game_jobs: Default::default(),
            launch_jobs: Default::default(),
            pending_injections: Default::default(),
            translation_notices: Default::default(),
            switching: Default::default(),
            play_after_switch: Default::default(),
            mode_checked: Default::default(),
            confirm_switch: None,
            retry_injections: Default::default(),
            game_errors: Default::default(),
            diagnostic_reports: Default::default(),
            diagnostic_warning: None,
            translate_turn: Default::default(),
            job: None,
            phase: JobKind::Scan,
            ctl: None,
            cancel: None,
            started: None,
            run_progress: progress::RunProgress::default(),
            tx,
            rx,
            running: Vec::new(),
            boot_reports: Default::default(),
            monitor: true,
            again: false,
            watch: None,
            auto_fix: None,
            auto_fix_last: Default::default(),
            confirm_forget: false,
            stopped_translate: Default::default(),
            handed_done: None,
            handed_check: None,
            window: window_state::Tracker::default(),
            activity: activity_drawer::Drawer::default(),
            error: None,
            confirm_clear: false,
            editor: None,
            editor_undo: std::collections::HashMap::new(),
            folder_input: String::new(),
            library_dirty: false,
            library_progress: None,
            library_error: None,
            library_ctl: None,
            settings_error: None,
            data_size: None,
            first_run: None,
            system: Default::default(),
            translator: translator::TranslatorPage::default(),
            confirm_rebuild: false,
            replace_saves: false,
            error_details: false,
            untranslated: Default::default(),
            pairs: Default::default(),
            api_url: String::new(),
            api_key: String::new(),
            model: String::new(),
            models: Vec::new(),
            models_at: String::new(),
            model_filter: String::new(),
            source: String::new(),
            target: String::new(),
            #[cfg(target_os = "linux")]
            protons: Vec::new(),
            proton: String::new(),
            gamescope: false,
            gamescope_fullscreen: false,
            fit_enabled: true,
            fit_min_font: String::new(),
            tracer: false,
            frame_times: Default::default(),
            #[cfg(all(debug_assertions, not(test)))]
            screenshot: None,
        }
    }
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::install(&cc.egui_ctx);
        let (cfg, config_error) = match config::try_load_config() {
            Ok(cfg) => (cfg, None),
            Err(error) => (config::defaults(), Some(format!("{error:#}"))),
        };
        #[cfg(target_os = "linux")]
        let protons = runner::find_protons()
            .iter()
            .map(|p| runner::proton_name(p))
            .collect::<Vec<_>>();
        let mut app = App {
            window: {
                let mut window = window_state::Tracker::default();
                window.start(cc.storage);
                window
            },
            cfg,
            #[cfg(target_os = "linux")]
            protons,
            ..App::default()
        };
        app.read_settings();
        app.push_log("RPGMrt ready");
        if let Some(error) = config_error {
            app.report_problem(None, &format!("could not load configuration: {error}"));
            app.settings_error = Some(error);
        }
        match first_run::initial_step(&config::config_path()) {
            Ok(step) => {
                app.first_run = step;
            }
            Err(error) => {
                app.report_problem(None, &format!("could not check configuration: {error}"))
            }
        }
        #[cfg(all(debug_assertions, not(test)))]
        let load_library = screenshots::setup(&mut app);
        #[cfg(not(all(debug_assertions, not(test))))]
        let load_library = true;
        if load_library {
            app.refresh_library();
        }
        #[cfg(all(debug_assertions, not(test)))]
        let discover = app.screenshot.is_none();
        #[cfg(not(all(debug_assertions, not(test))))]
        let discover = true;
        if discover {
            app.discover_translators(&cc.egui_ctx);
            app.run_system_check();
        }
        app.read_data_size(&cc.egui_ctx);
        app
    }

    /// Initialize editable settings from the effective configuration.
    fn read_settings(&mut self) {
        let cfg = self.cfg.clone();
        let s = |k: &str, d: &str| config::get_str(&cfg, k, d).to_string();
        self.api_url = s("api_url", "");
        self.api_key.clear();
        self.model = s("model", config::DEFAULT_MODEL);
        self.source = s("source_language", "auto");
        self.target = s("target_language", "English");
        self.proton = s("proton", "");
        self.gamescope = config::get_bool(&cfg, "gamescope", false);
        self.gamescope_fullscreen = config::get_bool(&cfg, "gamescope_fullscreen", false);
        self.fit_enabled = config::get_bool(&cfg, "text_fit_enabled", true);
        self.fit_min_font = format_count(
            config::get_i64(
                &cfg,
                "text_fit_min_font_size",
                config::DEFAULT_TEXT_FIT_MIN_FONT_SIZE,
            )
            .clamp(config::DEFAULT_TEXT_FIT_MIN_FONT_SIZE, 96),
        );
        self.monitor = config::get_bool(&cfg, "measure_coverage", true);
        self.tracer = config::get_bool(&cfg, "trace_api", false);
        self.load_model_choices();
    }

    fn push_log(&self, line: &str) {
        println!("[{}] {line}", clock());
        // The window's console output is best effort when stdout is closed.
        let _ = std::io::stdout().flush();
    }

    fn report_problem(&self, game: Option<&Entry>, line: &str) {
        self.push_log(line);
        let game = game.map(|entry| crate::activity::GameRef {
            path: entry.path.clone(),
            title: library_panel::original_title(entry).into(),
        });
        crate::activity::problem(game.as_ref(), crate::activity::Severity::Error, line, "");
    }

    fn busy(&self) -> bool {
        self.job.is_some()
            || !self.game_jobs.is_empty()
            || !self.launch_jobs.is_empty()
            || !self.pending_injections.is_empty()
            || self.editor_working()
    }

    fn editor_working(&self) -> bool {
        self.editor.as_ref().is_some_and(editor::Editor::working)
    }

    fn active_game_job(&self) -> Option<&GameJob> {
        let path = &self.selected_entry()?.path;
        self.game_jobs
            .get(path)
            .or_else(|| self.launch_jobs.get(path))
    }

    fn active_game_job_mut(&mut self) -> Option<&mut GameJob> {
        let path = &self.entries.get(self.selected?)?.path;
        self.game_jobs.get_mut(path)
    }

    fn injection_waiting(&self) -> bool {
        self.selected_entry()
            .is_some_and(|entry| self.pending_injections.contains_key(&entry.path))
    }

    fn game_busy_reason(&self) -> Option<&'static str> {
        if self.injection_waiting() {
            return Some(if self.playing_this() {
                "Close the game to finish applying translations."
            } else {
                "Wait for the working copy to finish updating."
            });
        }
        if self
            .selected_entry()
            .is_some_and(|entry| self.auto_fix_finishing(&entry.path))
        {
            return Some("Wait for Auto fix to finish the seen lines, or press Stop.");
        }
        self.visible_job().map(job_wait_reason).or_else(|| {
            self.editor_working()
                .then_some("Wait for the editor to finish.")
        })
    }

    fn busy_reason(&self) -> Option<&'static str> {
        self.game_busy_reason()
            .or_else(|| {
                self.game_jobs
                    .values()
                    .next()
                    .map(|job| job_wait_reason(job.kind))
            })
            .or_else(|| (!self.launch_jobs.is_empty()).then_some("Wait for the game to start."))
            .or_else(|| {
                (!self.pending_injections.is_empty())
                    .then_some("Close the game waiting to apply translations.")
            })
    }

    /// Why the model can't be changed now. Translate and Auto fix take a new
    /// model between batches, so they never block a switch.
    fn switch_reason(&self) -> Option<&'static str> {
        let switchable = |kind: JobKind| matches!(kind, JobKind::Translate | JobKind::AutoFix);
        self.job
            .filter(|kind| !switchable(*kind))
            .map(job_wait_reason)
            .or_else(|| {
                self.game_jobs
                    .values()
                    .find(|job| !switchable(job.kind))
                    .map(|job| job_wait_reason(job.kind))
            })
            .or_else(|| {
                self.editor_working()
                    .then_some("Wait for the editor to finish.")
            })
    }

    fn visible_job(&self) -> Option<JobKind> {
        #[cfg(all(debug_assertions, not(test)))]
        if self.screenshot_scene("autofix-translating") || self.screenshot_scene("autofix-together")
        {
            return Some(JobKind::Translate);
        }
        self.active_game_job().map(|job| job.kind).or(self.job)
    }

    fn visible_phase(&self) -> JobKind {
        #[cfg(all(debug_assertions, not(test)))]
        if self.screenshot_scene("autofix-translating") || self.screenshot_scene("autofix-together")
        {
            return JobKind::Translate;
        }
        self.active_game_job().map_or(self.phase, |job| job.kind)
    }

    fn visible_progress(&self) -> &progress::RunProgress {
        self.active_game_job()
            .map_or(&self.run_progress, |job| &job.progress)
    }

    fn selected_entry(&self) -> Option<&Entry> {
        self.selected.and_then(|i| self.entries.get(i))
    }

    /// The game on screen is the one this window launched and it is still up.
    /// Only that greys `Play`: a second copy of the same game is never meant,
    /// while a second game is a perfectly normal thing to be playing.
    fn playing_this(&self) -> bool {
        self.selected_entry()
            .is_some_and(|entry| self.playing(&entry.path))
    }

    fn playing(&self, path: &std::path::Path) -> bool {
        #[cfg(all(debug_assertions, not(test)))]
        if [
            "autofix-translating",
            "autofix-playing",
            "autofix-working",
            "autofix-stopped",
            "autofix-together",
        ]
        .iter()
        .any(|scene| self.screenshot_scene(scene))
        {
            return self
                .selected_entry()
                .is_some_and(|entry| entry.path == path);
        }
        self.running
            .iter()
            .any(|r| r.path == path && r.process.is_running())
    }

    /// The config as the screen would run it — the pair on the Game row and the
    /// saved translator. Endpoint form drafts only take effect after testing.
    fn cfg_form(&self) -> Map<String, Value> {
        let mut cfg = self.cfg.clone();
        for (k, v) in [
            ("source_language", self.source.clone()),
            ("target_language", self.target.clone()),
        ] {
            cfg.insert(k.into(), v.into());
        }
        // Jobs run in the selected game's own mode.
        if let Some(entry) = self.selected_entry() {
            let copy = self.game_copy(entry);
            let draw_time =
                match crate::engine::mvmz::loadtime::TranslationMode::explicit(&self.cfg) {
                    Ok(Some(mode)) => {
                        mode == crate::engine::mvmz::loadtime::TranslationMode::DrawTime
                    }
                    _ => crate::game_mode::recorded_draw_time(&self.cfg, &entry.path),
                };
            let file_mode = if draw_time { "draw_time" } else { "load_time" };
            cfg.insert(
                "translation_mode".into(),
                if copy { "copy" } else { file_mode }.into(),
            );
            if !self.cfg.contains_key("working_copy") {
                cfg.insert(
                    "working_copy".into(),
                    if copy { "full" } else { "thin" }.into(),
                );
            }
        }
        cfg
    }

    /// Whether this game is written into a game copy ("Write translations
    /// into a game copy"), rather than translated as it loads.
    fn game_copy(&self, entry: &library::Entry) -> bool {
        if !crate::game_mode::supports_load_time(&entry.engine) {
            return true;
        }
        if let Ok(Some(mode)) = crate::engine::mvmz::loadtime::TranslationMode::explicit(&self.cfg)
        {
            return mode == crate::engine::mvmz::loadtime::TranslationMode::Copy;
        }
        crate::game_mode::recorded(&self.cfg, &entry.path)
            .unwrap_or_else(|| crate::game_mode::default_copy(&self.cfg))
    }

    /// Whether the selected game is translated as it loads.
    fn load_time_mode(&self) -> bool {
        self.selected_entry()
            .is_some_and(|entry| !self.game_copy(entry))
    }
}

fn job_wait_reason(kind: JobKind) -> &'static str {
    match kind {
        JobKind::Translate => "Wait for translation to finish or press Stop on the game page.",
        JobKind::Inject => "Wait for the working copy to finish updating.",
        JobKind::Launch => "Wait for the game to start.",
        JobKind::Switch => "Wait for the working copy to finish switching.",
        JobKind::Diagnose => "Wait for diagnostics to finish or press Stop on the game page.",
        JobKind::Download => "Wait for the download to finish or press Cancel.",
        _ => "Wait for the current operation to finish.",
    }
}

#[derive(Clone, Hash, PartialEq, Eq)]
struct PairKey {
    path: PathBuf,
    source: String,
    target: String,
}

impl PairKey {
    fn new(path: PathBuf, source: &str, target: &str) -> Self {
        Self {
            path,
            source: crate::lang::canonical_lang_key(source),
            target: crate::lang::canonical_lang_key(target),
        }
    }
}

#[cfg(test)]
pub(crate) fn settings_monitoring_label() -> &'static str {
    settings::MONITORING_LABEL
}

#[cfg(test)]
mod tests;
