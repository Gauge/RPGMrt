//! Own the group until its leader has been reaped, and track helpers such as
//! gamescopereaper and Wine that start in independent process groups.

use anyhow::{Context, Result};
use rustix::event::{self, PollFd, PollFlags, Timespec};
use rustix::fd::OwnedFd;
use rustix::io::Errno;
use rustix::process::{self, Pid, PidfdFlags, Signal, WaitId, WaitIdOptions};
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader};
use std::os::unix::ffi::OsStrExt as _;
use std::os::unix::process::{CommandExt as _, ExitStatusExt as _};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const POLL: Duration = Duration::from_millis(50);
const GRACE: Duration = Duration::from_millis(750);
const DEADLINE: Duration = Duration::from_secs(2);
const RELAUNCH_GRACE: Duration = Duration::from_secs(2);
const WATCH_INTERVAL: Duration = Duration::from_millis(200);

pub(crate) struct GameSession {
    _lease: File,
    run: HashSet<String>,
    wine: Option<(PathBuf, PathBuf)>,
    main: Option<MainExecutable>,
    nested: bool,
}

impl GameSession {
    pub(crate) fn start(
        copy: &Path,
        run: &str,
        exe: &str,
        under_proton: bool,
        wineserver: Option<PathBuf>,
        nested: bool,
    ) -> Result<Self> {
        let copy = copy.canonicalize()?;
        let lease = open_lease(&copy)?;
        lease.try_lock().context(
            "could not reserve this working copy for Play; close any game already running from it",
        )?;

        let active = active_run_tokens()?;
        let stale = stale_runs(&crate::game_store::copy_path(
            copy.as_ref(),
            crate::runner::GAME_ERRORS,
        ))?;
        if !stale.is_disjoint(&active) {
            terminate(None, &stale, None).context("cleaning up earlier launches of this copy")?;
        }
        if let Err(error) = reap_siblings(&copy, &active) {
            eprintln!("could not clean up earlier game launches: {error:#}");
        }
        let prefix = copy.join(".proton/pfx");
        let wine = wineserver.map(|program| (program, prefix.clone()));
        let main = if under_proton {
            Some(MainExecutable::Wine {
                path: copy.join(exe),
                prefix,
            })
        } else if nested {
            Some(MainExecutable::Native(copy.join(exe).canonicalize()?))
        } else {
            None
        };
        Ok(Self {
            _lease: lease,
            run: HashSet::from([run.to_owned()]),
            wine,
            main,
            nested,
        })
    }
}

fn open_lease(copy: &Path) -> Result<File> {
    let relative = Path::new(crate::game_store::PLAY_LOCK);
    super::super::verify_write(copy, relative)?;
    Ok(File::options()
        .write(true)
        .create(true)
        .truncate(false)
        .open(copy.join(relative))?)
}

fn reap_siblings(copy: &Path, active: &HashSet<String>) -> Result<()> {
    if active.is_empty() {
        return Ok(());
    }
    for entry in fs::read_dir(copy.parent().context("working copy must have a parent")?)? {
        let entry = entry?;
        let sibling = entry.path();
        if sibling == copy || !entry.file_type()?.is_dir() {
            continue;
        }
        let log = crate::game_store::copy_path(sibling.as_ref(), crate::runner::GAME_ERRORS);
        if !log.symlink_metadata().is_ok_and(|meta| meta.is_file()) {
            continue;
        }
        let stale = stale_runs(&log)?;
        if stale.is_disjoint(active) {
            continue;
        }
        let Some(source) = crate::workdir::read_source(&sibling)? else {
            continue;
        };
        crate::workdir::guard_copy(&sibling, &source.original)?;
        let lease = open_lease(&sibling)?;
        match lease.try_lock() {
            Ok(()) => terminate(None, &stale, None)
                .with_context(|| format!("cleaning earlier launches from {}", sibling.display()))?,
            Err(fs::TryLockError::WouldBlock) => {}
            Err(error) => return Err(io::Error::from(error).into()),
        }
    }
    Ok(())
}

fn active_run_tokens() -> io::Result<HashSet<String>> {
    let mut tokens = HashSet::new();
    for process in fs::read_dir("/proc")? {
        if let Ok(environ) = fs::read(process?.path().join("environ")) {
            tokens.extend(run_tokens(&environ).map(str::to_owned));
        }
    }
    Ok(tokens)
}

fn run_tokens(environ: &[u8]) -> impl Iterator<Item = &str> {
    let name = crate::runner::RUN_ENV.as_bytes();
    environ
        .split(|&b| b == 0)
        .filter_map(|variable| variable.strip_prefix(name)?.strip_prefix(b"="))
        .filter_map(|run| str::from_utf8(run).ok())
}

fn stale_runs(path: &Path) -> Result<HashSet<String>> {
    let log = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(HashSet::new()),
        Err(error) => return Err(error.into()),
    };
    let mut starts = HashSet::new();
    let mut stale = HashSet::new();
    for line in BufReader::new(log).lines() {
        let line = line?;
        let Ok(event) = serde_json::from_str::<serde_json::Value>(&line) else {
            // An interrupted write can leave a partial line. Only act on
            // complete, versioned launch records.
            continue;
        };
        let Some(run) = event["run"].as_str().filter(|_| event["v"] == 1) else {
            continue;
        };
        match event["kind"].as_str() {
            Some("start") => {
                starts.insert(run.to_owned());
                let owner_gone = run
                    .split_once('-')
                    .and_then(|(pid, _)| pid.parse::<u32>().ok())
                    .is_some_and(|pid| !Path::new("/proc").join(pid.to_string()).exists());
                if event["managed"] == true || owner_gone {
                    stale.insert(run.to_owned());
                }
            }
            Some("exit" | "crash") if starts.contains(run) => {
                stale.insert(run.to_owned());
            }
            _ => {}
        }
    }
    Ok(stale)
}

pub(in crate::platform) fn wait_game(
    child: &mut Child,
    stop: &AtomicBool,
    session: Option<&GameSession>,
) -> (io::Result<ExitStatus>, bool) {
    fn wait(
        child: &mut Child,
        stop: &AtomicBool,
        stopped: &mut bool,
        session: Option<&GameSession>,
    ) -> io::Result<ExitStatus> {
        let pid = Pid::from_child(child);
        let mut display = session
            .filter(|session| session.nested)
            .map(|_| ProcessWatch::new());
        let mut main = session.and_then(|session| {
            session
                .main
                .as_ref()
                .map(|exe| (session, exe, MainWatch::Running(ProcessWatch::new())))
        });
        let mut main_exited = false;
        loop {
            if exited(pid)? {
                break;
            }
            if stop.load(Ordering::Relaxed) {
                *stopped = true;
                ignore_gone(process::kill_process(pid, Signal::TERM))?;
                break;
            }
            if let Some(watch) = &mut display {
                match watch.closed(|_, dir| is_gamescope_xwayland(dir, pid)) {
                    Ok(true) => break,
                    Ok(false) => {}
                    Err(error) => {
                        eprintln!("could not watch the Gamescope display: {error}");
                        display = None;
                    }
                }
            }
            if let Some((session, exe, watch)) = &mut main {
                match watch.closed(exe, pid, &session.run) {
                    Ok(true) => {
                        main_exited = true;
                        break;
                    }
                    Ok(false) => {}
                    Err(error) => {
                        eprintln!("could not watch the game executable: {error}");
                        main = None;
                    }
                }
            }
            std::thread::park_timeout(POLL);
        }
        let cleanup = session.map_or(Ok(()), |session| {
            terminate(Some(pid), &session.run, session.wine.as_ref())
        });
        let signalled_wrapper = !exited(pid)?;
        if signalled_wrapper {
            ignore_gone(process::kill_process(pid, Signal::TERM))?;
        }
        let deadline = Instant::now() + GRACE;
        while !exited(pid)? {
            if Instant::now() >= deadline {
                ignore_gone(process::kill_process(pid, Signal::KILL))?;
                break;
            }
            std::thread::sleep(POLL);
        }
        let status = child.wait();
        cleanup?;
        status.map(|status| {
            // A signal sent to close a stuck wrapper is not a game crash.
            if main_exited
                && signalled_wrapper
                && matches!(status.signal(), Some(libc::SIGTERM | libc::SIGKILL))
            {
                ExitStatus::from_raw(0)
            } else {
                status
            }
        })
    }

    let mut stopped = false;
    let status = wait(child, stop, &mut stopped, session);
    (status, stopped)
}

enum MainWatch {
    Running(ProcessWatch),
    Settling {
        next_check: Instant,
        quiet_since: Option<Instant>,
    },
}

impl MainWatch {
    fn closed(
        &mut self,
        exe: &MainExecutable,
        leader: Pid,
        runs: &HashSet<String>,
    ) -> io::Result<bool> {
        let now = Instant::now();
        match self {
            Self::Running(watch) => {
                if watch.closed(|pid, dir| {
                    pid != leader && exe.matches(dir) && belongs(pid, Some(leader), runs)
                })? {
                    *self = Self::Settling {
                        next_check: now,
                        quiet_since: None,
                    };
                }
            }
            Self::Settling {
                next_check,
                quiet_since,
            } if now >= *next_check => {
                *next_check = now + WATCH_INTERVAL;
                // A launcher may hand off to a differently named executable.
                // Require an entire quiet interval after the last game process.
                for (pid, fd) in members_of(Some(leader), runs)? {
                    let dir = Path::new("/proc").join(pid.as_raw_pid().to_string());
                    if !is_session_helper(&dir, exe) && !pidfd_closed(&fd)? {
                        *quiet_since = None;
                        return Ok(false);
                    }
                }
                return Ok(now.duration_since(*quiet_since.get_or_insert(now)) >= RELAUNCH_GRACE);
            }
            Self::Settling { .. } => {}
        }
        Ok(false)
    }
}

fn executable_name(program: &[u8]) -> &[u8] {
    program
        .rsplit(|byte| matches!(byte, b'/' | b'\\'))
        .next()
        .unwrap_or_default()
}

fn is_session_helper(dir: &Path, exe: &MainExecutable) -> bool {
    let Ok(cmdline) = fs::read(dir.join("cmdline")) else {
        return false;
    };
    let mut args = cmdline.split(|byte| *byte == 0);
    let program = args.next().unwrap_or_default();
    let name = executable_name(program);
    match name {
        b"gamescope" | b"gamescope-wl" | b"gamescopereaper" | b"Xwayland" => return true,
        // Gamescope and Proton may be started through an interpreter.
        b"python" | b"python3" | b"sh" | b"bash"
            if args
                .next()
                .is_some_and(|arg| matches!(executable_name(arg), b"gamescope" | b"proton")) =>
        {
            return true;
        }
        _ => {}
    }
    let MainExecutable::Wine { prefix, .. } = exe else {
        return false;
    };
    if !uses_prefix(dir, prefix) {
        return false;
    }
    if matches!(name, b"wineserver" | b"wineserver64") {
        return true;
    }
    const WINE_SERVICES: &[&[u8]] = &[
        b"winedevice.exe",
        b"services.exe",
        b"plugplay.exe",
        b"explorer.exe",
        b"rpcss.exe",
        b"svchost.exe",
        b"conhost.exe",
        b"tabtip.exe",
        b"start.exe",
        b"steam.exe",
    ];
    // Do not confuse a game executable under Z: with an identically named
    // Wine service. Wine may report its services by basename or system path.
    let system_program = program.eq_ignore_ascii_case(name)
        || program.get(..11).is_some_and(|root| {
            root.eq_ignore_ascii_case(b"c:\\windows\\") || root.eq_ignore_ascii_case(b"c:/windows/")
        })
        || Path::new(std::ffi::OsStr::from_bytes(program))
            .strip_prefix(prefix)
            .is_ok_and(|relative| relative.starts_with("drive_c/windows"));
    system_program
        && WINE_SERVICES
            .iter()
            .any(|service| name.eq_ignore_ascii_case(service))
}

fn exited(pid: Pid) -> io::Result<bool> {
    // Keep the dead leader waitable during cleanup so its PID cannot be
    // recycled as a new process-group ID.
    let options = WaitIdOptions::EXITED | WaitIdOptions::NOHANG | WaitIdOptions::NOWAIT;
    match process::waitid(WaitId::Pid(pid), options) {
        Ok(status) => Ok(status.is_some()),
        Err(Errno::INTR) => Ok(false),
        Err(error) => Err(error.into()),
    }
}

enum MainExecutable {
    Native(PathBuf),
    Wine { path: PathBuf, prefix: PathBuf },
}

impl MainExecutable {
    fn matches(&self, dir: &Path) -> bool {
        let Ok(cmdline) = fs::read(dir.join("cmdline")) else {
            return false;
        };
        let mut args = cmdline.split(|byte| *byte == 0);
        let Some(program) = args.next().filter(|arg| !arg.is_empty()) else {
            return false;
        };
        // NW.js renderers, GPU and other Chromium utility processes can
        // run the same executable as the browser process we launched.
        if args.any(|arg| arg == b"--type" || arg.starts_with(b"--type=")) {
            return false;
        }
        match self {
            Self::Native(path) => fs::read_link(dir.join("exe")).is_ok_and(|exe| exe == *path),
            Self::Wine { path, prefix } => {
                let name = executable_name(program);
                let expected = path.file_name().expect("game executable").as_bytes();
                if !name.eq_ignore_ascii_case(expected) {
                    return false;
                }
                // Wine can show either the executable basename or the Z:
                // path for the absolute host filename passed to Proton.
                if program
                    .get(..2)
                    .is_some_and(|drive| drive.eq_ignore_ascii_case(b"z:"))
                {
                    let host: Vec<_> = program[2..]
                        .iter()
                        .map(|byte| if *byte == b'\\' { b'/' } else { *byte })
                        .collect();
                    if !host.eq_ignore_ascii_case(path.as_os_str().as_bytes()) {
                        return false;
                    }
                }
                uses_prefix(dir, prefix)
            }
        }
    }
}

enum ProcessWatch {
    Looking(Instant),
    Open(OwnedFd),
}

impl ProcessWatch {
    fn new() -> Self {
        Self::Looking(Instant::now())
    }

    fn closed(&mut self, matches: impl Fn(Pid, &Path) -> bool) -> io::Result<bool> {
        match self {
            Self::Looking(next) if Instant::now() >= *next => {
                *next = Instant::now() + WATCH_INTERVAL;
                for entry in fs::read_dir("/proc")? {
                    let entry = entry?;
                    let dir = entry.path();
                    if let Some(pid) = process_id(&entry) {
                        if matches(pid, &dir) {
                            match process::pidfd_open(pid, PidfdFlags::empty()) {
                                Ok(fd) if matches(pid, &dir) => {
                                    *self = Self::Open(fd);
                                    break;
                                }
                                Ok(_) | Err(Errno::SRCH) => {}
                                Err(error) => return Err(error.into()),
                            }
                        }
                    }
                }
                Ok(false)
            }
            Self::Looking(_) => Ok(false),
            Self::Open(fd) => pidfd_closed(fd),
        }
    }
}

fn pidfd_closed(fd: &OwnedFd) -> io::Result<bool> {
    let mut fds = [PollFd::new(fd, PollFlags::IN)];
    let now = Timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    match event::poll(&mut fds, Some(&now)) {
        Ok(count) => Ok(count != 0),
        Err(Errno::INTR) => Ok(false),
        Err(error) => Err(error.into()),
    }
}

/// Gamescope shuts Xwayland down before waiting for its reaper. A lingering
/// Wine service can keep Gamescope alive after the user closed the window.
fn is_gamescope_xwayland(dir: &Path, gamescope: Pid) -> bool {
    let Ok(stat) = fs::read_to_string(dir.join("stat")) else {
        return false;
    };
    let Some((name, fields)) = stat.rsplit_once(") ") else {
        return false;
    };
    // wlroots can double-fork Xwayland, so its parent's PID may be
    // init's. Gamescope's reserved process group identifies the server.
    name.ends_with(" (Xwayland")
        && fields
            .split_ascii_whitespace()
            .nth(2)
            .and_then(|group| group.parse().ok())
            == Some(gamescope.as_raw_pid())
}

fn process_id(entry: &fs::DirEntry) -> Option<Pid> {
    entry
        .file_name()
        .to_str()?
        .parse()
        .ok()
        .and_then(Pid::from_raw)
}

fn terminate(
    group: Option<Pid>,
    runs: &HashSet<String>,
    wine: Option<&(PathBuf, PathBuf)>,
) -> io::Result<()> {
    let mut members = members_of(group, runs)?;
    let mut shutdown = match wine
        .map(|wine| shutdown_wine(wine, group, runs))
        .transpose()
    {
        Ok(helper) => helper.flatten(),
        Err(error) => {
            eprintln!("could not start shutdown for the working copy's Wine server: {error}");
            None
        }
    };
    // Give Gamescope's subreaper and wineserver time to reap their own
    // children before signalling the remaining processes.
    let start = Instant::now();
    let mut graceful_sent = false;
    loop {
        let elapsed = start.elapsed();
        let force = elapsed >= GRACE;
        if force || !graceful_sent && elapsed >= 2 * POLL {
            for process in members.values() {
                ignore_gone(process::pidfd_send_signal(
                    process,
                    if force { Signal::KILL } else { Signal::TERM },
                ))?;
            }
            graceful_sent = true;
        }
        if let Some(helper) = &mut shutdown {
            let error = match helper.try_wait()? {
                Some(status) => {
                    shutdown = None;
                    (!status.success()).then(|| format!("wineserver -k exited with {status}"))
                }
                None if force => {
                    helper.kill()?;
                    helper.wait()?;
                    shutdown = None;
                    Some("wineserver -k timed out".into())
                }
                None => None,
            };
            if let Some(error) = error {
                eprintln!("could not stop the working copy's Wine server: {error}");
            }
        }
        if members.is_empty() && shutdown.is_none() {
            return Ok(());
        }
        if elapsed >= DEADLINE {
            return Err(io::Error::other("the game process tree did not exit"));
        }
        std::thread::sleep(POLL);
        // Keep the pinned identity of a helper that was reparented when a
        // launcher or service reacted to TERM.
        let mut exited = Vec::new();
        for (&pid, process) in &members {
            if pidfd_closed(process)? {
                exited.push(pid);
            }
        }
        for pid in exited {
            members.remove(&pid);
        }
        for (pid, process) in members_of(group, runs)? {
            members.entry(pid).or_insert(process);
        }
    }
}

fn shutdown_wine(
    (program, prefix): &(PathBuf, PathBuf),
    group: Option<Pid>,
    runs: &HashSet<String>,
) -> io::Result<Option<Child>> {
    match prefix.canonicalize() {
        // The copy path was made absolute before the launch. Never pass an
        // absent or redirected prefix to Wine's control process.
        Ok(actual) if actual == *prefix && actual.is_dir() => {
            // Wine's control command is prefix-wide. If a process outside
            // our launch also uses the prefix, use only the pinned members.
            for entry in fs::read_dir("/proc")? {
                let entry = entry?;
                if let Some(pid) = process_id(&entry) {
                    if uses_prefix(&entry.path(), prefix) && !belongs(pid, group, runs) {
                        return Ok(None);
                    }
                }
            }
            Command::new(program)
                .args(["-k"])
                .env("WINEPREFIX", prefix)
                .current_dir(prefix)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .process_group(0)
                .spawn()
                .map(Some)
        }
        Ok(_) => Err(io::Error::other(
            "the game's Wine prefix points outside its expected path",
        )),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn uses_prefix(dir: &Path, prefix: &Path) -> bool {
    fs::read(dir.join("environ")).is_ok_and(|env| {
        env.split(|byte| *byte == 0)
            .filter_map(|var| var.strip_prefix(b"WINEPREFIX="))
            .map(|value| Path::new(std::ffi::OsStr::from_bytes(value)))
            .any(|value| value == prefix || value.canonicalize().is_ok_and(|value| value == prefix))
    })
}

fn members_of(group: Option<Pid>, runs: &HashSet<String>) -> io::Result<HashMap<Pid, OwnedFd>> {
    let mut members = HashMap::new();
    for entry in fs::read_dir("/proc")? {
        let entry = entry?;
        let Some(pid) = process_id(&entry) else {
            continue;
        };
        if Some(pid) == group || pid == process::getpid() {
            continue;
        }
        if !belongs(pid, group, runs) {
            continue;
        }
        let fd = match process::pidfd_open(pid, PidfdFlags::empty()) {
            Ok(fd) => fd,
            Err(Errno::SRCH) => continue,
            Err(error) => return Err(error.into()),
        };
        // Recheck ownership after pinning the PID, in case it was recycled.
        if belongs(pid, group, runs) {
            members.insert(pid, fd);
        }
    }
    Ok(members)
}

fn belongs(mut pid: Pid, group: Option<Pid>, runs: &HashSet<String>) -> bool {
    loop {
        let dir = Path::new("/proc").join(pid.as_raw_pid().to_string());
        let Ok(stat) = fs::read(dir.join("stat")) else {
            return false;
        };
        let Some(end) = stat.iter().rposition(|&b| b == b')') else {
            return false;
        };
        let mut fields = stat[end + 1..]
            .split(|b| b.is_ascii_whitespace())
            .filter(|b| !b.is_empty());
        if matches!(fields.next(), Some(b"Z" | b"X")) {
            return false;
        }
        let mut pids = fields.take(2).map(|field| {
            str::from_utf8(field)
                .ok()
                .and_then(|value| value.parse().ok())
                .and_then(Pid::from_raw)
        });
        let parent = pids.next().flatten();
        let process_group = pids.next().flatten();
        if group.is_some_and(|leader| pid == leader || Some(leader) == process_group)
            || fs::read(dir.join("environ"))
                .is_ok_and(|env| run_tokens(&env).any(|run| runs.contains(run)))
        {
            return true;
        }
        let Some(parent) = parent.filter(|parent| group.is_some() && *parent != Pid::INIT) else {
            return false;
        };
        if parent == pid {
            return false;
        }
        pid = parent;
    }
}

fn ignore_gone(result: rustix::io::Result<()>) -> io::Result<()> {
    match result {
        Ok(()) | Err(Errno::SRCH) => Ok(()),
        Err(error) => Err(error.into()),
    }
}
