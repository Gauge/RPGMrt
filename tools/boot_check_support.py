"""Local fake translator and Linux isolation shared by the two game harnesses."""
import http.server
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess

model = "boot-check-marker"


def mute_wine_audio(overrides):
    drivers = {"winepulse", "winepulse.drv", "winealsa", "winealsa.drv"}
    clauses = []
    for clause in filter(None, overrides.split(";")):
        names, equals, mode = clause.partition("=")
        if not equals:
            clauses.append(clause)
            continue
        names = [name for name in names.split(",")
                 if name.strip().removeprefix("*").casefold() not in drivers]
        if names:
            clauses.append(",".join(names) + equals + mode)
    return ";".join([*clauses, "winepulse.drv=d", "winealsa.drv=d"])


def headless_env():
    boot_env = os.environ.copy()
    icd_root = Path("/usr/share/vulkan/icd.d")
    radeon_icd = icd_root / "radeon_icd.x86_64.json"
    software_icd = icd_root / "lvp_icd.x86_64.json"
    if not (boot_env.get("VK_DRIVER_FILES") or boot_env.get("VK_ICD_FILENAMES")):
        amd = any(vendor.read_text().strip() == "0x1002"
                  for vendor in Path("/sys/class/drm").glob("card[0-9]*/device/vendor"))
        icd = radeon_icd if amd and radeon_icd.is_file() else software_icd
        if icd.is_file():
            boot_env["VK_DRIVER_FILES"] = str(icd)
    boot_env.setdefault("PROTON_USE_WINED3D", "1")
    boot_env["WINEDLLOVERRIDES"] = mute_wine_audio(boot_env.get("WINEDLLOVERRIDES", ""))
    return boot_env


def describe_env(boot_env):
    print("Headless boot configuration (override via environment): "
          f"{subprocess.check_output(['python3', '--version'], env=boot_env, text=True).strip()}, "
          f"Vulkan {boot_env.get('VK_DRIVER_FILES') or boot_env.get('VK_ICD_FILENAMES') or 'system default'}, "
          f"PROTON_USE_WINED3D={boot_env['PROTON_USE_WINED3D']}", flush=True)


def mark(text):
    # No whitespace in the prefix so MV command word boundaries are preserved.
    return "⟦EN⟧" + text


class Marker(http.server.BaseHTTPRequestHandler):
    def marker(self, text, _prompt):
        return mark(text)

    def log_message(self, *_):
        pass

    def reply(self, value):
        body = json.dumps(value, ensure_ascii=False).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        self.reply({"data": [{"id": model, "object": "model"}]})

    def do_POST(self):
        request = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        prompt = request["messages"][-1]["content"]
        text = prompt.rsplit("\n\n", 1)[-1]
        if prompt == "Reply with exactly: OK":
            answer = "OK"
        elif "\nSTRING TO TRANSLATE: " in prompt:
            source = prompt.split("\nSTRING TO TRANSLATE: ", 1)[1]
            answer = self.marker(source.split("\nADJACENT GAME TEXT (style reference only): ", 1)[0], prompt)
        elif request.get("response_format") and "JSON" in prompt and "[" not in prompt:
            answer = '{"a":"ok"}'
        else:
            candidate = text.splitlines()[-1] if "JSON array" in prompt else text
            try:
                rows = json.loads(candidate)
            except ValueError:
                rows = None
            if isinstance(rows, list) and all(isinstance(row, (dict, str)) for row in rows):
                answer = json.dumps([self.marker(row["t"] if isinstance(row, dict) else row, prompt)
                                     for row in rows],
                                    ensure_ascii=False)
            else:
                answer = mark(text)
        self.reply({"choices": [{"message": {"role": "assistant", "content": answer},
                                "finish_reason": "stop"}]})


class ExplorerMarker(Marker):
    expansion = 0

    def marker(self, text, prompt):
        # Preserve numbered placeholders, raw codes on single-string retries,
        # whitespace between lines and live numeric values. Replace source
        # prose with a stable ID so the language checks don't reject the probe
        # as a source echo, and distinct strings still count separately.
        tokens = [r"§[0-9]+§", r"[0-9]+"]
        raw = re.search(r"^It contains these control codes: (.*)\.$", prompt, re.M)
        if raw and raw[1] != "(none)":
            tokens[:0] = [re.escape(code) for code in raw[1].split(", then ")]
        keep = re.compile("|".join(tokens))
        result = []
        for line in re.split(r"(\r\n|[\r\n\f])", text):
            parts = re.split(f"({keep.pattern})", line)
            for i in range(0, len(parts), 2):
                part = parts[i]
                if not any(ch.isalpha() for ch in part):
                    continue
                digest = hashlib.sha256(" ".join(part.split()).encode()).hexdigest()[:12]
                # Marker IDs add no decimal digits to a live counter.
                identifier = digest.translate(str.maketrans("0123456789abcdef", "ABCDEFGHIJKLMNOP"))
                before = part[:len(part) - len(part.lstrip())]
                after = part[len(part.rstrip()):]
                core = part.strip()
                # Expansion stress sizes keep the full-length ID as their base.
                length = max(len(mark(identifier)), len(core))
                if len(core) <= 3:
                    # A short label (an HP-style stat abbreviation) stays short
                    # in regular mode: the marker prefix plus an ID at most one
                    # character longer than the source, so the probe does not
                    # invent an overflow a real abbreviation would not cause.
                    # The extra character keeps distinct short labels apart.
                    identifier = identifier[:len(core) + 1]
                marked = mark(identifier)
                if self.expansion:
                    # Keep short labels stressful too and make long prose at
                    # least the requested size after the stable ID is inserted.
                    expanded = (length * (100 + self.expansion) + 99) // 100
                    extra = expanded - len(marked)
                    # Neutral pseudo-words keep the stress payload from
                    # looking like a source-language echo in same-script pairs.
                    filler = " QVXKZJ QZJXVK"
                    padding = (filler * ((extra + len(filler) - 1) // len(filler)))[:extra]
                    marked += padding[:-1] + "Q" if padding.endswith(" ") else padding
                parts[i] = before + marked + after
            result.append("".join(parts))
        return "".join(result)


def isolated(command):
    # Isolate outbound traffic, Xwayland state and audio device discovery.
    # Use the private /tmp for runtime sockets instead of the desktop's.
    return ["unshare", "-rnm", "--pid", "--fork", "--mount-proc", "--kill-child", "sh", "-c",
            'ulimit -c 0; mount -t tmpfs -o mode=1777 tmpfs /tmp && '
            'mkdir -m 1777 /tmp/.X11-unix && mkdir -m 700 /tmp/rpgmrt-runtime || exit; '
            'if [ -d /dev/snd ]; then mount -t tmpfs -o mode=0555 tmpfs /dev/snd || exit; fi; '
            'unset DISPLAY WAYLAND_DISPLAY WAYLAND_SOCKET; '
            'export XDG_RUNTIME_DIR=/tmp/rpgmrt-runtime PULSE_SERVER=unix:/dev/null '
            'PIPEWIRE_REMOTE=/dev/null ALSA_CONFIG_PATH=/dev/null; exec "$@"', "sh", *command]
