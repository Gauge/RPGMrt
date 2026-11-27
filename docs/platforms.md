# Platforms

RPGMrt launches a verified working copy. Linux runs a native NW.js build
when its game root contains executable `nw` and `Game.desktop`. It starts
`nw` in the copy's directory with a private browser profile. Other Linux
builds use Proton, optionally through gamescope. Windows starts the selected
game executable directly from the copy. See [Saves](saves.md) for profile
isolation and migration.

ext4, btrfs and NTFS treat the precomposed (NFC) and decomposed (NFD) Unicode
forms of a name as different names. A game whose data asks for `し` + `゛`
while its file is named `じ` cannot find its own asset. Every time RPGMrt
prepares a working copy, it makes each asset name under the web root
available in both forms: files get a hard link (or a copy), and folders get a
folder of hard links. `data/`, `js/` and `save/` are excluded, and so are names
that the original already holds in both forms. The original is never touched.
Activity records how many names were added.

Under Proton, Wine draws a Windows title bar on the game window. For a
windowed gamescope launch of an MV/MZ game, RPGMrt sets
`RPGMRT_GAMESCOPE_FILL=1`, and the boot guard plugin puts the NW.js window in
full screen. Full screen removes the title bar, so the game fills the gamescope
output. The guard restores full screen after the engine's startup resize.
Launches without gamescope, headless checks and native NW.js builds do not
use the flag.

## Game display GPU

On Linux, open **Settings → Playing games → Game display GPU** or pass
`rpgmrt launch --gpu <id|auto>`. Use `rpgmrt hardware` to find the GPU ID.
The CLI override applies to a single launch. The choice is independent of the
device used by managed translation.

**Automatic** uses normal desktop GPU routing. For a nested gamescope
window, RPGMrt prefers the display GPU if all active displays use one adapter
and the session has no explicit offload setting. When launching an MV or MZ game
from the app during a managed translation on a discrete GPU, Automatic prefers
a Vulkan-capable integrated GPU if the discrete GPU has less than 4 GiB free
and less than one quarter of its memory free. If the driver cannot report free
memory or no suitable integrated GPU is available, normal desktop routing applies.

On Linux, manual selection uses PCI-based Mesa PRIME where possible and
NVIDIA PRIME for the proprietary NVIDIA driver. It also passes the vendor and
device IDs to gamescope and the Vulkan UUID to Proton's DXVK when available.
Which adapter a game can use ultimately depends on the installed drivers
and graphics API. During ordinary Play, if a manually selected GPU reports
an unsupported WebGL error at game startup, RPGMrt closes that launch and
retries once with the desktop's default GPU. Activity names the selected GPU
and explains the retry. The saved GPU choice stays in Settings. Boot checks
and Run Diagnostics report the result of the selected GPU directly.
On systems with identical NVIDIA cards, NVIDIA's native GLX
offload can still use the first NVIDIA screen. See the [Mesa environment variables](https://docs.mesa3d.org/envvars.html),
[NVIDIA PRIME Render Offload guide](https://download.nvidia.com/XFree86/Linux-x86_64/530.41.03/README/primerenderoffload.html),
[gamescope preference](https://github.com/ValveSoftware/gamescope/blob/master/src/main.cpp)
and [DXVK device filter](https://github.com/doitsujin/dxvk/blob/master/README.md#device-filter).

On Windows, use **Settings → System → Display → Graphics** to choose a GPU for
the game's executable. RPGMrt disables its game display GPU control and shows
the Windows settings path.

## Choosing the game's executable

Both platforms choose the copy's Windows `.exe` the same way
([`src/platform/exe.rs`](../src/platform/exe.rs)):

1. Programs that are never the game are skipped: NW.js and Chromium tools
   (`notification_helper.exe`, `nwjc.exe`, `chromedriver.exe`,
   `crashpad_handler.exe`, `nacl64.exe`, `payload.exe`), uninstallers
   (`unins000.exe`, names starting with `uninst` or containing
   `uninstall`), crash handlers and reporters, and redistributable installers
   (`vcredist*`, `vc_redist*`, `DXSETUP.exe`, `dxwebsetup.exe`, `oalinst.exe`).
2. If one program is left, it is the game.
3. `Game.exe` comes first. RPG Maker names its player `Game.exe` in every
   version, and an MV/MZ NW.js package's exe is the one beside `nw.dll`,
   `package.json` or `www/` in the game folder being scanned.
4. Otherwise the program named after the game wins: its title from
   `package.json` (`window.title`, `name`) or `System.json` (`gameTitle`), or
   the folder name. Names are compared by letters and digits only, and the
   title or folder may continue past the program's name, so
   `Sample Quest ver1.02` matches `SampleQuest.exe`.
5. If that still leaves more than one, or two match equally, Play and Run
   Diagnostics refuse with the candidates named instead of guessing.

## Linux launch

Linux discovers Proton in Steam's standard and Flatpak installations, in
libraries listed in `steamapps/libraryfolders.vdf`, and in
`compatibilitytools.d`. Stable versions sort newest first, followed by betas
and Experimental. A CLI launch can also take an explicit Proton path.
Proton receives the absolute path of the copy's executable so Wine can
resolve it even if its startup directory differs from the copy's directory.
See [Game boot diagnostics](boot-check.md) for the launch check and error log.

Gamescope makes the game window fill its nested display, with matching nested
and output dimensions. The outer window follows the [Playing games settings](configuration.md).
On Linux RPGMrt reads the preferred EDID timing of the largest connected display
by pixel area. Windows reads the current mode of the largest active display.

## Windows game session

Windows Play starts the game suspended, puts it in a new Job Object, and only
then lets it run. The job allows no breakaway, so every process the game
starts belongs to it, including a launcher's hand-off to the real game or a
second process. The session lasts until the job has no processes: the game
page shows it running, and a pending injection waits, until the last one
exits. **Close game** terminates the whole job. The exit status recorded is
the first process's. Headless and diagnostic checks keep their earlier
behaviour: no console window, and the job (with the game) ends if RPGMrt
ends. If Windows refuses to attach Play's game to a job, the game still
starts and RPGMrt watches only its first process, as before, and says so in
the console window. A game that a storefront client starts on its own (for
example through a `steam://` link) is outside the job and isn't tracked.

## Linux session

Linux Play reserves the working copy until session cleanup finishes. Closing
Gamescope, quitting from the game's menu or choosing **Close game** in the
game page's **⋯** menu ends the launch. RPGMrt watches the launched game
executable so a lingering Wine service cannot keep Gamescope open after the
game exits. After the executable exits, RPGMrt waits for two seconds with
only known session helpers left. A restart or launcher handoff keeps the
session open until the replacement exits. It asks the copy's Wine server
to shut down when the prefix is exclusive to the session. It sends TERM to
remaining session processes and force-stops survivors after a short grace
period. The next Play also checks earlier RPGMrt launch records for orphaned
processes.

Some native NW.js releases bundle a `libnode.so` with an executable
`PT_GNU_STACK` program header. glibc 2.41 stopped enabling an executable
stack when a library is loaded dynamically. With glibc 2.42 and later,
RPGMrt sets `glibc.rtld.execstack=2` for a native launch when that bundled
library requests it. On glibc 2.41, it explains the incompatibility and uses
the same release's `Game.exe` under Proton if present.

## The window

RPGMrt draws its window with OpenGL (glow) or with wgpu, and tries the other
when the first can't start. Windows tries wgpu on Direct3D 12 first: it also
runs on WARP, Windows' software renderer, so the window opens on PCs without
a vendor GPU driver (VMs, the Microsoft Basic Display Adapter, whose OpenGL is
only 1.1). Linux tries OpenGL first and Vulkan second. `RPGMRT_RENDERER=glow`
or `wgpu` puts that one first; on Windows `WGPU_BACKEND` (`dx12`, `vulkan`,
`gl`) picks the wgpu backend. If no renderer starts, or anything else stops
the window before it opens, Windows shows a message box with the error and
the data folder, and the reason is also printed to the terminal.

The window state (size, position) is saved in `data/app.ron` in the data
folder. The GUI library (eframe) writes and reads this file in its own
format, and RPGMrt never reads it, so it carries no RPGMrt version. If
eframe can't parse it (for example, after a newer eframe changes the format),
it starts with the default window state and writes a new file. Deleting the
file resets only the window's size and position.

`rpgmrt.exe` is a Windows GUI program, so a double-click opens only the
window, without a console window. Windows shells don't wait for a GUI
program, though: PowerShell would return at once without an exit code, and
`$out = & rpgmrt.exe library` would capture nothing. So the ZIP also holds
`rpgmrt.com`, a small console launcher. Typing `rpgmrt` in cmd or PowerShell
runs it (`PATHEXT` lists `.COM` before `.EXE`); it starts `rpgmrt.exe` with
the terminal's input and output, waits, and returns its exit code. Started
directly from a terminal, `rpgmrt.exe` still attaches to that console and
prints there, and output redirected to a file or a pipe works either way.

## Data folder

RPGMrt uses `~/.rpg-translator` on Linux and `%LOCALAPPDATA%\RPGMrt` on
Windows. `RPGMRT_HOME` overrides the default.

## Copies, hardware and the managed server

RPGMrt tries a reflink on Linux or a block clone on Windows, then falls back
to a plain copy when the filesystem cannot clone that file. Every copied file
has its own filesystem entry. Windows uses extended paths for launches and
checks names that differ only by
case or Win32 trailing-dot and space normalization, and reports files held
open by the game before editing its data or rebuilding its copy.

Windows inventories hardware adapters and their dedicated video memory through
DXGI. It checks the installed CUDA driver through `nvcuda.dll` and the
Vulkan loader through `vulkan-1.dll`. GPU detection failures that leave no
usable backend fall back to CPU and show the reason in Activity. The
`rpgmrt hardware` command prints the inventory and selected backend.
See [managed hardware selection](local-hosting.md#hardware-detection).

The Windows sidecar installs the pinned llama.cpp ZIP for the selected
backend. If Windows blocks or removes `llama-server.exe`, the supervisor retries
startup and reports the possible antivirus cause. On a subsequent use, a
known managed install with a missing executable can be rebuilt from its
verified archives. The install also puts Microsoft's Visual C++ runtime DLLs
beside `llama-server.exe` ([details](local-hosting.md#visual-c-runtime)); an
install made before that is rebuilt from its cached archives on next use.

## System check

RPGMrt checks this PC for the software it uses at startup, on **Check again**
(the first-run popup, or **Settings → System check**) and with
`rpgmrt system-check`. Each item is ok, missing or unknown (it couldn't be
checked), with what it affects and the [install guide](install-guide.md)
section that fixes it. The checks are file and environment lookups plus one
`bwrap --version`; nothing is downloaded or launched.

| Item | Platform | Missing means | Opens the popup |
|---|---|---|---|
| Proton (the discovery above) | Linux | Windows builds can't be played or diagnosed. Translate still works. Play and Run Diagnostics are unavailable for them with that reason. | Yes |
| gamescope on `PATH` | Linux | Optional. The Gamescope setting is unavailable; when it is already on, Play starts a normal window and says so once. Diagnostics open a visible window. | No |
| Bubblewrap (`bwrap`) 0.9 or newer | Linux | Run Diagnostics is unavailable. An older version only blocks Valve's Proton, which needs the overlay (GE-Proton still runs); it opens the popup only when every installed Proton is Valve's. | Yes |
| An X11 display (X11 or Xwayland) | Linux | Diagnostics without gamescope can't open their window. Not needed when gamescope is installed. | Yes |
| Visual C++ runtime (`vcruntime140.dll`, `vcruntime140_1.dll`, `msvcp140.dll`) | Windows | Fallback only. Every pinned b12627 Windows build (CPU, CUDA 12.4, Vulkan) imports these DLLs without bundling them (checked with `objdump -p`, 2026-11-26), so the managed install puts them beside `llama-server.exe`. The item is ok when System32 has them, when every managed llama.cpp install has its app-local copy, or before the first install (which brings them). It is missing only when an install lacks its copy and System32 lacks them too; Self Host then can't start llama.cpp. If Windows still can't load them (`STATUS_DLL_NOT_FOUND`), Self Host says so and points to this guide section. | Yes |
| GPU driver (CUDA or Vulkan, from hardware detection) | Windows | Report only: Self Host uses the CPU. | No |
| Free space in the data folder, under 5 GB | Both | Model downloads and working copies may fail. | Yes |

The popup appears once per set of missing items that open it: on the first
start, and later only when that set changes. It lists every item that needs
attention, each with its guide link, and has **Don't show again** and **Check
again**. The set the user dismissed is kept in `system_check_seen` and cleared
once nothing is missing, so a problem that comes back is shown again. The
first-run setup wizard comes first.

The install guide is compiled into the program and shown in an in-app viewer
section by section, so the links work offline and match the installed
version. **Open full guide** writes it to the data folder and opens it with the
system viewer; the release archives also carry `install-guide.md`. RPGMrt has
no published release page to link to, and the network rule (CONTRIBUTING H1)
keeps the app from fetching one.

## Verification

Run `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` and
`cargo test` on Linux or Windows. CI runs both native gates.

On Linux, install Wine and the x86-64 MinGW-w64 toolchain, then run:

```sh
rustup target add x86_64-pc-windows-gnu
tools/windows-gate.sh
```

The script runs Clippy and the full Windows GNU test suite in the checkout's
`target/wine-prefix`. It bounds first-time Wine setup, verifies that Wine's
`nsiproxy` driver is running for the Windows TCP listener tests, and stops
that prefix's server when the gate exits. The test harness defaults to four
threads under Wine. Delete `target/wine-prefix` while the gate is idle to
exercise first-time setup again. If the Wine prefix has no `node.exe`, run
`tools/windows-gate.sh -- --skip text_fit_runtime_fixtures` to exclude only
the fixture that needs it.

### Clean-system check

`tools/clean-system-check.sh` (needs podman) runs `rpgmrt system-check`, an
inject and a CLI `launch` of a synthetic Windows-build game in a Fedora
minimal container with no Steam, Proton, gamescope, Bubblewrap, display or
network, and with `gamescope` turned on in the config. It expects every item
reported missing with its guide section, the launch refused with the plain
"Proton isn't installed" reason and no `--proton` advice, and no gamescope
failure. A second run adds a Flatpak Steam layout
(`~/.var/app/com.valvesoftware.Steam/…/Proton 10.0`) whose `proton` script
records its arguments: Proton is found there, the launch reaches it, and the
missing gamescope falls back with the notice. A real Flatpak Steam needs
flatpak, network and a Steam sign-in to fetch Proton, so the layout is
simulated. The script is part of the 1.0 sweep.

Measured 2026-11-26 on Fedora 45 (podman, `fedora-minimal:latest`): all
twelve expectations passed.

Wine exercises Windows command, filesystem, and process code. Native NTFS
behavior, desktop shell integration, live game and GPU compatibility, and
antivirus behavior require a Windows system.

**What Windows verification covers for 1.0.** A manual smoke checklist
runs in a Windows 11 virtual machine with no GPU
([test VM](../tools/windows-vm/README.md)): extraction,
the window on Direct3D 12 WARP, the first-run wizard and System check, the
data-folder move to `%LOCALAPPDATA%\RPGMrt`, Translate with a fake server
and with a CPU managed model, Play and **Close game** on an MV game, the live
table and Auto fix counters, Run Diagnostics, long paths and Unicode names,
the Visual C++ runtime fallback and the `rpgmrt.com` console launcher.
**Documented limit:** RPGMrt has not been tested on real Windows hardware
with a GPU. Self Host on CUDA or Vulkan, and RPG Maker MZ games (which need
WebGL, which the VM lacks), have not been run on Windows.

### Checks for the Windows VM

The Wine gate covers the logic of the Windows session changes. These need a
real Windows 11 run, by hand in the
[Windows 11 test VM](../tools/windows-vm/README.md):

- **Job Object session.** Play a game that starts through a launcher stub or
  restarts itself: the game page stays "running" until the real game closes,
  a pending injection waits for it, and **Close game** closes every game
  process. Plain MV/MZ games: the session ends promptly when the window
  closes (no NW.js helper such as a crash handler keeps the job alive).
  RPGMrt started from inside another job (a terminal or a launcher that uses
  jobs) still tracks the game. Headless checks still stop when RPGMrt exits.
- **Exe choice.** Play and diagnostics start `Game.exe` on real MV and MZ
  deployments, and an ambiguous folder shows the refusal with its candidates.
- **Spoiler warning.** Run Diagnostics twice in a row: the spoiler warning
  shows before each run while **Warn before visible diagnostics** is on, and
  not after **Don't show this again**.
- **Visual C++ runtime.** On a clean Windows 11 without the Redistributable
  (no `vcruntime140*.dll` in System32), set up Self Host for CPU, Vulkan and
  CUDA: the three DLLs appear beside `llama-server.exe`, the server starts
  and translates, and the system check shows the item ok. Delete one DLL:
  Self Host reports the Visual C++ runtime failure with the guide link, and
  the system check shows it missing. An install from an earlier version is
  rebuilt with the DLLs on next use. Check that antivirus accepts the
  Microsoft-signed DLLs. Optionally run
  `RPGMRT_VC_PAYLOAD=<vsix> cargo test -- --ignored real_vc_runtime` natively.
