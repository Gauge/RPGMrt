#!/usr/bin/env python3
"""Measure canvas maxWidth with Chromium, Pillow and local libtesseract."""

import argparse
import base64
import csv
import ctypes as ct
from ctypes.util import find_library
import io
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile
import unicodedata
from collections import defaultdict

from PIL import Image

STRINGS = {
    "eng": ["New Game", "Continue", "Change Equipment", "Magic Defense",
            "Silver Key", "Return to Town", "Quest Complete", "Save Progress",
            "Potion Stock", "Battle Speed", "World Map", "Sound Volume"],
    "spa": ["Nueva partida", "Continuar", "Cambiar equipo", "Defensa mágica",
            "Llave de plata", "Volver al pueblo", "Misión cumplida", "Guardar partida",
            "Inventario", "Velocidad de combate", "Mapa del mundo", "Volumen de música"],
    "rus": ["Новая игра", "Продолжить", "Сменить снаряжение", "Магическая защита",
            "Серебряный ключ", "Вернуться в город", "Задание выполнено", "Сохранить игру",
            "Запас зелий", "Скорость боя", "Карта мира", "Громкость музыки"],
    "chi_sim": ["开始新游戏", "继续冒险", "更换装备", "魔法防御",
                "银色钥匙", "返回城镇", "任务完成", "保存进度",
                "药水库存", "战斗速度", "世界地图", "音乐音量"],
    "jpn": ["はじめから遊ぶ", "冒険を続ける", "装備を変更", "魔法防御",
            "銀のかぎ", "町へ帰る", "クエスト完了", "進行を保存",
            "回復薬の在庫", "戦闘速度", "世界地図", "音楽の音量"],
}
SIZES = [8, 9, 10, 12, 14, 18]
RATIOS = list(range(100, 29, -5))
SCRIPTS = {"Latin": ["eng", "spa"], "Cyrillic": ["rus"], "CJK": ["chi_sim", "jpn"]}

RENDER = r"""
async function render({strings, sizes, ratios, faces}) {
    for (const [family, file] of Object.entries(faces)) {
        const face = new FontFace(family, 'url(' + file + ')');
        document.fonts.add(await face.load());
    }
    const samples = [];
    const canvas = document.createElement('canvas');
    for (const [lang, rows] of Object.entries(strings)) {
        const fallback = ['jpn', 'chi_sim'].includes(lang) ? 'CJK' : 'Latin';
        for (const face of ['MV', 'MZ', fallback]) {
            const stack = face === fallback ? face : face + ', ' + fallback;
            for (const size of sizes) {
                const lineHeight = size + 5;
                canvas.width = 300;
                canvas.height = rows.length * lineHeight + 12;
                const ctx = canvas.getContext('2d');
                ctx.font = size + 'px ' + stack;
                for (const ratio of ratios) {
                    ctx.fillStyle = '#fff';
                    ctx.fillRect(0, 0, canvas.width, canvas.height);
                    ctx.fillStyle = '#000';
                    rows.forEach((line, i) => {
                        ctx.fillText(line, 8, 6 + size + i * lineHeight,
                                     ctx.measureText(line).width * ratio / 100);
                    });
                    samples.push([lang, face, size, ratio, canvas.toDataURL()]);
                }
            }
        }
    }
    document.getElementById('samples').textContent = JSON.stringify(samples);
}
"""


class OCR:
    def __init__(self, lang, tessdata):
        lib = find_library("tesseract")
        if not lib:
            raise RuntimeError("libtesseract was not found")
        self.lib = ct.CDLL(lib)
        signatures = {
            "Create": (ct.c_void_p, []),
            "Delete": (None, [ct.c_void_p]),
            "Init3": (ct.c_int, [ct.c_void_p, ct.c_char_p, ct.c_char_p]),
            "SetPageSegMode": (None, [ct.c_void_p, ct.c_int]),
            "SetImage": (None, [ct.c_void_p, ct.c_char_p] + [ct.c_int] * 4),
            "GetUTF8Text": (ct.c_void_p, [ct.c_void_p]),
        }
        for name, (result, arguments) in signatures.items():
            fn = getattr(self.lib, f"TessBaseAPI{name}")
            fn.restype = result
            fn.argtypes = arguments
        self.lib.TessDeleteText.argtypes = [ct.c_void_p]
        self.lib.TessDeleteText.restype = None
        self.handle = self.lib.TessBaseAPICreate()
        if self.lib.TessBaseAPIInit3(self.handle, os.fsencode(tessdata), lang.encode()):
            self.close()
            raise RuntimeError(f"Tesseract could not load {lang} from {tessdata}")
        self.lib.TessBaseAPISetPageSegMode(self.handle, 6)  # Uniform text block

    def close(self):
        self.lib.TessBaseAPIDelete(self.handle)

    def read(self, raster):
        pixels = raster.tobytes()
        width, height = raster.size
        self.lib.TessBaseAPISetImage(self.handle, pixels, width, height, 1, width)
        result = self.lib.TessBaseAPIGetUTF8Text(self.handle)
        if not result:
            raise RuntimeError("Tesseract failed to recognize a raster")
        try:
            return ct.string_at(result).decode()
        finally:
            self.lib.TessDeleteText(result)


def normalized(text):
    return "".join(unicodedata.normalize("NFC", text).split())


def edit_distance(reference, observed):
    row = list(range(len(observed) + 1))
    for i, left in enumerate(reference, 1):
        following = [i]
        for j, right in enumerate(observed, 1):
            following.append(min(row[j] + 1, following[-1] + 1,
                                 row[j - 1] + (left != right)))
        row = following
    return row[-1]


def render_samples(args):
    assets = Path(__file__).resolve().parents[1] / "assets" / "fonts"
    with tempfile.TemporaryDirectory(prefix="text-fit-study-") as scratch:
        directory = Path(scratch)
        faces = {}
        for family, original in {"MV": args.mv_font, "MZ": args.mz_font,
                                 "Latin": assets / "RPGMrtLatin.ttf",
                                 "CJK": assets / "RPGMrtCJK.ttf"}.items():
            name = family + original.suffix
            shutil.copyfile(original, directory / name)
            faces[family] = name
        page = directory / "study.html"
        data = dict(strings=STRINGS, sizes=SIZES, ratios=RATIOS, faces=faces)
        page.write_text('<meta charset="utf-8"><pre id="samples"></pre><script>'
                        + RENDER + f"render({json.dumps(data)});</script>", encoding="utf-8")
        output = subprocess.check_output([
            args.chromium, "--headless", "--disable-gpu", "--disable-dev-shm-usage",
            "--no-sandbox", "--allow-file-access-from-files", "--disable-background-networking",
            "--virtual-time-budget=10000", "--dump-dom", page.as_uri(),
        ], text=True)
        match = re.search(r'<pre id="samples">(\[.+\])</pre>', output)
        if match is None:
            raise RuntimeError("Chromium did not render the study matrix")
        return json.loads(match[1])


def measure(args):
    os.environ.setdefault("OMP_THREAD_LIMIT", "1")
    samples = render_samples(args)
    with args.output.open("w", newline="") as target:
        writer = csv.writer(target, lineterminator="\n")
        writer.writerow(["language", "face", "size_px", "width_percent", "scale",
                         "edit_errors", "reference_chars"])
        for lang, strings in STRINGS.items():
            recognizer = OCR(lang, args.tessdata)
            reference = normalized("".join(strings))
            try:
                for language, face, size, ratio, png in samples:
                    if language != lang:
                        continue
                    raster = Image.open(io.BytesIO(base64.b64decode(png.split(",")[1]))).convert("L")
                    enlarged = raster.resize((2 * raster.width, 2 * raster.height),
                                              Image.Resampling.BILINEAR)
                    for scale, image in [(1, raster), (2, enlarged)]:
                        errors = edit_distance(reference, normalized(recognizer.read(image)))
                        writer.writerow([lang, face, size, ratio, scale, errors, len(reference)])
            finally:
                recognizer.close()
            target.flush()


def pooled_cer(path):
    cells = defaultdict(lambda: [0, 0])
    script_of = {lang: script for script, langs in SCRIPTS.items() for lang in langs}
    with path.open() as source:
        for row in csv.DictReader(source):
            key = (script_of[row["language"]], int(row["scale"]), int(row["size_px"]),
                   int(row["width_percent"]))
            cells[key][0] += int(row["edit_errors"])
            cells[key][1] += int(row["reference_chars"])
    return {key: 100 * errors / length for key, (errors, length) in cells.items()}


def plot(path, chart):
    import matplotlib.pyplot as plt

    cer = pooled_cer(path)
    fig, axes = plt.subplots(2, 3, figsize=(11, 5.6), sharex=True, sharey=True,
                             layout="constrained")
    palette = ["#943560", "#aa530d", "#755412", "#23785c", "#205d9d", "#623b9d"]
    for scale, panels in enumerate(axes, 1):
        for script, panel in zip(SCRIPTS, panels):
            panel.set_title(f"{script}, {scale}× display", loc="left", fontweight="bold")
            panel.axhline(5, color="#555555", linestyle="--", linewidth=1)
            for size, color in zip(SIZES, palette):
                baseline = cer[script, scale, size, 100]
                excess = [cer[script, scale, size, ratio] - baseline for ratio in RATIOS]
                panel.plot(RATIOS, excess, color=color, linewidth=1.5, label=f"{size} px")
            panel.set_xlim(101, 29)
            panel.set_xticks([100, 90, 80, 70, 60, 50, 40, 30])
            panel.grid(alpha=0.2)
    axes[0, 0].set_ylabel("Additional CER (pp)")
    axes[1, 0].set_ylabel("Additional CER (pp)")
    fig.supxlabel("Letter width retained (%)")
    fig.legend(*axes[0, 0].get_legend_handles_labels(), loc="outside upper center", ncol=6)
    fig.savefig(chart, dpi=165)
    plt.close(fig)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--chromium")
    parser.add_argument("--tessdata", type=Path)
    parser.add_argument("--mv-font", type=Path)
    parser.add_argument("--mz-font", type=Path)
    parser.add_argument("--output", required=True, type=Path, help="CSV path")
    parser.add_argument("--chart", type=Path, help="plot the CSV with Matplotlib")
    parser.add_argument("--plot-only", action="store_true")
    args = parser.parse_args()
    if args.plot_only:
        if not args.chart:
            parser.error("--plot-only requires --chart")
    else:
        if not all([args.chromium, args.tessdata, args.mv_font, args.mz_font]):
            parser.error("rendering requires --chromium, --tessdata, --mv-font and --mz-font")
        measure(args)
    if args.chart:
        plot(args.output, args.chart)


if __name__ == "__main__":
    main()
