//! Track a whole Windows game session with a Job Object.
//!
//! The game starts suspended, joins a new job and only then runs, so every
//! process it starts belongs to the job too: the job is created without
//! `JOB_OBJECT_LIMIT_BREAKAWAY_OK` or `JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK`,
//! so a launcher handoff or a second process cannot leave it. The session
//! lasts until the job has no processes, and Stop terminates the job.

use anyhow::{Context, Result};
use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::os::windows::process::CommandExt;
use std::process::{Child, Command, ExitStatus};
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Thread32First, Thread32Next, TH32CS_SNAPTHREAD, THREADENTRY32,
};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectBasicAccountingInformation,
    JobObjectExtendedLimitInformation, QueryInformationJobObject, SetInformationJobObject,
    TerminateJobObject, JOBOBJECT_BASIC_ACCOUNTING_INFORMATION,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
};
use windows_sys::Win32::System::Threading::{
    OpenThread, ResumeThread, CREATE_NEW_PROCESS_GROUP, CREATE_NO_WINDOW, CREATE_SUSPENDED,
    THREAD_SUSPEND_RESUME,
};

const POLL: Duration = Duration::from_millis(100);
/// How long Stop waits for terminated processes to leave the job.
const STOP_DEADLINE: Duration = Duration::from_secs(5);

/// The job that holds a game session. Checks (headless and diagnostic runs)
/// also end with RPGMrt: closing the last handle kills the job.
pub(crate) struct GameJob {
    handle: OwnedHandle,
}

fn owned(raw: *mut std::ffi::c_void) -> io::Result<OwnedHandle> {
    if raw.is_null() {
        Err(io::Error::last_os_error())
    } else {
        // The caller passes a handle a Win32 create or open call just returned.
        Ok(unsafe { OwnedHandle::from_raw_handle(raw) })
    }
}

impl GameJob {
    fn create(kill_on_close: bool) -> Result<Self> {
        // A null name and attributes give a private, non-inheritable job.
        let handle = owned(unsafe { CreateJobObjectW(ptr::null(), ptr::null()) })
            .context("creating the Windows job")?;
        // No breakaway flag is set, so children stay in the job.
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        if kill_on_close {
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        }
        // The limits record lives through the call and has the size given.
        if unsafe {
            SetInformationJobObject(
                handle.as_raw_handle(),
                JobObjectExtendedLimitInformation,
                (&raw const limits).cast(),
                size_of_val(&limits) as u32,
            )
        } == 0
        {
            return Err(io::Error::last_os_error()).context("setting the Windows job limits");
        }
        Ok(Self { handle })
    }

    /// Processes still running in the job.
    pub(crate) fn active_processes(&self) -> io::Result<u32> {
        let mut info = JOBOBJECT_BASIC_ACCOUNTING_INFORMATION::default();
        // The output record lives through the call and has the size given.
        if unsafe {
            QueryInformationJobObject(
                self.handle.as_raw_handle(),
                JobObjectBasicAccountingInformation,
                (&raw mut info).cast(),
                size_of_val(&info) as u32,
                ptr::null_mut(),
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        Ok(info.ActiveProcesses)
    }

    fn terminate(&self) -> io::Result<()> {
        // The job handle is live; terminating an empty job succeeds.
        if unsafe { TerminateJobObject(self.handle.as_raw_handle(), 1) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
}

/// Resume the only thread of a process created suspended.
fn resume(child: &Child) -> io::Result<()> {
    let raw = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) };
    // Failure returns INVALID_HANDLE_VALUE (-1), not null.
    if raw as isize == -1 {
        return Err(io::Error::last_os_error());
    }
    // The snapshot handle is owned and closed when this function returns.
    let snapshot = owned(raw)?;
    let mut entry = THREADENTRY32 {
        dwSize: size_of::<THREADENTRY32>() as u32,
        ..Default::default()
    };
    let mut resumed = 0;
    // The entry is a live, sized record for every call on this snapshot.
    let mut more = unsafe { Thread32First(snapshot.as_raw_handle(), &mut entry) } != 0;
    while more {
        if entry.th32OwnerProcessID == child.id() {
            let thread =
                owned(unsafe { OpenThread(THREAD_SUSPEND_RESUME, 0, entry.th32ThreadID) })?;
            // The thread handle is live; ResumeThread returns u32::MAX on failure.
            if unsafe { ResumeThread(thread.as_raw_handle()) } == u32::MAX {
                return Err(io::Error::last_os_error());
            }
            resumed += 1;
        }
        more = unsafe { Thread32Next(snapshot.as_raw_handle(), &mut entry) } != 0;
    }
    if resumed == 0 {
        return Err(io::Error::other(
            "the suspended process had no thread to resume",
        ));
    }
    Ok(())
}

fn stop_child(child: &mut Child) -> Result<()> {
    if child.try_wait()?.is_none() {
        child.kill()?;
        child.wait()?;
    }
    Ok(())
}

/// Start the game suspended, put it in its job, then let it run.
///
/// A check keeps the earlier `CheckJob` behaviour: no console window, and
/// the job (with the game) ends if RPGMrt ends. If Play cannot attach the
/// game to a job (a parent job that forbids nesting), the game still starts
/// and RPGMrt watches only its first process, as before.
pub(crate) fn spawn(command: &mut Command, check: bool) -> Result<(Child, Option<GameJob>)> {
    spawn_in_job(command, check, "the game")
}

pub(super) fn spawn_in_job(
    command: &mut Command,
    kill_on_close: bool,
    name: &str,
) -> Result<(Child, Option<GameJob>)> {
    spawn_in_job_with(command, kill_on_close, name, |command| Ok(command.spawn()?))
}

pub(super) fn spawn_in_job_with(
    command: &mut Command,
    kill_on_close: bool,
    name: &str,
    spawn: impl FnOnce(&mut Command) -> Result<Child>,
) -> Result<(Child, Option<GameJob>)> {
    let job = GameJob::create(kill_on_close)?;
    let flags = if kill_on_close {
        CREATE_NO_WINDOW
    } else {
        CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW
    };
    let mut child = spawn(command.creation_flags(flags | CREATE_SUSPENDED))?;
    // Both handles are live for the call.
    let assigned =
        unsafe { AssignProcessToJobObject(job.handle.as_raw_handle(), child.as_raw_handle()) } != 0;
    let job = if assigned {
        Some(job)
    } else {
        let error = io::Error::last_os_error();
        if kill_on_close {
            stop_child(&mut child)
                .with_context(|| format!("stopping {name} after job assignment failed"))?;
            return Err(error)
                .with_context(|| format!("could not attach {name} to its Windows job"));
        }
        eprintln!(
            "could not attach the game to a Windows job ({error}); RPGMrt will watch only its first process"
        );
        None
    };
    if let Err(error) = resume(&child) {
        if let Some(job) = &job {
            // Best effort before reporting the resume failure; the child
            // handle is reaped below either way.
            if let Err(terminate) = job.terminate() {
                eprintln!("could not stop the game's job: {terminate}");
            }
        }
        stop_child(&mut child).with_context(|| format!("stopping {name} after resume failed"))?;
        return Err(error).with_context(|| format!("starting {name}"));
    }
    Ok((child, job))
}

/// Wait until the session ends or Stop is requested.
///
/// With a job, the session ends when the first process has exited and the
/// job holds no processes; the first process's status is reported. Without
/// one, only the first process is watched.
pub(crate) fn wait(
    child: &mut Child,
    stop: &AtomicBool,
    job: Option<&GameJob>,
) -> (io::Result<ExitStatus>, bool) {
    let mut job = job;
    let mut status = None;
    loop {
        if status.is_none() {
            match child.try_wait() {
                Ok(found) => status = found,
                Err(error) => return (Err(error), false),
            }
        }
        if let Some(found) = status {
            match job.map(GameJob::active_processes) {
                None | Some(Ok(0)) => return (Ok(found), false),
                Some(Ok(_)) => {}
                Some(Err(error)) => {
                    eprintln!("could not read the game's Windows job ({error}); the session ends with its first process");
                    job = None;
                    continue;
                }
            }
        }
        if stop.load(Ordering::Relaxed) {
            return (stop_session(child, job, status), true);
        }
        std::thread::park_timeout(POLL);
    }
}

fn stop_session(
    child: &mut Child,
    job: Option<&GameJob>,
    status: Option<ExitStatus>,
) -> io::Result<ExitStatus> {
    let Some(job) = job else {
        return match status {
            Some(status) => Ok(status),
            None => child.kill().and_then(|()| child.wait()),
        };
    };
    job.terminate()?;
    let status = match status {
        Some(status) => status,
        None => child.wait()?,
    };
    let deadline = Instant::now() + STOP_DEADLINE;
    while job.active_processes()? != 0 {
        if Instant::now() >= deadline {
            return Err(io::Error::other(
                "processes of the stopped game are still running",
            ));
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    Ok(status)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::GameProcess;
    use std::sync::{Arc, Mutex};

    const ROLE: &str = "RPGMRT_JOB_TEST_ROLE";
    const HELPER: &str = "platform::windows::game_job::tests::job_test_helper";

    /// Re-run this test binary as a launcher or a long-lived game process.
    fn helper(role: &str) -> Command {
        let mut command = Command::new(std::env::current_exe().unwrap());
        command
            .args(["--exact", HELPER, "--nocapture", "--test-threads=1"])
            .env(ROLE, role)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        command
    }

    #[test]
    fn job_test_helper() {
        match std::env::var(ROLE).as_deref() {
            // A launcher hands off to the game and exits at once.
            Ok(role) if role.starts_with("launcher:") => {
                // Leaving the game running is the handoff under test; the
                // job, not this launcher, waits for it.
                #[allow(clippy::zombie_processes)]
                helper(&role["launcher:".len()..]).spawn().unwrap();
            }
            Ok(role) if role.starts_with("game:") => {
                let seconds: u64 = role["game:".len()..].parse().unwrap();
                std::thread::sleep(Duration::from_secs(seconds));
            }
            _ => {}
        }
    }

    type Ended = Arc<Mutex<Option<(bool, Instant)>>>;

    fn launch(role: &str) -> (GameProcess, Ended) {
        let ended = Arc::new(Mutex::new(None));
        let record = Arc::clone(&ended);
        let process = GameProcess::spawn(&mut helper(role), false, None, move |status, stopped| {
            status.unwrap();
            *record.lock().unwrap() = Some((stopped, Instant::now()));
        })
        .unwrap();
        (process, ended)
    }

    #[test]
    fn launcher_handoff_keeps_the_session_until_the_game_exits() {
        let started = Instant::now();
        let (process, ended) = launch("launcher:game:4");
        // The launcher exits within a moment; the session must not.
        std::thread::sleep(Duration::from_millis(2_000));
        assert!(process.is_running(), "the session ended with the launcher");
        process.wait().unwrap();
        let (stopped, at) = ended.lock().unwrap().unwrap();
        assert!(!stopped);
        assert!(
            at.duration_since(started) >= Duration::from_secs(4),
            "the session ended before the handed-off game: {:?}",
            at.duration_since(started)
        );
    }

    #[test]
    fn stop_game_terminates_every_process_in_the_job() {
        let started = Instant::now();
        let (process, ended) = launch("launcher:game:120");
        std::thread::sleep(Duration::from_millis(2_000));
        assert!(process.is_running());
        process.stop();
        process.wait().unwrap();
        let (stopped, at) = ended.lock().unwrap().unwrap();
        assert!(stopped);
        // The session only ends when the job is empty, so the 120 s game
        // process must have been terminated with it.
        assert!(at.duration_since(started) < Duration::from_secs(60));
    }

    #[test]
    fn sidecars_die_when_their_job_handle_closes() {
        let (mut child, job) =
            super::super::runtime::spawn_sidecar(&mut helper("game:120")).unwrap();
        assert_eq!(job.active_processes().unwrap(), 1);
        drop(job);
        let deadline = Instant::now() + Duration::from_secs(10);
        while child.try_wait().unwrap().is_none() {
            assert!(
                Instant::now() < deadline,
                "closing the sidecar job left it running"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn check_jobs_still_end_with_their_last_handle() {
        let (mut child, job) = spawn(&mut helper("game:120"), true).unwrap();
        let job = job.expect("a check always has its job");
        assert_eq!(job.active_processes().unwrap(), 1);
        drop(job);
        let deadline = Instant::now() + Duration::from_secs(10);
        while child.try_wait().unwrap().is_none() {
            assert!(
                Instant::now() < deadline,
                "closing the check job left the game running"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}
