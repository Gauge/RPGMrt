# The translation file

For MV and MZ games, Translate and Inject keep the game's translation in one
file instead of writing it into the working copy's data files. This is
**load-time translation**, the default for new games from 1.1. A plugin in the working copy, `RPGMrtLoadTime`, applies the file
as the game loads its data files, its plugin parameters and the text files
its plugins read.

Each game has its own mode. **Write translations into a game copy** in the
game page's **⋯** menu switches a game to a full working copy with the
translations written into its files, and back; **Write new games into a game
copy** (Settings → Playing games) is the choice new games start with. A game
translated before 1.1 keeps its full copy until it is switched. On the
command line, `--mode` sets the game's choice and switches an existing copy:

```sh
rpgmrt translate --mode load_time /path/to/game
rpgmrt inject --mode copy /path/to/game
rpgmrt launch --mode draw_time /path/to/game
```

A third mode, `draw_time`, translates **on screen only**: see
[below](#translate-on-screen-only). On the game page it's **Translate on
screen only** in the **⋯** menu, above **Write translations into a game
copy**.

Switching keeps saves (see [Saves](saves.md)). Going to a game copy makes
the copy a full one and writes the data files, plugin parameters and plugin
text files from the cache; the translation file stays where it is. Going back
puts the original data files in the copy again (cloned where the file system
can), shares the read-only assets with the original again, and writes the
translation file. A data file in the copy that was changed outside RPGMrt
(it no longer matches what Inject last wrote, recorded in the copy's
`.rpgmrt-written.json`) is backed up to
`<copy>/.rpgmrt-backup/data-<timestamp>/` first; the game page asks once
before it does.

In load-time mode, `data/*.json`, plugin parameters
and plugin text files are applied at load time; the copy keeps their
original contents. `index.html` and `package.json` are still written into
the copy as in copy mode.

## Where it is

`rpgmrt-translation.<source>-<target>.json`, where `<source>` and `<target>`
are the language keys (for example `rpgmrt-translation.japanese-english.json`).

- It sits **in the original game folder, beside the executable that launches
  the game** (`Game.exe`, or `nw`/`Game` on Linux builds). This is the only
  file RPGMrt writes into the original folder.
- It's written atomically: a temporary file is written and synced, then
  renamed over the old one. The previous version is kept beside it as
  `<name>.bak`, one version deep. Rewriting identical content changes
  nothing.
- If the game folder can't be written (permissions, a read-only drive), the
  file goes in the working copy's root instead. Inject prints one line saying
  so, which is also returned to the game page.

## Format, version 1

UTF-8 JSON. Readers must refuse any `v` other than `1`.

```json
{
  "v": 1,
  "game": { "engine": "MZ", "fingerprint": "…" },
  "pair": { "source": "Japanese", "target": "English" },
  "files": {
    "data/Map012.json": [
      { "op": "set", "at": "/events/3/pages/0/list/7/parameters/0",
        "was": "<hash>", "to": "…" },
      { "op": "splice", "at": "/events/3/pages/0/list", "index": 9,
        "remove": 3, "was": "<hash>", "insert": [ … ] }
    ],
    "js/plugins.js": [
      { "op": "param", "plugin": "…", "at": "/Commands/0/Help", "was": "<hash>", "to": "…" }
    ],
    "data/text/scenes.csv": [
      { "op": "cell", "row": 12, "col": 3, "start": 812, "end": 845,
        "bstart": 1530, "bend": 1597, "was": "<hash>", "to": "…" }
    ]
  },
  "labels": { "<original>": { "to": "…", "where": ["System.json:/terms/commands/0"] } },
  "drawn": [],
  "seen": [
    { "where": "data/Map012.json:/events/3", "state": "queued", "tries": 1 },
    { "text": "…", "runtime_only": false, "seen": true, "tries": 0,
      "state": "queued", "mapping": "extracted" }
  ],
  "stretch": { "done": 12, "total": 40 },
  "live": {
    "files": { "data/Map012.json": [ … ] },
    "labels": { "<original>": { "to": "…", "where": [ … ] } },
    "drawn": [ { "v": 1, "exact": ["…", "…"] } ]
  }
}
```

| Field | Meaning |
|---|---|
| `game.engine` | `MV` or `MZ` |
| `game.fingerprint` | The first 16 hex digits of the SHA-256 of the original `System.json` |
| `pair` | The cache's source and target language |
| `files` | Operations per file: `data/<file name>` for data files and plugin text files, whatever the game's data folder is, and `js/plugins.js` for plugin parameters |
| `labels` | Text drawn as a label, keyed by its original: the answer and every location it was found at (`<file>:<JSON pointer>`) |
| `drawn` | Reserved for text assembled in plugin code (later phase); empty |
| `seen` | The lines waiting for work. Entries with `where` are operations whose original no longer matched in an earlier session, queued for the next Translate. Entries with `text` are the Auto fix seen list (below). |
| `stretch` | How far the last stretch of Auto fix work got (`done` of `total`), for the paused card; absent when the seen list is empty |
| `live` | Answers that arrived while the game ran (below); absent when there are none |

### Operations

`at` is a JSON pointer (RFC 6901: `~0` for `~`, `~1` for `/`) into the file
as parsed. Data files have `set` and `splice` operations, plugin parameters
`param`, and plugin text files `cell`.

- **`set`** replaces the value at `at` with `to` (any JSON value).
- **`splice`** replaces `remove` items of the array at `at`, starting at
  `index`, with the `insert` items. It's used when a list changed length,
  such as a message block with a different number of `401` lines. It covers
  the span from the first to the last differing item.

Every operation's pointer is in the original file's coordinates. Operations
in one file never overlap: nothing inside a spliced array is the target of
another operation, so they can be applied in any order.

- **`param`** sets a value in the parameters `PluginManager` stores for
  `plugin` (the first enabled entry of that name, as the engine stores it).
  `at` points into the plugin's parameter object, and carries on inside a
  parameter string that holds JSON (the editor's structs and lists): the
  plugin parses that string, sets the value and serialises it again with
  `JSON.stringify`.
- **`cell`** replaces one cell of a plugin text file: its raw text, quotes
  included, with `to`. `row` and `col` locate it for people. `start` and
  `end` are its position in UTF-16 units of the decoded text without a
  byte-order mark, for loaders that read text; `bstart` and `bend` are its
  position in the file's bytes, for loaders that read bytes and decode them
  themselves. A file that isn't UTF-8 also carries the replacement's bytes
  as `raw` (hex) and its `charset`.

Values the injector refuses (IDs, keys, symbols, file names, code) are never
changed, so they never become operations. Only the files the injector
writes in copy mode have `cell` operations: ExternMessage CSV files.

The operations come from the injector itself. Inject runs it exactly as in
copy mode, with the `data/*.json` results kept in memory, and records how
each one differs from the original. Before the file is written, Inject
replays the operations on the original and checks that they reproduce the
injected file, labels aside. Otherwise it stops with an error.

### The `was` hash

`was` guards every operation against a game update. The plugin hashes the
value it's about to replace (for a splice, the whole array at `at`)
and skips the operation if the hash differs. It records the skip in the
copy's local log, and the next Translate puts it in `seen`.

The hash is computed over a canonical text of the value:
- `null`, `true`, `false`;
- numbers as JavaScript prints them (`1.0` is `1`; `-0` is `0`);
- strings in double quotes, with `"` and `\` preceded by `\`;
- arrays as `[a,b]`;
- objects as `{"key":value,…}` with keys sorted by UTF-16 code units.

Over the UTF-16 code units of that text, two 32-bit hashes are computed:
- FNV-1a: start at `0x811c9dc5`, then for each unit `h = (h ^ unit) * 0x01000193`;
- djb2-xor: start at `5381`, then for each unit `h = (h * 33) ^ unit`.

Both wrap at 32 bits. `was` is the two as 8 hex digits each, FNV-1a first,
for example `06414eeb824b58c7` for the string `Hello`.

### Labels

These fields are labels. They are not operations: the game's memory keeps
the original, and the plugin swaps the label when it's drawn.
- `System.json`: `gameTitle`, `currencyUnit`, `elements`, `skillTypes`,
  `weaponTypes`, `armorTypes`, `equipTypes`, and `terms.basic`,
  `terms.commands` and `terms.params`. (`terms.messages` are templates, and
  they are operations.)
- Database names in `Actors`, `Classes`, `Skills`, `Items`, `Weapons`,
  `Armors`, `Enemies` and `States`, plus actor nicknames.
- Map display names (`Map###.json` `displayName`).

Plugin strings are labels when they're short UI text: one line (no line
break, and no `\n` a plugin turns into one), no sentence punctuation (`。`,
`！`, `？`, `!`, `?`, `、`, `,`, `…`, `「」`, `『』`, or a `.` before a space
or the end), and at most 32 columns wide, where a full-width character
(kana, CJK ideographs, Hangul, full-width forms) counts two columns, any
other character one, and escape codes such as `\C[2]` none. This applies to plugin parameters
(located as `js/plugins.js:<plugin><pointer>`) and to plugin text-file cells
(`data/<file>:/<row>/<col>`). Anything longer is an operation.

The limit is measured, on text whose kind is known: the database labels
above and the database and event text that isn't a label, counting only
one-line strings without sentence punctuation, which are the ones the limit
decides. The study reads only lengths and kinds, never the text
(`label_threshold_study` in `src/engine/mvmz/loadtime_plugins.rs`):

Widths are in columns. The candidates are the one-line strings without
sentence punctuation. "Prose" is the database's descriptions, profiles and
messages together with event text (dialogue lines, choices, scrolling
text).

| Set | Games | Database labels (candidates) | Labels p50 / p90 / p99 | Width keeping 99% of labels | Labels above 32 | Prose at or under 32 |
|---|---|---|---|---|---|---|
| Both samples | 2 | 186 | 6 / 10 / 14 | 16 | 0% | 76.6% |
| Library, full-width scripts | 32 | 16,158 | 12 / 21 / 30 | 30 | 0.6% | 83.2% |
| Library, other scripts | 32 | 4,357 | 13 / 26 / 36 | 36 | 3.5% | 85.3% |
| Library, all | 32 | 20,515 | 12 / 22 / 33 | 33 | 1.2% | 83.5% |

Once a string is one line with no sentence punctuation, its length hardly
separates labels from prose: at the best width (23 for the library) the two
error rates still add up to about 80%. So the limit is set from the label
side. The cost of a label translated in memory is the game's own logic
breaking. The cost of prose kept original is only that it's swapped when
drawn. 32 columns keeps 99.4% of the library's full-width labels, and all
of the samples', original in memory.

With that limit, 2,036 of the library's 3,411 translatable plugin parameters
and 1,763 of its 6,340 plugin text-file strings would be labels. The samples
have 4 translatable plugin parameters (all labels) and no plugin text files
the injector writes.

Names the game's own Script commands compare (the scan's backstop names) are
never written in either mode. They're labels too, with the locations where
they appear in the database.

If one original has different answers at two locations, the first is drawn
everywhere, and Inject reports the count.

## Live answers

While the game runs, an answer from Translate or from an Auto fix batch is
written into the file's `live` section. There is no inject step and no
reload:
- **`live.files`**: for each data file holding an answered line, the
  injector runs on that file in memory exactly as Inject runs it, and its
  complete new list of operations is stored here. It stands in for the
  file's own list in `files`.
- **`live.labels`**: labels with a new answer, read on top of `labels`.
- **`live.drawn`**: text fit's drawn rows (`exact`, `rich`, `pattern`,
  `numeric`, as in its live table), so text already on screen changes too.

Each write reads the file, adds only what differs, and rewrites it whole,
atomically, with the backup, under a lock in RPGMrt's state folder. The
seen list and a rebuild take the same lock. Nothing in the working copy is
written. The next Inject rebuilds the file from the cache, which holds every
live answer, so the `live` section is folded into `files` and `labels`.

In copy mode the working copy's `rpgmrt-live.jsonl` stays as it is.

## The seen list

In load-time mode the Auto fix seen list is kept in `seen`: each queued
line is written as it is queued, with `text` (the line as seen), `source`
(the extracted line it resolved to, if any), `runtime_only`, `seen`
(whether the player saw it), `tries`, `state` (`queued`, or `failed` after a
try) and `mapping` (`extracted`, `pattern` or `runtime-only`). An entry
leaves when its answer is on screen or it needs no translation. A rebuild
keeps these entries and `stretch`.

In copy mode the list is `seen.json` beside the coverage queue in RPGMrt's
data folder. Switching modes carries the list over: the first time Auto fix
or the game page opens it in the other mode, the entries move to that
mode's store.

## Sharing

The file is written in both modes: a game in a game copy gets it beside its
executable too. To share a translation, copy the file next to the other copy
of the game's executable. There is no export or import step.

RPGMrt remembers what it last wrote to each translation file (a hash in its
state folder). When it scans or opens a game (the game page, `rpgmrt scan`,
Translate), a translation file beside the executable that it didn't write is
**taken in**: it's checked (version, languages; the game's fingerprint is
reported if it differs), its labels and its `set`s of whole extracted lines
go into the cache as imported answers, and the file is kept. An imported
answer never replaces a line the player edited or reviewed. Activity
records one entry: *"Translation file found beside the game: N lines taken
in"*. Operations that match no line stay in the file until the next
Translate rebuilds it.

`rpgmrt pack export` and `rpgmrt pack import` still read and write the old
`.rpgmrt` packs for one more release.

## The plugin

The same script is installed twice:
- as `RPGMrtLoadTimeEarly`, first in the plugin list (after the boot guard).
  It reads the translation file, rewrites the parameters `PluginManager`
  stores, and hooks the file loaders, all before any other plugin's script
  runs. `PluginManager.setup` stores every plugin's parameters before the
  first script runs, in MV and MZ;
- as `RPGMrtLoadTime`, right after `TranslatorTextFit`, so text fit
  measures the translated label. It adds the data and draw hooks.

A plugin list with only the later entry gets everything there, but its
parameters are then translated after the other plugins have read them.
Both entries have the same parameters:
- `file`: the absolute path of the translation file;
- `name`: its file name, also looked for in the working copy's root;
- `ranges`: the code-point ranges of the source language's scripts that the
  target doesn't use.

It reads the file once at startup through NW.js. On Proton, it also tries
the same path on drive `Z:`.

**Loading.** Operations are applied to the parsed object, before the
engine's `DataManager.onLoad` sees it:
- `DataManager.loadDataFile` in MV and MZ;
- `DataManager.onXhrLoad` in MZ.

Other loaders of `data/*.json` and plugin text files are covered too. A
path or URL matches when it ends in `data/` followed by a key of `files`,
in any letter case and with either slash:
- an `XMLHttpRequest` made outside `DataManager` gets the patched text as
  `responseText` and `response`, or the patched bytes for an `arraybuffer`
  response;
- `fetch` gets a patched `Response`;
- NW.js `fs.readFile`, `fs.readFileSync` and `fs.promises.readFile` return
  the patched text when asked for text and the patched bytes otherwise.

Data files are re-serialised from the patched object. Text files are
patched in place: a byte-order mark is kept.

**Labels at draw time.** Labels are swapped:
- in the output of `Window_Base.convertEscapeCharacters`, and of any window
  class that overrides it, before the message is laid out, only inside the
  display context (below);
- in `Window_Base.drawText` and `Bitmap.drawText`;
- in `PIXI.Text`, while the text is rendered: `text` still reads the
  original;
- in `CanvasRenderingContext2D.fillText` and `strokeText`, for plugins that
  draw straight to a canvas. Only exact labels are swapped there, and never
  text the hooks above already handled;
- in the document title.

**The display context.** RPGMrt changes text only while it is preparing
text for the screen. Its wrappers around the engine's display paths mark
that time: `drawTextEx`, `createTextState`, `processAllText`, `textSizeEx`,
`textWidthEx` and `drawText` of `Window_Base` and of any window class that
overrides them; each window class's `refresh` and `draw...` methods; every method of `Window_Message`, `Window_ChoiceList`,
`Window_NameBox` and `Window_ScrollText` and their subclasses;
`Window_Help.setText`, `setItem` and `refresh`; `Window_BattleLog.addText`,
`drawLineText` and `refresh`; `Bitmap.drawText`, `PIXI.Text` rendering and
canvas `fillText`. A hook that returns a value to its caller (the converter,
the message getters) changes it only inside that context. Called from
anywhere else (a plugin at boot, an event script, a comparison), it returns
exactly what the engine returns. Windows keep the text the game gave them
(`Window_Help`'s `_text`, the battle log's `_lines`), and a `PIXI.Text` or
bitmap-font text that text fit substitutes still reads back, through `text`,
what the game assigned.

The draw hooks' cost was measured in the game on both samples on the
laptop: a window repainted every frame with 24 database names through
`drawText`, 24 descriptions with an actor name through `drawTextEx`, a
`PIXI.Text` label and 24 direct `fillText` calls (169 swaps a frame). The
hooks took 0.66 ms a frame on average (p95 0.77 ms, worst 1.45 ms), within
a repaint of 12–13 ms. Menus redraw on change, not every frame, so a real
scene costs far less.

A label is replaced where it's a whole source-language span. This means the
characters beside it are outside the source scripts, or start another label.
Longest labels are tried first.
- A label with no source-script characters, or any label in a pair that
  shares its scripts, needs word boundaries.
- A label inside an untranslated sentence is left alone. That line is a
  real miss for Auto fix.

**Live answers.** Every 2.5 s the plugin checks the file's size, time and
inode. A new version is read whole and applied to the data objects already
in memory (`$dataItems`, the current `$dataMap` and so on): operations that
left are taken back using what they replaced, and new ones are applied. A
splice builds a new list and puts it in place, so an event already running
keeps the list it started with. Labels are swapped with the new answers.
The drawn rows go to text fit, which redraws the windows on screen; a
change to the data redraws every window on screen. A data file loaded later
(a map entered afterwards) gets the live operations at load.

**The local log** is `rpgmrt-loadtime.jsonl` in the working copy. It holds
no game text. Each row carries `"v": 1` and a `kind`:
- `loaded`: the time to read and parse the file, and the file and label
  counts;
- `timing`: one row per data file, plugin text-file read and the plugin
  parameters, with its time in milliseconds and the counts of operations,
  applied and skipped;
- `mismatch`: an operation skipped because its `was` hash didn't match
  (`file`, `at`, `op`, and `live: true` for one that arrived while the game
  ran). For a `param` operation `at` is `/<plugin><at>`; for a `cell`
  operation it's `/<row>/<col>`;
- `live`: a new version of the file was applied: the counts of operations
  changed and skipped, and whether labels changed;
- `error`: the file could not be read or parsed.

Mismatches also go to the local issue log
(`diagnostics/play/<game>/issues.jsonl` in RPGMrt's data folder) as
`load-time-mismatch` issues, while Auto fix watches the game and at the next
Translate. `rpgmrt-loadtime.reported` in the working copy remembers how far
the log has been read, so each is recorded once. The next Translate carries
the mismatches into `seen` and clears the log.

## Translate on screen only

Some games check their own text in code: a plugin compares a message, a
template, a plugin parameter or a line of its text file with the value it
expects. Load-time mode keeps labels original in memory, but the rest is
translated as it loads. In **draw-time mode** (`translation_mode =
"draw_time"`, or `--mode draw_time` on `translate`, `inject` and `launch`,
remembered as `"mode": "draw_time"` under `games`) the game's memory keeps every
original value, and every translation is applied where text reaches the
screen. It's a general compatibility mode with no game- or plugin-specific
rules.

It uses the same translation file, the same thin copy, the same Auto fix and
seen list, and the same plugin, installed with the parameter `mode` set to
`draw_time`.

On the game page, **Translate on screen only** in the **⋯** menu sits above
**Write translations into a game copy**; the two can't both be on. Ticking
one unticks the other, and while the game copy is on the on-screen choice is
greyed out ("Not used in a game copy"). Both unticked is load-time. They
share the game copy toggle's other reasons: the game is running, a job is
working on the game, an engine other than MV or MZ, or `translation_mode`
set in the settings file. Switching between load-time and on-screen only
rewrites only the plugin's `mode` in the working copy's `js/plugins.js`:
nothing is copied or rebuilt, and saves are untouched. **Play runs** on the
game page ends in *translated as it loads* or *translated on screen only*. Then the plugin:
- applies no operation: data files, `PluginManager`'s parameters and plugin
  text files stay exactly as the game ships them, and it adds no file hook;
- pairs each operation with the original it would replace, as each data
  file loads (`DataManager.onLoad`), plus the plugin parameters and plugin
  text files at startup, and every other data file in the background, one
  per frame. Nothing is changed by the pairing.

**The lookup table** is keyed by the original as it reaches the screen:
- a message block: the `401` lines of a `101`, joined with line breaks, as
  `Game_Message.allText` returns them; scrolling text the same with `405`
  lines;
- each choice of a `102`;
- every other changed string: descriptions, profiles, templates
  (`terms.messages`, skill and state messages), plugin parameters (including
  those inside JSON structs, and with `\n` as a line break), plugin text
  cells (unquoted), the value of each changed `<tag:value>` note tag, each
  line of a multi-line string with as many lines as its answer, and the
  string literals of Script commands (`355`/`655`, `111`, `122`) whose
  literal count didn't change;
- labels, as in load-time mode.

When one original has different answers at different locations, the
location the engine gives at display is used: the command list and index
of the message, scrolling text or choices the interpreter is showing
(`Game_Interpreter.command101`, `command105` and `setupChoices`). Without a
location, the most common answer is used. Each such original is logged once
(`ambiguous`, below) and goes to the local issue log as a
`draw-time-ambiguous` issue, with its first location and counts, never its
text.

**Where it applies,** always before layout, so wrapping and pages see the
answer:
- `Game_Message.allText`, `choices` and `speakerName` return the answer only
  inside the display context (the message windows, or another display
  path). Any other caller, including the game's own code, gets the original;
- the input of `convertEscapeCharacters`, then labels in its output, inside
  the display context only: help text and battle log lines are translated
  as their windows draw them;
- `Window_Base.drawText`, `Bitmap.drawText` and `PIXI.Text` (whole strings,
  templates and labels), and `CanvasRenderingContext2D.fillText` (whole
  known strings only).

A line that isn't a known whole string may be a template with its slots
filled: `%1` to `%9` match any text, and the line is swapped when every
slot's value is a known string or label (or holds no source-language
text). A skill or state message (`message1`–`message4`), which MV draws
after the subject's name, also matches with a name before it. Several lines
are matched as the longest known blocks first, then line by line.

The text-fit rules don't change: text fit measures the drawn answer as in
load-time mode.

**Live answers** pair everything again with the new file; windows on screen
are redrawn. Nothing in memory changes.

**The local log** has three more kinds of row in draw-time mode: `timing`
rows for pairing (with `rows`, the pairs found), `unpaired` (a command
list whose answer has different commands: nothing in it is paired, so what
it shows is left to Auto fix) and `ambiguous` (`file`, `at`, `answers`, `locations`). A `loaded` row
says `"mode": "draw_time"`.

**The game page** shows Inject's one-line notice under the action row while
the file is kept in the working copy because the game folder can't be
written.
