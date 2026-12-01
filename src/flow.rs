//! The work a worker thread does and the report it produces.
//!
//! These four functions are the whole tool. The CLI is a thin parser around
//! them and the GUI is a thin widget tree around them, which is the only way to
//! guarantee that "what the button does" and "what the manual says" stay the
//! same program.

use crate::cache::TranslationCache;
use crate::config::{self};
use crate::detect::Game;
use crate::engine::mvmz::loadtime;
use crate::engine::ScanCfg;
use crate::extract;
use crate::telemetry;
use crate::workdir;
use serde_json::Map;
use serde_json::Value;

/// An explicit source selection wins over config. An empty value means auto.
pub fn source_language(cfg: &Map<String, Value>, pinned: Option<&str>) -> String {
    pinned
        .or_else(|| cfg.get("source_language").and_then(Value::as_str))
        .map(str::trim)
        .filter(|s| !s.eq_ignore_ascii_case("auto") && !s.eq_ignore_ascii_case("unknown"))
        .unwrap_or_default()
        .to_string()
}

pub const SOURCE_NOT_DETECTED: &str = "source language not detected yet";
pub(crate) const PICK_SOURCE: &str =
    "Could not confidently detect the source language. Pick it in the game page or pass --lang.";
const SOURCE_STATE_VERSION: u32 = 1;

#[derive(serde::Serialize, serde::Deserialize)]
struct DetectedSource {
    version: u32,
    source: String,
}

fn source_state_path(game: &std::path::Path) -> anyhow::Result<std::path::PathBuf> {
    use sha2::{Digest, Sha256};
    let game = game.canonicalize()?;
    let key = Sha256::digest(game.as_os_str().as_encoded_bytes());
    Ok(config::state_dir().join(format!("source-{key:x}.json")))
}

pub fn game_source_language(
    cfg: &Map<String, Value>,
    pinned: Option<&str>,
    game: &std::path::Path,
) -> anyhow::Result<Option<String>> {
    let explicit = source_language(cfg, pinned);
    if !explicit.is_empty() {
        return Ok(Some(explicit));
    }
    let path = source_state_path(game)?;
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    let state: DetectedSource =
        config::parse_versioned(&bytes, "source state", SOURCE_STATE_VERSION.into())?;
    let source = source_language(&Map::new(), Some(&state.source));
    Ok((!source.is_empty()).then_some(source))
}

pub(crate) fn save_detected_source(game: &std::path::Path, source: &str) -> anyhow::Result<()> {
    anyhow::ensure!(
        !source_language(&Map::new(), Some(source)).is_empty(),
        "{SOURCE_NOT_DETECTED}"
    );
    let path = source_state_path(game)?;
    std::fs::create_dir_all(config::state_dir())?;
    let state = DetectedSource {
        version: SOURCE_STATE_VERSION,
        source: source.to_owned(),
    };
    config::atomic_write(&path, &serde_json::to_vec(&state)?)
}

pub fn target_language(cfg: &Map<String, Value>) -> String {
    config::get_str(cfg, "target_language", "English").to_string()
}

pub fn same_language(source: &str, target: &str) -> bool {
    let source = crate::lang::canonical_lang_key(source);
    source != "unknown" && source == crate::lang::canonical_lang_key(target)
}

pub fn already_in_language(target: &str) -> String {
    format!(
        "This game is already in {}.",
        crate::llm::detect_display_name(target)
    )
}

/// The extraction switches, read from the shared config and the game folder.
///
/// `translate_script_literals` is `off`, `allowlist` (the default) or `review`;
/// `display_sinks` / `never_sinks` in the config and the game's own
/// `rpgmrt-text-policy.json` add the sinks this tool's stock engine table
/// cannot know about (`sinks.rs`).
pub fn scan_cfg(cfg: &Map<String, Value>, g: &Game) -> anyhow::Result<Box<dyn ScanCfg>> {
    g.engine().scan_cfg(g, cfg)
}

/// What `rpgmrt literals` answers: every sink a Script command in this game
/// hands a string to, with its tier, its count and one example — the document a
/// person writes `<game>/rpgmrt-text-policy.json` from, and the thing to read
/// before trusting a game's copy.
pub struct LiteralReport {
    pub seen: usize,
    pub display: usize,
    pub refused: usize,
    pub broken: usize,
    /// `(tier, sink) -> count`, biggest first.
    pub sinks: Vec<(String, String, usize, Vec<String>)>,
    /// `(file, literals seen, literals a display sink takes)`, biggest file first.
    pub files: Vec<(String, usize, usize)>,
    /// Literals a display sink takes, per file — what would be rewritten today.
    pub rewrite: Vec<(String, String, String)>,
}

pub fn literal_report(g: &Game, cfg: &Map<String, Value>) -> anyhow::Result<LiteralReport> {
    // The report is about what a game's sinks *are*, so it classifies even when
    // the game is configured not to rewrite anything: `off` hides the literals
    // from a translate run, and from a person deciding what to allow.
    let mut scfg = scan_cfg(cfg, g)?;
    scfg.classify_script_literals();
    let assets = g.assets();
    let ex = extract::extract(g, scfg.as_ref(), assets.as_ref())?;
    let mut sinks: Vec<(String, String, usize, Vec<String>)> = ex
        .script_sinks
        .iter()
        .map(|(k, v)| {
            let (tier, sink) = k.split_once('\t').unwrap_or(("?", k.as_str()));
            (
                tier.to_string(),
                sink.to_string(),
                *v,
                ex.script_examples.get(k).cloned().unwrap_or_default(),
            )
        })
        .collect();
    sinks.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.1.cmp(&b.1)));
    let mut files: Vec<(String, usize, usize)> = ex
        .script_files
        .iter()
        .map(|(f, (seen, display))| (f.clone(), *seen, *display))
        .collect();
    files.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let rewrite = ex
        .script_lits
        .iter()
        .map(|l| {
            let file = if l.command.is_some() {
                format!("{}#{}", l.relfile, l.location())
            } else {
                l.relfile.clone()
            };
            (file, l.sink.clone(), l.value.clone())
        })
        .collect();
    Ok(LiteralReport {
        seen: ex.script_seen,
        display: ex.script_display,
        refused: ex.script_refused,
        broken: ex.script_broken,
        sinks,
        files,
        rewrite,
    })
}

/// What an inject did.
pub struct InjectReport {
    pub workdir: std::path::PathBuf,
    pub applied: usize,
    /// Literal rewrites inside Script commands, counted apart from `applied`
    /// because they are not whole data values (`workdir::apply_script_lits`).
    pub applied_script: usize,
    pub files: usize,
    pub untranslated: usize,
    pub seconds: f64,
    /// One line for the game page, such as the translation file being kept
    /// in the working copy because the game folder can't be written.
    pub notice: Option<String>,
}

pub(crate) const LIVE_PENDING: &str =
    "Translations are live now; they'll be built into the game the next time it starts";

/// A GUI translation owns the cache until it hands this request to the game
/// page. The page owns launch admission and knows when the process has exited.
#[derive(Clone)]
pub(crate) struct PendingInjection {
    pub cfg: Map<String, Value>,
    source: String,
    target: String,
}

impl PendingInjection {
    pub fn for_translation(
        g: &Game,
        cfg: Map<String, Value>,
        stats: &crate::pipeline::Stats,
    ) -> anyhow::Result<Self> {
        let (source, target) = injection_pair(g, &cfg, stats)?;
        Ok(Self::for_pair(cfg, source, target))
    }

    /// A monitored game has a fixed pair even if selection moves to another
    /// game and its language controls before the working copy can be written.
    pub(crate) fn for_pair(mut cfg: Map<String, Value>, source: String, target: String) -> Self {
        if !source.is_empty() {
            cfg.insert("source_language".into(), source.clone().into());
        }
        cfg.insert("target_language".into(), target.clone().into());
        Self {
            cfg,
            source,
            target,
        }
    }

    pub fn when_closed(
        &self,
        game: &Game,
        running_or_launching: bool,
        log: &mut dyn FnMut(&str),
        ctl: &crate::pipeline::Ctl,
    ) -> anyhow::Result<Option<InjectReport>> {
        if running_or_launching {
            return Ok(None);
        }
        let report = inject_game(game, &self.cfg, &self.source, &self.target, false, log, ctl)?;
        // The accepted answers are already durable in the cache. Retire the
        // derived feed after injection so stale rows cannot override later edits.
        let table = std::path::Path::new(crate::engine::mvmz::textfit::LIVE_TABLE);
        crate::platform::verify_write(&report.workdir, table)?;
        match std::fs::remove_file(report.workdir.join(table)) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
        crate::engine::mvmz::play_events::end(&report.workdir);
        Ok(Some(report))
    }
}

pub(crate) fn enable_live_translation(
    game: &Game,
    cfg: &Map<String, Value>,
    ctl: &mut crate::pipeline::Ctl,
    log: &mut dyn FnMut(&str),
) -> anyhow::Result<()> {
    let target = target_language(cfg);
    let copy = workdir::copy_path_for(&game.path, &target);
    ctl.live_copy = Some(if workdir::has_target_copy(&copy, &game.path, &target) {
        copy
    } else {
        ctl.stage("Preparing working copy");
        workdir::prepare_with_mode(game, &target, &target, workdir::CopyMode::Reuse, log)?
    });
    // The game's events are advisory: without the file, Translate keeps its order.
    if let Some(copy) = &ctl.live_copy {
        if let Err(error) = crate::engine::mvmz::play_events::begin(game, copy) {
            log(&format!("Play order will not follow the game: {error:#}"));
        }
    }
    Ok(())
}

/// End the session's game events; the plugin stops reporting.
pub(crate) fn end_live_translation(ctl: &crate::pipeline::Ctl) {
    if let Some(copy) = &ctl.live_copy {
        crate::engine::mvmz::play_events::end(copy);
    }
}

/// The two phases of a launch, named for the Play button to show: the
/// panel that used to say them is gone, so the button carries them and needs
/// words it can match on rather than a stage string it has to guess at.
pub(crate) const PREPARING_COPY: &str = "preparing the working copy";
pub(crate) const STARTING_GAME: &str = "starting the game";

pub fn prepare_for_play(
    game: &Game,
    cfg: &Map<String, Value>,
    source: Option<&str>,
    complete: bool,
    translating: bool,
    ctl: &crate::pipeline::Ctl,
    log: &mut dyn FnMut(&str),
) -> anyhow::Result<std::path::PathBuf> {
    use crate::engine::mvmz::textfit;
    ctl.stage(PREPARING_COPY);
    let target = target_language(cfg);
    let copy = workdir::copy_path_for(&game.path, &target);
    let exists = workdir::has_target_copy(&copy, &game.path, &target);
    let copy = if complete && !exists && !translating {
        let source = source.ok_or_else(|| anyhow::anyhow!("{SOURCE_NOT_DETECTED}"))?;
        inject_game(game, cfg, source, &target, false, log, ctl)?.workdir
    } else {
        workdir::prepare_with_mode(game, &target, &target, workdir::CopyMode::Reuse, log)?
    };
    ctl.stage(PREPARING_COPY);
    // `inject_game` names each of its own phases on the bar; from the Play
    // button's side they are all one thing, and the text-fit install that
    // follows belongs to the copy too.
    log(&textfit::install_for_play(game, &copy, cfg, &target)?);
    if matches!(game.engine.as_str(), "MV" | "MZ") {
        if let Some(note) = loadtime::install_for_play(game, &copy, cfg, source, &target)? {
            log(&note);
        }
    }
    Ok(copy)
}

/// Copy the game (if needed) and write every cached translation into the copy.
///
/// An inject has three slow parts and the bar names the one it is in: reading the
/// game to learn what to write, copying gigabytes with the game's own art in
/// tow, and rewriting the data files. All of it runs on the ORIGINAL — the copy
/// is the only thing written.
pub fn inject_game(
    g: &Game,
    cfg: &Map<String, Value>,
    src: &str,
    tgt: &str,
    fresh: bool,
    log: &mut dyn FnMut(&str),
    ctl: &crate::pipeline::Ctl,
) -> anyhow::Result<InjectReport> {
    let mode = if fresh {
        workdir::CopyMode::Rebuild
    } else {
        workdir::CopyMode::Reuse
    };
    inject_game_with_mode(g, cfg, src, tgt, mode, log, ctl)
}

pub fn inject_game_with_mode(
    g: &Game,
    cfg: &Map<String, Value>,
    src: &str,
    tgt: &str,
    mode: workdir::CopyMode,
    log: &mut dyn FnMut(&str),
    ctl: &crate::pipeline::Ctl,
) -> anyhow::Result<InjectReport> {
    let t0 = std::time::Instant::now();
    ctl.stage("scanning");
    let scfg = scan_cfg(cfg, g)?;
    let assets = g.assets();
    let ex = extract::extract_with_progress(
        g,
        scfg.as_ref(),
        assets.as_ref(),
        Some(&mut |st| {
            ctl.set_progress(st.done, st.total);
        }),
    )
    .inspect_err(|error| {
        crate::activity::game_problem(g, error, "ending injection before copying")
    })?;
    anyhow::ensure!(
        !src.is_empty() || ex.unique.is_empty(),
        "{SOURCE_NOT_DETECTED}"
    );
    let cache = (!src.is_empty())
        .then(|| TranslationCache::for_game(&g.path, src, tgt))
        .transpose()?;
    // A first inject of a big game spends most of its time here, inside a
    // recursive copy that cannot report anything, so the stage name is the only
    // honest thing the bar has to show.
    ctl.stage("copying the game");
    let wd = workdir::prepare_with_mode(g, tgt, &target_language(cfg), mode, log)?;
    // Both managed plugins can write after the translated data.
    for relative in [
        "plugins.js",
        "plugins/TranslatorTextFit.js",
        "plugins/RPGMrtBootGuard.js",
    ] {
        crate::platform::verify_write(&wd, &std::path::Path::new(&g.js_base).join(relative))?;
    }
    ctl.stage("writing data");
    // The step count is the list `apply` walks: every file holding a translatable
    // value, plus the files whose only content is Script-command literals. It is
    // counted here rather than returned from `apply` so the bar can be drawn at
    // 0% before the first file is opened.
    let total = {
        use std::collections::BTreeSet;
        let mut files: BTreeSet<&str> = ex.locations.iter().map(|(f, _, _)| f.as_str()).collect();
        files.extend(ex.script_lits.iter().map(|l| l.relfile.as_str()));
        files.extend(
            ex.name_box_locations
                .iter()
                .map(|(file, _, _)| file.as_str()),
        );
        files.len()
    };
    let mut done = 0usize;
    loadtime::TranslationMode::explicit(cfg)?;
    let game_mode = crate::game_mode::mode(cfg, g);
    let load_time = game_mode.uses_file();
    let mut visited = std::collections::BTreeSet::new();
    // A game copy gets the translation file too, the shareable translation
    // in both modes: the injector runs once into memory to build it.
    let copy_file = match &cache {
        Some(cache) if !load_time && crate::game_mode::supports_load_time(&g.engine) => Some(
            crate::engine::mvmz::data::capture_data_files(|| {
                workdir::apply_with_progress(g, &ex, cache, &wd, src, tgt, &mut |_| {}, None)
            })
            .inspect_err(|error| crate::activity::game_problem(g, error, "stopping injection"))?
            .1,
        ),
        _ => None,
    };
    let ((changed, applied_script), captured) = if let Some(cache) = &cache {
        let log = &mut *log;
        let mut run = || {
            workdir::apply_with_progress(
                g,
                &ex,
                cache,
                &wd,
                src,
                tgt,
                log,
                Some(&mut |relfile: &str, _written: usize| {
                    visited.insert(relfile.to_owned());
                    done += 1;
                    ctl.set_progress(done, total);
                }),
            )
        };
        if load_time {
            crate::engine::mvmz::data::capture_data_files(run)
        } else {
            run().map(|applied| (applied, Default::default()))
        }
        .inspect_err(|error| crate::activity::game_problem(g, error, "stopping injection"))?
    } else {
        Default::default()
    };
    if load_time {
        crate::game_mode::forget_written(&wd)?;
    } else if crate::game_mode::supports_load_time(&g.engine) {
        crate::game_mode::record_written(g, &wd, &visited)?;
    }
    if load_time {
        let restored = loadtime::restore_data_files(g, &wd)?;
        if restored > 0 {
            log(&format!(
                "  load-time: restored {restored} data file(s) in the copy to the original"
            ));
        }
    }
    // Overflow control follows the game plugins so its wrappers install
    // after theirs.
    ctl.stage("overflow control");
    let note = g
        .engine()
        .install_text_fit(g, &wd, cfg, tgt, cache.as_ref(), &ex)?;
    log(&format!("  {note}"));
    crate::engine::mvmz::boot_guard::install(g, &wd)?;
    let mut notice = None;
    match (&cache, load_time) {
        (Some(cache), true) => {
            notice = loadtime::publish(g, &wd, &ex, cache, &captured, game_mode, log)?;
        }
        (None, true) => {}
        (_, false) if matches!(g.engine.as_str(), "MV" | "MZ") => {
            loadtime::uninstall(g, &wd)?;
            if let (Some(cache), Some(captured)) = (&cache, &copy_file) {
                notice = loadtime::write_file(g, &wd, &ex, cache, captured, None, log)?;
            }
        }
        _ => {}
    }
    let applied: usize = changed.values().sum();
    let location_flags = cache
        .as_ref()
        .map(|cache| crate::pipeline::assess_game_locations(g, cache, &ex))
        .transpose()?
        .unwrap_or_default();
    let names = cache
        .as_ref()
        .map(|cache| crate::characters::name_box_translations(g, cache, &ex))
        .transpose()?
        .unwrap_or_default();
    let untranslated = ex
        .unique
        .iter()
        .filter(|s| {
            !names.contains_key(s.as_str())
                && location_flags.get(s.as_str()).map_or_else(
                    || cache.as_ref().and_then(|c| c.get_with_meta(s)).is_none(),
                    |flags| !flags.0,
                )
        })
        .count();
    // Only an inject that actually wrote something has earned the game a line in
    // the pair's game list: the list is the library's answer to "does this game
    // have translated content?", and a copy of a game whose cache was empty has
    // none.
    if applied + applied_script > 0 {
        crate::pipeline::note_game(src, tgt, g, log);
    }
    Ok(InjectReport {
        workdir: wd,
        applied,
        applied_script,
        files: changed.len(),
        untranslated,
        seconds: t0.elapsed().as_secs_f64(),
        notice,
    })
}

/// Translate into the cache, then apply that run's language pair to a copy.
// Keep the shared CLI and GUI entry point compatible with existing library callers.
#[allow(clippy::too_many_arguments)]
pub fn translate_and_inject(
    g: &Game,
    cfg: &mut Map<String, Value>,
    limit: Option<usize>,
    again: bool,
    fresh: bool,
    log: &mut dyn FnMut(&str),
    ctl: &crate::pipeline::Ctl,
    on_inject: impl FnOnce(),
) -> anyhow::Result<(crate::pipeline::Stats, Option<InjectReport>)> {
    translate_with_session(g, cfg, limit, again, fresh, log, ctl, on_inject, None)
}

/// Keep a managed server between GUI jobs. The CLI's transient session drops
/// its server when this command exits.
#[allow(clippy::too_many_arguments)]
pub fn translate_with_session(
    g: &Game,
    cfg: &mut Map<String, Value>,
    limit: Option<usize>,
    again: bool,
    fresh: bool,
    log: &mut dyn FnMut(&str),
    ctl: &crate::pipeline::Ctl,
    on_inject: impl FnOnce(),
    session: Option<(&crate::runtime::ManagedSession, &crate::runtime::Hardware)>,
) -> anyhow::Result<(crate::pipeline::Stats, Option<InjectReport>)> {
    let started = std::time::Instant::now();
    let mut stats = translate_drafts_with_session(g, cfg, limit, again, log, ctl, session)?;
    if stats.already_in_language() {
        return Ok((stats, None));
    }
    on_inject();
    let (src, tgt) = injection_pair(g, cfg, &stats)?;
    let mode = if fresh {
        workdir::CopyMode::Rebuild
    } else {
        workdir::CopyMode::Reuse
    };
    let injected = inject_game_with_mode(g, cfg, &src, &tgt, mode, log, ctl)?;
    if let Some(summary) = &mut stats.summary {
        summary.seconds = started.elapsed().as_secs_f64();
        summary.injection_seconds = Some(injected.seconds);
        summary.publish(g, log);
    }
    Ok((stats, Some(injected)))
}

fn injection_pair(
    g: &Game,
    cfg: &Map<String, Value>,
    stats: &crate::pipeline::Stats,
) -> anyhow::Result<(String, String)> {
    // An empty scan returns before selecting a pair. It still gets a working copy.
    if stats.unique == 0 {
        Ok((
            game_source_language(cfg, None, &g.path)?.unwrap_or_default(),
            target_language(cfg),
        ))
    } else {
        Ok((stats.source_lang.clone(), stats.target_lang.clone()))
    }
}

pub(crate) type TranslationSession<'a> = (
    &'a crate::runtime::ManagedSession,
    &'a crate::runtime::Hardware,
);

/// Translate with the selected model. When the user picks another model
/// while this runs, the batches in flight finish, the old Self Host server
/// stops and the remaining lines go to the new model; no finished line is
/// asked twice. A new model that cannot start leaves Translate paused until
/// the user chooses another one or presses Stop.
#[allow(clippy::too_many_arguments)]
/// Take in a translation file beside the game that RPGMrt didn't write
/// (shared by another player). A file that can't be read is reported and
/// left alone; scanning and translating carry on.
pub fn take_in_translation_files(g: &Game, cfg: &Map<String, Value>, log: &mut dyn FnMut(&str)) {
    match crate::engine::mvmz::translation_file::take_in(g, cfg) {
        Ok(0) => {}
        Ok(lines) => log(&format!(
            "Translation file found beside the game: {lines} lines taken in"
        )),
        Err(error) => log(&format!(
            "A translation file beside the game could not be taken in: {error:#}"
        )),
    }
}

pub(crate) fn translate_drafts_with_session(
    g: &Game,
    cfg: &mut Map<String, Value>,
    limit: Option<usize>,
    again: bool,
    log: &mut dyn FnMut(&str),
    ctl: &crate::pipeline::Ctl,
    session: Option<TranslationSession<'_>>,
) -> anyhow::Result<crate::pipeline::Stats> {
    use crate::pipeline::Switch;
    take_in_translation_files(g, cfg, log);
    ctl.set_resume(None);
    let mut total: Option<crate::pipeline::Stats> = None;
    let mut limit = limit;
    let result = loop {
        let mut stats = match translate_main(g, cfg, limit, again, log, ctl, session) {
            Ok(stats) => stats,
            Err(error) => {
                let Some(done) = total.take() else {
                    break Err(error);
                };
                // The new model could not start or stopped answering. The
                // lines the old one finished are cached; nothing half-runs.
                let message = format!(
                    "Paused: {} could not translate ({error:#}). Choose another model in \
                     Translator to continue, or press Stop.",
                    translator_name(cfg)
                );
                log(&message);
                if let Some((session, _)) = session {
                    if let Err(error) = session.stop() {
                        log(&format!("Could not stop the local translator: {error:#}"));
                    }
                }
                ctl.set_switch(Switch::Paused(message));
                while !ctl.cancelled() && !ctl.switch_wanted(cfg) {
                    if matches!(ctl.switch(), Switch::None) {
                        // The model in use was chosen again: try it once more.
                        break;
                    }
                    std::thread::park_timeout(std::time::Duration::from_millis(100));
                }
                total = Some(done);
                if ctl.cancelled() {
                    log("  stopped while paused - strings translated so far are already cached");
                    break Ok(());
                }
                begin_switch(cfg, ctl, session, log);
                continue;
            }
        };
        let remaining = stats.remaining.take();
        absorb(&mut total, stats);
        let Some(remaining) = remaining else {
            break Ok(());
        };
        ctl.set_resume(Some(remaining.into_iter().collect()));
        limit = None;
        begin_switch(cfg, ctl, session, log);
    };
    ctl.set_resume(None);
    // A switch asked for after the last batch: the next job uses it. A Self
    // Host server the new choice does not need is not left running.
    if ctl.switch_wanted(cfg) {
        if let (Some((session, _)), Ok(config::Translator::Managed(_))) =
            (session, config::translator(cfg))
        {
            session.stop()?;
        }
    }
    ctl.set_switch(Switch::None);
    result?;
    let stats = total.expect("a translation run");
    if !ctl.cancelled() {
        if let Some(notice) = left_notice(&stats) {
            log(&notice);
        }
    }
    Ok(stats)
}

/// Take the requested model into `cfg`. The old Self Host server stops
/// first, so two are never running; a connection needs no server work.
fn begin_switch(
    cfg: &mut Map<String, Value>,
    ctl: &crate::pipeline::Ctl,
    session: Option<TranslationSession<'_>>,
    log: &mut dyn FnMut(&str),
) {
    use crate::pipeline::Switch;
    let Switch::Requested(chosen, name) = ctl.switch() else {
        ctl.set_switch(Switch::Switching(translator_name(cfg)));
        return;
    };
    ctl.set_switch(Switch::Switching(name.clone()));
    log(&format!("Switching to {name}…"));
    let was_managed = matches!(config::translator(cfg), Ok(config::Translator::Managed(_)));
    config::apply_translator_selection(cfg, &chosen);
    if was_managed {
        if let Some((session, _)) = session {
            if let Err(error) = session.stop() {
                log(&format!("Could not stop the local translator: {error:#}"));
            }
        }
    }
}

/// Add one part of a switched run to the whole.
fn absorb(total: &mut Option<crate::pipeline::Stats>, part: crate::pipeline::Stats) {
    let Some(total) = total else {
        *total = Some(part);
        return;
    };
    total.translated += part.translated;
    total.passthrough += part.passthrough;
    total.failed.extend(part.failed);
    total.refused.extend(part.refused);
    total.partial.extend(part.partial);
    match (&mut total.summary, part.summary) {
        (Some(sum), Some(part)) => {
            sum.lines += part.lines;
            sum.failed += part.failed;
            sum.refused += part.refused;
            sum.partial += part.partial;
            sum.seconds += part.seconds;
            sum.scan_seconds += part.scan_seconds;
            sum.connect_seconds += part.connect_seconds;
            sum.preflight_seconds += part.preflight_seconds;
            sum.calls += part.calls;
            sum.preflight_calls += part.preflight_calls;
            sum.prompt_tokens += part.prompt_tokens;
            sum.cached_prompt_tokens += part.cached_prompt_tokens;
            sum.completion_tokens += part.completion_tokens;
            sum.prompt_seconds += part.prompt_seconds;
            sum.completion_seconds += part.completion_seconds;
            sum.http_retries += part.http_retries;
            sum.numbered_retries += part.numbered_retries;
            sum.tail_retries += part.tail_retries;
            sum.splits += part.splits;
            sum.single_requests += part.single_requests;
            sum.loop_guard_retries += part.loop_guard_retries;
            sum.batch_cap_hits += part.batch_cap_hits;
            sum.tokenizer_requests += part.tokenizer_requests;
            sum.tokenizer_seconds += part.tokenizer_seconds;
            sum.parallelism = sum.parallelism.max(part.parallelism);
            sum.first_reply_code_lines += part.first_reply_code_lines;
            sum.first_reply_code_ok += part.first_reply_code_ok;
            if part.slot_memory_limit.is_some() {
                sum.slot_memory_limit = part.slot_memory_limit;
            }
        }
        (slot @ None, part) => *slot = part,
        (Some(_), None) => {}
    }
}

/// The lines a finished Translate left without a usable answer, counted once.
pub fn untranslated_lines(stats: &crate::pipeline::Stats) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    stats
        .failed
        .iter()
        .chain(&stats.refused)
        .chain(&stats.partial)
        .filter(|line| seen.insert(line.as_str()))
        .cloned()
        .collect()
}

/// What the end of Translate says about the lines still left. Translate
/// retries them with the selected model on every run.
pub fn left_notice(stats: &crate::pipeline::Stats) -> Option<String> {
    match untranslated_lines(stats).len() {
        0 => None,
        n => Some(format!(
            "{} {} still untranslated. Switch to a larger model and press Translate to retry \
             them.",
            crate::activity::format_count(n),
            if n == 1 { "line is" } else { "lines are" }
        )),
    }
}

/// A readable name for the model `cfg` translates with.
pub(crate) fn translator_name(cfg: &Map<String, Value>) -> String {
    match config::translator(cfg) {
        Ok(config::Translator::Managed(id)) => crate::runtime::catalogue_model(id)
            .map_or_else(|_| id.to_owned(), |entry| entry.display_name.clone()),
        _ => {
            let model = config::get_str(cfg, "model", "").trim();
            if model.is_empty() {
                "the translator".into()
            } else {
                model.to_owned()
            }
        }
    }
}

/// Translate only `only` with the selected model (Auto fix). Lines that
/// failed before are retried with it too: there is no other model.
pub(crate) fn translate_set(
    g: &Game,
    cfg: &Map<String, Value>,
    (source, target): (&str, &str),
    only: &std::collections::HashSet<String>,
    log: &mut dyn FnMut(&str),
    ctl: &crate::pipeline::Ctl,
    session: Option<TranslationSession<'_>>,
) -> anyhow::Result<crate::pipeline::Stats> {
    use crate::{pipeline, runtime};
    let mut chosen = cfg.clone();
    // The session settled the pair; the batch must not detect it again.
    chosen.insert("source_language".into(), source.into());
    chosen.insert("target_language".into(), target.into());
    // Auto fix holds the play session's scan; only a run without one reads
    // the game, and only that run needs the scan settings.
    let scfg: Box<dyn crate::engine::ScanCfg> = if ctl
        .scan
        .as_ref()
        .is_some_and(|memo| memo.current().is_some())
    {
        Box::new(crate::pipeline::scan_memo::Reused)
    } else {
        scan_cfg(&chosen, g)?
    };
    let id = match config::translator(cfg)? {
        config::Translator::Endpoint => {
            return pipeline::translate_only(g, &mut chosen, scfg.as_ref(), only, log, ctl, None);
        }
        config::Translator::Managed(id) => id.to_owned(),
    };
    let (temporary, detected);
    let (session, hardware) = match session {
        Some(session) => session,
        None => {
            temporary = runtime::ManagedSession::default();
            detected = runtime::Hardware::detect();
            (&temporary, &detected)
        }
    };
    let hardware = &hardware.clone().with_preference(&chosen);
    let entry = runtime::catalogue_model(&id)?;
    let profile = runtime::prompt_profile(&entry.prompt_profile)
        .map_err(|error| error.context("The model has no prompt profile"))?;
    let id = &entry.id;
    // Self Host hosts one model: `ensure` stops another model's server
    // before this one starts.
    let mut connect = |cfg: &Map<String, Value>, log: &mut dyn FnMut(&str)| {
        let model = ensure_managed_model(cfg, (session, hardware), id, log, ctl)?;
        pipeline::connect_managed(cfg, &model, log)
    };
    pipeline::translate_only(
        g,
        &mut chosen,
        scfg.as_ref(),
        only,
        log,
        ctl,
        Some((profile, &mut connect)),
    )
}

#[allow(clippy::too_many_arguments)]
fn translate_main(
    g: &Game,
    cfg: &mut Map<String, Value>,
    limit: Option<usize>,
    again: bool,
    log: &mut dyn FnMut(&str),
    ctl: &crate::pipeline::Ctl,
    session: Option<TranslationSession<'_>>,
) -> anyhow::Result<crate::pipeline::Stats> {
    use crate::{pipeline, runtime};
    let scfg = scan_cfg(cfg, g)?;
    match config::translator(cfg)? {
        config::Translator::Endpoint => {
            pipeline::translate_game_ctl(g, cfg, scfg.as_ref(), limit, again, log, ctl)
        }
        config::Translator::Managed(id) => {
            let (temporary, detected);
            let (session, hardware) = match session {
                Some(session) => session,
                None => {
                    temporary = runtime::ManagedSession::default();
                    detected = runtime::Hardware::detect();
                    (&temporary, &detected)
                }
            };
            let hardware = &hardware.clone().with_preference(cfg);
            hardware.report_missing_preference();
            let entry = runtime::catalogue_model(id)?;
            let id = &entry.id;
            let profile = runtime::prompt_profile(&entry.prompt_profile)?;
            let mut translation_device = None;
            let mut connect = |cfg: &Map<String, Value>, log: &mut dyn FnMut(&str)| {
                let model = ensure_managed_model(cfg, (session, hardware), id, log, ctl)?;
                translation_device = Some(model.activity_identity().2);
                pipeline::connect_managed(cfg, &model, log)
            };
            let judge_cfg = cfg.clone();
            let mut judge = |log: &mut dyn FnMut(&str)| {
                let cpu_only = runtime::cpu_only(&judge_cfg);
                let store = runtime::DownloadStore::new(config::app_dir());
                let mut candidates = runtime::catalogue_models()?
                    .filter(|entry| {
                        !entry.fixture
                            && entry.match_hardware(hardware, cpu_only).fit != runtime::Fit::WontFit
                    })
                    .collect::<Vec<_>>();
                candidates.sort_by_key(|entry| entry.download.bytes);
                for entry in candidates {
                    if !runtime::prompt_profile(&entry.prompt_profile)?.translation_only
                        && store.model_state(entry)? == runtime::ModelState::Downloaded
                    {
                        log(&format!("Character inference uses {}", entry.display_name));
                        return connect_managed_session(
                            &judge_cfg,
                            (session, hardware),
                            &entry.id,
                            log,
                            ctl,
                        )
                        .map(Some);
                    }
                }
                Ok(None)
            };
            let stats = pipeline::translate_game_managed_lazy(
                g,
                cfg,
                scfg.as_ref(),
                limit,
                again,
                log,
                ctl,
                profile,
                &mut connect,
                profile.translation_only.then_some(&mut judge),
            )?;
            if !ctl.cancelled() && limit.is_none() {
                if let (Some(device), Some(summary)) = (translation_device, &stats.summary) {
                    let pair = runtime::LanguagePair::new(&stats.source_lang, &stats.target_lang);
                    if let Err(error) = runtime::speed::record_translation(
                        &config::app_dir(),
                        entry,
                        hardware,
                        &device,
                        pair.as_ref().ok().and_then(|pair| entry.evidence_for(pair)),
                        summary,
                    ) {
                        log(&format!("Could not save this PC's model speed: {error:#}"));
                    }
                }
            }
            Ok(stats)
        }
    }
}

pub(crate) fn connect_managed_session(
    cfg: &Map<String, Value>,
    (session, hardware): TranslationSession<'_>,
    id: &str,
    log: &mut dyn FnMut(&str),
    ctl: &crate::pipeline::Ctl,
) -> anyhow::Result<crate::llm::Llm> {
    let hardware = hardware.clone().with_preference(cfg);
    hardware.report_missing_preference();
    let model = ensure_managed_model(cfg, (session, &hardware), id, log, ctl)?;
    crate::pipeline::connect_managed(cfg, &model, log)
}

pub(crate) fn ensure_managed_model(
    cfg: &Map<String, Value>,
    (session, hardware): TranslationSession<'_>,
    id: &str,
    log: &mut dyn FnMut(&str),
    ctl: &crate::pipeline::Ctl,
) -> anyhow::Result<std::sync::Arc<crate::runtime::ManagedModel>> {
    let cpu_only = crate::runtime::cpu_only(cfg);
    anyhow::ensure!(!ctl.cancelled(), "translation cancelled");
    ctl.stage("Preparing local translator");
    let mut last_update = None;
    let model = session.ensure(&config::app_dir(), id, hardware, cpu_only, |progress| {
        ctl.set_progress(
            usize::try_from(progress.received).unwrap_or(usize::MAX),
            usize::try_from(progress.total).unwrap_or(usize::MAX),
        );
        if last_update.is_none_or(|time: std::time::Instant| {
            time.elapsed() >= std::time::Duration::from_secs(3)
        }) {
            log(&format!(
                "Preparing local translator · {:.1} / {:.1} MB",
                progress.received as f64 / 1_000_000.0,
                progress.total as f64 / 1_000_000.0,
            ));
            last_update = Some(std::time::Instant::now());
        }
        if ctl.cancelled() {
            std::ops::ControlFlow::Break(())
        } else {
            std::ops::ControlFlow::Continue(())
        }
    })?;
    anyhow::ensure!(!ctl.cancelled(), "translation cancelled");
    Ok(model)
}

pub fn lines_per_minute(lines: usize, elapsed: std::time::Duration) -> usize {
    (60.0 * lines as f64 / elapsed.as_secs_f64().max(0.001)).round() as usize
}

/// The numbers of a finished run, formatted the same way everywhere.
pub fn summary_line(s: &crate::pipeline::Stats) -> String {
    let m = telemetry::snapshot();
    format!(
        "{} → {} · {} translated ({} cached, {} failed, {} partial, {} refused) · {} API calls, {} tokens",
        s.source_lang,
        s.target_lang,
        s.translated,
        s.cached_before,
        s.failed.len(),
        s.partial.len(),
        s.refused.len(),
        m.api_calls,
        m.tokens,
    ) + &left_notice(s)
        .map(|notice| format!(" · {notice}"))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::detect::Game;

    /// `state/source-*.json` without a version reads as version
    /// 1, the current file reads, and a newer version is refused.
    #[test]
    fn detected_source_state_reads_old_and_current_files_and_refuses_newer() {
        let read = |text: &str| {
            config::parse_versioned::<DetectedSource>(
                text.as_bytes(),
                "source state",
                SOURCE_STATE_VERSION.into(),
            )
        };
        assert_eq!(read(r#"{"source":"Japanese"}"#).unwrap().version, 1);
        let current = serde_json::to_string(&DetectedSource {
            version: SOURCE_STATE_VERSION,
            source: "Turkish".into(),
        })
        .unwrap();
        assert_eq!(read(&current).unwrap().source, "Turkish");
        let error = read(r#"{"version":2,"source":"Japanese"}"#).err().unwrap();
        assert!(error.to_string().contains("version 2"), "{error}");
    }

    fn door(n: usize) -> (String, String) {
        (
            format!("第{n}の扉を開けてください。"),
            format!("Please open door number {n}."),
        )
    }

    /// A connection answers JSON batches by the door table, and echoes the
    /// preflight and probe samples. `on_game` runs on its first game batch.
    fn connection(mut on_game: impl FnMut() + Send + 'static) -> crate::gui::test_server::Server {
        use crate::gui::test_server::{Reply, Script};
        let mut script = Script::default();
        script.chat(Reply::chat(r#"["uno","dos","tres","cuatro"]"#));
        script.chat(Reply::chat(r#"{"a":"ok"}"#));
        let mut first = true;
        script.respond(move |request| {
            let user = request.user();
            if user.starts_with("Reply with exactly: OK") {
                return Reply::chat("OK");
            }
            let last = user.lines().last().unwrap_or_default();
            let items: Vec<Value> = serde_json::from_str(last).unwrap_or_default();
            let answers: Vec<Value> = items
                .iter()
                .map(|item| {
                    let text = item
                        .as_str()
                        .or_else(|| item["t"].as_str())
                        .unwrap_or_default();
                    (1..=40)
                        .map(door)
                        .find(|(source, _)| source == text)
                        .map_or_else(|| text.to_owned(), |(_, answer)| answer)
                        .into()
                })
                .collect();
            if first
                && answers.iter().any(|answer| {
                    answer
                        .as_str()
                        .is_some_and(|a| a.starts_with("Please open door"))
                })
            {
                first = false;
                on_game();
            }
            Reply::chat(&Value::Array(answers).to_string())
        });
        script.start()
    }

    #[test]
    fn a_connection_switch_takes_the_next_batch_without_server_work() {
        let home = crate::runtime::tests::TestHome::new();
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--ignored",
                "--exact",
                "flow::tests::connection_switch_child",
                "--nocapture",
            ])
            .env("RPGMRT_HOME", home.path())
            .env("NO_PROXY", "127.0.0.1")
            .env("no_proxy", "127.0.0.1")
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }

    #[test]
    #[ignore = "runs as a child with an isolated app home"]
    fn connection_switch_child() {
        use crate::gui::test_server::CHAT;
        let home = config::app_dir();
        let ctl = crate::pipeline::Ctl::silent();
        let b = connection(|| {});
        let mut chosen = Map::new();
        chosen.insert(
            config::TRANSLATOR_KEY.into(),
            config::Translator::Endpoint.setting(),
        );
        chosen.insert("active_connection".into(), "b".into());
        chosen.insert("api_url".into(), b.url().into());
        let b_url = b.url().to_owned();
        chosen.insert("model".into(), "model-b".into());
        let switch = ctl.clone();
        let a = connection(move || switch.request_switch(chosen.clone(), "model-b".into()));
        let game = home.join("Doors");
        std::fs::create_dir_all(game.join("data")).unwrap();
        std::fs::create_dir_all(game.join("js")).unwrap();
        std::fs::write(game.join("js/rmmz_core.js"), "// MZ core stub").unwrap();
        for map in 1..=8 {
            let list: Vec<Value> = [map, map + 20]
                .into_iter()
                .map(|n| serde_json::json!({"code": 401, "parameters": [door(n).0]}))
                .collect();
            let data = serde_json::json!({"events": [null, {"pages": [{"list": list}]}]});
            std::fs::write(
                game.join(format!("data/Map{map:03}.json")),
                data.to_string(),
            )
            .unwrap();
        }
        let game = Game::detect(game.to_str().unwrap()).unwrap();
        let mut cfg = config::defaults();
        cfg.extend([
            (
                config::TRANSLATOR_KEY.into(),
                config::Translator::Endpoint.setting(),
            ),
            (
                "connections".into(),
                serde_json::json!([
                    {"id": "a", "name": "A", "address": a.url(), "model": "model-a"},
                    {"id": "b", "name": "B", "address": b_url, "model": "model-b"},
                ]),
            ),
            ("active_connection".into(), "a".into()),
            ("api_url".into(), a.url().into()),
            ("model".into(), "model-a".into()),
            ("source_language".into(), "Japanese".into()),
            ("target_language".into(), "English".into()),
            // One two-line map per request, so the switch lands between batches.
            ("batch_strings".into(), 2.into()),
        ]);
        let mut log = Vec::new();
        let stats = translate_drafts_with_session(
            &game,
            &mut cfg,
            None,
            false,
            &mut |line| {
                println!("{line}");
                log.push(line.to_owned());
            },
            &ctl,
            None,
        )
        .unwrap();
        assert_eq!(stats.translated, 16);
        assert!(stats.failed.is_empty());
        assert!(log.iter().any(|line| line == "Switching to model-b…"));
        let asked = |server: crate::gui::test_server::Server| -> Vec<String> {
            server
                .finish()
                .into_iter()
                .filter(|request| request.path == CHAT)
                .flat_map(|request| {
                    let last = request.user().lines().last().unwrap_or_default().to_owned();
                    serde_json::from_str::<Vec<Value>>(&last)
                        .unwrap_or_default()
                        .into_iter()
                        .filter_map(|item| {
                            item.as_str()
                                .or_else(|| item["t"].as_str())
                                .map(str::to_owned)
                        })
                        .filter(|text| text.starts_with('第'))
                        .collect::<Vec<_>>()
                })
                .collect()
        };
        let (on_a, on_b) = (asked(a), asked(b));
        assert!(!on_a.is_empty() && !on_b.is_empty(), "{on_a:?} {on_b:?}");
        let mut all: Vec<_> = on_a.iter().chain(&on_b).cloned().collect();
        all.sort();
        let total = all.len();
        all.dedup();
        assert_eq!(total, all.len(), "a line was asked twice");
        assert_eq!(all.len(), 16);
        let cache = TranslationCache::for_game(&game.path, "Japanese", "English").unwrap();
        for line in &on_b {
            assert_eq!(cache.get_with_meta(line).unwrap().1["model"], "model-b");
        }
        for line in &on_a {
            assert_eq!(cache.get_with_meta(line).unwrap().1["model"], "model-a");
        }
    }

    #[test]
    fn pending_screen_injection_uses_the_monitored_pair_after_selection_changes() {
        let settings = serde_json::Map::from_iter([
            ("source_language".into(), "French".into()),
            ("target_language".into(), "Spanish".into()),
        ]);
        let pending = PendingInjection::for_pair(settings, "Japanese".into(), "English".into());
        assert_eq!(
            (&*pending.source, &*pending.target),
            ("Japanese", "English")
        );
        assert_eq!(source_language(&pending.cfg, None), "Japanese");
        assert_eq!(target_language(&pending.cfg), "English");
    }
}
