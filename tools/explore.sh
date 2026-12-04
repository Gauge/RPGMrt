#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
# Prefer the tested Python 3.13 for Proton's env shebang when it is installed.
if [[ -x "${PYENV_ROOT:-$HOME/.pyenv}/versions/3.13.5/bin/python3" ]]; then
    export PATH="${PYENV_ROOT:-$HOME/.pyenv}/versions/3.13.5/bin:$PATH"
elif python3.13 -c 'from typing import Self' 2>/dev/null; then
    export PATH="$(dirname "$(command -v python3.13)"):$PATH"
elif ! python3 -c 'from typing import Self' 2>/dev/null; then
    export PATH="/usr/bin:$PATH"
fi
export PYTHONDONTWRITEBYTECODE=1
exec python3 - "$@" <<'PY'
import argparse
from collections import Counter
from concurrent.futures import ThreadPoolExecutor, as_completed
import http.server
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import threading

sys.path.insert(0, "tools")
from boot_check_support import ExplorerMarker, describe_env, headless_env, isolated, model

parser = argparse.ArgumentParser(description="Explore marker-translated copies of local MV/MZ samples")
parser.add_argument("games", nargs="*", type=Path)
parser.add_argument("--all", action="store_true", help="try every release in the local sample library")
parser.add_argument("--bin", type=Path, default=Path("target/debug/rpgmrt"))
parser.add_argument("--proton")
parser.add_argument("--source", help="override local source detection")
parser.add_argument("--target", default="English")
parser.add_argument("--mode", choices=("copy", "load_time", "draw_time"), default="copy",
                    help="translation_mode for the translated copy")
mode = parser.add_mutually_exclusive_group()
mode.add_argument("--expansion", action="store_true", help="stress text-fit with longer marker prose")
mode.add_argument("--untreated", action="store_true", help="run the same driver on an untranslated clone")
parser.add_argument("--jobs", type=int, choices=range(1, 4), default=1, metavar="1-3")
parser.add_argument("--minutes", type=int, default=10)
parser.add_argument("--map-seconds", type=int, default=45)
parser.add_argument("--event-seconds", type=int, default=20)
parser.add_argument("--stall-seconds", type=int, default=8)
parser.add_argument("--steps", type=int, default=5000)
parser.add_argument("--seed", type=int, default=1)
args = parser.parse_args()
if args.all == bool(args.games):
    parser.error("choose --all or give one or more sample paths")
if not (1 <= args.minutes <= 1440 and 1 <= args.map_seconds <= 3600
        and 1 <= args.stall_seconds <= args.event_seconds <= 3600
        and 1 <= args.steps < 2**32 and 0 <= args.seed < 2**32):
    parser.error("invalid budgets or seed")

# The local sample library is the folder named by RPGMRT_SAMPLES; the
# rpgmrt explorer reads the same variable.
if not os.environ.get("RPGMRT_SAMPLES"):
    parser.error("set RPGMRT_SAMPLES to the local sample library folder")
library = Path(os.environ["RPGMRT_SAMPLES"]).expanduser().resolve(strict=True)
os.environ["RPGMRT_SAMPLES"] = str(library)
games = sorted(p for p in library.iterdir() if p.is_dir()) if args.all else args.games
games = list(dict.fromkeys(p.resolve(strict=True) for p in games))
if not games or any(game == library or not game.is_relative_to(library) or not game.is_dir()
                    for game in games):
    parser.error("select game folders inside the local sample library")
source_bin = args.bin.resolve(strict=True)
results = Path("target/explore").absolute()
trial = Path("target/trial-home").absolute()
for directory in (results, trial):
    directory.mkdir(parents=True, exist_ok=True)
    if directory.resolve() != directory:
        parser.error("the explorer output and trial directories must not be symlinks")
results_run = Path(tempfile.mkdtemp(prefix="run-", dir=results))
env = headless_env()
describe_env(env)
print(f"Private reports in {results_run.relative_to(Path.cwd())}", flush=True)


def label_for(index):
    letters = ""
    while index >= 0:
        letters = chr(ord("A") + index % 26) + letters
        index = index // 26 - 1
    return f"Sample Title {letters}"


(results_run / "inputs.json").write_text(json.dumps({
    "v": 1, "seed": args.seed, "minutes": args.minutes, "expansion": args.expansion,
    "untreated": args.untreated,
    "games": {label_for(index): str(game) for index, game in enumerate(games)},
}, indent=2) + "\n")


def call(argv, env, log, timeout):
    log.write("\n" + "\n".join(str(a) for a in argv) + "\n")
    log.flush()
    try:
        proc = subprocess.run(argv, env=env, text=True, errors="replace",
                              capture_output=True, timeout=timeout)
    except subprocess.TimeoutExpired as error:
        for output in (error.stdout, error.stderr):
            if output:
                log.write(output.decode(errors="replace"))
        log.write("\nProcess deadline elapsed\n")
        return subprocess.CompletedProcess(argv, 124, "", "Process deadline elapsed")
    log.write(proc.stdout + proc.stderr)
    log.flush()
    return proc


def config_for(home, target):
    (home / "config.json").write_text(json.dumps({
        "config_version": 2, "source_language": args.source or "Auto", "target_language": target,
        "connections": [{"id": model, "name": model, "address": endpoint, "model": model}],
        "active_connection": model, "translation_mode": args.mode,
    }))


def sweep(path, source, report, run_env, log):
    command = [binary, "explore", path, "--source", source, "--report", report]
    if args.proton:
        command += ["--proton", args.proton]
    for option in ("minutes", "map_seconds", "event_seconds", "stall_seconds", "steps", "seed"):
        command += ["--" + option.replace("_", "-"), str(getattr(args, option))]
    result = call(isolated(command), run_env, log, args.minutes * 60 + 150)
    if report.is_file() and report.stat().st_size:
        return json.loads(report.read_text())
    if "Operation not permitted" in result.stderr:
        return {"status": "isolation-unavailable"}
    return {"status": "headless-timeout" if result.returncode == 124 else "launch-failed"}


def explore_one(index, game):
    label = label_for(index)
    name = label.split()[-1]
    print(f"{label} starting", flush=True)
    report = results_run / f"{name}.json"
    with (results_run / f"{name}.log").open("w") as log, \
            tempfile.TemporaryDirectory(prefix="explore-", dir=trial) as directory:
        home = Path(directory)
        run_env = env | {"RPGMRT_HOME": directory, "NO_PROXY": "127.0.0.1", "no_proxy": "127.0.0.1"}
        if args.untreated:
            return sweep(game, args.source or "Auto", report, run_env, log)
        target = args.target
        for _ in range(2):
            config_for(home, target)
            translation = [binary, "translate"]
            if args.source:
                translation += ["--lang", args.source]
            result = call([*translation, game], run_env, log, 1500)
            if result.returncode:
                detail = result.stderr.lower()
                if ("unsupported engine" in detail or "is not supported yet" in detail
                        or "no system.json" in detail or "this is an installer" in detail):
                    return {"status": "unsupported-engine"}
                if "multiple rpg maker games" in detail:
                    return {"status": "select-nested-release"}
                return {"status": "translation-failed"}
            pair = re.search(r"^Source: (.+) -> (.+)$", result.stdout, re.M)
            same = re.search(r"^This game is already in (.+)\.$", result.stdout, re.M)
            if same:
                target = "Spanish" if same[1].casefold() == "english" else "English"
                continue
            break
        if not pair:
            return {"status": "source-or-translation-unavailable"}
        source = pair[1]
        working = re.search(r"^Working copy: (.+)$", result.stdout, re.M)
        if not working:
            return {"status": "missing-copy"}
        copy = Path(working[1]).resolve()
        if copy.parent != home / "games" or not (copy / ".rpgmrt-source").is_file():
            return {"status": "unexpected-copy"}
        if not ((copy / "nw").is_file() and (copy / "Game.desktop").is_file()) and not any(
                path.is_file() and path.suffix.lower() == ".exe" for path in copy.iterdir()):
            return {"status": "unsupported-executable"}
        result = call([binary, "inject", "--lang", source, game], run_env, log, 600)
        if result.returncode:
            return {"status": "injection-failed"}
        if not re.search(r"Applied (?:[1-9]\d* string|\d+ string\(s\) and [1-9]\d* Script)", result.stdout):
            return {"status": "missing-markers"}
        # Keep launcher output only inside the private per-run report.
        config = home / "config.json"
        config.write_text(json.dumps(json.loads(config.read_text()) | {"trace_api": True}))
        row = sweep(copy, source, report, run_env, log)
        launch_log = copy / "translator_launch.log"
        if launch_log.is_file():
            shutil.copyfile(launch_log, results_run / f"{name}.launch.log")
        return row


def location_groups(gap):
    groups = set()
    for place in gap["commands"] + gap["extraction"] + gap["data"]:
        if re.search(r"(?i)(?:^|/)Map[0-9]+\.json", place):
            groups.add("Map data and events")
        elif "CommonEvents.json" in place:
            groups.add("Common events")
        elif "Troops.json" in place:
            groups.add("Troop data and battle events")
        elif "System.json" in place:
            groups.add("System labels and terms")
        elif re.search(r"(?i)(?:Actors|Classes|Skills|Items|Weapons|Armors|Enemies|States)\.json", place):
            groups.add("Database labels and descriptions")
        elif "plugins.js" in place:
            groups.add("Plugin parameters")
        else:
            groups.add("Other file locations")
    return groups or {"No matching file location"}


def window_group(window):
    if window in {"message window", "Window_Message", "Window_ScrollText"}:
        return "Message and scrolling text"
    if window == "battle log":
        return "Window_BattleLog"
    if window == "menu":
        return "Menu (window unresolved)"
    return window if window in STOCK_WINDOWS else "Custom/other"


def failure_category(row):
    if row["status"] == "authored-map-blocked":
        return "Authored map work exhausted its retry budget"
    if row["status"] not in {"engine-failed", "crashed", "game-exited", "driver-timeout",
                             "boot-timeout", "title-failed", "launch-failed"}:
        return "—"
    notices = row.get("errors_and_notices", [])
    kinds = {entry.get("kind") for entry in notices}
    if "engine_error" in kinds:
        return "Engine script error"
    if "resource" in kinds:
        return "Resource load failure"
    if "crash" in kinds or row["status"] == "crashed":
        return "Game process crashed"
    render_events = [entry["kind"] for entry in row.get("driver", [])
                     if entry["kind"] in {"explore-render-stalled", "explore-render-resumed"}]
    if render_events and render_events[-1] == "explore-render-stalled":
        return "Scene updates stopped while the game timer could still run"
    return {"driver-timeout": "Driver stopped reporting",
            "boot-timeout": "Driver did not start",
            "title-failed": "First playable map did not start",
            "launch-failed": "Launch failed before a report",
            "game-exited": "Game exited before the sweep completed"}.get(
                row["status"], "Engine could not continue the sweep")


def summary(rows):
    mode_label = "untreated clone" if args.untreated else "expanded marker" if args.expansion else "regular marker"
    lines = [
        "# Explorer results",
        "",
        f"Seed {args.seed}, at most {args.minutes} minute(s) of driver time per sample, "
        f"{mode_label}.",
        "",
        "| Sample | Status | Reason | Pair | Maps swept / entered | Events | Common | Menu scenes | Battles | Seconds | Drawn | Marked | Source | Coverage | Overflow | Intake candidates | Diagnostics |",
        "|---|---|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|",
    ]
    categories = Counter()
    windows = Counter()
    locations = Counter()
    overflow_windows = Counter()
    overflow_categories = Counter()
    for index, row in sorted(rows.items()):
        cover = row.get("coverage", {})
        overflow = row.get("overflow") or {}
        counted = cover.get("marked", 0) + cover.get("source", 0)
        rate = f'{cover["marked"] / counted:.2%}' if counted else "—"
        pair = f'{row["source"]} → {row["target"]}' if row.get("target") else "—"
        map_counts = f'{len(row.get("map_sweeps", []))} / {len(row.get("maps", []))}'
        time = f'{row["elapsed_ms"] / 1000:.1f}' if "elapsed_ms" in row else "—"
        cols = [label_for(index), row["status"], failure_category(row), pair, map_counts, row.get("events", "—"),
                len(row.get("common_events", [])), len(row.get("menus", [])),
                row.get("battles", "—"), time, *(cover.get(key, "—") for key in
                  ("drawn", "marked", "source")), rate, overflow.get("count", "—"),
                cover.get("runtime", "—"), len(row.get("errors_and_notices", []))]
        lines.append("| " + " | ".join(map(str, cols)) + " |")
        for window, count in overflow.get("by_window", {}).items():
            overflow_windows[window if window in STOCK_WINDOWS else "Custom/other"] += count
        overflow_categories.update(overflow.get("by_category", {}))
        for gap in cover.get("untranslated", []):
            if gap["verdict"] in ("untranslated", "partial"):
                categories[gap["category"]] += 1
                # Preserve generic windows in the aggregate. Exact custom
                # classes may identify the release and stay in private JSON.
                windows.update({window_group(window) for window in gap["windows"]})
                locations.update(location_groups(gap))
    lines += ["", "## Overflow draws by window", ""]
    lines.extend(f"- {window} — {total}" for window, total in overflow_windows.most_common())
    lines += ["", "## Overflow draws by category", ""]
    lines.extend(f"- {category.replace('_', ' ')} — {total}"
                 for category, total in overflow_categories.most_common())
    lines += ["", "## Source-language gaps by provenance", ""]
    lines.extend(f"- {category} — {total}" for category, total in categories.most_common())
    lines += ["", "## Most frequent windows for source-language gaps", ""]
    lines.extend(f"- {window} — {total}" for window, total in windows.most_common(10))
    lines += ["", "## Most frequent file categories for source-language gaps", ""]
    lines.extend(f"- {location} — {total}" for location, total in locations.most_common())
    text = "\n".join(lines) + "\n"
    for path in (results_run / "summary.md", results / "summary.md"):
        with tempfile.NamedTemporaryFile(mode="w", dir=path.parent, delete=False) as temporary:
            temporary.write(text)
        Path(temporary.name).replace(path)


STOCK_WINDOWS = set(("Bitmap Window_Message Window_ChoiceList Window_Command Window_MenuCommand Window_MenuStatus "
    "Window_TitleCommand Window_Help Window_ItemList Window_ItemCategory Window_SkillList Window_SkillStatus "
    "Window_SkillType Window_EquipStatus Window_EquipCommand Window_EquipSlot Window_EquipItem Window_NameBox "
    "Window_Status Window_StatusParams Window_StatusEquip Window_Options Window_SavefileList "
    "Window_ShopCommand Window_ShopBuy Window_ShopSell Window_ShopStatus Window_NameEdit "
    "Window_NameInput Window_BattleLog Window_BattleStatus Window_ActorCommand Window_PartyCommand "
    "Window_BattleEnemy Window_Gold Window_MapName Window_NumberInput Window_GameEnd").split())

class ExpansionMarker(ExplorerMarker):
    expansion = 40


with tempfile.TemporaryDirectory(prefix="binary-", dir=trial) as snapshot:
    binary = Path(snapshot) / "rpgmrt"
    shutil.copy2(source_bin, binary)
    handler = ExpansionMarker if args.expansion else ExplorerMarker
    with http.server.ThreadingHTTPServer(("127.0.0.1", 0), handler) as server:
        threading.Thread(target=server.serve_forever, daemon=True).start()
        endpoint = f"http://127.0.0.1:{server.server_port}"
        rows = {}
        try:
            with ThreadPoolExecutor(max_workers=args.jobs) as executor:
                pending = {executor.submit(explore_one, i, game): i for i, game in enumerate(games)}
                for future in as_completed(pending):
                    index = pending[future]
                    try:
                        rows[index] = future.result()
                    except (OSError, ValueError) as error:
                        rows[index] = {"status": "harness-error"}
                        with (results_run / f"{label_for(index).split()[-1]}.log").open("a") as log:
                            log.write(f"\nHarness error: {error}\n")
                    case = rows[index]
                    if "v" not in case:
                        name = label_for(index).split()[-1]
                        case["v"] = 1
                        case["log"] = f"{name}.log"
                        (results_run / f"{name}.json").write_text(json.dumps(case, indent=2) + "\n")
                    print(f"{label_for(index)} {case['status']}", flush=True)
                    summary(rows)
        finally:
            server.shutdown()

try:
    trial.rmdir()
except OSError:
    # Another harness can still have a disposable home here.
    pass
print("target/explore/summary.md")
acceptable = {"completed", "game-budget", "unsupported-engine", "unsupported-executable"}
raise SystemExit(int(any(row["status"] not in acceptable for row in rows.values())))
PY
