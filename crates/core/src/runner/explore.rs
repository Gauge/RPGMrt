//! Run the internal MV/MZ explorer and summarize its monitor feed.

use super::{launch_game_inner, require_playable, InterruptFlag, LaunchOptions, GAME_ERRORS};
use crate::{
    cache::TranslationCache, config, detect::Game, engine::mvmz, extract, flow, observe, platform,
    workdir,
};
use anyhow::{ensure, Context, Result};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const MARKER: &str = "⟦EN⟧";
const BOOT_SECONDS: u64 = 90;
/// A diagnostic game whose log and observer stay silent this long is frozen.
const FREEZE_SECONDS: u64 = 45;
/// Restarts after a freeze, within the run's total budget.
const MAX_RESTARTS: usize = 3;
/// A restart needs time to boot and still sweep something.
const RESTART_MIN_SECONDS: u64 = 120;
pub(crate) const FROZE: &str = "froze";

#[doc(hidden)]
pub struct ExploreOptions {
    pub copy: PathBuf,
    pub source: String,
    pub report: PathBuf,
    pub proton: Option<String>,
    pub minutes: u64,
    pub map_seconds: u64,
    pub event_seconds: u64,
    pub stall_seconds: u64,
    pub steps: u32,
    pub seed: u32,
}

/// The game error log's version (`"v"` on every row). Every writer (the
/// launcher, BootGuard, the explorer) stamps 1.
const GAME_ERRORS_VERSION: u64 = 1;

fn log_records(copy: &Path, run: &str) -> Result<Vec<Value>> {
    read_log_records(
        BufReader::new(File::open(crate::game_store::copy_path(copy, GAME_ERRORS))?),
        run,
    )
}

/// One run's rows. A row of another version is skipped, as the play-event
/// reader does: the log is shared and append-only, so a newer writer's row
/// must not stop this run's report.
pub(super) fn read_log_records(reader: impl BufRead, run: &str) -> Result<Vec<Value>> {
    let mut out = Vec::new();
    let mut ended = false;
    for line in reader.split(b'\n') {
        let line = line?;
        if line.is_empty() {
            continue;
        }
        let record: Value = match serde_json::from_slice(&line) {
            Ok(record) => record,
            Err(_) if out.is_empty() || ended => continue,
            Err(error) => return Err(error).context("invalid game error log entry"),
        };
        if record["run"] == run && record["v"].as_u64() == Some(GAME_ERRORS_VERSION) {
            ended |= matches!(record["kind"].as_str(), Some("exit" | "crash"));
            out.push(record);
        }
    }
    Ok(out)
}

#[doc(hidden)]
pub fn explore_cli(opts: &ExploreOptions) -> Result<()> {
    platform::require_explorer_isolation()?;
    ensure!(
        (1..=1440).contains(&opts.minutes)
            && (1..=3600).contains(&opts.map_seconds)
            && (1..=3600).contains(&opts.event_seconds)
            && (1..=opts.event_seconds).contains(&opts.stall_seconds)
            && opts.steps > 0,
        "invalid explorer budgets (set positive limits and stall seconds at most event seconds)"
    );
    // A normal app directory can contain user saves, even for a sample game.
    let target_root = std::env::current_dir()?.join("target");
    let trial = target_root.join("trial-home");
    let home = config::app_dir().canonicalize()?;
    ensure!(
        trial.canonicalize()? == trial && home.parent() == Some(trial.as_path()),
        "the explorer requires a disposable home directly under target/trial-home"
    );
    let input = opts.copy.canonicalize()?;
    let source = workdir::read_source(&input)?;
    let original = source
        .as_ref()
        .map_or(input.as_path(), |entry| entry.original.as_path());
    if source.is_some() {
        workdir::guard_copy(&input, original)?;
    }
    let game = Game::detect(&original.to_string_lossy())?;
    crate::engine::data_for(&game).check_scan(&game)?;
    // The local sample library: the folder named by RPGMRT_SAMPLES.
    let library = std::path::PathBuf::from(
        std::env::var_os("RPGMRT_SAMPLES")
            .context("set RPGMRT_SAMPLES to the local sample library folder")?,
    )
    .canonicalize()?;
    let game_path = game.path.canonicalize()?;
    ensure!(
        game_path.starts_with(&library) && game_path != library,
        "the explorer only runs copies from the local sample library"
    );
    let (copy, target) = if let Some(source) = source {
        let target = source
            .target
            .context("the explorer requires a target in the copy marker")?;
        ensure!(
            !flow::same_language(&opts.source, &target),
            "choose distinct source and target languages"
        );
        (input, Some(target))
    } else {
        // Like the boot check, prepare an untreated clone for the same driver
        // path so we can compare a failure beyond the first menu.
        ensure!(
            !home.join("games").exists(),
            "untreated exploration requires a fresh trial home"
        );
        require_playable(&game.path)?;
        // A scratch target distinct from the configured target skips
        // adoption of any legacy copy beside the original.
        let copy = workdir::prepare_with_mode(
            &game,
            "English",
            "Spanish",
            workdir::CopyMode::Reuse,
            &mut |line| println!("{line}"),
        )?;
        (copy, None)
    };
    ensure!(
        !observe::capture_active(&copy)?,
        "the explorer copy already has an active monitor"
    );
    let results = target_root.join("explore");
    let parent = opts
        .report
        .parent()
        .context("report path needs a parent")?
        .canonicalize()?;
    ensure!(
        results.canonicalize()? == results && parent.starts_with(&results),
        "write explorer reports under target/explore"
    );
    let name = opts
        .report
        .file_name()
        .context("report path needs a filename")?;
    let report_path = parent.join(name);
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&report_path)?;
    let (events, status, elapsed_ms) = run_game(&game, &copy, opts, target.is_some())
        .unwrap_or_else(|error| {
            (
                vec![json!({"kind": "runner-error", "message": format!("{error:#}")})],
                "runner-failed".into(),
                0,
            )
        });
    let (coverage, monitor_error) = match target.as_ref() {
        Some(target) => match coverage(&game, &copy, &opts.source, target) {
            Ok(coverage) => (coverage, None),
            Err(error) => (Coverage::default(), Some(format!("{error:#}"))),
        },
        None => (Coverage::default(), None),
    };
    let issues = events
        .iter()
        .filter(|entry| {
            !matches!(
                entry["kind"].as_str(),
                Some("start" | "exit" | "guard" | "boot" | "font")
            ) && !entry["kind"]
                .as_str()
                .is_some_and(|kind| kind.starts_with("explore-") && kind != "explore-error")
        })
        .collect::<Vec<_>>();
    let mut runtime_status = status;
    if monitor_error.is_some() && matches!(runtime_status.as_str(), "completed" | "game-budget") {
        runtime_status = "monitor-failed".to_owned();
    }
    let result = json!({
        "v": 3, "status": runtime_status, "elapsed_ms": elapsed_ms,
        "source": opts.source, "target": target, "seed": opts.seed, "untreated": target.is_none(),
        "maps": distinct(&events, "explore-map", "map"),
        "map_sweeps": distinct(&events, "explore-map-sweep", "map"),
        "events": count(&events, "explore-event"),
        "common_events": distinct(&events, "explore-common", "common"),
        "menus": distinct(&events, "explore-menu", "scene"),
        "battles": count(&events, "explore-battle"),
        "overflow": coverage.overflow.json(),
        "coverage": coverage.json(),
        "monitor_error": monitor_error,
        "process_exit": events.iter().rev().find(|entry| matches!(entry["kind"].as_str(), Some("crash" | "exit"))),
        "errors_and_notices": issues,
        "driver": events.iter().filter(|entry| entry["kind"].as_str()
            .is_some_and(|kind| kind.starts_with("explore-") && kind != "explore-error")).collect::<Vec<_>>(),
    });
    serde_json::to_writer_pretty(&mut file, &result)?;
    writeln!(file)?;
    ensure!(
        matches!(runtime_status.as_str(), "completed" | "game-budget"),
        "explorer stopped with status {runtime_status}"
    );
    Ok(())
}

fn run_game(
    game: &Game,
    copy: &Path,
    opts: &ExploreOptions,
    measure: bool,
) -> Result<(Vec<Value>, String, u128)> {
    let interrupt = InterruptFlag::install()?;
    let capture = measure
        .then(|| observe::Capture::start(game, copy))
        .transpose()?;
    let launched = launch_game_inner(
        copy,
        &LaunchOptions {
            proton: opts.proton.as_deref(),
            gamescope: true,
            headless: true,
            width: 1280,
            height: 720,
            refresh: 60,
            ..Default::default()
        },
        false,
        capture.as_ref(),
        Some(
            &json!({
                "totalMs": opts.minutes * 60_000, "mapMs": opts.map_seconds * 1000,
                "eventMs": opts.event_seconds * 1000, "stallMs": opts.stall_seconds * 1000,
                "bootMs": BOOT_SECONDS * 1000, "steps": opts.steps, "seed": opts.seed,
            })
            .to_string(),
        ),
        &mut |line| println!("{line}"),
    );
    let outcome = match launched {
        Ok(run) => watch(
            run,
            &Watch {
                budget: Duration::from_secs(opts.minutes * 60),
                end: None,
                freeze_after: None,
            },
            &|| interrupt.is_set(),
            &mut |_| {},
        ),
        Err(error) => Ok((
            vec![json!({"kind": "launch-error", "message": format!("{error:#}")})],
            "launch-failed".into(),
            0,
        )),
    };
    // The feed remains available after deactivating capture.
    let capture_cleanup = capture.as_ref().map(observe::Capture::stop).transpose();
    let driver_cleanup = mvmz::explorer::install(game, copy, false);
    capture_cleanup?;
    driver_cleanup?;
    outcome
}

/// Limits for one game launch under the explorer.
struct Watch {
    /// The explorer's own budget, counted from its start.
    budget: Duration,
    /// A hard end shared by every launch of one diagnostic run.
    end: Option<Instant>,
    /// Silence after which a running game counts as frozen.
    freeze_after: Option<Duration>,
}

/// The modification state of a file the game appends to.
fn file_stamp(path: &Path) -> Option<(u64, std::time::SystemTime)> {
    let metadata = fs::metadata(path).ok()?;
    Some((metadata.len(), metadata.modified().ok()?))
}

fn explorer_end(record: &Value) -> Option<&str> {
    (record["kind"] == "explore-end").then(|| {
        record["message"]
            .as_str()
            .unwrap_or("invalid-driver-status")
    })
}

fn exited_status(records: &[Value]) -> &str {
    records.iter().find_map(explorer_end).unwrap_or_else(|| {
        if count(records, "crash") > 0 {
            "crashed"
        } else {
            "game-exited"
        }
    })
}

fn watch(
    run: super::RunningGame,
    limits: &Watch,
    cancelled: &dyn Fn() -> bool,
    record_event: &mut dyn FnMut(&Value),
) -> Result<(Vec<Value>, String, u128)> {
    let clock = Instant::now();
    let capped = |at: Instant| limits.end.map_or(at, |end| at.min(end));
    let mut deadline = capped(clock + Duration::from_secs(BOOT_SECONDS));
    let mut ready = false;
    // The explorer's heartbeat and the observer's flushes both stop when
    // the page's main loop is blocked.
    let copy_dir = run.errors.parent().map(Path::to_path_buf);
    let flushes = |dir: &Option<PathBuf>| {
        dir.as_ref().map(|dir| {
            [observe::FEED_FILE, observe::DIAG_FILE].map(|name| file_stamp(&dir.join(name)))
        })
    };
    let mut last_flush = flushes(&copy_dir);
    let mut active_at = Instant::now();
    let mut engine_failure_at = None;
    let mut offset = 0;
    let mut status = "game-exited".to_owned();
    let mut result = Ok(());
    while run.is_running() {
        // Read only newline-terminated records while the guard is appending.
        match fs::read(&run.errors) {
            Ok(bytes) => {
                if let Some(end) = bytes
                    .get(offset..)
                    .and_then(|tail| tail.iter().rposition(|byte| *byte == b'\n'))
                {
                    let end = offset + end;
                    let lines = bytes[offset..end].split(|byte| *byte == b'\n');
                    offset = end + 1;
                    for line in lines {
                        if let Ok(record) = serde_json::from_slice::<Value>(line) {
                            if record["run"] != run.run {
                                continue;
                            }
                            record_event(&record);
                            if record["kind"]
                                .as_str()
                                .is_some_and(|kind| kind.starts_with("explore-"))
                            {
                                active_at = Instant::now();
                            }
                            if !ready && record["kind"] == "explore-start" {
                                ready = true;
                                deadline =
                                    capped(Instant::now() + limits.budget + Duration::from_secs(5));
                            }
                            if record["kind"] == "engine_error" {
                                engine_failure_at.get_or_insert_with(Instant::now);
                            } else if record["kind"].as_str().is_some_and(|kind| {
                                kind.starts_with("explore-")
                                    && !matches!(kind, "explore-render-stalled" | "explore-alive")
                            }) {
                                engine_failure_at = None;
                            }
                            if let Some(end) = explorer_end(&record) {
                                status = end.into();
                                break;
                            }
                        }
                    }
                }
            }
            Err(error) => {
                result = Err(error).context("reading the explorer completion log");
                break;
            }
        }
        if status != "game-exited" {
            break;
        }
        if engine_failure_at.is_some_and(|at| at.elapsed() >= Duration::from_secs(5)) {
            status = "engine-failed".into();
            break;
        }
        let flushed = flushes(&copy_dir);
        if flushed != last_flush {
            last_flush = flushed;
            active_at = Instant::now();
        }
        if ready
            && limits
                .freeze_after
                .is_some_and(|after| active_at.elapsed() >= after)
        {
            status = FROZE.into();
            break;
        }
        if cancelled() || Instant::now() >= deadline {
            status = if cancelled() {
                "interrupted"
            } else if ready {
                "driver-timeout"
            } else {
                "boot-timeout"
            }
            .into();
            break;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    let errors = run.errors.clone();
    let run_id = run.run.clone();
    let copy = errors.parent().context("game log needs a parent")?;
    run.process.stop();
    run.process.wait()?;
    result?;
    let records = log_records(copy, &run_id)?;
    if status == "game-exited" {
        // The process can write its result and exit between polling ticks.
        status = exited_status(&records).into();
    }
    Ok((records, status, clock.elapsed().as_millis()))
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn run_diagnostic(
    copy: &Path,
    proton: Option<&str>,
    headless: bool,
    minutes: u64,
    seed: u32,
    driver: crate::diagnostics::Driver,
    cancelled: &dyn Fn() -> bool,
    progress: &mut dyn FnMut(crate::diagnostics::Stage),
) -> Result<crate::diagnostics::GameRun> {
    use crate::diagnostics::Stage;

    let original = workdir::read_source(copy)?.context("Diagnostic copy has no source.")?;
    workdir::guard_copy(copy, &original.original)?;
    let game = Game::detect(&original.original.to_string_lossy())?;
    let capture = observe::Capture::start(&game, copy)?;
    let started = Instant::now();
    let budget = Duration::from_secs(minutes * 60);
    // A restart's boot may run slightly past the explorer's own budget.
    let end = started + budget + Duration::from_secs(60);
    let mut events = Vec::new();
    let mut freezes = 0;
    let mut resume = Value::Null;
    let driver_name = driver.name();
    let status = loop {
        let remaining = budget.saturating_sub(started.elapsed());
        let mut config = json!({
            "totalMs": remaining.as_millis() as u64, "mapMs": 45_000, "eventMs": 20_000,
            "stallMs": 8_000, "bootMs": BOOT_SECONDS * 1000, "steps": 5000,
            "seed": seed, "diagnostic": true, "driver": driver_name,
            // How much of the run the player gets before the sweep takes the
            // rest (the 1.0 default: the first half in context).
            "playShare": driver.play_share(),
            "sweepAfter": driver.sweeps_after(),
        });
        if !resume.is_null() {
            config["resume"] = resume.clone();
        }
        let run = launch_game_inner(
            copy,
            &LaunchOptions {
                proton,
                headless,
                gamescope: headless,
                diagnostic: true,
                width: 1280,
                height: 720,
                refresh: 60,
                ..Default::default()
            },
            false,
            Some(&capture),
            Some(&config.to_string()),
            &mut |_| {},
        )?;
        let (launch, status, _) = watch(
            run,
            &Watch {
                budget: remaining,
                end: Some(end),
                freeze_after: Some(Duration::from_secs(FREEZE_SECONDS)),
            },
            cancelled,
            &mut |event| {
                if let Some(stage) = Stage::from_event(event) {
                    progress(stage);
                }
            },
        )?;
        events.extend(launch);
        if status != FROZE {
            break status;
        }
        let place = frozen_place(&events);
        let restart = freezes < MAX_RESTARTS
            && !cancelled()
            && budget.saturating_sub(started.elapsed()) >= Duration::from_secs(RESTART_MIN_SECONDS);
        events.push(json!({
            "kind": "explore-froze", "message": "Game froze",
            "context": {"map": place.map, "event": place.event, "page": place.page,
                "common": place.common, "restarted": restart},
        }));
        if !restart {
            break status;
        }
        freezes += 1;
        let mut skip: Vec<u64> = resume["skip"]
            .as_array()
            .map(|ids| ids.iter().filter_map(Value::as_u64).collect())
            .unwrap_or_default();
        skip.extend(place.map);
        let mut commons: Vec<u64> = resume["commons"]
            .as_array()
            .map(|ids| ids.iter().filter_map(Value::as_u64).collect())
            .unwrap_or_default();
        commons.extend(place.common);
        if driver.plays() {
            // Play restores the checkpoint it saved in the copy and skips
            // the event (or map) that froze.
            resume = json!({
                "checkpoint": true,
                "froze": {"map": place.map, "event": place.event},
            });
            continue;
        }
        resume = json!({
            // The sweep continues after the last map it started.
            "after": place.after.unwrap_or(0),
            "skip": skip, "commons": commons, "swept": place.swept,
            "menus": place.menus.map(|(done, total)| json!({"done": done, "total": total})),
        });
    };
    capture.stop()?;
    let status = if freezes > 0 && matches!(status.as_str(), "completed" | "game-budget") {
        // Restarts covered the rest, but the frozen maps were skipped.
        FROZE.to_owned()
    } else {
        status
    };
    Ok(classify_start(events, status))
}

/// Where the explorer was when its log went silent.
#[derive(Debug, Default, PartialEq)]
struct FrozenPlace {
    /// The map the game was on or loading.
    map: Option<u64>,
    event: Option<u64>,
    page: Option<u64>,
    common: Option<u64>,
    /// The last map whose sweep started before the freeze.
    after: Option<u64>,
    swept: u64,
    menus: Option<(u64, u64)>,
}

fn frozen_place(events: &[Value]) -> FrozenPlace {
    let mut place = FrozenPlace::default();
    // Only the latest launch's records describe this freeze.
    let latest = events
        .iter()
        .rposition(|event| event["kind"] == "explore-start")
        .unwrap_or(0);
    // The sweep position carries over from earlier launches.
    for event in events {
        let context = &event["context"];
        match (event["kind"].as_str(), event["message"].as_str()) {
            (Some("explore-map-sweep"), _) => place.after = context["map"].as_u64(),
            (Some("explore-resume"), _) => {
                place.after = place.after.max(context["after"].as_u64());
            }
            (Some("explore-progress"), Some("maps")) => {
                place.swept = context["done"].as_u64().unwrap_or(place.swept);
            }
            (Some("explore-progress"), Some("menus")) => {
                place.menus = context["done"].as_u64().zip(context["total"].as_u64());
            }
            _ => {}
        }
    }
    if let Some(last) = events[latest..].iter().rev().find(|event| {
        event["kind"].as_str().is_some_and(|kind| {
            kind.starts_with("explore-") && kind != "explore-alive" && kind != "explore-progress"
        }) && event["context"]["map"].as_u64().is_some()
    }) {
        let context = &last["context"];
        place.map = context["map"].as_u64();
        place.event = context["event"].as_u64();
        place.page = context["page"].as_u64();
        place.common = context["common"].as_u64();
    }
    place
}

/// A game that exits before the explorer starts never reached a scene, and
/// its error output says why.
fn classify_start(events: Vec<Value>, status: String) -> crate::diagnostics::GameRun {
    use crate::diagnostics::{GameRun, FAILED_TO_START};

    let started = events.iter().any(|event| event["kind"] == "explore-start");
    let not_started =
        !started && matches!(status.as_str(), "game-exited" | "crashed" | "boot-timeout");
    let detail = if not_started {
        events
            .iter()
            .rev()
            .find(|event| matches!(event["kind"].as_str(), Some("crash" | "exit")))
            .and_then(|event| event["stderr_tail"].as_array())
            .map(|lines| {
                lines
                    .iter()
                    .filter_map(|line| line.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    let status = if not_started && status != "boot-timeout" {
        FAILED_TO_START.to_owned()
    } else {
        status
    };
    GameRun {
        events,
        status,
        detail,
    }
}

fn count(events: &[Value], kind: &str) -> usize {
    events.iter().filter(|entry| entry["kind"] == kind).count()
}

fn distinct(events: &[Value], kind: &str, context: &str) -> BTreeSet<String> {
    events
        .iter()
        .filter(|entry| entry["kind"] == kind)
        .filter_map(|entry| {
            let item = &entry["context"][context];
            if let Some(id) = item.as_u64() {
                Some(id.to_string())
            } else {
                item.as_str().map(str::to_owned)
            }
        })
        .collect()
}

#[derive(Default)]
pub(crate) struct Sighting {
    pub windows: BTreeSet<String>,
    pub commands: BTreeSet<String>,
    pub stacks: BTreeSet<String>,
    pub routes: BTreeSet<String>,
    pub plugins: BTreeSet<String>,
    /// Where it was drawn, for the local issue log only.
    pub seen: crate::diagnostics::Seen,
    seen_in_window: bool,
    expanded: bool,
}

#[derive(Default)]
pub(crate) struct ScreenFeed {
    pub draws: BTreeMap<String, Sighting>,
    pub snapshots: usize,
    pub overflow: OverflowReport,
    pub titles: BTreeSet<String>,
}

#[derive(Default)]
struct Coverage {
    snapshots: usize,
    drawn: usize,
    marked: usize,
    source: usize,
    runtime: usize,
    missing: Vec<Value>,
    window_title_misses: Vec<String>,
    capitalisation_intake: Vec<String>,
    unreadable_data: Vec<String>,
    overflow: OverflowReport,
}

#[derive(Default)]
pub(crate) struct OverflowReport {
    measured: bool,
    pub count: u64,
    by_window: BTreeMap<String, u64>,
    pub by_category: BTreeMap<&'static str, u64>,
    details: BTreeMap<String, Value>,
}

impl OverflowReport {
    fn record(&mut self, snapshot: &Value, marker_only: bool) {
        let Some(rows) = snapshot["overflow"].as_array() else {
            return;
        };
        self.measured = true;
        for row in rows {
            let (Some(text), Some(window), Some(count)) = (
                row["t"].as_str(),
                row["window"].as_str(),
                row["count"].as_u64(),
            ) else {
                continue;
            };
            let scrolled;
            let row = if window == "Window_ScrollText" {
                // Scrolling text moves its contents through the viewport by
                // design: height and line capacity are not overflow there.
                let mut copy = row.clone();
                if let Some(geometry) = copy["overflow"].as_object_mut() {
                    for field in ["lines", "height", "top", "bottom"] {
                        geometry.remove(field);
                    }
                }
                if !copy["overflow"].as_object().is_some_and(|geometry| {
                    geometry
                        .values()
                        .any(|n| n.as_f64().is_some_and(|n| n > 0.5))
                }) {
                    continue;
                }
                scrolled = copy;
                &scrolled
            } else {
                row
            };
            if !marker_only || text.contains(MARKER) {
                self.count = self.count.saturating_add(count);
                let window_count = self.by_window.entry(window.to_owned()).or_default();
                *window_count = window_count.saturating_add(count);
                let geometry = &row["overflow"];
                let positive = |field: &str| geometry[field].as_f64().is_some_and(|n| n > 0.5);
                let at_limits = positive("limits");
                let at_floor = row["size"]
                    .as_f64()
                    .zip(row["floor"].as_f64())
                    .is_some_and(|(size, floor)| size <= floor);
                for (category, present) in [
                    ("overflow_at_limits", at_limits),
                    (
                        "width_at_floor",
                        positive("width") && at_floor && !at_limits,
                    ),
                    ("width", positive("width") && !at_floor && !at_limits),
                    ("line_capacity", positive("lines") || positive("height")),
                    ("left_edge", positive("left")),
                    ("right_edge", positive("right")),
                    ("vertical_edge", positive("top") || positive("bottom")),
                    ("cell_overlap", positive("cell")),
                ] {
                    if present {
                        let total = self.by_category.entry(category).or_default();
                        *total = total.saturating_add(count);
                    }
                }
                let mut geometry = row.clone();
                if let Some(fields) = geometry.as_object_mut() {
                    fields.remove("count");
                }
                let details = self.details.entry(geometry.to_string()).or_insert_with(|| {
                    geometry["count"] = 0.into();
                    geometry
                });
                details["count"] = details["count"]
                    .as_u64()
                    .unwrap_or(0)
                    .saturating_add(count)
                    .into();
            }
        }
    }

    /// Each distinct overflow geometry with its total count.
    pub(crate) fn rows(&self) -> impl Iterator<Item = &Value> {
        self.details.values()
    }

    fn json(&self) -> Value {
        if !self.measured {
            return Value::Null;
        }
        let details: Vec<&Value> = self.details.values().collect();
        json!({
            "count": self.count, "by_window": self.by_window,
            "by_category": self.by_category, "details": details
        })
    }
}

impl Coverage {
    fn json(self) -> Value {
        json!({
            "snapshots": self.snapshots, "drawn": self.drawn, "marked": self.marked,
            "source": self.source, "runtime": self.runtime, "untranslated": self.missing,
            "window_title_misses": self.window_title_misses,
            "capitalisation_intake": self.capitalisation_intake,
            "unreadable_data": self.unreadable_data,
        })
    }
}

impl Sighting {
    pub(crate) fn window_title() -> Self {
        Self {
            routes: ["window-title".into()].into(),
            ..Self::default()
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn add_sighting(
    draws: &mut BTreeMap<String, Sighting>,
    text: &str,
    class: Option<&str>,
    window: bool,
    command: Option<&str>,
    expanded: bool,
    snapshot: &Value,
    origin: &Value,
) {
    for line in text.lines() {
        let key = observe::sighting_key(line);
        if key.chars().any(char::is_alphabetic) {
            let sighting = draws.entry(key).or_default();
            sighting.seen.record(snapshot, origin, line, window);
            sighting.seen_in_window |= window;
            sighting.expanded |= expanded;
            if let Some(class) = class {
                sighting.windows.insert(class.to_owned());
            }
            if let Some(command) = command {
                sighting.commands.insert(command.to_owned());
            }
        }
    }
}

fn add_provenance(draws: &mut BTreeMap<String, Sighting>, text: &str, row: &Value) {
    for line in text.lines() {
        if let Some(sighting) = draws.get_mut(&observe::sighting_key(line)) {
            if let Some(route) = row["route"].as_str() {
                sighting.routes.insert(route.into());
            }
            if let Some(plugin) = row["plugin"].as_str() {
                sighting.plugins.insert(plugin.into());
            }
        }
    }
}

pub(crate) fn read_draws(feed: impl BufRead, marker_only: bool) -> Result<ScreenFeed> {
    read_draws_with(feed, marker_only, !marker_only)
}

/// `marker_only` limits overflow to marked text; `provenance` keeps routes.
pub(crate) fn read_draws_with(
    feed: impl BufRead,
    marker_only: bool,
    provenance: bool,
) -> Result<ScreenFeed> {
    let mut draws = BTreeMap::<String, Sighting>::new();
    let mut sources = BTreeMap::<String, BTreeSet<String>>::new();
    let mut sites = BTreeMap::<String, BTreeSet<String>>::new();
    let mut normalizer = observe::DrawRuns::default();
    let mut snapshots = 0;
    let mut overflow = OverflowReport::default();
    let mut titles = BTreeSet::new();
    for line in feed.lines() {
        let mut snapshot = observe::decode_snapshot(line?.as_bytes())?;
        overflow.record(&snapshot, marker_only);
        snapshots += 1;
        for prefix in normalizer.normalize(&mut snapshot) {
            let key = observe::sighting_key(&prefix);
            if draws.get(&key).is_some_and(|entry| !entry.seen_in_window) {
                draws.remove(&key);
            }
        }
        // Choice lists and battle log queues can contain off-screen entries.
        // Only visible window rows and normalized draw calls count.
        titles.extend(observe::window_titles(&snapshot).map(str::to_owned));
        for row in observe::screen_rows(&snapshot) {
            if let Some(text) = row["t"].as_str() {
                let class = row["cls"].as_str().or_else(|| row["window"].as_str());
                let command = observe::where_hint(&row["w"])
                    .map(|hint| format!("{} · {hint}", observe::where_text(&row["w"])));
                add_sighting(
                    &mut draws,
                    text,
                    class,
                    row["raster"] != true,
                    command.as_deref(),
                    row["expanded"] == true,
                    &snapshot,
                    &row["w"],
                );
                if provenance {
                    add_provenance(&mut draws, text, row);
                }
            }
        }
        let lines = snapshot["lines"]
            .as_array()
            .or_else(|| snapshot["drawn"].as_array());
        for row in lines.into_iter().flatten() {
            if let Some(text) = row["t"].as_str() {
                add_sighting(
                    &mut draws,
                    text,
                    row["w"].as_str(),
                    false,
                    None,
                    false,
                    &snapshot,
                    &Value::Null,
                );
                if provenance {
                    add_provenance(&mut draws, text, row);
                }
            }
        }
        for comment in snapshot["comments"].as_array().into_iter().flatten() {
            if let Some(hint) = observe::where_hint(comment) {
                for text in comment["draws"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                {
                    sources
                        .entry(observe::sighting_key(text))
                        .or_default()
                        .insert(format!(
                            "comment-tag · {} · {hint}",
                            observe::where_text(comment)
                        ));
                }
            }
        }
        for row in snapshot["sites"].as_array().into_iter().flatten() {
            if let (Some(text), Some(stack)) = (row["t"].as_str(), row["stack"].as_str()) {
                for line in text.lines() {
                    let found = sites.entry(observe::sighting_key(line)).or_default();
                    if found.len() < 4 {
                        found.insert(stack.to_owned());
                    }
                }
            }
        }
        for row in snapshot["src"].as_array().into_iter().flatten() {
            if let (Some(text), Some(hint)) = (row["t"].as_str(), observe::where_hint(&row["w"])) {
                let origin = format!("{} · {hint}", observe::where_text(&row["w"]));
                for line in text.lines() {
                    sources
                        .entry(observe::sighting_key(line))
                        .or_default()
                        .insert(origin.clone());
                }
            }
        }
    }
    ensure!(snapshots > 0, "screen monitor feed was empty");
    for (text, sighting) in &mut draws {
        if let Some(commands) = sources.remove(text) {
            sighting.commands.extend(commands);
        }
        if let Some(stacks) = sites.remove(text) {
            sighting.stacks = stacks;
        }
    }
    Ok(ScreenFeed {
        draws,
        snapshots,
        overflow,
        titles,
    })
}

pub(crate) fn index_data(
    value: &Value,
    file: &str,
    path: &mut Vec<extract::Seg>,
    index: &mut BTreeMap<String, BTreeSet<String>>,
) {
    match value {
        Value::String(text) => {
            for line in text.lines() {
                if let Some(locations) = index.get_mut(&observe::sighting_key(line)) {
                    if locations.len() < 20 {
                        locations
                            .insert(format!("{file} · {}", extract::format_location(path, None)));
                    }
                }
            }
        }
        Value::Array(items) => {
            for (i, item) in items.iter().enumerate() {
                path.push(extract::Seg::Idx(i));
                index_data(item, file, path, index);
                path.pop();
            }
        }
        Value::Object(items) => {
            for (key, item) in items {
                path.push(extract::Seg::Key(key.clone()));
                index_data(item, file, path, index);
                path.pop();
            }
        }
        _ => {}
    }
}

fn answer_status(original: &str, answer: Option<&str>, written: Option<&str>) -> &'static str {
    match (answer, written) {
        (None, _) => "no cached answer",
        (Some(answer), _) if answer == original => "cached source unchanged",
        (Some(answer), _) if !crate::scriptcheck::safe_to_inject(original, answer) => {
            "unsafe cached answer"
        }
        (Some(answer), Some(written))
            if written.trim() == answer.trim() && answer.contains(MARKER) =>
        {
            "marked in copy"
        }
        (Some(answer), Some(written)) if written.trim() == answer.trim() => {
            "unmarked answer in copy"
        }
        (Some(_), Some(written)) if written == original => "cached rewrite absent from copy",
        (Some(_), Some(_)) => "copy value differs",
        (Some(answer), None) if answer.contains(MARKER) => "marker cached, copy unverified",
        (Some(_), None) => "unmarked answer cached, copy unverified",
    }
}

fn coverage(game: &Game, copy: &Path, source: &str, target: &str) -> Result<Coverage> {
    let feed = File::open(crate::game_store::copy_path(copy, observe::FEED_FILE))
        .context("no screen monitor feed")?;
    let ScreenFeed {
        draws,
        snapshots,
        overflow,
        titles,
    } = read_draws(BufReader::new(feed), true)?;
    let mut result = Coverage {
        snapshots,
        drawn: draws.len(),
        overflow,
        ..Default::default()
    };
    let mut missing = BTreeMap::new();
    for (text, sighting) in draws {
        if text.contains(MARKER) {
            result.marked += 1;
            continue;
        }
        let verdict = crate::scriptcheck::observed_completeness(&text, source, target);
        let runtime_eligible = observe::runtime_display(&text)
            && observe::runtime_source_language(&text, source, target);
        if runtime_eligible
            && crate::rpgmaker::is_translatable(&text)
            && crate::scriptcheck::capitalised_source(&text, source, target)
            && !observe::runtime_abstention_fallback(&text, source, target)
        {
            result.capitalisation_intake.push(text.clone());
        }
        if matches!(verdict, "untranslated" | "partial") || runtime_eligible {
            missing.insert(text, (sighting, verdict, runtime_eligible));
        }
    }
    let cfg = config::try_load_config()?;
    let scan = flow::scan_cfg(&cfg, game)?;
    let assets = game.assets();
    let extraction = extract::extract(game, scan.as_ref(), assets.as_ref())?;
    let extracted_text: BTreeSet<_> = extraction.unique.iter().map(String::as_str).collect();
    result
        .capitalisation_intake
        .retain(|text| !extracted_text.contains(text.as_str()));
    let cache = TranslationCache::for_game(&game.path, source, target)?;
    result.window_title_misses = titles
        .into_iter()
        .filter(|text| {
            !text.contains(MARKER)
                && observe::window_title_missed(
                    text,
                    source,
                    target,
                    &game.title,
                    cache.get(&game.title),
                )
        })
        .collect();
    let extract_locations = extraction
        .locations
        .iter()
        .map(|(file, path, text)| (file, path, text, None, None))
        .chain(extraction.script_lits.iter().map(|lit| {
            (
                &lit.relfile,
                &lit.path,
                &lit.value,
                lit.command,
                Some(lit.start),
            )
        }));
    let mut extracted = BTreeMap::<String, BTreeSet<String>>::new();
    let mut evidence = BTreeMap::<String, BTreeSet<(String, &'static str, &'static str)>>::new();
    let mut copy_data = BTreeMap::new();
    for (file, path, text, command, offset) in extract_locations {
        for line in text.lines() {
            let key = observe::sighting_key(line);
            if !missing.contains_key(&key) {
                continue;
            }
            let location = format!("{file} · {}", extract::format_location(path, command));
            let answer = cache.get_at(file, path, offset, text);
            let written = if offset.is_none() {
                copy_data
                    .entry(file)
                    .or_insert_with(|| mvmz::explorer::extracted_document(game, copy, file).ok())
                    .as_ref()
                    .and_then(|data| mvmz::data::read_parameter_text(data, path))
            } else {
                None
            };
            let join = if text != line {
                "line of extracted text"
            } else if key != *text {
                "normalized"
            } else {
                "exact"
            };
            let status = answer_status(text, answer, written.as_deref());
            evidence
                .entry(key.clone())
                .or_default()
                .insert((location.clone(), join, status));
            extracted.entry(key).or_default().insert(location);
        }
    }
    let mut in_data = missing
        .keys()
        .filter(|text| !extracted.contains_key(*text))
        .map(|text| (text.clone(), BTreeSet::new()))
        .collect::<BTreeMap<_, _>>();
    if !in_data.is_empty() {
        for file in crate::engine::data_for(game).data_files(game) {
            match mvmz::explorer::extracted_document(game, &game.path, &file) {
                Ok(data) => index_data(&data, &file, &mut Vec::new(), &mut in_data),
                Err(error) => result.unreadable_data.push(format!("{file}: {error:#}")),
            }
        }
    }
    let mut code = mvmz::explorer::code_matches(
        game,
        &in_data
            .iter()
            .filter(|(_, locations)| locations.is_empty())
            .map(|(text, _)| text.as_str())
            .collect(),
    );
    for (text, (sighting, verdict, eligible)) in missing {
        let runtime = eligible && !extracted.contains_key(&text);
        let is_source = matches!(verdict, "untranslated" | "partial");
        result.runtime += usize::from(runtime);
        result.source += usize::from(is_source);
        let extraction = extracted.remove(&text).unwrap_or_default();
        let extraction_evidence = evidence.remove(&text).unwrap_or_default().into_iter()
            .map(|(location, matching, status)| json!({"location": location, "match": matching, "status": status}))
            .collect::<Vec<_>>();
        let data = in_data.remove(&text).unwrap_or_default();
        let code = code.remove(&text).unwrap_or_default();
        let category = if !extraction.is_empty() {
            "extracted"
        } else if sighting.expanded {
            "expanded message"
        } else if !data.is_empty() {
            "data outside extraction"
        } else if !sighting.commands.is_empty() {
            "event command"
        } else if code
            .iter()
            .any(|(_, kind)| *kind == "plugin source literal")
        {
            "possible plugin source literal"
        } else if !code.is_empty() {
            "possible engine source literal"
        } else {
            "draw only"
        };
        result.missing.push(json!({
            "text": text, "verdict": verdict, "runtime_candidate": runtime, "category": category,
            "windows": sighting.windows, "commands": sighting.commands,
            "extraction": extraction, "extraction_evidence": extraction_evidence, "data": data,
            "code": code.into_iter().map(|(file, kind)| json!({"file": file, "kind": kind})).collect::<Vec<_>>(),
        }));
    }
    Ok(result)
}

#[cfg(test)]
mod start_tests {
    use super::{classify_start, exited_status, read_log_records};
    use serde_json::json;

    #[test]
    fn the_game_error_log_reads_version_one_rows_and_skips_others() {
        let log = [
            json!({"v": 1, "run": "a", "kind": "start"}),
            json!({"v": 2, "run": "a", "kind": "crash"}),
            json!({"run": "a", "kind": "crash"}),
            json!({"v": 1, "run": "b", "kind": "exit"}),
            json!({"v": 1, "run": "a", "kind": "exit"}),
        ]
        .map(|row| row.to_string())
        .join("\n");
        let rows = read_log_records(log.as_bytes(), "a").unwrap();
        let kinds: Vec<_> = rows
            .iter()
            .map(|row| row["kind"].as_str().unwrap())
            .collect();
        assert_eq!(kinds, ["start", "exit"]);
    }

    #[test]
    fn the_final_game_log_recovers_completion_written_just_before_exit() {
        let rows = [
            json!({"kind": "explore-start"}),
            json!({"kind": "explore-end", "message": "completed"}),
            json!({"kind": "exit"}),
        ];
        assert_eq!(exited_status(&rows), "completed");
        assert_eq!(exited_status(&rows[2..]), "game-exited");
        assert_eq!(exited_status(&[json!({"kind": "crash"})]), "crashed");
    }

    #[test]
    fn game_exit_before_the_explorer_starts_is_a_failed_start_with_its_errors() {
        let events = vec![
            json!({"kind": "start"}),
            json!({"kind": "exit", "stderr_tail": ["OSError: [Errno 30] Read-only file system"]}),
        ];
        let run = classify_start(events, "game-exited".into());
        assert_eq!(run.status, "failed-to-start");
        assert_eq!(run.detail, ["OSError: [Errno 30] Read-only file system"]);
        let run = classify_start(vec![json!({"kind": "crash"})], "crashed".into());
        assert_eq!(run.status, "failed-to-start");
        let hung = classify_start(
            vec![json!({"kind": "exit", "stderr_tail": ["err: x"]})],
            "boot-timeout".into(),
        );
        assert_eq!(
            (hung.status.as_str(), hung.detail.len()),
            ("boot-timeout", 1)
        );
        let started = classify_start(
            vec![
                json!({"kind": "explore-start"}),
                json!({"kind": "exit", "stderr_tail": ["err: x"]}),
            ],
            "game-exited".into(),
        );
        assert_eq!(started.status, "game-exited");
        assert!(started.detail.is_empty());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_freeze_is_placed_on_the_latest_launch_and_continues_after_the_last_sweep() {
        let events = vec![
            json!({"kind": "explore-start"}),
            json!({"kind": "explore-progress", "message": "menus", "context": {"done": 10, "total": 10}}),
            json!({"kind": "explore-map-sweep", "context": {"map": 2}}),
            json!({"kind": "explore-progress", "message": "maps", "context": {"done": 2, "total": 76}}),
            json!({"kind": "explore-event", "context": {"map": 2, "event": 7, "page": 1}}),
            json!({"kind": "explore-map", "context": {"map": 3}}),
            json!({"kind": "explore-alive", "context": {"map": 9}}),
        ];
        assert_eq!(
            frozen_place(&events),
            FrozenPlace {
                map: Some(3),
                event: None,
                page: None,
                common: None,
                after: Some(2),
                swept: 2,
                menus: Some((10, 10)),
            }
        );
        // A second launch resumes after map 2, then freezes in a common event.
        let mut more = events;
        more.extend([
            json!({"kind": "explore-start"}),
            json!({"kind": "explore-resume", "context": {"map": 4, "after": 2}}),
            json!({"kind": "explore-common", "context": {"common": 8, "map": 4}}),
        ]);
        let place = frozen_place(&more);
        assert_eq!(
            (place.map, place.common, place.after),
            (Some(4), Some(8), Some(2))
        );
    }

    #[test]
    fn counts_marked_overflow_occurrences_and_distinguishes_missing_measurements() {
        let legacy = json!({"v":2, "visible":[]});
        let measured = json!({"v":3, "overflow":[]});
        let marked = json!({
            "window":"Window_Help", "t":"⟦EN⟧Fixture", "box":[80,24], "size":12, "floor":12,
            "overflow":{"width":15,"cell":3}, "count":2
        });
        let rows = json!({"v":3, "overflow":[marked, {
            "window":"Window_Help", "t":"Unmarked fixture", "count":7
        }]});
        let overflow = read_draws(format!("{legacy}\n").as_bytes(), true)
            .unwrap()
            .overflow;
        assert!(overflow.json().is_null());
        let overflow = read_draws(format!("{measured}\n").as_bytes(), true)
            .unwrap()
            .overflow;
        assert_eq!(overflow.json()["count"], 0);
        let feed = format!("{legacy}\n{rows}\n{rows}\n");
        let overflow = read_draws(feed.as_bytes(), true).unwrap().overflow;
        let overflow = overflow.json();
        assert_eq!(overflow["count"], 4);
        assert_eq!(overflow["by_window"]["Window_Help"], 4);
        assert_eq!(
            overflow["by_category"],
            json!({"width_at_floor": 4, "cell_overlap": 4})
        );
        assert_eq!(overflow["details"][0]["overflow"]["cell"], 3);
        assert_eq!(overflow["details"][0]["count"], 4);

        let clipped = json!({"v":3, "overflow":[{
            "window":"Window_Help", "t":"⟦EN⟧Clipped", "box":[40,24], "size":8, "floor":8,
            "overflow":{"width":8,"limits":8}, "count":3
        }]});
        let feed = read_draws(format!("{clipped}\n").as_bytes(), true).unwrap();
        assert_eq!(
            feed.overflow.json()["by_category"],
            json!({"overflow_at_limits": 3})
        );

        let scrolling = json!({"v":3, "overflow":[{
            "window":"Window_ScrollText", "t":"⟦EN⟧Scrolled", "box":[600,400], "size":28, "floor":8,
            "overflow":{"lines":3,"height":40,"bottom":41,"top":0}, "count":2
        }, {
            "window":"Window_ScrollText", "t":"⟦EN⟧Scrolled wide", "box":[600,400], "size":28, "floor":8,
            "overflow":{"right":12,"bottom":5}, "count":1
        }]});
        let feed = read_draws(format!("{scrolling}\n").as_bytes(), true).unwrap();
        let overflow = feed.overflow.json();
        assert_eq!(overflow["count"], 1);
        assert_eq!(overflow["by_category"], json!({"right_edge": 1}));
    }

    #[test]
    fn counts_visible_rows_and_joins_command_provenance() {
        let snapshot = json!({
            "v": 2, "scene": "Scene_Map", "mapId": 1,
            "window_title": {"t": "⟦EN⟧Desktop title", "route": "window-title"},
            "visible": [
                {"t": "Legacy desktop title", "window": "dom", "cls": "Title", "route": "dom"},
                {"t": "Visible message", "window": "message window", "cls": "Window_Message"},
                {"t": "Visible message", "window": "message window", "cls": "Window_Message"},
            ],
            "windows": [{"w": "Window_Command", "items": ["Offscreen choice"]}],
            "log": ["Queued but never drawn"],
            "lines": [{"t": "⟦EN⟧Marked label", "w": "Window_Command"}],
            "src": [
                {"t": "Other paragraph\nVisible message", "w": {"map": 1, "event": 4, "page": 2, "cmd": 2, "code": 101}},
                {"t": "Never drawn", "w": {"map": 1, "event": 5, "page": 1, "cmd": 0, "code": 101}}
            ]
        }).to_string();
        let ScreenFeed {
            draws,
            snapshots,
            titles,
            ..
        } = read_draws(snapshot.as_bytes(), true).unwrap();
        assert_eq!(snapshots, 1);
        assert_eq!(draws.len(), 2);
        assert_eq!(
            titles,
            ["Legacy desktop title".into(), "⟦EN⟧Desktop title".into()].into()
        );
        assert!(draws.keys().any(|text| text.contains(MARKER)));
        assert!(draws["Visible message"].windows.contains("Window_Message"));
        assert!(draws["Visible message"]
            .commands
            .iter()
            .any(|hint| hint.contains("Map001.json → events[4].pages[1].list[2]")));
    }

    #[test]
    fn indexes_only_the_requested_display_text_in_original_data() {
        let mut index = BTreeMap::from([("Visible label".into(), BTreeSet::new())]);
        let data = json!([null, {"name": "Visible label", "note": "Unrelated internal data"}]);
        index_data(&data, "data/Items.json", &mut Vec::new(), &mut index);
        assert_eq!(
            index,
            BTreeMap::from([(
                "Visible label".into(),
                BTreeSet::from(["data/Items.json · /1/name".into()]),
            )])
        );
    }

    #[test]
    fn extraction_evidence_separates_absent_answers_and_written_markers() {
        let source = "The lantern is lit";
        let answer = "⟦EN⟧3728";
        assert_eq!(
            answer_status(source, None, Some(source)),
            "no cached answer"
        );
        assert_eq!(
            answer_status(source, Some(answer), Some(source)),
            "cached rewrite absent from copy"
        );
        assert_eq!(
            answer_status(source, Some(answer), Some(answer)),
            "marked in copy"
        );
    }
}
