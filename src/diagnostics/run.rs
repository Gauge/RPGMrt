use super::{marker, runlog, ExplorerMessage, Finished, Mode, Request, Stage};
use crate::{config, detect::Game, platform, workdir};
use anyhow::{bail, ensure, Context, Result};
use serde_json::Value;
use std::fs;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_dir_all(&self.0) {
            if error.kind() != io::ErrorKind::NotFound {
                eprintln!("Could not remove the disposable diagnostic directory: {error}");
            }
        }
    }
}

pub(super) fn diagnose(
    request: Request,
    cfg: &crate::config::Settings,
    cancelled: &dyn Fn() -> bool,
    progress: &mut dyn FnMut(Stage),
) -> Result<Finished> {
    platform::diagnostic::lower_priority()?;
    let started = chrono::Utc::now();
    progress(Stage::Preparing);
    let game = Game::detect(&request.original.to_string_lossy())?;
    crate::engine::data_for(&game).check_scan(&game)?;
    if let Some(reason) = super::disabled_reason(game.engine) {
        bail!("{reason}");
    }
    let requested_root = std::path::absolute(config::app_dir())?;
    let existing = requested_root
        .ancestors()
        .find(|parent| parent.exists())
        .context("The diagnostic directory has no accessible parent.")?;
    let root = existing
        .canonicalize()?
        .join(requested_root.strip_prefix(existing)?);
    ensure!(
        !root.starts_with(&game.path),
        "The application directory is inside the original game."
    );
    let report_dir = crate::game_store::diagnostics_dir(&root);
    ensure!(
        !report_dir.starts_with(&game.path),
        "The report directory is inside the original game."
    );
    fs::create_dir_all(&root)?;
    let root = root.canonicalize()?;
    let games = root.join("games");
    fs::create_dir_all(&games)?;
    ensure!(
        games.canonicalize()? == games,
        "The copies directory must not be a symbolic link."
    );
    let id = platform::diagnostic::random_id()?;
    let scratch = crate::game_store::diagnostic_scratch(&games, &id);
    ensure!(
        !scratch.starts_with(&game.path),
        "The diagnostic directory overlaps the original game."
    );
    platform::diagnostic::secure_directory(&scratch)?;
    let scratch = Scratch(scratch);
    let copies = scratch.0.join("games");
    fs::create_dir(&copies)?;
    let copy = copies.join("game");
    let existing = workdir::copy_path_for(&game.path, &request.target);
    let source_copy = if request.options.mode == Mode::Real
        && workdir::has_target_copy(&existing, &game.path, &request.target)
    {
        workdir::guard_copy(&existing, &game.path)?;
        ensure!(
            !crate::observe::capture_active(&existing)?,
            "Close the game before running diagnostics."
        );
        existing.as_path()
    } else {
        &game.path
    };
    let mut translated = request.translated && source_copy == existing;
    let mut source = request.source.clone();
    let mut target = request.target.clone();
    let mut marker_cache = None;
    let mut failed = None;
    let marker_copy;
    let source_copy = if request.options.mode == Mode::Marker && !cancelled() {
        progress(Stage::Preparing);
        match marker::prepare(
            &game.path,
            &scratch.0.join("marker"),
            &request.target,
            cancelled,
        )? {
            marker::Outcome::Ready(prepared) => {
                translated = true;
                source = Some(prepared.source);
                target = prepared.target;
                marker_cache = Some(prepared.cache);
                marker_copy = prepared.copy;
                marker_copy.as_path()
            }
            marker::Outcome::Failed(status, detail) => {
                failed = Some(super::GameRun {
                    events: Vec::new(),
                    status: status.into(),
                    detail: super::error_lines(&detail),
                });
                source_copy
            }
            marker::Outcome::Cancelled => source_copy,
        }
    } else {
        source_copy
    };
    if failed.is_none()
        && copy_for_diagnostics(&game, source_copy, &copy, &target, cancelled, progress)?
    {
        if let Some(focus) = &request.options.focus {
            focus_maps(&game, &scratch.0, &copy, focus.map)?;
        }
    }
    if marker_cache.is_some() {
        // The marker copy has been cloned; only its cache is still needed.
        fs::remove_dir_all(scratch.0.join("marker").join("games"))?;
    }
    let outcome = if let Some(failed) = failed {
        failed
    } else if cancelled() {
        super::GameRun {
            events: Vec::new(),
            status: "interrupted".into(),
            detail: Vec::new(),
        }
    } else {
        progress(Stage::Starting);
        drive(&request, &scratch.0, &copy, cancelled, progress)?
    };
    progress(Stage::Writing);
    let run_id = format!("{}-{}", chrono::Utc::now().format("%Y-%m-%d"), &id[..12]);
    let report_dir = crate::game_store::diagnostics_dir(&root);
    fs::create_dir_all(&report_dir)?;
    ensure!(
        report_dir.canonicalize()? == report_dir,
        "The diagnostics directory must not be a symbolic link."
    );
    let path = report_dir.join(format!("{run_id}.json"));
    let run_dir = report_dir.join(&run_id);
    fs::create_dir(&run_dir)?;
    let saved = runlog::save_inputs(
        &run_dir,
        &crate::game_store::copy_path(copy.as_ref(), crate::observe::FEED_FILE),
        &outcome,
        marker_cache.as_deref(),
    )?;
    let meta = runlog::Meta {
        run: run_id.clone(),
        game: game.path.clone(),
        title: game.title.clone(),
        engine: game.engine,
        mode: request.options.mode,
        seed: request.options.seed,
        minutes: request.options.minutes,
        driver: if request.options.focus.is_some() {
            super::Driver::Sweep
        } else {
            request.options.driver
        },
        source: source.clone(),
        target: target.clone(),
        translated,
        visible: request.visible,
        repro_of: request.options.focus.as_ref().map(|f| f.repro_of.clone()),
        focus_map: request.options.focus.as_ref().and_then(|f| f.map),
        report: path.clone(),
        started: started.to_rfc3339(),
    };
    let result = runlog::write(&meta, &saved, &game, Some(&copy), cfg)?;
    // The report and the issue log are independent of the trial copy, so
    // they survive cleanup.
    fs::remove_dir_all(&scratch.0)
        .context("Could not remove the disposable diagnostic directory.")?;
    Ok(result)
}

/// Copy the game (or its translated copy) into the disposable folder, mark it,
/// and give its asset names both Unicode forms. Returns false when cancelled.
fn copy_for_diagnostics(
    game: &Game,
    source_copy: &Path,
    copy: &Path,
    target: &str,
    cancelled: &dyn Fn() -> bool,
    progress: &mut dyn FnMut(Stage),
) -> Result<bool> {
    if cancelled()
        || !platform::copy_diagnostic_tree(source_copy, copy, cancelled, &mut |done, total| {
            progress(Stage::Copying { done, total })
        })?
    {
        return Ok(false);
    }
    workdir::record_source(copy, &game.path, &crate::lang::canonical_lang_key(target))?;
    // Whichever tree was copied, the untouched original decides which names
    // are the release's own.
    workdir::alias_unicode_names(game, copy, &game.path, &mut |line| eprintln!("{line}"))?;
    Ok(true)
}

/// A repro replays one map: the explorer sweeps the maps the map list
/// names, so the disposable copy's list keeps only that map.
fn focus_maps(game: &Game, scratch: &Path, copy: &Path, map: Option<u64>) -> Result<()> {
    // Only the disposable copy of this game is ever written.
    let copy = copy.canonicalize()?;
    ensure!(
        copy.starts_with(scratch.canonicalize()?) && !copy.starts_with(&game.path),
        "The repro map list belongs to the disposable copy."
    );
    let source = workdir::read_source(&copy)?.context("The disposable copy has no source.")?;
    ensure!(
        source.original.canonicalize()? == game.path.canonicalize()?,
        "The disposable copy names another game."
    );
    let path = copy.join(&game.data_base).join("MapInfos.json");
    let mut infos: Value = serde_json::from_slice(&fs::read(&path)?)?;
    let rows = infos
        .as_array_mut()
        .context("MapInfos.json is not a list.")?;
    for (index, row) in rows.iter_mut().enumerate() {
        if Some(index as u64) != map {
            *row = Value::Null;
        }
    }
    config::atomic_write(&path, &serde_json::to_vec(&infos)?)
}

fn selected_proton(wanted: Option<&str>, found: &[PathBuf]) -> Result<Option<PathBuf>> {
    // The diagnostic worker runs from the copy and needs the same install as
    // the sandbox overlay, resolved from the requesting process.
    if let Some(path) = wanted.filter(|wanted| wanted.contains(['/', '\\'])) {
        return Ok(Some(std::path::absolute(path)?));
    }
    Ok(wanted
        .and_then(|wanted| {
            found
                .iter()
                .find(|path| platform::proton_name(path) == wanted)
        })
        .or_else(|| found.first())
        .cloned())
}

fn drive(
    request: &Request,
    home: &Path,
    copy: &Path,
    cancelled: &dyn Fn() -> bool,
    progress: &mut dyn FnMut(Stage),
) -> Result<super::GameRun> {
    let proton = selected_proton(request.proton.as_deref(), &platform::find_protons())?;
    // Only a launch through Proton needs its install inside the sandbox.
    let sandboxed = proton
        .as_deref()
        .filter(|_| platform::launches_with_proton(copy));
    let mut command = match platform::diagnostic::command(home, request.visible, sandboxed) {
        Ok(command) => command,
        Err(error) => return Ok(not_started(&format!("{error:#}"))),
    };
    command
        .arg("diagnostic-explorer")
        .arg(copy)
        .arg("--minutes")
        .arg(request.options.minutes.to_string())
        .arg("--seed")
        .arg(request.options.seed.to_string())
        .arg("--driver")
        // A repro replays one map: only the sweep can aim at it.
        .arg(if request.options.focus.is_some() {
            "sweep"
        } else {
            request.options.driver.name()
        });
    if request.visible {
        command.arg("--visible");
    }
    if let Some(proton) = proton {
        command.arg("--proton").arg(proton);
    }
    let error_path = home.join("launch-error");
    let error_log = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&error_path)?;
    command
        .current_dir(copy)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::from(error_log));
    let mut child = command
        .spawn()
        .context("Could not start the diagnostic session.")?;
    let mut stop = child.stdin.take();
    let output = child.stdout.take().expect("diagnostic stdout is piped");
    let (tx, rx) = mpsc::channel();
    let reader = std::thread::spawn(move || {
        for line in BufReader::new(output).lines() {
            let message = line.map_err(anyhow::Error::from).and_then(|line| {
                serde_json::from_str::<ExplorerMessage>(&line).map_err(Into::into)
            });
            if tx.send(message).is_err() {
                break;
            }
        }
    });
    let mut result = None;
    let deadline = Instant::now() + Duration::from_secs(request.options.minutes * 60 + 120);
    let mut stop_at = None;
    let status = loop {
        while let Ok(message) = rx.try_recv() {
            match message {
                Ok(ExplorerMessage::Progress(stage)) => progress(stage),
                other => result = Some(other),
            }
        }
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if cancelled() && stop_at.is_none() {
            // EOF and a byte are both stop requests. A concurrently exited
            // child can close the pipe between try_wait and this write.
            if let Some(mut pipe) = stop.take() {
                if let Err(error) = pipe.write_all(b"q") {
                    if error.kind() != io::ErrorKind::BrokenPipe {
                        eprintln!("Could not signal the diagnostic session: {error}");
                    }
                }
            }
            stop_at = Some(Instant::now());
        }
        if Instant::now() >= deadline
            || stop_at.is_some_and(|at| at.elapsed() > Duration::from_secs(8))
        {
            child.kill()?;
            child.wait()?;
            return Ok(super::GameRun {
                events: Vec::new(),
                status: if cancelled() {
                    "interrupted"
                } else {
                    "driver-timeout"
                }
                .into(),
                detail: Vec::new(),
            });
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    reader
        .join()
        .map_err(|_| anyhow::anyhow!("The diagnostic output reader failed."))?;
    for message in rx {
        match message {
            Ok(ExplorerMessage::Progress(stage)) => progress(stage),
            other => result = Some(other),
        }
    }
    if cancelled() && result.is_none() {
        return Ok(super::GameRun {
            events: Vec::new(),
            status: "interrupted".into(),
            detail: Vec::new(),
        });
    }
    if !status.success() {
        let mut detail = String::new();
        fs::File::open(&error_path)?
            .take(8192)
            .read_to_string(&mut detail)?;
        return Ok(not_started(&detail));
    }
    match result.context("The explorer produced no result.")?? {
        ExplorerMessage::Finished(run) => Ok(run),
        ExplorerMessage::Progress(_) => bail!("The explorer exited before reporting a result."),
    }
}

/// A run that ended before the game reached a scene, with the reason.
fn not_started(detail: &str) -> super::GameRun {
    super::GameRun {
        events: Vec::new(),
        status: super::FAILED_TO_START.into(),
        detail: super::error_lines(detail),
    }
}

pub(super) fn diagnostic_explorer(
    copy: PathBuf,
    proton: Option<String>,
    visible: bool,
    minutes: u64,
    seed: u32,
    driver: super::Driver,
) -> Result<()> {
    platform::diagnostic::check_worker(visible)?;
    let home = config::app_dir().canonicalize()?;
    let id = home
        .file_name()
        .and_then(|name| name.to_str())
        .and_then(|name| name.strip_prefix(crate::game_store::DIAGNOSTICS_PREFIX));
    ensure!(
        id.is_some_and(|id| id.len() == 32 && id.bytes().all(|byte| byte.is_ascii_hexdigit()))
            && home
                .parent()
                .and_then(Path::file_name)
                .is_some_and(|name| name == "games")
            && home.join("games").join("game") == copy.canonicalize()?,
        "The diagnostic explorer requires a disposable copy."
    );
    let stopped = Arc::new(AtomicBool::new(false));
    let interrupt = Arc::clone(&stopped);
    std::thread::spawn(move || {
        let mut input = [0];
        let _stop_or_parent_closed = io::stdin().read(&mut input);
        interrupt.store(true, Ordering::Relaxed);
    });
    let mut output = io::stdout().lock();
    let mut emit = |message| -> Result<()> {
        serde_json::to_writer(&mut output, &message)?;
        writeln!(output)?;
        output.flush()?;
        Ok(())
    };
    let run = crate::runner::explore::run_diagnostic(
        &copy,
        proton.as_deref(),
        !visible,
        minutes,
        seed,
        driver,
        &|| stopped.load(Ordering::Relaxed),
        &mut |stage| {
            if emit(ExplorerMessage::Progress(stage)).is_err() {
                stopped.store(true, Ordering::Relaxed);
            }
        },
    )?;
    emit(ExplorerMessage::Finished(run))
}

#[cfg(test)]
mod tests {
    use super::*;

    const NFC: &str = "\u{3058}1.png_";
    const NFD: &str = "\u{3057}\u{3099}1.png_";

    fn write(path: &Path, body: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, body).unwrap();
    }

    fn names(dir: &Path) -> Vec<std::ffi::OsString> {
        let mut v: Vec<_> = fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        v.sort();
        v
    }

    #[test]
    #[cfg(unix)]
    fn a_relative_proton_install_runs_from_the_disposable_copy() {
        use std::os::unix::fs::PermissionsExt;

        // The lab sources are read-only during tests, so use a relative path
        // anchored at cwd through a parent, to a private fixture outside it.
        let dir = Scratch(
            std::env::temp_dir().join(format!("rpgmrt-diag-proton-{}", std::process::id())),
        );
        let install = dir.0.join("Proton Harness");
        let script = install.join("proton");
        write(&script, "#!/bin/sh\nprintf '%s\\n' \"$PWD\"\n");
        fs::set_permissions(&script, fs::Permissions::from_mode(0o700)).unwrap();
        let copy = dir.0.join("copy");
        fs::create_dir(&copy).unwrap();
        let cwd = std::env::current_dir().unwrap();
        let relative = cwd
            .components()
            .skip(1)
            .fold(PathBuf::new(), |p, _| p.join(".."))
            .join(install.strip_prefix("/").unwrap());
        let proton = selected_proton(relative.to_str(), &[]).unwrap().unwrap();
        assert!(proton.is_absolute());
        let output = std::process::Command::new(proton.join("proton"))
            .current_dir(&copy)
            .output()
            .unwrap();
        assert!(output.status.success());
        assert_eq!(
            String::from_utf8_lossy(&output.stdout).trim_end(),
            copy.display().to_string()
        );
    }

    /// The disposable copy is the tree the diagnostics game starts from, so the
    /// alias must be there before launch, whether the copy came from the
    /// original or from an older translated copy that never had it.
    #[test]
    fn the_diagnostics_copy_has_both_unicode_forms_before_launch() {
        let root = std::env::temp_dir().join(format!("rpgmrt-diag-uni-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let original = root.join("Game");
        write(&original.join("js/rmmz_core.js"), "// core");
        write(&original.join("js/plugins.js"), "var $plugins = [];\n");
        write(&original.join("data/System.json"), "{}");
        write(&original.join("index.html"), "<html></html>");
        write(&original.join("img/pictures/Title").join(NFC), "encrypted");
        let game = Game::detect(&original.to_string_lossy()).unwrap();
        let before = names(&original.join("img/pictures/Title"));
        // An existing translated copy from before aliasing existed.
        let translated = root.join("translated");
        platform::copy_tree(&original, &translated).unwrap();

        for (tag, source) in [("original", &game.path), ("translated", &translated)] {
            let copy = root.join(format!("disposable-{tag}"));
            let copied =
                copy_for_diagnostics(&game, source, &copy, "English", &|| false, &mut |_| {})
                    .unwrap();
            assert!(copied, "{tag}");
            let title = copy.join("img/pictures/Title");
            assert_eq!(fs::read(title.join(NFD)).unwrap(), b"encrypted", "{tag}");
            assert_eq!(fs::read(title.join(NFC)).unwrap(), b"encrypted", "{tag}");
            assert!(workdir::read_source(&copy).unwrap().is_some(), "{tag}");
        }
        assert_eq!(names(&original.join("img/pictures/Title")), before);
        assert!(!translated.join("img/pictures/Title").join(NFD).exists());
        let _ = fs::remove_dir_all(&root);
    }
}
