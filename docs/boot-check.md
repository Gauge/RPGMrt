# Game boot diagnostics and verification

RPGT installs `RPGMrtBootGuard.js` at the start of the MV/MZ plugin list
in a working copy. The guard records when the engine starts its title scene,
or the first playable scene for games that skip the title. It records
uncaught browser errors and asset, font and data load failures. Those
diagnostics keep the error type and relevant resource or script path.

The guard also records browser `alert`, `confirm` and `prompt` calls, including
calls through the game window exposed by NW.js. Dialogs run normally. The
guard logs the message before the dialog opens and links confirmation and
prompt answers when the dialog closes. It records leave-page prompt requests
and uncaught NW.js exceptions. It captures the time, current scene and
calling script when available. Console errors and warnings from game scripts
keep the first three occurrences per distinct message and level in each
game session, with each occurrence numbered. Stock MV 1.6.1 and MZ 1.3.3
error screens pass their full title and message through
`Graphics.printError` and `Graphics._makeErrorHtml`.

The launcher adds process exits and crashes. On a Proton launch it scans
captured stderr and any enabled `steam-*.log` for Wine `err:` lines and
unhandled exceptions. The game log keeps the matching diagnostic lines.
Request tracing (`trace_api`) retains raw process output and includes captured
stderr and Proton log paths in the exit record. Otherwise the launcher
discards raw output after processing.

Game diagnostics are stored in `rpgmrt-game-errors.jsonl` in the working
copy, with `v: 1` and a run ID on each record. Popup and error entries also
go to local Activity. See [the monitor and Activity](observe.md#game-popups-and-errors).

CLI Play prints diagnostic counts when the game exits. Open **Details** on
the game page or the working copy's game log for popup messages and answers.

## Unity games

Unity games have no guard. While one runs, RPGT reads the engine's `Player.log`
or older `output_log.txt` and the loader's `BepInEx/LogOutput.log`. Many games
log errors that harm nothing, so RPGT reports only these (`engine/unity/failures.rs`):

| What happened | Signs |
|---|---|
| The game stopped while loading | An uncaught error ended a coroutine in the first scene. For 30 seconds after it, the game logs nothing, loads no scene and shows no new text. |
| The game crashed | The engine logs a crash before it logs that it is closing. Engines that don't log their state are left out, because many games crash while closing. |
| The translation tools did not start | The first scene is loaded, but the loader hasn't finished 30 seconds later. |
| The translation tools stopped | The loader or XUnity logs that it gave up. |

A game without `app.info` has no known engine log, so only the loader is watched.

For broader marker-translation coverage on disposable samples, use the
[internal content explorer](explorer.md).

## Check one game

```sh
rpgt launch --check /path/to/game --seconds 5
```

The check makes an untreated working copy if needed. With an existing copy
it checks that copy. It runs through gamescope's headless backend on Linux
and uses the native launcher on Windows. The guard starts a new game from
the title, waits for the first map scene to finish starting, and opens its
main menu. It can check the menu while the map is waiting on an intro message.
It uses `Scene_Map.callMenu` in MV 1.6.1 and MZ 1.3.3, so a plugin override
can choose the menu scene. If the map remains open and the entry point
schedules no transition, the guard pushes the engine menu scene directly.
It checks scene readiness through MV's
`SceneManager.isCurrentSceneStarted` or MZ's `Scene_Base.isStarted`. After two
seconds in the menu, the guard opens each enabled command whose handler
directly pushes another scene. It returns
from each scene and then from the main menu. Actor selection, common events
and other commands that require interacting with more game state are skipped.
Writes through the engine's save APIs are disabled during a check so a
transfer or autosave leaves the working copy's saves alone.

The launch waits up to 90 seconds for the menu walk, then observes the game
for the requested interval. An error, a missing completion marker or an
early exit fails the check. Dismissed popups are counted independently of
errors. A modal popup still open before the check completes is reported as
a blocker. Use network isolation for real-game verification.

Automated checks mute NW.js at launch. On Linux they point audio clients
away from the desktop servers and disable Wine's PulseAudio and ALSA
drivers for the check process. The shell harnesses also use a private
runtime socket directory, clear inherited desktop display addresses, and
hide sound devices inside the mount namespace.

## Check the sample set

Build the development binary, then run the opt-in suite on local paths.

```sh
cargo build --bin rpgt
tools/boot-check.sh --seconds 5 /path/to/sample-one /path/to/sample-two
```

Pass `--bin` to use a different binary, `--proton` for a specific installed
Proton, `--jobs` to run several games concurrently, and `--source` for games
in another source language. Use `--report` to save separate comparisons.
Pass `--mode load_time` to translate with the
[translation file](translation-file.md) instead of the copy's data files.
The Linux script needs Python 3, gamescope,
unshare with user and network namespaces, and a local Proton installation
for Windows builds. Proton builds that import `typing.Self` need Python
3.11 or later on `PATH`. The script tries the distro Python when the active
interpreter is older.

The script prints the headless configuration it selected. It defaults to
the Radeon ICD when an AMD device is present and Mesa llvmpipe otherwise,
with WineD3D under Proton. On a different host set `VK_DRIVER_FILES` to a working Vulkan ICD and set
`PROTON_USE_WINED3D` as needed. NVIDIA gamescope crashed with the default
driver on the Fedora verification host. Mesa llvmpipe with WineD3D is another
working configuration on that host.

The suite boots an untreated working copy, translates it using a localhost
fake OpenAI-compatible service that prepends `⟦EN⟧`, reinjects, and checks
the translated boot. After a failure, it also boots a disposable snapshot
of the original with only the boot guard installed. It launches from that
snapshot with separate user storage and a new prefix under Proton. All
boots use headless gamescope in a network namespace. Between native boots
the script clears the disposable profile's stale Chromium singleton links
after the previous boot's namespace has exited.

The summary at `target/boot-check/summary.md` identifies samples by letter
and shows original-release evidence in its own column. A failure is
classified as pre-existing when the same engine diagnostics, including
their resource paths, occur at the same stages of all three boots.
The suite still returns failure for that sample. Launch infrastructure
failures, missing translations and changes in engine diagnostics also fail the
check. The translated result also identifies optional fallback font loads recorded
by the guard.

Select MV and MZ games, including encrypted assets, the `www/` layout, a
game with many plugins, and a native Linux build.

### Load-time parity

`tools/loadtime-parity.sh` checks that load-time mode gives the game the same
data as copy mode. For each sample it translates with the marker service,
adds `tests/loadtime_parity_dump.js` to the working copy as a plugin after
each inject, and boots the copy twice: in copy mode, then in `load_time`
mode. In each boot the probe loads
the database and every map through `DataManager.loadDataFile` and dumps them.
The two dumps must be equal, except label fields, which must hold the
original in load-time mode and its answer in copy mode. It also reports:
- the same comparison against the injected files;
- whether the original folder changed beyond the translation file;
- the translation file's size and per-file load timings from the plugin's
  log.

```sh
tools/loadtime-parity.sh --source Japanese --source Korean --report out.json /path/to/a /path/to/b
```

To boot a working copy that already contains translations, pass its app
directory and the copy path. The same headless isolation applies. The tool
writes the result to `target/boot-check/existing-summary.md`.

```sh
tools/boot-check.sh --existing-home /path/to/app-dir /path/to/app-dir/games/copy
```

The hermetic translation suite separately boots a synthetic MZ fixture before
and after translating its ExternMessage CSV. The fixture reaches the title
only after the loader reads the expected dialogue and preserved directives.
