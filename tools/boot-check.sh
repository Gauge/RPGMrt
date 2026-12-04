#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
# Proton's env shebang uses python3 on PATH. Prefer the distro Python
# when an older pyenv interpreter is active.
if ! python3 -c 'import typing; assert hasattr(typing, "Self")' 2>/dev/null; then
    export PATH="/usr/bin:$PATH"
fi
export PYTHONDONTWRITEBYTECODE=1
exec python3 - "$@" <<'PY'
import argparse
import contextlib
from concurrent.futures import ThreadPoolExecutor, as_completed
import http.server
import json
import os
from pathlib import Path
import re
import shutil
import signal
import subprocess
import tempfile
import threading
import time
from urllib.parse import unquote
import sys

sys.path.insert(0, "tools")
from boot_check_support import Marker, describe_env, headless_env, isolated, model

parser = argparse.ArgumentParser(description="Compare working-copy boots and confirm failures against the original release")
parser.add_argument("--bin", default="target/debug/rpgmrt")
parser.add_argument("--proton")
parser.add_argument("--existing-home", type=Path,
                    help="Boot existing working copies from this RPGMRT_HOME without translating them")
parser.add_argument("--source", default="Japanese")
parser.add_argument("--mode", choices=("default", "copy", "load_time", "draw_time"), default="default",
                    help="translation_mode for the translated working copy "
                         "(default: none set, so the game's own mode, load-time for a new MV/MZ game)")
parser.add_argument("--seconds", default=5, type=int)
parser.add_argument("--jobs", default=1, type=int)
parser.add_argument("--report", type=Path, help="Write the comparison to this Markdown file")
parser.add_argument("--working-copy", choices=["default", "full", "thin"], default="default",
                    help="How the working copies are built (default: none set, so thin for "
                         "load-time translation and full for a game copy)")
parser.add_argument("--trial-dir", type=Path, default=Path("target/trial-home"),
                    help="Where the temporary homes go (default: target/trial-home); put it on "
                         "the games' file system to test hard-linked thin copies")
parser.add_argument("games", nargs="+", type=Path)
args = parser.parse_args()
if args.jobs < 1 or args.seconds < 0:
    parser.error("--jobs must be positive and --seconds cannot be negative")
built_binary = Path(args.bin).resolve(strict=True)
report_dir = Path("target/boot-check")
report_dir.mkdir(parents=True, exist_ok=True)
existing_home = args.existing_home.resolve(strict=True) if args.existing_home else None
trial_dir = args.trial_dir.resolve()
trial_dir.mkdir(parents=True, exist_ok=True)
boot_env = headless_env()
describe_env(boot_env)


def execute(command, env):
    return subprocess.run(command, env=env, capture_output=True, text=True, errors="replace")


def boot(game, env):
    command = [binary, "launch", "--check", "--seconds", str(args.seconds),
               "--width", "1280", "--height", "720", "--refresh", "60"]
    if args.proton:
        command += ["--proton", args.proton]
    wrapped = isolated([*command, game])
    try:
        return subprocess.run(wrapped, env=env, capture_output=True, text=True,
                              errors="replace", timeout=args.seconds + 180)
    except subprocess.TimeoutExpired:
        return subprocess.CompletedProcess(wrapped, 124, "", "Headless launch deadline elapsed")


def boot_details(result):
    popups = re.search(r"^Game popups and warnings recorded: (\d+)$", result.stdout, re.MULTILINE)
    note = f" (popups and warnings: {popups[1]})" if popups else ""
    if result.returncode == 0:
        return "Completed menu check" + note
    if "A game popup was still open before the menu check completed." in result.stdout:
        return "Menu check blocked by an open popup" + note
    if "A game popup was still open before the first playable scene." in result.stdout:
        return "First playable scene blocked by an open popup" + note
    _, found, summary = result.stdout.partition("The game reported ")
    lines = [line.strip() for line in summary.splitlines() if line.startswith("  ")] if found else []
    if not lines:
        stderr = result.stderr.lower()
        for needle, reason in (
            ("operation not permitted", "Headless isolation was unavailable"),
            ("headless launch deadline elapsed", "Headless launch process timed out"),
            ("unrecognized plugins.js", "Plugin list could not be instrumented"),
            ("no playable executable", "No supported executable"),
            ("cannot verify", "Working copy verification failed"),
            ("invalid game error log", "Game error log could not be read"),
            ("sharing violation", "Working copy file was in use"),
        ):
            if needle in stderr:
                return reason
        return "Launch infrastructure failed before boot"
    return "<br>".join(dict.fromkeys(safe_detail(line) for line in lines)) + note


def resource_path(path):
    path = unquote(path).replace("\\", "/")
    match = re.search(r"(?:^|/)((?:img|audio|data|fonts|js|effects)/.*)", path)
    return match[1] if match else path


def safe_detail(line):
    # Keep whole names for the comparison, but omit identifying resource
    # basenames and exception payloads from the published summary.
    message, separator, path = line.rpartition(" (")
    if not separator or not any(character in path for character in "/\\"):
        message, path = line, ""
    match = re.match(r"(img|audio|data|fonts|js|effects)(?:/([\w-]+))?/", resource_path(path))
    if match:
        message += " (" + match[0].rstrip("/") + "/<file>)"
    return message.replace("|", "&#124;")


def records(log, run=None):
    if not log.is_file():
        return []
    # The child may be appending during a poll. A final partial line will
    # be considered in the next poll after the complete write.
    return [record for line in log.read_bytes().splitlines(keepends=True)
            if line.endswith(b"\n") and (record := json.loads(line))
            and (run is None or record.get("run") == run)]


def working_copy_records(home):
    logs = list((home / "games").glob("*/rpgmrt-game-errors.jsonl"))
    if len(logs) != 1:
        return []
    events = records(logs[0])
    run = next((event["run"] for event in reversed(events) if event["kind"] == "start"), None)
    return [event for event in events if run and event.get("run") == run]


ENGINE_ERROR_KINDS = {"resource", "error", "engine_error", "console_error", "node_exception"}


def signature(events):
    errors = frozenset((event["kind"], event["message"], resource_path(event.get("path", "")))
                       for event in events if event["kind"] in ENGINE_ERROR_KINDS)
    scenes = frozenset((event["kind"], event["message"]) for event in events
                       if event["kind"] in {"boot", "menu", "menu-command", "menu-complete", "menu-off"})
    if not errors:
        return None
    if any(event["kind"] in {"crash", "wine_error", "wine_exception"} for event in events):
        return None
    return errors, scenes


def instrument_original(game):
    # Use the same guard without editing System.json, managed save paths, or
    # the order of any of the release's own plugins.
    for folder in ("js", "www/js"):
        js = game / folder
        source = js / "plugins.js"
        if not source.is_file():
            continue
        raw = source.read_text(encoding="utf-8")
        match = re.fullmatch(r"(?s)(.*?\bvar\s+\$plugins\s*=\s*)(\[.*\])(\s*;\s*)", raw)
        if not match:
            raise ValueError("Original plugin list could not be instrumented")
        plugins = json.loads(match[2])
        plugins.insert(0, {"name": "RPGMrtBootGuard", "status": True,
                           "description": "RPGMrt game boot diagnostics", "parameters": {}})
        (js / "plugins").mkdir(exist_ok=True)
        shutil.copyfile("assets/RPGMrtBootGuard.js", js / "plugins/RPGMrtBootGuard.js")
        source.write_text(match[1] + json.dumps(plugins, ensure_ascii=True) + match[3], encoding="utf-8")
        (game / ".rpgmrt-source").touch()
        return
    raise ValueError("Original release has no plugin list to instrument")


def proton_program(env):
    steam = Path(env["HOME"]) / ".steam/root"
    proton = args.proton
    if proton and "/" in proton:
        return Path(proton).resolve(strict=True) / "proton", steam
    if not proton:
        versions = execute([binary, "protons"], env).stdout.splitlines()
        proton = next(iter(versions), None)
    if proton:
        for folder in ("compatibilitytools.d", "steamapps/common"):
            candidate = steam / folder / proton / "proton"
            if candidate.is_file():
                return candidate, steam
    raise ValueError("Pass --proton with the installed Proton directory for original boots")


def stop_original(process):
    if process.poll() is not None:
        return
    # Kill the PID namespace init and let unshare reap it. Waiting for
    # unshare after killing its parent side alone races Wine's prefix writes.
    children = Path(f"/proc/{process.pid}/task/{process.pid}/children")
    try:
        child, = children.read_text().split()
        descriptor = os.pidfd_open(int(child))
        try:
            signal.pidfd_send_signal(descriptor, signal.SIGKILL)
        finally:
            os.close(descriptor)
        process.wait(timeout=10)
    except (OSError, ValueError, subprocess.TimeoutExpired):
        process.kill()


def detected_root(game, home):
    # Detection can descend into a release wrapper. Compare the same game
    # root the launcher used, which is recorded in the disposable copy.
    markers = list((home / "games").glob("*/.rpgmrt-source"))
    if len(markers) == 1:
        try:
            source = Path(json.loads(markers[0].read_text())["original"]).resolve(strict=True)
            if source.is_dir() and source.is_relative_to(game):
                return source
        except (OSError, ValueError, KeyError, TypeError):
            pass
    return game


def original_boot(game, home, env):
    root = home / "original"
    root.mkdir()
    copy = root / game.name
    snapshot = execute(["cp", "-a", "--reflink=auto", "--", game, copy], env)
    if snapshot.returncode:
        return "Original test copy could not be created", None
    try:
        # Do not instrument or launch any executable reached via an external link.
        for path in copy.rglob("*"):
            if path.is_symlink() and not path.resolve().is_relative_to(copy):
                raise ValueError("Original snapshot has a link outside the disposable tree")
        instrument_original(copy)
        nw = copy / "nw"
        if (copy / "Game.desktop").is_file() and os.access(nw, os.X_OK):
            launcher = [nw, "--mute-audio"]
        else:
            exes = sorted(path for path in copy.iterdir()
                          if path.suffix.lower() == ".exe" and path.is_file())
            executable = next((exe for exe in exes if "game" in exe.name.lower()),
                              next(iter(exes), None))
            if executable is None:
                return "No supported executable", None
            proton, steam = proton_program(env)
            prefix = root / "proton"
            prefix.mkdir()
            env = env | {"STEAM_COMPAT_DATA_PATH": str(prefix), "STEAM_RUNTIME": "0",
                         "STEAM_COMPAT_CLIENT_INSTALL_PATH": str(steam),
                         "STEAM_COMPAT_LIBRARY_PATHS": str(steam / "steamapps")}
            launcher = [proton, "run", executable, "--mute-audio"]
    except (OSError, ValueError) as error:
        return safe_detail(str(error)), None
    user_home = root / "home"
    user_home.mkdir()
    env = env | {"HOME": str(user_home), "XDG_CONFIG_HOME": str(user_home / ".config"),
                 "XDG_DATA_HOME": str(user_home / ".local/share"),
                 "XDG_CACHE_HOME": str(user_home / ".cache"),
                 "RPGMRT_BOOT_RUN": "original", "RPGMRT_BOOT_CHECK": "1"}
    env.pop("WINEPREFIX", None)
    command = isolated(["gamescope", "--backend", "headless", "--force-windows-fullscreen",
                        "-S", "fit", "-w", "1280", "-h", "720", "-W", "1280", "-H", "720", "-r", "60", "--", *launcher])
    log = copy / "rpgmrt-game-errors.jsonl"
    completed = False
    with subprocess.Popen(command, cwd=copy, env=env, stdout=subprocess.DEVNULL,
                           stderr=subprocess.DEVNULL,
                          start_new_session=True) as process:
        try:
            deadline = time.monotonic() + 90
            observed_until = None
            while process.poll() is None and time.monotonic() < deadline:
                now = time.monotonic()
                events = records(log, "original")
                if any(event["kind"] in ENGINE_ERROR_KINDS for event in events):
                    break
                if observed_until is None and any(event["kind"] in ("menu-complete", "menu-off")
                        for event in events):
                    observed_until = now + args.seconds
                    deadline = max(deadline, observed_until + 1)
                if observed_until is not None and now >= observed_until:
                    completed = True
                    break
                time.sleep(0.2)
        finally:
            stop_original(process)
    events = records(log, "original")
    observed = signature(events)
    if observed:
        details = [safe_detail(f"{message} ({path})" if path else message)
                   if kind in {"resource", "error"} else kind.replace("_", " ").capitalize()
                   for kind, message, path in sorted(observed[0])]
        return "<br>".join(dict.fromkeys(details)), observed
    if completed:
        return "Completed menu check", None
    return "Original did not complete the menu check and observation interval", None


def engine_of(game, env):
    scanned = execute([binary, "scan", game], env)
    match = re.search(r"^Engine:\s+(\S+)$", scanned.stdout, re.MULTILINE)
    return match[1] if match else None


# RPG Maker VX Ace has no plugin to report its scenes, so its check is a
# smoke check: start Game.exe headless and watch its windows. RGSS3 reports a
# script or data load error in a dialog and exits once it is answered; a game
# that boots keeps exactly one window. Startup dialogs are answered with
# Enter, as a player would, and counted. Headless gamescope screenshots come
# back black, so the screen itself is not judged. RGSS3 needs an audio device
# to start: it gets ALSA's null device, so nothing is played.
SMOKE_SCRIPT = r"""
export ALSA_CONFIG_PATH="$SMOKE_ALSA"
list_windows() {
    for window in $(xdotool search --onlyvisible --name . 2>/dev/null); do
        kind=$(xprop -id "$window" _NET_WM_WINDOW_TYPE 2>/dev/null | sed -n 's/.*_NET_WM_WINDOW_TYPE_//p')
        printf '%s\t%s\t%s\n' "$window" "${kind:-NORMAL}" \
            "$(xdotool getwindowgeometry "$window" 2>/dev/null | sed -n 's/.*Geometry: //p')"
    done
}
# Build the prefix first: its setup notice is not the game's.
"$PROTON" run wineboot -u >/dev/null 2>&1
"$PROTON" run "$EXE" >/dev/null 2>&1 &
pid=$!
: > "$WINDOWS"
for step in $(seq 1 120); do
    sleep 2
    [ -n "$(list_windows)" ] && break
done
for attempt in 1 2 3; do
    sleep 6
    dialog=$(list_windows | awk -F '\t' '$2 == "DIALOG" { print $1; exit }')
    [ -z "$dialog" ] && break
    echo "dialog" >> "$WINDOWS"
    xdotool windowactivate --sync "$dialog" key Return 2>/dev/null || xdotool key Return
done
sleep "$WAIT"
echo "final" >> "$WINDOWS"
list_windows >> "$WINDOWS"
kill "$pid" 2>/dev/null
exit 0
"""


def smoke_boot(folder, root, env, tag, wait=20):
    exes = sorted(path for path in folder.iterdir()
                  if path.suffix.lower() == ".exe" and path.is_file())
    executable = next((exe for exe in exes if "game" in exe.name.lower()), next(iter(exes), None))
    if executable is None:
        return "No supported executable"
    proton, steam = proton_program(env)
    # One prefix per game: creating one takes minutes.
    prefix = root / "proton"
    prefix.mkdir(exist_ok=True)
    user_home = root / "home"
    user_home.mkdir(exist_ok=True)
    silent = root / "null-asound.conf"
    silent.write_text("pcm.!default { type null }\n")
    windows = root / f"{tag}.windows"
    env = env | {"STEAM_COMPAT_DATA_PATH": str(prefix), "STEAM_RUNTIME": "0",
                 "STEAM_COMPAT_CLIENT_INSTALL_PATH": str(steam),
                 "STEAM_COMPAT_LIBRARY_PATHS": str(steam / "steamapps"),
                 "HOME": str(user_home), "PROTON": str(proton), "EXE": str(executable),
                 "WAIT": str(wait), "WINDOWS": str(windows),
                 "WINEDLLOVERRIDES": "winepulse.drv=d", "PULSE_SERVER": "unix:/nonexistent",
                 "SMOKE_ALSA": str(silent)}
    env.pop("WINEPREFIX", None)
    command = isolated(["gamescope", "--backend", "headless", "-w", "544", "-h", "416",
                        "-W", "544", "-H", "416", "--", "bash", "-c", SMOKE_SCRIPT])
    with subprocess.Popen(command, cwd=folder, env=env, stdout=subprocess.DEVNULL,
                          stderr=subprocess.DEVNULL, start_new_session=True) as process:
        try:
            deadline = time.monotonic() + 360
            while process.poll() is None and time.monotonic() < deadline:
                if windows.is_file() and "final" in windows.read_text().split():
                    time.sleep(3)
                    break
                time.sleep(1)
        finally:
            stop_original(process)
    lines = windows.read_text().splitlines() if windows.is_file() else []
    if windows.is_file():
        shutil.copyfile(windows, report_dir / f"{folder.name}-{tag}.windows")
    if "final" not in lines:
        return "No result (timed out)"
    dialogs = lines.count("dialog")
    final = [line for line in lines[lines.index("final") + 1:] if line.strip()]
    note = f"; {dialogs} startup dialog(s) answered" if dialogs else ""
    if not final:
        return "Game exited" + note
    kinds = [line.split("\t") + ["", ""] for line in final]
    sized = [tuple(int(n) for n in fields[2].split("x")) for fields in kinds
             if re.fullmatch(r"\d+x\d+", fields[2])]
    if any(fields[1] == "DIALOG" for fields in kinds):
        return f"Dialog open ({len(final)} windows)" + note
    if any(width >= 544 and height >= 416 for width, height in sized):
        return f"Running, game window shown ({len(final)} windows)" + note
    return f"No game-sized window ({len(final)} windows)" + note


def check_vxace(label, game, home, env):
    original_root = home / "original"
    original_root.mkdir()
    snapshot = original_root / game.name
    if execute(["cp", "-a", "--reflink=auto", "--", game, snapshot], env).returncode:
        return f"| {label} | — | Original test copy could not be created | — | Smoke check unavailable |", False
    translation = execute([binary, "translate", "--lang", args.source, game], env)
    if translation.returncode or "Working copy:" not in translation.stdout:
        return f"| {label} | — | Translation failed | — | Translated boot unavailable |", False
    injection = execute([binary, "inject", "--lang", args.source, game], env)
    if injection.returncode or not re.search(r"Applied [1-9]\d* string", injection.stdout):
        return f"| {label} | — | No marked translations applied | — | Translated boot unavailable |", False
    copies = [path for path in (home / "games").iterdir() if (path / ".rpgmrt-source").is_file()]
    if len(copies) != 1:
        return f"| {label} | — | Working copy not found | — | Translated boot unavailable |", False
    copy = copies[0]
    if any(path.suffix.lower() == ".rgss3a" for path in copy.iterdir()):
        return f"| {label} | — | Archive still in the copy | — | Smoke check failed |", False
    original = snapshot / detected_root(game, home).relative_to(game)
    before = smoke_boot(original, home, env, "original")
    after = smoke_boot(copy, home, env, "translated")
    passed = after == before and after.startswith("Running")
    verdict = ("Smoke check passed" if passed else
               "Original fails too" if after == before else "Smoke check failed")
    return f"| {label} | — (VX Ace smoke check) | {after} | {before} | {verdict} |", passed


def label_for(index):
    label = ""
    while index >= 0:
        label = chr(ord("A") + index % 26) + label
        index = index // 26 - 1
    return f"Sample Title {label}"


def clear_native_boot_locks(home):
    # All processes from the prior PID and mount namespaces have exited.
    # Old NW.js can mistake a reused PID for its still-live profile owner.
    games = home / "games"
    for copy in games.iterdir() if games.is_dir() else ():
        if not (copy / "nw").is_file():
            continue
        profile = copy / ".rpgmrt/nw-profile"
        if not profile.is_dir() or profile.resolve() != profile:
            continue
        for name in ("SingletonLock", "SingletonSocket", "SingletonCookie"):
            lock = profile / name
            if lock.is_symlink():
                lock.unlink()


def check_one(case):
    index, game, endpoint = case
    label = label_for(index)
    print(f"{label}: checking untreated and translated working copies", flush=True)
    with tempfile.TemporaryDirectory(prefix="boot-", dir=trial_dir) as directory:
        home = Path(directory)
        env = boot_env | {"RPGMRT_HOME": directory, "NO_PROXY": "127.0.0.1",
                          "no_proxy": "127.0.0.1"}
        config = {
            "config_version": 2, "source_language": args.source, "target_language": "English",
            "connections": [{"id": model, "name": model, "address": endpoint, "model": model}],
            "active_connection": model,
        }
        if args.working_copy != "default":
            config["working_copy"] = args.working_copy
        if args.mode != "default":
            config["translation_mode"] = args.mode
        (home / "config.json").write_text(json.dumps(config))
        if engine_of(game, env) == "VXAce":
            return check_vxace(label, game, home, env)
        baseline = boot(game, env)
        before = boot_details(baseline)
        if before == "No supported executable" and any(
                parent.suffix == ".app" for parent in (game, *game.parents)):
            return f"| {label} | {before} | — | — | Unsupported macOS release |", True
        original_events = working_copy_records(home)
        clear_native_boot_locks(home)
        translation = execute([binary, "translate", "--lang", args.source, game], env)
        if translation.returncode or "Working copy:" not in translation.stdout:
            return f"| {label} | {before} | Translation failed | — | Translated boot unavailable |", False
        injection = execute([binary, "inject", "--lang", args.source, game], env)
        if injection.returncode or not re.search(
                r"Applied (?:[1-9]\d* string|\d+ string\(s\) and [1-9]\d* Script)", injection.stdout):
            return f"| {label} | {before} | No marked translations applied | — | Translated boot unavailable |", False
        translated = boot(game, env)
        after = boot_details(translated)
        marker_events = working_copy_records(home)
        if any(event["kind"] == "font" for event in marker_events):
            after += " (optional fallback loaded)"
        if not baseline.returncode and not translated.returncode:
            return f"| {label} | {before} | {after} | — | Both working copies passed |", True
        original, untreated_release = original_boot(detected_root(game, home), home, env)
        completed = all(any(event["kind"] == "exit" and
                            event["message"] == "Boot check ended the game" for event in events)
                        for events in (original_events, marker_events))
        pre_existing = (untreated_release is not None and baseline.returncode and translated.returncode
                        and completed
                        and untreated_release == signature(original_events) == signature(marker_events))
        comparison = "Original fails too (same engine diagnostics)" if pre_existing else "Boot check failed"
        return f"| {label} | {before} | {after} | {original} | {comparison} |", False


def check_existing(case):
    index, game = case
    label = label_for(index)
    print(f"{label}: checking existing working copy", flush=True)
    if game.parent != (existing_home / "games").resolve() or not (game / ".rpgmrt-source").is_file():
        return f"| {label} | Choose a working copy under the selected app directory |", False
    env = boot_env | {"RPGMRT_HOME": str(existing_home)}
    result = boot(game, env)
    return f"| {label} | {boot_details(result)} |", result.returncode == 0


games = [game.resolve(strict=True) for game in args.games]
if existing_home:
    header = ["| Sample | Existing-copy boot |", "|---|---|"]
    summary = report_dir / "existing-summary.md"
else:
    header = ["| Sample | Untreated working copy | Marker-translated working copy | Untouched original | Verdict |",
              "|---|---|---|---|---|"]
    summary = report_dir / "summary.md"

if args.report:
    summary = args.report
    summary.parent.mkdir(parents=True, exist_ok=True)


def record_cases(executor, task, cases):
    futures = {executor.submit(task, case): case[0] for case in cases}
    rows = {}
    failed = False
    for future in as_completed(futures):
        row, passed = future.result()
        rows[futures[future]] = row
        failed |= not passed
        lines = header + [rows[index] for index in sorted(rows)]
        summary.write_text("\n".join(lines) + "\n")
    return failed


with tempfile.TemporaryDirectory(prefix="binary-", dir=trial_dir) as snapshot:
    # A concurrent build can replace the binary between boots.
    binary = Path(snapshot) / built_binary.name
    shutil.copy2(built_binary, binary)
    with ThreadPoolExecutor(max_workers=min(args.jobs, len(games))) as executor:
        if existing_home:
            failed = record_cases(executor, check_existing, enumerate(games))
        else:
            with http.server.ThreadingHTTPServer(("127.0.0.1", 0), Marker) as server:
                threading.Thread(target=server.serve_forever, daemon=True).start()
                endpoint = f"http://127.0.0.1:{server.server_port}"
                try:
                    failed = record_cases(executor, check_one,
                                          ((index, game, endpoint) for index, game in enumerate(games)))
                finally:
                    server.shutdown()

with contextlib.suppress(OSError):
    trial_dir.rmdir()
print(summary)
raise SystemExit(int(failed))
PY
