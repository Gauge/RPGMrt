# Runtime text display

`inject` installs `js/plugins/TranslatorTextFit.js` in the working copy and
adds it after the game's plugins in `plugins.js`. The bundled JavaScript is
the source of truth.
The plugin fits bounded bitmap text, rich text blocks, and message windows.
The overflow controls are configured through the settings in
[Configuration](configuration.md).

One boundary the engine never learns is a **cell**: bars or columns drawn
inside a window that is wider than they are — a full-screen status screen
whose labels each live in a 260 px bar, for example. MV's `drawTextEx`
discards the game's own cell width, so such text fits the window yet runs
over the bar. The plugin measures the cell itself instead of being told: a
row's **companion value** is right-aligned into the box `[x, x + maxWidth]`,
and that box's right edge is where the cell ends. TextFit records the edge
and the painted advance for right-aligned draws on known window contents,
including direct bitmap draws. A widthless `drawTextEx` run uses the nearest edge to the right
of its start, with room reserved for the value. When a label has displaced
its companion and left it a negative `maxWidth`, the plugin uses the right
edge encoded in the original arguments, as in the stock engine's
`drawCurrentAndMax`.

`text_fit_cell_widths` stays as the manual override, for the one case the
learner cannot see: a row that draws no companion value at all.

```
"text_fit_cell_widths": ["Window_Status:260:40"]
```

Each entry is `Window_Class:width[:margin]`, and a class listed here ignores
whatever the plugin learned: the `width` caps widthless `drawTextEx` runs in
that class, the optional `margin` keeps that much of the cell's right edge
clear. Neither this key nor `text_fit_excluded_windows` is in the Settings
tab — both are hand-edit overrides, both default to empty.

Caveats — what a cell cannot do:

- A learned edge belongs to the window instance and row that drew it. A new
  instance can use observations from windows with the same class and
  contents dimensions until it has a matching edge of its own. Multiple
  right-aligned values can establish separate edges on a row.
- A label drawn before its companion learns the limit on the next redraw.
  Set a manual width for a fixed cell that needs an explicit boundary on
  the first draw.
- A *configured* cell is global and per class, as it always was:
  `Window_Status:260` applies in every injected game whose windows carry that
  exact class name, exact match only, one width per class — set it for the
  game you are fixing, remove it for the next one. Where a window mixes cells
  of different widths, the cap can over-shrink the wider ones.
- Cells apply to widthless `drawTextEx` calls on MV and MZ. A call that
  supplies a width already declares where its text belongs.
- Where a companion value's position is computed from the untranslated
  text width, a negative `maxWidth` (fully collapsed room) is normalised
  as above — label and value both land in the cell. A value that keeps
  a *positive* but wrong `maxWidth` can still sit a little off; the
  margin form (`Class:width:margin`) is the blunt fix: the label
  shrinks clear of the value's corner.


## Wrapping and shrinking

Where the caller gives a width and the rich-text block has room for multiple
lines, the plugin wraps first. Stock MV help also wraps within its contents
bitmap when its caller omits the width. Single-row battle log, choice, and name windows
still fit within their row. Message windows wrap within the space beside the
face and use the engine's own pagination. If text still exceeds the box,
RPGT shrinks the font. **Smallest font size** under **Settings → Playing
games → Text fitting** defaults to **8 px**. Raising it sets a higher floor.
RPGT uses the floor as a hard limit when shrinking and removes the former
two-pixel emergency allowance. Smaller fonts set by the game keep their
authored size. With message height fitting enabled, the plugin also shrinks
a page that still needs more vertical space.

A plain label can use two lines if both fit inside its original line-height
box, first at Unicode line breaks and then, after shrinking, inside a long
alphabetic run. Combining marks, numbers and punctuation stay intact.
The observer retains the label as one logical string. RPGT always draws
the complete wording and never abbreviates a label.

After wrapping and shrinking, RPGT can narrow the letters of text that
still exceeds its width. It uses the stricter threshold from both display
scales in the [legibility study](text-fit-study.md), with a 100% limit for
all scripts through 10 px. Between sampled sizes it uses the next smaller
measured size. Mixed scripts use the strictest limit in the text and
unmeasured scripts keep their full width. Rich blocks with authored cursor
positions, icons or custom controls keep those positions and their full
horizontal scale.

At the default 8 px floor, letters retain 100% of their width. Text that
still does not fit at that size clips to the cell edge. Squeezing only
occurs when the player raises the font floor and the measured limit permits
it at the actual drawn size. At a higher floor, if the allowed squeeze
still leaves text too wide, the same clipping rule applies. The diagnostic
reports this as **overflow at limits**.

RPGT can widen the generic speaker-name box above the message window to
fit a translated name. It caps the box at the width of the message
window and uses the engine's own placement to keep the left, centre, or right
anchor. The runtime checks the sizing and placement methods on MZ's
`Window_NameBox` and MV's YEP_MessageCore `Window_NameBox` against verified
stock implementations. If another plugin changes those methods, the box
keeps its size and RPGT fits the text within it. This is the only
layout element RPGT resizes.

Plain window draws fit against the remaining width of the bitmap and the
fixed contents viewport. TextFit uses the canvas font metrics when available,
including when a game plugin reports a different advance. It measures again
after changing the font size and leaves room for glyph ink beyond the advance
at the right edge. In MZ 1.3.3, stock `Sprite_Gauge` bitmaps get the same right-edge
check.
Pages composed from ExternMessage CSV dialogue keep the plugin's source line
count. The message window shrinks those pages to fit without adding lines or
changing its authored page breaks. On plain wrapped messages, TextFit can
request the next visual page through the engine's own page-break predicate
when the next line would cross the bottom edge.

With the [screen monitor](observe.md) active, TextFit reports what still
exceeds the box after fitting. **Overflow at limits** counts the width
that the font floor and measured squeeze limit leave outside the cell.
Bitmap-edge clipping and cell encroachment are recorded in pixels.
A message that can continue through the engine's pagination has
space on later pages, while a fixed page can have more lines than fit.
Message diagnostics wait for the renderer to start with a sized bitmap.
Plain and rich draws also require a sized bitmap for overflow measurement.

Line break classes come from Unicode 17 data. Han and kana admit breaks
between characters and keep kinsoku punctuation on its permitted side of the
break. Hangul keeps space-delimited words together. Complex-context scripts
such as Thai use dictionary-free breaks at base-character boundaries, with
combining marks and joined sequences attached. Thai breaks can fall inside
words. Colour codes, icons, and stock font-size codes stay intact. A line
with a custom escape or explicit cursor coordinates keeps its authored
breaks. MZ measurement starts at the draw's actual position. For messages
with stock absolute cursor moves, TextFit rechecks the remaining space
after shrinking because the cursor coordinates stay fixed.

## Fonts and right-to-left text

Injection installs one fallback for the target's primary script in
`js/plugins/rpgmrt-fonts/`. Canvas tries the game's font first, then the
bundled fallback before generic browser families. The shared SIL Open Font
License file is installed next to the font. The bundled fonts are Noto Sans
for Latin, Vietnamese diacritics and Cyrillic, Noto Sans CJK JP for Han,
kana and Hangul, and Noto Sans Thai, Arabic, or Hebrew for those scripts.
The CJK fallback uses Japanese regional glyph forms where a Han code point
has multiple regional forms. Text fit reads the local font bytes and adds
the fallback face after it has loaded. The bundled static Noto Sans faces
omit the TrueType `OVERLAP_SIMPLE` flag, which the legacy NW.js in the MV
1.5.0 sample rejects. A missing or invalid font emits one console diagnostic
and keeps the game's font stack.

For RTL text, MV and MZ send logical runs to NW.js canvas, which handles bidi
ordering and Arabic shaping. Message lines start at the right margin and the
face occupies the right side. Numbers, color changes and icons keep their
logical order. Escape codes are still interpreted by the engine and styled
spans are drawn as separate runs. A message reveals a complete span at a
time where it needs shaping. The drawing hooks follow MV 1.6.1's
`processNormalCharacter` and MZ 1.3.3's
`createTextState`/`flushTextState`. The battle log uses each engine's
`Window_BattleLog.drawLineText` to reach `drawTextEx`.
RTL game pairs are outside the tested language set.

## Runtime backstop

After Translate, an observed line containing an already-translated actor
name can supply a name slot when the cached answer retains that name
exactly once. A label followed by a colon and a live number can supply a
numeric slot when the answer preserves that number. The rest of the source
line anchors the match, and substitutions apply only to rendered text.

At inject time, RPGT looks up observed source text in the selected pair's
cache. It reads captured draw arguments from the pair's screen-monitor history.
A usable cached answer can replace any observed source-language draw. This
covers plugin draws that reuse a string also extracted from the database or a
dialogue file. Older sightings keep the answer available after a later play
session sees the translated draw.

Templates can contain numbered `%N` and RPG Maker `\V[n]`, `\N[n]`, or
`\P[n]` slots. An observed label with a live count such as `Found 0 / 25`
can also yield a numeric pattern when the answer preserves both values in
order. A line Auto fix answers from the screen (runtime-only) whose answer
keeps each of its one or two numbers exactly once also yields a numeric
pattern, in the answer's own order: a log line built from a template swaps
the next time with other numbers. The numeric slots match the digits in JavaScript’s rendered integers
and draw the current values. Templates need literal anchors, and ambiguous
matches keep the original display text. See [the coverage queue](observe.md#queued-lines-and-coverage-reports)
for observed cache misses.

The version 1 table is a JSON string in the plugin's `backstop` parameter
in the working copy's `plugins.js`. It contains `version`, `exact` pairs,
`patterns` pairs and optional `numeric` and `windows` fields. Pattern parts
alternate literal strings and slot indices. Unsupported versions leave the
backstop inactive and log a warning.

`windows` holds **engine terms**: exact pairs that apply only to draws by a
window of the named class or a subclass, for example
`{"Window_NameInput": [["決定", "OK"]]}`. They draw the words the engine
writes from its own code, which no data file holds. Today that is the
name-entry screen's commands: the Japanese pages' page labels
(`カナ`, `英数`, `かな`) and `決定` become the core's own English `Page` and
`OK` for a Japanese → English pair, and `OK` becomes `決定` for English →
Japanese. The character tables and the game's locale are not changed. A
plugin name-input window that subclasses `Window_NameInput` gets the same
rows; one that draws its own words does not. A malformed `windows` field
disables only the engine terms. A table without it, from an earlier version,
is read as before. The engine resolves control codes and live
values before rich text is matched. The backstop supports the following
display APIs.

- Bitmap and rich-text draws, including the message renderer and the stock
  battle log's `drawLineText`. A rich-text line with formatting codes inside
  it (`\C[2]名前\C[0]は…`) is matched by its plain text, the form the
  screen monitor records, and swapped whole: icon and size codes at its
  edges stay, its colours go, since the answer orders the words differently.
  Plugin windows that draw with `drawTextEx` (a custom menu list, a log
  window) take the same path.
- Direct Canvas 2D `fillText` and `strokeText`, including offscreen canvases.
  Fitting uses the caller's width or the available canvas width when the
  transform and alignment establish it. Draws keep their anchor, and a later
  blit copies the resulting pixels.
- Pixi `Text` and `BitmapText` assignments. A bitmap font displays a
  replacement only when its registered atlas contains all the required
  glyphs. Otherwise it keeps the original string. The fitter uses Pixi's
  word-wrap width or the bitmap font's maximum width when one is set, then
  applies the font floor, the measured squeeze limit, and cell clipping to
  the rendered text. Other uses keep their existing geometry.
- DOM text nodes outside form controls and editable regions. TextFit
  preserves surrounding whitespace. Input values, placeholders, and the
  window title are capture-only.

Draw fitting and cached substitution each work without screen monitoring.
Cached substitution requires a backstop table. The screen observer and
attribution hooks run only while Active Translation Monitoring is on for the
play session (it is also on for Auto fix and for diagnostics).
Canvas, Pixi, and DOM draws within a rich live dialogue render preserve the
text already translated for that render.
Substitution applies to display text. The backstop setting is independent
of the overflow setting. Re-inject a working copy after changing either
setting.
The same draw hooks consume newly accepted answers during
[Play while translating](live-translation.md).

### Plugin text found before play (the lookahead pass)

Translate also asks for source-language text in the game's own code, after
the data and with lower priority.
Candidates are string literals in the enabled plugins and in Script commands
(codes 355 and 655, joined as the engine runs them), plugin parameters the
extractor did not take, and CSV, JSON or TXT files in the data folder that a
plugin names. The `rpgt literals` lexer reads the code. Text already
extracted, asset file names, ASCII identifiers, identifier lists, and
literals used only for `console` output, an `Error` or a comparison are left
out.

A simple `+` concatenation or a template literal becomes one pattern: its
literal parts are anchors and each live value is a `%N` slot
(`"鍵を" + n + "個見つけた"` → `鍵を%1個見つけた`). A pattern needs a
non-empty first or last anchor, two letters of anchor text and at most
eight slots, and two slots may not touch.

- Script commands on a map and their batches follow play order; text in a
  plugin's `Scene_*` code joins that scene's Auto fix area.
- The progress line reads "Preparing plugin text N / M".
- Answers are cached like any line, reach the live table as they finish and
  become backstop rows at inject. The code itself is never edited.
- A poll that brings new live rows redraws text already on screen: the
  current message page, windows whose recorded draws changed, and PIXI
  labels ([live translation](live-translation.md)).

`rpgt lookahead-measure <batch>` (hidden) reports, from a finished
diagnostics batch, the runtime-only sightings these candidates cover and the
share of candidates that no draw matched.

The headless runtime regression tests use synthetic MV and MZ engine stubs.
`cargo test` runs them through Node.js. Run the text fitting and capture
fixtures with `cargo test --test text_fit_runtime --test observe`.

A November 2026 sample-library sweep measured the before and after
results for expansion pairs and regular-marker controls.
Cargo's Boa parser test also checks the same plugin bytes.

## Local debug bridge

The optional `debug_bridge.json` marker can set `inspectPort` on supported
NW.js versions. The inspector always binds to `127.0.0.1`. This keeps the
existing local QA tooling available with a fixed loopback address. The
human-readable `debug_bridge.status` begins with `[v1]`.

## Unity games

`RPGTTranslate.dll` does this in the running game, and only for translated text (`unity/RPGTTranslate/Fit.cs`, `Fonts.cs`).

**Fit.** Text larger than its place is drawn smaller. The place is the text's own rectangle or the button around it, as far as it is on the screen. Short texts in one row or column that are built alike, such as a menu, share one size. The game's next text gets its own size back.
- The text is never changed or cut.
- The smallest size is the one in **Settings**, 8 px by default. It is for a screen 624 px high, in proportion on larger ones. Text inside a 3D scene shrinks to half.
- What still doesn't fit is drawn whole, and the activity log names it after the game.
- The **Text fitting** settings apply from the next Play. Message windows have no setting of their own here.

**Fonts.** The game's own font always comes first. Play also puts RPGT's font for the target language in the copy, for characters the game's font lacks:

| Target script | TextMesh Pro | Older Unity text |
|---|---|---|
| Latin, Cyrillic | RPGT's font. Can mix with a Japanese font's wide Cyrillic letters | The system's fonts |
| Han, kana, Hangul | RPGT's font | The system's fonts |
| Thai | RPGT's font. Stacked marks can touch | The system's fonts |
| Arabic, Hebrew | RPGT's font | The system's fonts |
| Others | Only what the game's font has | The system's fonts |

Proton brings the system's fonts with it. TextMesh Pro versions that can't make a font while running keep only the game's.

**Arabic and Hebrew.** Unity's text neither joins Arabic letters nor puts right-to-left text in order, so the plugin does both as it draws (`Rtl.cs`). Saved and sent text stays in normal order. Text keeps the game's alignment. In UI Toolkit, text that wraps has its lines in the wrong order.
