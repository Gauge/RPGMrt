# Horizontal text squeeze study

The measured limit at the default **8 px** font floor is **100%**. The first
squeezed test point, 95%, exceeded the 5 percentage-point character error
margin in all three scripts at 8 px on a 2× display. At that size, pooled
character error rose from 2.0% to 7.6% for Latin, 0.4% to 7.1% for Cyrillic,
and 37.6% to 53.5% for CJK. RPGMrt uses the more conservative measurement
at each size, keeps full width through 10 px, and chooses the limit by
script at larger sizes. See [Runtime text display](text-fit.md).

![Additional OCR character error by font size, script, and display scale](images/text-fit-study.png)

## Measured thresholds

Each cell gives the lowest retained width before character error first
exceeded the unsqueezed error by more than 5 percentage points. The scan
starts at 100%, so a lower ratio has to pass along with every wider sample.
These are operational knees at 5-point resolution. A dagger marks an
unsqueezed baseline above 25% character error, where the relative threshold
has limited value as a legibility measure.

| Font size | Latin 1× | Latin 2× | Cyrillic 1× | Cyrillic 2× | CJK 1× | CJK 2× |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 8 px | 95%† | 100% | 95%† | 100% | 90%† | 100%† |
| 9 px | 100% | 75% | 100% | 80% | 95%† | 100% |
| 10 px | 95% | 75% | 100% | 80% | 100%† | 95% |
| 12 px | 85% | 65% | 90% | 70% | 100% | 90% |
| 14 px | 70% | 55% | 80% | 60% | 85% | 85% |
| 18 px | 55% | 55% | 65% | 60% | 75% | 75% |

## Method

On 2026-11-24, headless Chromium 131.0.6778.33 rendered 60 synthetic game
labels as black canvas text on white, with each line passed to
`fillText(text, x, y, measureText(text).width * ratio)`. The six sizes were
8, 9, 10, 12, 14, and 18 px. Width ran from 100% to 30% in 5-point steps.
Each language ran on MV's bundled M+ 1m TTF, MZ's bundled M+ 1m WOFF
(both with the applicable injected fallback), and that fallback alone.
The injected faces were RPGMrtLatin for English, Spanish and Russian, and
RPGMrtCJK for Simplified Chinese and Japanese.

Tesseract 5.5.4 ran locally with the `tessdata_fast` `eng`, `spa`, `rus`,
`chi_sim`, and `jpn` models and uniform-block segmentation (PSM 6).
It read the native raster and a bilinearly enlarged 2× copy of the same
raster. Character error is Levenshtein distance divided by reference
character count, after NFC normalization and whitespace removal. Script
curves pool edit and reference counts across fonts and languages.

OCR measures how much character detail survives rasterization. The
particularly high unsqueezed error at 8 px native and for small CJK text
limits what the study says about human readability. The measurements use
high-contrast foreground glyphs and one scaling filter. Game outlines,
custom fonts, backgrounds and display filters can produce different results.

[Raw character counts for all 2,700 observations](text-fit-study.csv).
Reproduce with Python, Pillow, libtesseract, the language data, the engine
fonts from local game copies, and Chromium. Matplotlib is needed for the
chart.

```sh
python3 tools/text_fit_study.py --chromium /path/to/chromium \
  --tessdata /path/to/tessdata --mv-font /path/to/mplus-1m-regular.ttf \
  --mz-font /path/to/mplus-1m-regular.woff --output /tmp/text-fit-study.csv \
  --chart /tmp/text-fit-study.png
```
