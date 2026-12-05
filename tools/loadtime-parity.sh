#!/usr/bin/env bash
# Load-time parity in the real game: for each sample, the data the game holds
# after loading in load_time mode must equal what it holds in copy mode, label
# fields aside: the database, every map, the parameters PluginManager stores
# and the plugin text files as fs and XMLHttpRequest read them. In draw_time
# mode the same must equal the ORIGINAL game exactly: nothing in memory is
# translated. All runs use the boot check's headless launch and its marker
# translator, with a probe plugin, added to the working copy after each
# inject, that dumps them and measures the draw hooks' cost per frame.
set -euo pipefail
cd "$(dirname "$0")/.."
if ! python3 -c 'import typing; assert hasattr(typing, "Self")' 2>/dev/null; then
    export PATH="/usr/bin:$PATH"
fi
export PYTHONDONTWRITEBYTECODE=1
exec python3 - "$@" <<'PY'
import argparse
import hashlib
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
import time

sys.path.insert(0, "tools")
from boot_check_support import Marker, headless_env, isolated, model

parser = argparse.ArgumentParser(description="Compare in-game data between copy and load_time modes")
parser.add_argument("--bin", default="target/debug/rpgt")
parser.add_argument("--proton")
parser.add_argument("--source", action="append", default=[],
                    help="Source language per game, in order (default Japanese)")
parser.add_argument("--seconds", default=30, type=int)
parser.add_argument("--report", type=Path)
parser.add_argument("games", nargs="+", type=Path)
args = parser.parse_args()
binary = Path(args.bin).resolve(strict=True)
probe = Path("tests/loadtime_parity_dump.js").resolve(strict=True)
trial_dir = Path("target/trial-home").resolve()
trial_dir.mkdir(parents=True, exist_ok=True)
boot_env = headless_env()

DATABASE_NAMES = {"Actors.json", "Classes.json", "Skills.json", "Items.json", "Weapons.json",
                  "Armors.json", "Enemies.json", "States.json"}


def is_label(file, at):
    # Mirrors crates/core/src/engine/mvmz/loadtime.rs is_label_field.
    if file == "System.json":
        return (at in (["gameTitle"], ["currencyUnit"])
                or (len(at) == 2 and at[0] in ("elements", "skillTypes", "weaponTypes", "armorTypes", "equipTypes"))
                or (len(at) == 3 and at[0] == "terms" and at[1] in ("basic", "commands", "params")))
    if len(at) == 2 and at[1] == "nickname" and file == "Actors.json":
        return True
    if len(at) == 2 and at[1] == "name" and file in DATABASE_NAMES:
        return True
    return bool(re.fullmatch(r"Map\d+\.json", file)) and at == ["displayName"]


def differences(a, b, at, found):
    if a == b and type(a) is type(b):
        return
    if isinstance(a, dict) and isinstance(b, dict) and a.keys() == b.keys():
        for key in a:
            differences(a[key], b[key], at + [key], found)
    elif isinstance(a, list) and isinstance(b, list) and len(a) == len(b):
        for index, (x, y) in enumerate(zip(a, b)):
            differences(x, y, at + [str(index)], found)
    else:
        found.append((at, a, b))


def deep(value):
    # Parameter strings holding JSON, decoded all the way down.
    if isinstance(value, str):
        try:
            inner = json.loads(value)
        except ValueError:
            return value
        return deep(inner) if isinstance(inner, (dict, list)) else value
    if isinstance(value, list):
        return [deep(item) for item in value]
    if isinstance(value, dict):
        return {key: deep(item) for key, item in value.items()}
    return value


def plugin_list(path):
    raw = path.read_text(encoding="utf-8-sig")
    match = re.search(r"\$plugins\s*=\s*(\[.*\])\s*;", raw, re.S)
    return json.loads(match.group(1)) if match else []


PROBE_NAME = "RPGTParityProbe"


def add_probe(copy):
    # Last in the list, after every plugin the game and RPGT install.
    js = copy / ("www/js" if (copy / "www/js").is_dir() else "js")
    shutil.copyfile(probe, js / "plugins" / f"{PROBE_NAME}.js")
    path = js / "plugins.js"
    raw = path.read_text(encoding="utf-8-sig")
    match = re.search(r"\$plugins\s*=\s*(\[.*\])\s*;", raw, re.S)
    entries = [entry for entry in json.loads(match.group(1)) if entry.get("name") != PROBE_NAME]
    entries.append({"name": PROBE_NAME, "status": True, "description": "Parity probe", "parameters": {}})
    # Replace rather than rewrite in place: a thin copy's file may share its inode with the game's.
    temporary = path.with_name("plugins.js.parity-tmp")
    temporary.write_text(raw[:match.start(1)] + json.dumps(entries, ensure_ascii=False) + raw[match.end(1):],
                         encoding="utf-8")
    os.replace(temporary, path)


def snapshot(root):
    digests = {}
    for path in sorted(root.rglob("*")):
        if path.is_file() and not path.is_symlink():
            digests[str(path.relative_to(root))] = hashlib.sha256(path.read_bytes()).hexdigest()
    return digests


def run(command, env, timeout=1800):
    result = subprocess.run(command, env=env, capture_output=True, text=True, errors="replace", timeout=timeout)
    if result.returncode:
        raise RuntimeError(f"{command[1]} failed ({result.returncode}):\n{result.stdout[-3000:]}\n{result.stderr[-3000:]}")
    return result


def launch(game, env):
    command = [str(binary), "launch", "--check", "--seconds", str(args.seconds),
               "--width", "1280", "--height", "720", "--refresh", "60"]
    if args.proton:
        command += ["--proton", args.proton]
    return subprocess.run(isolated([*command, str(game)]), env=env, capture_output=True, text=True,
                          errors="replace", timeout=args.seconds + 300)


def dump_for(copy, game, env, label):
    dump = copy / "rpgt-parity-dump.json"
    dump.unlink(missing_ok=True)
    result = launch(game, env)
    if not dump.is_file():
        raise RuntimeError(f"{label}: the game wrote no dump (launch exit {result.returncode}):\n"
                           f"{result.stdout[-3000:]}\n{result.stderr[-2000:]}")
    data = json.loads(dump.read_text(encoding="utf-8"))
    dump.rename(copy / f"rpgt-parity-dump.{label}.json")
    return data, result


def check(index, game, source, endpoint):
    rows = []
    with tempfile.TemporaryDirectory(prefix="parity-", dir=trial_dir) as directory:
        home = Path(directory)
        env = boot_env | {"RPGMRT_HOME": directory, "NO_PROXY": "127.0.0.1", "no_proxy": "127.0.0.1"}
        (home / "config.json").write_text(json.dumps({
            "config_version": 2, "source_language": source, "target_language": "English",
            "connections": [{"id": model, "name": model, "address": endpoint, "model": model}],
            "active_connection": model, "translation_mode": "copy",
        }))
        before = snapshot(game)
        run([str(binary), "translate", "--lang", source, str(game)], env)
        injected = run([str(binary), "inject", "--lang", source, str(game)], env).stdout
        copies = list((home / "games").iterdir())
        copy = next(path for path in copies if (path / ".rpgmrt-source").is_file())
        add_probe(copy)
        source_root = Path(json.loads((copy / ".rpgmrt-source").read_text())["original"])
        data_rel = "www/data" if (copy / "www/data").is_dir() else "data"
        injected_files = {path.name: json.loads(path.read_text(encoding="utf-8-sig"))
                          for path in (copy / data_rel).glob("*.json")}
        js_dir = "www/js" if (copy / "www/js").is_dir() else "js"
        injected_params = {}
        for entry in plugin_list(copy / js_dir / "plugins.js"):
            if entry.get("status") and entry.get("name") not in injected_params:
                injected_params[entry.get("name")] = entry.get("parameters") or {}
        copy_dump, copy_launch = dump_for(copy, game, env, "copy")

        started = time.monotonic()
        loaded = run([str(binary), "inject", "--mode", "load_time", "--lang", source, str(game)], env).stdout
        inject_seconds = time.monotonic() - started
        add_probe(copy)
        original_data = source_root / data_rel
        restored = all((copy / data_rel / path.name).read_bytes() == path.read_bytes()
                       for path in original_data.glob("*.json"))
        (copy / "rpgmrt-loadtime.jsonl").unlink(missing_ok=True)
        js_rel = "www/js" if (copy / "www/js").is_dir() else "js"
        original_plugins = plugin_list(source_root / js_rel / "plugins.js")
        copy_plugins = [entry.get("name") for entry in plugin_list(copy / js_rel / "plugins.js")]
        original_names = []
        for entry in original_plugins:
            if entry.get("status") and entry.get("name") not in original_names:
                original_names.append(entry.get("name"))
        early = copy_plugins.index("RPGMrtLoadTimeEarly") if "RPGMrtLoadTimeEarly" in copy_plugins else None
        early_first = early is not None and all(
            early < index for index, name in enumerate(copy_plugins) if name in original_names)
        copy_params_original = all(
            entry.get("parameters") == next((o.get("parameters") for o in original_plugins
                                             if o.get("name") == entry.get("name")), entry.get("parameters"))
            for entry in plugin_list(copy / js_rel / "plugins.js"))
        lt_dump, lt_launch = dump_for(copy, game, env, "load_time")
        log = [json.loads(line) for line in (copy / "rpgmrt-loadtime.jsonl").read_text().splitlines() if line]

        # Draw-time: the same translation file, nothing changed in memory.
        run([str(binary), "inject", "--mode", "draw_time", "--lang", source, str(game)], env)
        add_probe(copy)
        (copy / "rpgmrt-loadtime.jsonl").unlink(missing_ok=True)
        dt_dump, dt_launch = dump_for(copy, game, env, "draw_time")
        dt_log = [json.loads(line) for line in (copy / "rpgmrt-loadtime.jsonl").read_text().splitlines() if line]
        dt_mode = next((row.get("mode") for row in dt_log if row.get("kind") == "loaded"), None)

        names = sorted(path.name for path in source_root.iterdir() if path.name.startswith("rpgmrt-translation."))
        # The file for this run's pair: a folder can hold files for other pairs.
        wanted = f"rpgmrt-translation.{source.lower()}-english.json"
        translation_path = source_root / (wanted if wanted in names else
                                          next(name for name in names if name.endswith(".json")))
        translation = json.loads(translation_path.read_text(encoding="utf-8"))
        after = snapshot(game)
        added = sorted(set(after) - set(before))
        other_changes = sorted(name for name in set(before) | set(after)
                               if before.get(name) != after.get(name)
                               and Path(name).name not in names)

        label_diffs, other_diffs = 0, []
        compared = 0
        for section in ("database", "maps"):
            for file, copy_value in copy_dump[section].items():
                compared += 1
                found = []
                differences(copy_value, lt_dump[section].get(file), [], found)
                for at, in_copy, in_lt in found:
                    if is_label(file, at) and isinstance(in_lt, str):
                        row = translation["labels"].get(in_lt)
                        if row and row["to"] == in_copy:
                            label_diffs += 1
                            continue
                    other_diffs.append(f"{file}:/{'/'.join(at)}")
        missing = sorted(set(copy_dump["database"]) ^ set(lt_dump["database"])) + \
            sorted(set(copy_dump["maps"]) ^ set(lt_dump["maps"]))
        # The load_time dump against today's injected files as parsed, with
        # the engine's own `meta` (added at load from notes) removed.
        def strip_meta(value):
            if isinstance(value, dict):
                return {key: strip_meta(item) for key, item in value.items() if key != "meta"}
            if isinstance(value, list):
                return [strip_meta(item) for item in value]
            return value
        file_diffs, file_labels, files_checked = [], 0, 0
        for file, parsed in injected_files.items():
            section = "maps" if re.fullmatch(r"Map\d+\.json", file) else "database"
            if file not in lt_dump[section]:
                continue
            files_checked += 1
            found = []
            differences(parsed, strip_meta(lt_dump[section][file]), [], found)
            for at, in_file, in_lt in found:
                if is_label(file, at) and isinstance(in_lt, str) and \
                        translation["labels"].get(in_lt, {}).get("to") == in_file:
                    file_labels += 1
                else:
                    file_diffs.append(f"{file}:/{'/'.join(at)}")
        # Draw-time memory against the original files. Paths where the copy
        # run's memory also differs from its own files are the game's own
        # changes at load (none expected), reported apart.
        original_files = {path.name: json.loads(path.read_text(encoding="utf-8-sig"))
                          for path in (source_root / data_rel).glob("*.json")}
        game_own = set()
        for file, parsed in injected_files.items():
            section = "maps" if re.fullmatch(r"Map\d+\.json", file) else "database"
            if file in copy_dump[section]:
                found = []
                differences(parsed, strip_meta(copy_dump[section][file]), [], found)
                game_own.update(f"{file}:/{'/'.join(at)}" for at, _, _ in found)
        dt_memory, dt_game_own, dt_files = [], [], 0
        for section in ("database", "maps"):
            for file, value in dt_dump[section].items():
                if file not in original_files:
                    continue
                dt_files += 1
                found = []
                differences(original_files[file], strip_meta(value), [], found)
                for at, _, _ in found:
                    place = f"{file}:/{'/'.join(at)}"
                    (dt_game_own if place in game_own else dt_memory).append(place)
        original_params = {}
        for entry in original_plugins:
            if entry.get("status") and entry.get("name") not in original_params:
                original_params[entry.get("name")] = entry.get("parameters") or {}
        # A plugin that rewrites its own stored parameters as it runs does
        # so in every mode: those paths differ in the copy run too.
        params_own = set()
        for name in original_names:
            found = []
            differences(injected_params.get(name), copy_dump.get("plugins", {}).get(name.lower()), [], found)
            params_own.update(f"{name}:/{'/'.join(at)}" for at, _, _ in found)
        dt_params, dt_params_own = [], []
        for name in original_names:
            found = []
            differences(original_params.get(name), dt_dump.get("plugins", {}).get(name.lower()), [], found)
            for at, _, _ in found:
                place = f"{name}:/{'/'.join(at)}"
                (dt_params_own if place in params_own else dt_params).append(place)
        dt_texts, dt_text_reads = [], 0
        for file, row in dt_dump.get("texts", {}).items():
            original_text = (source_root / data_rel / file).read_bytes().decode("utf-8", "replace").lstrip("\ufeff")
            for reader in ("fs", "xhr"):
                dt_text_reads += 1
                if (row.get(reader) or "").lstrip("\ufeff") != original_text:
                    dt_texts.append(f"{file} ({reader})")
        dt_mismatches = [row for row in dt_log if row.get("kind") == "mismatch"]
        dt_unpaired = [row for row in dt_log if row.get("kind") == "unpaired"]
        dt_ambiguous = [row for row in dt_log if row.get("kind") == "ambiguous"]
        dt_timing = [row for row in dt_log if row.get("kind") == "timing"]

        # Plugin parameters as PluginManager stores them.
        param_labels, param_diffs = 0, []
        for name in original_names:
            found = []
            differences(deep(copy_dump.get("plugins", {}).get(name.lower())),
                        deep(lt_dump.get("plugins", {}).get(name.lower())), [], found)
            for at, in_copy, in_lt in found:
                row = translation["labels"].get(in_lt) if isinstance(in_lt, str) else None
                if row and row["to"] == in_copy:
                    param_labels += 1
                else:
                    param_diffs.append(f"{name}:/{'/'.join(at)}")
        # Plugin text files as fs and XMLHttpRequest read them.
        text_reads, text_labels, text_diffs = 0, 0, []
        for file, row in copy_dump.get("texts", {}).items():
            other = lt_dump.get("texts", {}).get(file) or {}
            for reader in ("fs", "xhr"):
                text_reads += 1
                in_copy, in_lt = row.get(reader), other.get(reader)
                if in_copy == in_lt:
                    continue
                swapped = in_lt
                for original, label in translation["labels"].items():
                    if swapped and any(where.startswith(f"data/{file}:") for where in label["where"]):
                        swapped = swapped.replace(original, label["to"])
                if swapped == in_copy:
                    text_labels += 1
                else:
                    text_diffs.append(f"{file} ({reader})")
        kinds = {}
        for key, ops_list in translation["files"].items():
            for op in ops_list:
                kinds[op["op"]] = kinds.get(op["op"], 0) + 1
        timing = [row for row in log if row.get("kind") == "timing"]
        mismatches = [row for row in log if row.get("kind") == "mismatch"]
        loaded_row = next((row for row in log if row.get("kind") == "loaded"), {})
        per_file = {}
        for row in timing:
            per_file.setdefault(row["file"], []).append(row["ms"])
        ops = sum(len(v) for v in translation["files"].values())
        size = translation_path.stat().st_size
        boot = lambda r: "passed" if r.returncode == 0 else f"exit {r.returncode}"
        result = {
            "sample": f"Sample Title {chr(65 + index)}",
            "files_compared": compared,
            "label_fields_differing_as_expected": label_diffs,
            "other_differences": len(other_diffs),
            "first_other_differences": other_diffs[:20],
            "files_missing_in_one_mode": missing,
            "injected_files_checked": files_checked,
            "injected_files_label_differences": file_labels,
            "injected_files_other_differences": len(file_diffs),
            "first_injected_file_differences": file_diffs[:20],
            "plugins_compared": len(original_names),
            "plugin_parameter_label_differences": param_labels,
            "plugin_parameter_other_differences": len(param_diffs),
            "first_plugin_parameter_differences": param_diffs[:20],
            "plugin_text_reads_compared": text_reads,
            "plugin_text_label_differences": text_labels,
            "plugin_text_other_differences": len(text_diffs),
            "first_plugin_text_differences": text_diffs[:20],
            "early_entry_before_game_plugins": early_first,
            "copy_plugin_parameters_original": copy_params_original,
            "operations_by_kind": kinds,
            "plugin_labels": sum(1 for label in translation["labels"].values()
                                 if any(where.startswith("js/plugins.js:") for where in label["where"])),
            "draw_cost": lt_dump.get("drawCost") or lt_dump.get("drawCostError"),
            "copy_data_restored_to_original": restored,
            "original_folder_added": added,
            "original_folder_other_changes": other_changes,
            "translation_file_bytes": size,
            "operations": ops,
            "labels": len(translation["labels"]),
            "operation_files": len(translation["files"]),
            "mismatches": len(mismatches),
            "file_parse_ms": loaded_row.get("ms"),
            "apply_ms_total": round(sum(row["ms"] for row in timing), 3),
            "apply_ms_max_file": max((row["ms"] for row in timing), default=0),
            "apply_ms_median_file": sorted(row["ms"] for row in timing)[len(timing) // 2] if timing else 0,
            "files_applied": len(per_file),
            "load_time_inject_seconds": round(inject_seconds, 1),
            "copy_boot": boot(copy_launch),
            "load_time_boot": boot(lt_launch),
            "inject_note": [line.strip() for line in loaded.splitlines() if "load-time:" in line],
            "draw_time": {
                "plugin_mode": dt_mode,
                "files_compared_with_original": dt_files,
                "memory_differences_from_original": len(dt_memory),
                "first_memory_differences": dt_memory[:20],
                "game_own_load_changes": len(dt_game_own),
                "plugins_compared": len(original_names),
                "plugin_parameter_differences_from_original": len(dt_params),
                "first_plugin_parameter_differences": dt_params[:20],
                "plugin_parameters_the_game_changes_itself": len(dt_params_own),
                "plugin_text_reads_compared": dt_text_reads,
                "plugin_text_differences_from_original": len(dt_texts),
                "first_plugin_text_differences": dt_texts[:20],
                "mismatches": len(dt_mismatches),
                "unpaired_lists": len(dt_unpaired),
                "ambiguous_originals_logged": len(dt_ambiguous),
                "pair_ms_total": round(sum(row["ms"] for row in dt_timing), 3),
                "pair_ms_max_file": max((row["ms"] for row in dt_timing), default=0),
                "table": dt_dump.get("drawTable"),
                "draw_cost": dt_dump.get("drawCost") or dt_dump.get("drawCostError"),
                "boot": boot(dt_launch),
            },
        }
        passed = (not other_diffs and not missing and restored and not other_changes
                  and not param_diffs and not text_diffs and early_first and copy_params_original
                  and not mismatches and copy_launch.returncode == 0 and lt_launch.returncode == 0
                  and dt_mode == "draw_time" and not dt_memory and not dt_params and not dt_texts
                  and not dt_mismatches and dt_launch.returncode == 0)
        result["verdict"] = "parity" if passed else "FAILED"
        return result, passed


games = [game.resolve(strict=True) for game in args.games]
sources = args.source + ["Japanese"] * (len(games) - len(args.source))
results, failed = [], False
with http.server.ThreadingHTTPServer(("127.0.0.1", 0), Marker) as server:
    threading.Thread(target=server.serve_forever, daemon=True).start()
    endpoint = f"http://127.0.0.1:{server.server_port}"
    try:
        for index, game in enumerate(games):
            print(f"Sample Title {chr(65 + index)}: copy, load_time and draw_time runs", flush=True)
            try:
                result, passed = check(index, game, sources[index], endpoint)
            except Exception as error:  # Report and continue with the next sample.
                result, passed = {"sample": f"Sample Title {chr(65 + index)}", "error": str(error)[-4000:]}, False
            results.append(result)
            failed |= not passed
            print(json.dumps(result, ensure_ascii=False, indent=1), flush=True)
    finally:
        server.shutdown()
if args.report:
    args.report.parent.mkdir(parents=True, exist_ok=True)
    args.report.write_text(json.dumps(results, ensure_ascii=False, indent=1) + "\n")
raise SystemExit(int(failed))
PY
