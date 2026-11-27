#!/usr/bin/env python3
"""Build the RPGMrt app icon from the approved concept
(the concept drawing, at its 120% tome option).

Writes:
  assets/rpgmrt.svg              master, no font dependency, no filters
  assets/icons/rpgmrt-N.png      N = 16 24 32 48 64 128 256
  assets/rpgmrt.ico              16 24 32 48 64 256

256-48 px are rendered from the master. 32, 24 and 16 px are drawn on
their own pixel grids by tools/icon/small.py, over the master's background.

Needs fontTools, Pillow and ImageMagick with librsvg. The glyph outlines
come from Noto Sans CJK JP Black (the CJK build of Noto Sans JP, SIL Open
Font License 1.1); Fedora ships it as google-noto-sans-cjk-vf-fonts.
"""
import io
import pathlib
import subprocess
import re
import sys
import tempfile

from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
from fontTools.ttLib import TTCollection
from fontTools.varLib.instancer import instantiateVariableFont
from PIL import Image

import small

ROOT = pathlib.Path(__file__).resolve().parents[2]
FONT = "/usr/share/fonts/google-noto-sans-cjk-vf-fonts/NotoSansCJK-VF.ttc"
RENDERED = (256, 128, 64, 48)
TUNED = (32, 24, 16)
ICO = (16, 24, 32, 48, 64, 256)


def outlines(font_path):
    """あ and A as path data, placed like the concept's <text> elements
    (font size, text-anchor="middle", baseline), before the 120% scale."""
    collection = TTCollection(font_path)
    font = next(f for f in collection.fonts if f["name"].getDebugName(1) == "Noto Sans CJK JP")
    font = instantiateVariableFont(font, {"wght": 900})  # Black
    glyphs, cmap, upm = font.getGlyphSet(), font.getBestCmap(), font["head"].unitsPerEm

    def place(char, x, y, size):
        name = cmap[ord(char)]
        s = size / upm
        left = x - font["hmtx"][name][0] * s / 2
        pen = SVGPathPen(glyphs, ntos=lambda v: f"{v:.2f}".rstrip("0").rstrip("."))
        glyphs[name].draw(TransformPen(pen, (s, 0, 0, -s, left, y)))
        return pen.getCommands()

    return place("あ", 56, 62, 22), place("A", 68, 76, 26)


CORNER = '<path d="M0 0h14l-3 3H3v8l-3 3z" fill="#d9b65a"/><circle cx="5" cy="5" r="2" fill="#f2d68a"/>'


def master(hira, latin):
    corners = "\n".join(
        f'      <g transform="{t}">{CORNER}</g>'
        for t in ("translate(37 22)", "translate(91 22) scale(-1 1)",
                  "translate(37 104) scale(1 -1)", "translate(91 104) scale(-1 -1)"))
    return f'''<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 128 128" width="128" height="128">
  <!-- RPGMrt app icon, the "tome of tongues".
       Built by tools/icon/build.py. The あ and A are outlines from Noto Sans CJK JP
       Black (Noto Sans JP), SIL Open Font License 1.1; see THIRD-PARTY-LICENSES. -->
  <defs>
    <radialGradient id="wine" cx=".5" cy=".42" r=".75"><stop offset="0" stop-color="#8a2f3c"/><stop offset="1" stop-color="#3c0f1a"/></radialGradient>
    <linearGradient id="leather" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#2f4a7a"/><stop offset="1" stop-color="#172645"/></linearGradient>
    <linearGradient id="page" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#f6ead0"/><stop offset="1" stop-color="#e3cfa0"/></linearGradient>
    <clipPath id="r"><rect width="128" height="128" rx="24"/></clipPath>
  </defs>
  <g clip-path="url(#r)">
    <rect width="128" height="128" fill="url(#wine)"/>
    <g transform="translate(64 64) scale(1.2) translate(-64 -64)">
      <!-- The concept's hard drop shadow (dx 2, dy 3, no blur, 60%) as a plain shape:
           the page and cover outlines moved by (2, 3), painted once. -->
      <path d="M38 21h60a5 5 0 0 1 5 5v84a5 5 0 0 1-5 5H38a5 5 0 0 1-5-5V26a5 5 0 0 1 5-5zM34 19h60a5 5 0 0 1 5 5v84a5 5 0 0 1-5 5H34a5 5 0 0 1-5-5V24a5 5 0 0 1 5-5z" fill="#120a10" fill-opacity=".6"/>
      <rect x="31" y="18" width="70" height="94" rx="5" fill="url(#page)"/>
      <rect x="27" y="16" width="70" height="94" rx="5" fill="url(#leather)"/>
      <rect x="27" y="16" width="8" height="94" fill="#0e1830" fill-opacity=".6"/>
{corners}
      <circle cx="64" cy="63" r="24" fill="none" stroke="#d9b65a" stroke-width="3"/>
      <path d="{hira}" fill="#f2d68a" fill-opacity=".6"/>
      <path d="{latin}" fill="#f2d68a"/>
    </g>
  </g>
</svg>
'''


def render(svg_path, size):
    """librsvg through ImageMagick, straight to the target size."""
    density = 96 * size / int(svg_viewbox(svg_path))
    png = subprocess.run(
        ["magick", "-background", "none", "-density", f"{density:.4f}", f"rsvg:{svg_path}",
         "-resize", f"{size}x{size}!", "png32:-"],
        check=True, capture_output=True).stdout
    image = Image.open(io.BytesIO(png)).convert("RGBA")
    assert image.size == (size, size), (svg_path, image.size)
    return image


def svg_viewbox(path):
    text = pathlib.Path(path).read_text()
    return text.split('viewBox="0 0 ', 1)[1].split()[0]


def main():
    font = sys.argv[1] if len(sys.argv) > 1 else FONT
    svg = ROOT / "assets/rpgmrt.svg"
    svg.write_text(master(*outlines(font)), encoding="utf-8")
    out = ROOT / "assets/icons"
    out.mkdir(exist_ok=True)
    images = {}
    for size in RENDERED:
        images[size] = render(svg, size)
    # The background alone: the master without the tome.
    background = re.sub(r'\n    <g transform="translate\(64 64\).*?\n    </g>', "", svg.read_text(), flags=re.S)
    assert "url(#leather)" not in background
    with tempfile.NamedTemporaryFile("w", suffix=".svg") as tmp:
        tmp.write(background)
        tmp.flush()
        for size in TUNED:
            images[size] = small.draw(size, render(tmp.name, size))
    for size, image in images.items():
        image.save(out / f"rpgmrt-{size}.png", optimize=True)
    # Pillow writes every size given in `sizes` from the largest image unless
    # each size has its own frame; append_images supplies the tuned ones.
    big = images[256]
    big.save(ROOT / "assets/rpgmrt.ico", format="ICO", sizes=[(s, s) for s in ICO],
             append_images=[images[s] for s in ICO if s != 256])


if __name__ == "__main__":
    main()
