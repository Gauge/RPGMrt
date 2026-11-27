//! `rpgmrt.com`, the console launcher shipped beside `rpgmrt.exe` on Windows.
//!
//! `rpgmrt.exe` is a GUI-subsystem program so a double-click opens no
//! console window. Windows shells don't wait for GUI programs: PowerShell
//! returns at once with no exit code and `$out = & rpgmrt.exe …` captures
//! nothing. Typing `rpgmrt` in cmd or PowerShell picks `rpgmrt.com` first
//! (`PATHEXT` lists `.COM` before `.EXE`). This console program runs
//! `rpgmrt.exe` with the terminal's handles, waits for it and returns its
//! exit code, so the command-line tools behave like any console program.

#[cfg(windows)]
fn main() {
    use windows_sys::Win32::System::Console::SetConsoleCtrlHandler;
    // Ctrl+C reaches rpgmrt.exe through the shared console; stay alive to
    // report how it ended.
    // SAFETY: a null handler with TRUE only makes this process ignore Ctrl+C.
    unsafe { SetConsoleCtrlHandler(None, 1) };
    let code = match std::env::current_exe() {
        Ok(me) => {
            let app = me.with_file_name("rpgmrt.exe");
            match std::process::Command::new(&app)
                .args(std::env::args_os().skip(1))
                .status()
            {
                Ok(status) => status.code().unwrap_or(1),
                Err(error) => {
                    eprintln!("Could not start {}: {error}", app.display());
                    1
                }
            }
        }
        Err(error) => {
            eprintln!("Could not find rpgmrt.exe: {error}");
            1
        }
    };
    std::process::exit(code);
}

#[cfg(not(windows))]
fn main() {
    eprintln!("rpgmrt-console is the Windows console launcher; run rpgmrt instead.");
    std::process::exit(2);
}
