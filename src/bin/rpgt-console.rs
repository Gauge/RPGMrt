//! `rpgt.com`, the console launcher shipped beside `rpgt.exe` on Windows.
//!
//! `rpgt.exe` is a GUI-subsystem program so a double-click opens no
//! console window. Windows shells don't wait for GUI programs: PowerShell
//! returns at once with no exit code and `$out = & rpgt.exe …` captures
//! nothing. Typing `rpgt` in cmd or PowerShell picks `rpgt.com` first
//! (`PATHEXT` lists `.COM` before `.EXE`). This console program runs
//! `rpgt.exe` with the terminal's handles, waits for it and returns its
//! exit code, so the command-line tools behave like any console program.

#[cfg(windows)]
fn main() {
    use windows_sys::Win32::System::Console::SetConsoleCtrlHandler;
    // Ctrl+C reaches rpgt.exe through the shared console; stay alive to
    // report how it ended.
    // SAFETY: a null handler with TRUE only makes this process ignore Ctrl+C.
    unsafe { SetConsoleCtrlHandler(None, 1) };
    let code = match std::env::current_exe() {
        Ok(me) => {
            let app = me.with_file_name("rpgt.exe");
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
            eprintln!("Could not find rpgt.exe: {error}");
            1
        }
    };
    std::process::exit(code);
}

#[cfg(not(windows))]
fn main() {
    eprintln!("rpgt-console is the Windows console launcher; run rpgt instead.");
    std::process::exit(2);
}
