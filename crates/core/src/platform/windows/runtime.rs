pub(crate) use super::hardware::{
    available_ram, available_vram, detect_hardware, gpu_available_vram,
};
use anyhow::{ensure, Context, Result};
use std::fs::{self, File};
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::Path;
use std::process::{Child, Command};
use std::ptr;
use windows_sys::Win32::Foundation::{
    ERROR_INSUFFICIENT_BUFFER, ERROR_INVALID_PARAMETER, ERROR_SUCCESS, FILETIME, WAIT_OBJECT_0,
};
use windows_sys::Win32::NetworkManagement::IpHelper::{
    GetExtendedTcpTable, TCP_TABLE_OWNER_PID_LISTENER,
};
use windows_sys::Win32::Storage::FileSystem::{
    GetDiskFreeSpaceExW, GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION,
    FILE_FLAG_OPEN_REPARSE_POINT,
};
use windows_sys::Win32::System::Threading::{
    GetProcessTimes, OpenProcess, TerminateProcess, WaitForSingleObject,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
};

pub(crate) fn free_space(path: &Path) -> Result<u64> {
    let path: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
    let mut available = 0;
    // The path is NUL-terminated and only the available-bytes output is requested.
    if unsafe {
        GetDiskFreeSpaceExW(
            path.as_ptr(),
            &mut available,
            ptr::null_mut(),
            ptr::null_mut(),
        )
    } == 0
    {
        return Err(io::Error::last_os_error()).context("checking managed storage space");
    }
    Ok(available)
}

pub(crate) fn open_managed(path: &Path, append: bool, create: bool) -> Result<File> {
    let file = File::options()
        .read(true)
        .write(create)
        .append(append)
        .create(create)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)?;
    let mut record = BY_HANDLE_FILE_INFORMATION::default();
    // Inspect the opened handle, which can't follow a substituted link.
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut record) } == 0 {
        return Err(io::Error::last_os_error()).context("checking a managed file");
    }
    let meta = file.metadata()?;
    ensure!(
        meta.is_file() && !super::is_link(&meta) && record.nNumberOfLinks == 1,
        "managed file must be a regular file without hard links: {}",
        path.display()
    );
    Ok(file)
}

pub(crate) fn remove_file_in(dir: &Path, name: &str) -> Result<()> {
    ensure!(
        !super::is_link(&fs::symlink_metadata(dir)?),
        "managed directory is a reparse point"
    );
    match fs::remove_file(dir.join(name)) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}

pub(crate) type ServerJob = super::game_job::GameJob;

pub(crate) type SidecarJob = super::game_job::GameJob;

pub(crate) fn spawn_sidecar(command: &mut Command) -> Result<(Child, SidecarJob)> {
    let (child, job) = super::game_job::spawn_in_job(command, true, "the CTranslate2 sidecar")?;
    Ok((child, job.expect("a kill-on-close job is mandatory")))
}

pub(crate) fn spawn_server(
    command: &mut Command,
    _library_dir: &Path,
) -> Result<(Child, ServerJob)> {
    spawn_server_with(command, |command| {
        command.spawn().map_err(server_start_error)
    })
}

fn spawn_server_with(
    command: &mut Command,
    spawn: impl FnOnce(&mut Command) -> Result<Child>,
) -> Result<(Child, ServerJob)> {
    let (child, job) =
        super::game_job::spawn_in_job_with(command, true, "llama-server.exe", spawn)?;
    Ok((child, job.expect("a kill-on-close job is mandatory")))
}

trait CheckedHandle {
    fn from_raw_handle_checked(raw: *mut std::ffi::c_void) -> io::Result<OwnedHandle>;
}

impl CheckedHandle for OwnedHandle {
    fn from_raw_handle_checked(raw: *mut std::ffi::c_void) -> io::Result<OwnedHandle> {
        if raw.is_null() {
            Err(io::Error::last_os_error())
        } else {
            // The caller transfers a handle returned by a Win32 create or open call.
            Ok(unsafe { Self::from_raw_handle(raw) })
        }
    }
}

/// STATUS_DLL_NOT_FOUND: the loader could not find an imported DLL.
pub(crate) const DLL_NOT_FOUND: i32 = 0xC000_0135_u32 as i32;

pub(crate) const VC_RUNTIME_FAILED: &str =
    "Windows couldn't load the Visual C++ runtime for llama-server.exe. Install the Microsoft Visual C++ Redistributable (x64) as the install guide's \"Visual C++ runtime\" section shows, then retry.";

pub(crate) const SERVER_BLOCKED: &str =
    "Windows could not open llama-server.exe. Antivirus may have blocked or removed it. Check your antivirus and retry.";

fn server_start_error(error: io::Error) -> anyhow::Error {
    if matches!(error.raw_os_error(), Some(2 | 3 | 5 | 126 | 225 | 226)) {
        anyhow::Error::new(error).context(SERVER_BLOCKED)
    } else {
        anyhow::Error::new(error).context("launching llama-server.exe")
    }
}

fn open_process(pid: u32, access: u32) -> Result<Option<OwnedHandle>> {
    ensure!(pid != 0, "invalid managed server PID");
    // A successful return owns a handle bound to this process even after PID reuse.
    match OwnedHandle::from_raw_handle_checked(unsafe { OpenProcess(access, 0, pid) }) {
        Ok(handle) => Ok(Some(handle)),
        Err(error) if error.raw_os_error() == Some(ERROR_INVALID_PARAMETER as i32) => Ok(None),
        Err(error) => Err(error).context("opening the managed server process"),
    }
}

fn identity(process: &OwnedHandle) -> Result<String> {
    let (mut creation, mut exit, mut kernel, mut user) = (
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
    );
    if unsafe {
        GetProcessTimes(
            process.as_raw_handle(),
            &mut creation,
            &mut exit,
            &mut kernel,
            &mut user,
        )
    } == 0
    {
        return Err(io::Error::last_os_error()).context("reading managed process creation time");
    }
    Ok(format!(
        "win:{:08x}{:08x}",
        creation.dwHighDateTime, creation.dwLowDateTime
    ))
}

pub(crate) fn process_identity(pid: u32) -> Result<Option<String>> {
    open_process(pid, PROCESS_QUERY_LIMITED_INFORMATION)?
        .as_ref()
        .map(identity)
        .transpose()
}

pub(crate) fn stop_orphan(pid: u32, expected: &str) -> Result<()> {
    // Read the creation time and terminate through the same process handle.
    let rights = PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE | PROCESS_SYNCHRONIZE;
    let Some(process) = open_process(pid, rights)? else {
        return Ok(());
    };
    if identity(&process)? != expected {
        return Ok(());
    }
    let handle = process.as_raw_handle();
    if unsafe { WaitForSingleObject(handle, 0) } == WAIT_OBJECT_0 {
        return Ok(());
    }
    // A process may exit on its own between the status probe and termination.
    let terminated = unsafe { TerminateProcess(handle, 1) };
    let error = io::Error::last_os_error();
    let waited = unsafe { WaitForSingleObject(handle, if terminated == 0 { 0 } else { 5_000 }) };
    if waited != WAIT_OBJECT_0 && terminated == 0 {
        return Err(error).context("terminating the orphaned managed server");
    }
    ensure!(
        waited == WAIT_OBJECT_0,
        "orphaned server {pid} did not stop"
    );
    Ok(())
}

pub(crate) fn owns_listener(pid: u32, port: u16) -> Result<bool> {
    const AF_INET: u32 = 2;
    let mut table = Vec::<u32>::new();
    loop {
        let mut bytes = (table.len() * size_of::<u32>()) as u32;
        let data = if table.is_empty() {
            ptr::null_mut()
        } else {
            table.as_mut_ptr().cast()
        };
        // MIB_TCPTABLE_OWNER_PID contains a count and rows of six DWORDs.
        let result = unsafe {
            GetExtendedTcpTable(
                data,
                &mut bytes,
                0,
                AF_INET,
                TCP_TABLE_OWNER_PID_LISTENER,
                0,
            )
        };
        match result {
            ERROR_INSUFFICIENT_BUFFER => {
                table.resize((bytes as usize).div_ceil(size_of::<u32>()), 0)
            }
            ERROR_SUCCESS => break,
            error => {
                return Err(io::Error::from_raw_os_error(error as i32))
                    .context("checking the managed server's listening socket")
            }
        }
    }
    Ok(table
        .get(1..)
        .unwrap_or_default()
        .as_chunks::<6>()
        .0
        .iter()
        .take(table.first().copied().unwrap_or_default() as usize)
        .any(|row| {
            row[1].to_ne_bytes() == [127, 0, 0, 1]
                && u16::from_be(row[2] as u16) == port
                && row[5] == pid
        }))
}

pub(crate) fn interface_ipv4() -> std::io::Result<Vec<std::net::Ipv4Addr>> {
    use std::net::Ipv4Addr;
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        GetAdaptersAddresses, GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER,
        GAA_FLAG_SKIP_MULTICAST, IP_ADAPTER_ADDRESSES_LH,
    };
    use windows_sys::Win32::NetworkManagement::Ndis::IfOperStatusUp;
    use windows_sys::Win32::Networking::WinSock::{AF_INET, SOCKADDR_IN};

    let mut bytes = 15 * 1024u32;
    for _ in 0..3 {
        // Use a buffer with the alignment Windows requires for the linked
        // adapter records. All returned pointers live only inside this buffer.
        let mut buffer = vec![0u64; (bytes as usize).div_ceil(size_of::<u64>())];
        let head = buffer.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
        unsafe {
            let result = GetAdaptersAddresses(
                AF_INET.into(),
                GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_DNS_SERVER | GAA_FLAG_SKIP_MULTICAST,
                std::ptr::null(),
                head,
                &mut bytes,
            );
            match result {
                0 => {}
                111 => continue, // ERROR_BUFFER_OVERFLOW, bytes is the new required size
                232 => return Ok(Vec::new()), // ERROR_NO_DATA
                error => return Err(std::io::Error::from_raw_os_error(error as i32)),
            }
            let mut addresses = Vec::new();
            let mut next = head;
            while let Some(adapter) = next.as_ref() {
                next = adapter.Next;
                if adapter.OperStatus != IfOperStatusUp {
                    continue;
                }
                let mut next_unicast = adapter.FirstUnicastAddress;
                while let Some(unicast) = next_unicast.as_ref() {
                    next_unicast = unicast.Next;
                    let socket = unicast.Address.lpSockaddr;
                    if socket
                        .as_ref()
                        .is_some_and(|addr| addr.sa_family == AF_INET)
                    {
                        let address = (*socket.cast::<SOCKADDR_IN>()).sin_addr.S_un.S_addr;
                        addresses.push(Ipv4Addr::from(address.to_ne_bytes()));
                    }
                }
            }
            return Ok(addresses);
        }
    }
    Err(std::io::Error::other(
        "Network interfaces changed during enumeration",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{Ipv4Addr, TcpListener};

    #[test]
    fn process_identity_and_listener_belong_to_the_current_process() {
        let pid = std::process::id();
        let first = process_identity(pid).unwrap().unwrap();
        assert!(first.starts_with("win:"));
        stop_orphan(pid, "some other process").unwrap();
        assert_eq!(
            process_identity(pid).unwrap().as_deref(),
            Some(first.as_str())
        );
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        assert!(owns_listener(pid, port).unwrap());
        assert!(!owns_listener(pid.wrapping_add(1), port).unwrap());
    }

    #[test]
    fn closing_the_windows_job_stops_its_live_child() {
        use std::process::Stdio;
        use std::time::{Duration, Instant};

        let windows = std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap());
        let system = windows.join("System32");
        let mut command = Command::new(system.join("cmd.exe"));
        command
            .args(["/D", "/Q"])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let (mut child, job) = spawn_server(&mut command, &system).unwrap();
        // Keep stdin open, so EOF can't make the fixture pass on its own.
        let _stdin = child.stdin.take().unwrap();
        assert!(child.try_wait().unwrap().is_none());
        drop(job);
        let deadline = Instant::now() + Duration::from_secs(5);
        while child.try_wait().unwrap().is_none() {
            if Instant::now() >= deadline {
                child.kill().unwrap();
                child.wait().unwrap();
                panic!("the Windows job failed to stop its child");
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn a_server_cannot_run_before_it_is_assigned_to_its_job() {
        use std::time::{Duration, Instant};

        const CHILD: &str = "RPGMRT_SERVER_JOB_TEST_CHILD";
        const EXIT_CODE: i32 = 23;
        if std::env::var_os(CHILD).is_some() {
            std::process::exit(EXIT_CODE);
        }

        // Re-run this test as the child so the exit code is independent of
        // how the host's command interpreter handles its command line.
        let mut command = Command::new(std::env::current_exe().unwrap());
        command
            .args([
                "--exact",
                "platform::windows::runtime::tests::a_server_cannot_run_before_it_is_assigned_to_its_job",
            ])
            .env(CHILD, "1");
        let (mut child, _job) = spawn_server_with(&mut command, |command| {
            let mut child = command.spawn().map_err(server_start_error)?;
            // A runnable fixture exits immediately. Keep the assignment
            // pending long enough to see it run if suspension is missing.
            let deadline = Instant::now() + Duration::from_millis(500);
            while Instant::now() < deadline {
                assert!(
                    child.try_wait()?.is_none(),
                    "server ran before job assignment"
                );
                std::thread::sleep(Duration::from_millis(10));
            }
            Ok(child)
        })
        .unwrap();
        assert_eq!(child.wait().unwrap().code(), Some(EXIT_CODE));
    }

    #[test]
    fn windows_reports_missing_or_antivirus_blocked_executable() {
        for code in [2, 5, 225, 226] {
            let error = server_start_error(io::Error::from_raw_os_error(code));
            let message = error.to_string();
            assert!(
                message.contains("llama-server.exe")
                    && message.contains("Antivirus")
                    && message.contains("retry")
            );
        }
    }
}
