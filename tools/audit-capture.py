#!/usr/bin/env python3
"""Capture every RPGT workbench screen with its element map JSON and index.json.

Usage:
    python3 tools/audit-capture.py --out /path/to/shots
    python3 tools/audit-capture.py --out /path/to/shots --scene settings
"""

from __future__ import annotations

import argparse
import getpass
import json
import os
import shutil
import struct
import subprocess
import sys
import tempfile
import zlib
from pathlib import Path


def ppm_to_png(ppm_path: Path, png_path: Path) -> tuple[int, int]:
    """Convert a binary P6 PPM file to PNG. Returns (width, height)."""
    data = ppm_path.read_bytes()
    if not data.startswith(b"P6\n"):
        raise ValueError(f"{ppm_path}: expected binary P6 PPM")
    idx = 3
    # Skip optional comments
    while data[idx : idx + 1] == b"#":
        idx = data.index(b"\n", idx) + 1
    dims_end = data.index(b"\n", idx)
    width_s, height_s = data[idx:dims_end].split()
    width, height = int(width_s), int(height_s)
    maxval_end = data.index(b"\n", dims_end + 1)
    if data[dims_end + 1 : maxval_end].strip() != b"255":
        raise ValueError(f"{ppm_path}: unsupported maxval")
    rgb = data[maxval_end + 1 :]
    expected = width * height * 3
    if len(rgb) != expected:
        raise ValueError(f"{ppm_path}: expected {expected} RGB bytes, got {len(rgb)}")

    try:
        from PIL import Image  # type: ignore

        Image.frombytes("RGB", (width, height), rgb).save(png_path, "PNG", optimize=False)
        return width, height
    except ImportError:
        pass

    # Pure-Python PNG writer fallback (no external deps).
    stride = width * 3
    raw = bytearray()
    for y in range(height):
        raw.append(0)  # Filter type 0 (None)
        start = y * stride
        raw.extend(rgb[start : start + stride])

    def chunk(tag: bytes, payload: bytes) -> bytes:
        crc = zlib.crc32(tag + payload) & 0xFFFFFFFF
        return struct.pack(">I", len(payload)) + tag + payload + struct.pack(">I", crc)

    ihdr = struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
    png = (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", ihdr)
        + chunk(b"IDAT", zlib.compress(bytes(raw), level=6))
        + chunk(b"IEND", b"")
    )
    png_path.write_bytes(png)
    return width, height


def validate_output(out_dir: Path) -> tuple[int, int, list[str]]:
    """Validate index.json, scene JSONs, PNGs, rects, and leak checks."""
    errors: list[str] = []
    index_path = out_dir / "index.json"
    if not index_path.is_file():
        return 0, 0, [f"Missing {index_path}"]

    index_text = index_path.read_text(encoding="utf-8")
    index = json.loads(index_text)
    pages = index.get("pages", [])
    if not pages:
        errors.append("index.json has no pages")

    user = getpass.getuser()
    forbidden = [
        tok
        for tok in [user, "5900HS", "3070", "Cezanne", "w272", "rpgmrt-lab"]
        if tok and len(tok) >= 3 and tok not in {"player", "root", "user"}
    ]

    total_scenes = 0
    total_elements = 0

    for page in pages:
        for scene in page.get("scenes", []):
            total_scenes += 1
            sid = scene["scene"]
            png_path = out_dir / scene["image"]
            json_path = out_dir / scene["elements"]
            if not png_path.is_file():
                errors.append(f"{sid}: missing PNG {png_path.name}")
            if not json_path.is_file():
                errors.append(f"{sid}: missing JSON {json_path.name}")
                continue
            raw_json = json_path.read_text(encoding="utf-8")
            for tok in forbidden:
                if tok.lower() in raw_json.lower():
                    errors.append(f"{sid}.json: leaked forbidden token {tok!r}")
            doc = json.loads(raw_json)
            w = doc.get("width", 0)
            h = doc.get("height", 0)
            if w <= 0 or h <= 0:
                errors.append(f"{sid}.json: invalid dimensions {w}x{h}")
            if (w, h) != (scene.get("width"), scene.get("height")):
                errors.append(
                    f"{sid}.json: size {w}x{h} != expected {scene.get('width')}x{scene.get('height')}"
                )
            elems = doc.get("elements", [])
            if not elems:
                errors.append(f"{sid}.json: 0 elements extracted")
            total_elements += len(elems)
            for idx, el in enumerate(elems):
                rect = el.get("rect", [])
                if len(rect) != 4:
                    errors.append(f"{sid}.json[{idx}]: bad rect {rect}")
                    continue
                x, y, rw, rh = rect
                if rw <= 0 or rh <= 0 or x < 0 or y < 0 or x + rw > w or y + rh > h:
                    errors.append(
                        f"{sid}.json[{idx}]: rect {rect} out of bounds for {w}x{h}"
                    )

    return total_scenes, total_elements, errors


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--out",
        type=Path,
        default=Path("target/audit-shots"),
        help="Output directory for PNGs, JSONs, and index.json",
    )
    parser.add_argument(
        "--scene",
        default=None,
        help="Optional single scene or suite name (RPGMRT_DEV_GUI_SCENE)",
    )
    parser.add_argument(
        "--ui-language",
        default=None,
        help="Interface language BCP-47 tag (sets RPGT_UI_LANGUAGE, e.g. en-XA)",
    )
    parser.add_argument(
        "--skip-build",
        action="store_true",
        help="Reuse existing target/debug/rpgt without running cargo build",
    )
    parser.add_argument(
        "--timeout",
        type=int,
        default=300,
        help="Hard timeout in seconds for the headless capture run",
    )
    args = parser.parse_args()

    repo_root = Path(__file__).resolve().parent.parent
    out_dir = args.out.resolve()
    out_dir.mkdir(parents=True, exist_ok=True)

    # Clear previous capture files when doing a full run.
    if args.scene is None:
        for old in out_dir.iterdir():
            if old.suffix in {".ppm", ".png", ".json"}:
                old.unlink()

    if not args.skip_build:
        build_cmd = ["nice", "-n", "19", "cargo", "build", "--bin", "rpgt"]
        print(f"+ {' '.join(build_cmd)}", flush=True)
        subprocess.run(build_cmd, cwd=repo_root, check=True)

    binary = repo_root / "target" / "debug" / "rpgt"
    if not binary.is_file():
        print(f"error: binary not found at {binary}", file=sys.stderr)
        return 1

    preview_home = Path(tempfile.gettempdir()) / "rpgt-preview"
    if preview_home.exists():
        shutil.rmtree(preview_home)
    preview_home.mkdir(parents=True, exist_ok=True)
    try:
        env = os.environ.copy()
        env.pop("DISPLAY", None)
        env.pop("WAYLAND_DISPLAY", None)
        env["RPGMRT_HOME"] = str(preview_home / ".rpg-translator")
        env["RPGMRT_DEV_GUI_SHOTS"] = str(out_dir)
        env["RPGMRT_DEV_GUI_HARDWARE"] = "desktop"
        if args.scene:
            env["RPGMRT_DEV_GUI_SCENE"] = args.scene
        else:
            env.pop("RPGMRT_DEV_GUI_SCENE", None)
        if args.ui_language:
            env["RPGT_UI_LANGUAGE"] = args.ui_language
        else:
            env.pop("RPGT_UI_LANGUAGE", None)

        radeon_icd = Path("/usr/share/vulkan/icd.d/radeon_icd.x86_64.json")
        if "VK_DRIVER_FILES" not in env and radeon_icd.is_file():
            env["VK_DRIVER_FILES"] = str(radeon_icd)

        if not shutil.which("gamescope"):
            print("error: gamescope not found in PATH", file=sys.stderr)
            return 1

        capture_cmd = [
            "timeout",
            "-k",
            "10",
            "-s",
            "INT",
            str(args.timeout),
            "nice",
            "-n",
            "19",
            "gamescope",
            "--backend",
            "headless",
            "-w",
            "1280",
            "-h",
            "2000",
            "-W",
            "1280",
            "-H",
            "2000",
            "--",
            str(binary),
        ]
        print(f"+ {' '.join(capture_cmd)}", flush=True)
        proc = subprocess.run(capture_cmd, cwd=repo_root, env=env)
        if proc.returncode != 0:
            print(
                f"error: headless capture exited with code {proc.returncode}",
                file=sys.stderr,
            )
            return proc.returncode
    finally:
        shutil.rmtree(preview_home, ignore_errors=True)

    ppms = sorted(out_dir.glob("*.ppm"))
    if not ppms:
        print(f"error: no .ppm screenshots produced in {out_dir}", file=sys.stderr)
        return 1

    for ppm in ppms:
        png = ppm.with_suffix(".png")
        ppm_to_png(ppm, png)
        ppm.unlink()

    scenes, elements, errors = validate_output(out_dir)
    print(f"Captured {scenes} scenes ({elements} total elements) -> {out_dir}")
    if errors:
        print(f"Validation found {len(errors)} issue(s):", file=sys.stderr)
        for err in errors[:30]:
            print(f"  - {err}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
