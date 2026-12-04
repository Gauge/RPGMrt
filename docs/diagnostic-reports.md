# Coverage diagnostic reports

**Status:** Tier 1 is implemented by **Run Diagnostics** in the game page's ▾ menu. Tier 2 remains a proposal.

**Goal:** a report that tells RPGMrt's developers *how* text escaped translation, without exposing the game. The report must be safe to share:
- with RPGMrt's developers (for games still in development);
- with AI agents working on RPGMrt;
- as a built-in "send a report" feature, so users can send reports without the developers ever holding sensitive game content.

## 1. Principles

1. **Report mechanisms, never content.** A field is allowed only if it can change a fix decision: which extractor, hook, validator or fit rule needs work. If no code change could depend on a field, it isn't collected.
2. **Classify on the user's machine.** RPGMrt already knows locally which text was missed and where it came from: the screen monitor, the language-ID ledger, and the extraction locations. The local side does the analysis. Only the classification leaves.
3. **Allowlist, not blocklist.** The report is a typed schema. Every string field is either:
   - from a fixed vocabulary that ships with RPGMrt (engine class and function names, event command codes, category names); or
   - a report-local identifier (`custom-plugin-1`).

   There is no free-text field anywhere.
4. **No hashes of game text.** Short strings can be recovered from unsalted hashes by guessing. Text is described by its shape, never hashed.
5. **The user sees exactly what leaves.** Run Diagnostics shows counts and reveals the resulting JSON in the system file manager. Sharing requires a separate decision by the user.
6. **Nothing is uploaded by RPGMrt.** CONTRIBUTING H1 forbids telemetry upload. The report is *saved to a file* that the user chooses to send. Automatic sending would need an explicit change to H1.

## 2. What the report contains (tier 1, the default)

### 2.1 Per missed string: a "miss record"

| Field | Example | Why it's useful |
|---|---|---|
| Route | `data`, `plugin-parameter`, `plugin-file`, `script-built`, `runtime-draw-only`, `comment-tag`, `csv`, `variable` | Tells you which extractor or hook is missing |
| Data location (route `data`) | `Map#.json events[].pages[].list[] code=357 param=args.*` (indices and file numbers removed) | Points to the exact extractor rule |
| Draw site | `Window_Base.drawText ← custom-window (extends Window_Selectable) ← custom-plugin-2` | Shows which draw hook and window type |
| Capture route | `bitmap`, `canvas`, `pixi-text`, `bitmap-font`, `dom`, `offscreen`, `window-title` | Points to the capture surface. Untranslated desktop titles are reported independently of on-screen coverage. |
| Engine frames | `rpg_windows.js: Window_Base.drawTextEx`, MV 1.6.2 | Engine names are public; reproducible on our side |
| Text shape | length bucket `41–120`; script `CJK`; 1 line; codes `\C \N`; composed: `text + number` | Covers fit, wrapping and composed-label cases |
| Template skeleton (composed strings only) | `‹T› ‹N›/‹N›` | Shows how text and values are glued, with no words |
| Outcome | `untranslated`, `partly translated`, `translated but not substituted`, `overflow` (category from the fitter) | Which stage failed |
| Count | the number of distinct strings with this exact record, bucketed: 1, 2–4, 5–16, 17–64, 65+ | Priority, without exact counts |

**Overflow at limits** counts text that still extends past its cell at the
font floor and the measured horizontal squeeze limit. The game clips that
text at the cell edge.

Identical records are merged. A report is a list of distinct mechanisms with bucketed counts, not a list of strings.

### 2.2 Plugins

- **Public plugins:** a name and version can be emitted only for a verified match against a shipped registry of release SHA-256 values. The registry remains open, so current reports use report-local identifiers for every custom file.
- **Everything else:** `custom-plugin-N`. N is assigned per report, so two reports can't be linked through it. Each custom plugin gets only:
  - a size bucket;
  - the engine prototype methods it overrides (from static analysis; the names are public);
  - which RPGMrt-relevant features it uses: draws text, reads CSV or JSON, defines plugin commands, uses comment tags.
- **The full plugin list is not included.** Only plugins that appear in a miss record are listed, plus the total plugin count, bucketed.

### 2.3 Errors and popups

- Error type and engine frames only.
- The message is turned into a template: numbers become `‹N›`, quoted strings `‹S›`, paths `‹P›`.
- Custom frames become `custom-plugin-N`.

### 2.4 Context

- **Engine:** MV or MZ, plus its version.
- **NW.js:** its version.
- **RPGMrt:** version and commit.
- **Pair:** the source and target language.
- **Game size, bucketed:** maps, events and database entries.
- **Coverage:** RPGMrt's own coverage %, rounded to 1%.
- **Machine:** the OS family only.
- **Launch:** whether the game ran headless or in a visible window and whether it used private namespaces or normal Play.

### 2.5 Never included

- Game text in any form: no originals, no translations, no hashes.
- Images, audio, screenshots.
- The game title, folder or file names (map file numbers are removed), plugin file names for custom plugins.
- Usernames, paths, hostnames, hardware serials or IDs.
- The exact plugin combination or exact counts. These fingerprint a game.

## 3. Tier 2 (separate opt-in, never the default)

Some escapes can't be fixed without seeing *how* a custom plugin builds its text. Tier 2 adds, for one miss record the user picks, the implicated custom function:
- every string literal replaced by `‹S›`;
- every identifier that isn't an engine or JavaScript name renamed (`f1`, `v2`);
- comments removed.

This keeps the shape of the code, without its words or names. It is offered per report, with its own preview. For in-development games it would simply not be used.

## 4. How we make sure it can't leak

1. **Canary test (gate).** A synthetic fixture game has unique canary strings in every place text can live:
   - database, maps and events;
   - plugin parameters, plugin source code, comments, CSV files and image names;
   - the title and folder names, error messages.

   The test builds a report and fails if any canary, or any 4-character piece of one, appears in the report file.
2. **Schema validator (gate).** Every string in the report must match the fixed vocabulary or the `custom-…` identifier pattern. Anything else fails the build.
3. **Re-identification test (periodic).** Give an AI agent the sample library's titles and tier-1 reports for them, and ask it to match reports to games. The target is no better than chance. If an identifying signal is found (for example one unusual public plugin), bucket or drop that field.
4. **Usefulness test (periodic).** Replay past real fixes against what a tier-1 report would have shown, and check whether the report pointed to the right fix:
   - an encryption key;
   - CSV dialogue;
   - menu IDs;
   - missed draw text;
   - the ExternMessage popup.

   Each field that never helps is a candidate for removal.

## 5. Running diagnostics

**Run Diagnostics** is available for RPG Maker MV and MZ. It clones the
current working copy for the selected language pair, creating a disposable
copy from the original when no working copy exists. Diagnostics use the
translations already present in that copy. An untranslated run checks for
crashes and counts observed source-language text without calculating a
translation coverage percentage. The screen monitor and boot guard write
detailed local evidence to the disposable copy during the run. RPGMrt removes
the copy after report creation.

The explorer's default game budget is twenty minutes. The game page shows
the current phase, elapsed time and remaining budget. **Stop** ends the game
and writes a partial report. A timeout or game failure can also produce a
partial report. Report files have `v: 1` and live under
`<app dir>/diagnostics/` as `YYYY-MM-DD-<12 hex digits>.json`.

Linux uses Bubblewrap for private network, mount, PID and IPC namespaces, a
read-only view of the host, and a private copy, display and audio environment.
Gamescope normally runs headless. When Gamescope is absent, a local X11
display can show the isolated game after the spoiler warning.

Valve's official Proton writes into its own install folder on every run
(`dist.lock`, steampipe fixups, the default prefix). The sandbox gives the
Proton install the launch uses a throwaway in-memory overlay
(`--overlay-src`/`--tmp-overlay` on the resolved folder), so those writes are
discarded and the host install stays read-only. This needs Bubblewrap 0.9 or
newer and a kernel that allows the overlay. Without it, a GE-Proton build
(which only reads its folder) runs as before, and Valve's Proton stops at once
with the reason and the remedy. The Proton folder is never bound read-write.

When the game exits before the explorer reaches a scene, or the sandbox
cannot start it, the report status is `failed-to-start` (`boot-timeout` when
the game hangs before its title screen). The game page and `rpgmrt diagnose`
then say the game did not start and show up to 20 error lines from the game's
output, such as a Proton traceback. Those lines stay on this computer: the
report file holds only the status, and `rpgmrt diagnose` exits with an error.

Windows runs the disposable copy in a visible window through normal Play,
without OS-enforced network or filesystem isolation. RPGMrt requests muted
audio for NW.js games. Some games can still play sound. RPGMrt sends nothing.
Closing the game window stops the run and saves a partial report.

Before a visible run, the warning explains that the game plays itself and
may show story content, menus and endings. Select **Don’t show this again**
and confirm to skip future warnings. **Settings → Playing games → Warn before
visible diagnostics** restores the prompt. Every Windows run is visible, so
the warning comes before each Windows run while that setting is on.

### 5.1 The local issue log

Every run also writes a folder next to its report, `<app dir>/diagnostics/<run>/`,
built from the same collected data as the report, so the two always agree:

- `issues.jsonl` (for agents) and `issues.md` (for people): one issue per
  mechanism and place, with its kind, severity, where it was seen (map, x and
  y, event, page, command, scene, window class, draw function), where its text
  comes from (data file and JSON path, plugin parameter, plugin file, script,
  runtime only), the source, shown and cached text, a mechanism fingerprint,
  the RPGMrt component that would fix it with a suggested regression test, a
  repro handle, a count and the first sighting.
- `run.json`: game, mode, seed, minutes, RPGMrt version, end status, the
  explorer's progress, dialogue coverage and the local reason lines.
- `feed.jsonl.gz`, `outcome.json` and in marker mode `marker-cache.json`: what
  the run recorded, so a newer RPGMrt can rebuild the log without playing again.

Play sessions with [Auto fix](live-translation.md#auto-fix) add to the same
work list: every runtime-only line Auto fix catches is appended to
`<app dir>/diagnostics/play/<game key>/issues.jsonl`, one `runtime-only`
issue per sighting in this schema (stamped `v: 1`), with the plugin that drew
it when the monitor could tell. A `not-redrawn` issue records an answer that
reached the live table while its text was on screen, in a draw TextFit could
not repaint (a window without `refresh`, or a plugin's own bitmap).

**These files contain game text. They stay in the local app home**: they are
never part of the shareable report and never go into the repository. Logs
from a developer's own games stay on that developer's machine.

The **fingerprint** hashes only the mechanism: kind, route, the data location
with indices removed (and only engine schema keys kept), the stock window
class or `custom-window`, the engine draw function, and the plugin identity (a
public plugin's registry name, otherwise `custom plugin` and the engine
methods it overrides). It holds no game text and no game-specific name, so the
same mechanism matches across games.

Issue kinds: `untranslated`, `partly-translated`, `translated-not-used`,
`runtime-only`, `not-redrawn` (play sessions only), `overflow`, `broken-code` (a control code drawn as text),
`wrong-language` (real mode: a used translation with source script beyond
names), `untranslated-title`, `crash`, `engine-error`, `asset-failed`, `stuck`
(the explorer could not move on: stalled interpreter, map budget, no first
map), `freeze` (the driver's freeze watchdog, the event loop cap, or a render
stall that never resumed) and `explorer-error`.

### 5.2 Modes and commands

- `rpgmrt diagnose <game> [--mode marker|real] [--driver play|sweep|play-then-sweep] [--minutes N] [--seed S]`
  - **Driver:** see §5.3.
  - **Marker mode** translates the disposable copy with the localhost fake
    marker translator (a port of the one the boot check and `tools/explore.sh`
    use: stable IDs, control codes and numbers kept, short labels stay short),
    in an isolated home inside the disposable directory. The user's cache and
    working copy never change. Anything drawn that is not a marker is a miss;
    only marked text counts as overflow.
  - **Real mode** checks the user's translated working copy, as before.
  - Defaults: **Run Diagnostics** and a single `rpgmrt diagnose <game>` use
    real mode when the game has a translation for the target, because that
    checks the user's own translation, and marker mode otherwise, because real
    mode would count every drawn line as missed. `--batch` uses marker mode:
    it needs no model, is repeatable and works for any game and language.
  - An explicit real-mode run on an untranslated game says so ("This game
    isn't translated yet…"), counts no missed text and logs no text issues;
    crashes, errors, freezes and stuck points are still logged.
- A run the engine ended (status `engine-failed` or `crashed`) always has a
  `crash` issue for the error that ended it, and counts as a crash in the
  summary, so the counts agree with the reason line.
- `rpgmrt diagnose --repro <issue-id>`: replays the issue's map (only that map
  stays in the disposable copy's map list; menus and common events still run)
  with today's explorer, the same mode and seed, 5 minutes by default, and
  says whether the same fingerprint appears at the same place.
- `rpgmrt diagnose --compare <run A> <run B>`: fixed, still there and new
  issues, matched by fingerprint and location; "No change" when nothing moved.
- `rpgmrt diagnose --batch <folder> --jobs N`: one run per MV/MZ game in the
  folder, then `batch.md` and `batch.json` in
  `<app dir>/diagnostics/batch-<date>-<id>/`. They rank mechanisms by the
  number of games affected, then by count, with the fingerprint, kind, route,
  fix route and an example issue id per game. **They contain no game text and
  no game names**: games are labelled "Sample Title A, B, …", and the mapping to
  folders stays in the local `games.json` beside them. The shareable tables
  replace private plugin names and custom data keys with fixed classifications
  while retaining the issue fingerprints for comparisons. RPGMrt refuses to
  write a batch file that would contain a game's title or folder name.
- `rpgmrt diagnose --rebuild <batch>` regenerates the batch and its run
  reports from their recorded inputs. If you move a batch, keep its run
  folders beside the batch folder.

### 5.3 The player

`--driver play-then-sweep` is the default, in the CLI and in **Run
Diagnostics**: play gets the first half of the run from New Game, then the
sweep takes the maps play never reached, so one report carries both the
in-context coverage and the breadth (the 1.0 default).
`--driver play` plays the whole run and ends when play gives up (status
`play-blocked`, no sweep behind it); `--driver sweep` is the content sweep
alone, as before. A `--repro` always uses the sweep, because it replays one
map.

- **Title:** the standard New Game command, or a direct start on custom
  titles that have no command window.
- **Walking:** the engine's click-to-move (`$gameTemp.setDestination`) and the
  player's own pathfinding, eight tiles at a time along a route the driver
  plans over the map's passability. If a plugin disables click-to-move, it
  falls back to the direction keys. Play never teleports.
- **Interaction:** next to an NPC or a door, it taps the direction key
  towards it (against a blocked tile, the engine turns the player) and presses
  OK through `Input`. Touch events and below-the-player events are stepped
  onto. Autorun and parallel events run as authored.
- **Order on a map:** events not interacted with yet whose current page does
  something, nearest by path first; then exits, ranked by the map graph. The
  graph comes from every Transfer Player command, including variable
  transfers resolved from constant Control Variables. A map counts as
  unfinished again after switches change.
- **Messages and choices:** each page advances after the monitor has captured
  it. Choices are picked by seed, and each pick is recorded
  (`explore-choice`).
- **Checkpoints:** the engine's own save contents (`DataManager.makeSaveContents`,
  after `$gameSystem.onBeforeSave` as a real save does), taken on each new map
  and before each choice. The latest twelve stay in memory, and the latest map
  checkpoint goes to `rpgmrt-play-state.json` in the disposable copy. A game
  over or a return to the title restores the last map checkpoint and takes
  another branch at the choice that led there. After a freeze, the watchdog
  restart resumes from this checkpoint and skips the event that froze.
- **Battles:** auto-battle as before, with a minimal HP floor (a quarter of
  max HP, dead members revived) in the disposable copy only.
- **Stuck:** with no new text, no new interaction and no new map for 60
  seconds (15 seconds when there is nothing to do; at once when an autorun
  never waits or the same choice repeats eight times), it logs `stuck` with
  the map, x and y and a reason: no reachable targets, path blocked, or
  waiting on an unknown condition. Then it escalates: retry the remaining
  reachable targets; restore the checkpoint before the last choice and take
  another branch; jump to an unvisited map at an entrance taken from transfer
  data; finally hand over to the sweep. Text seen after a jump is labelled
  out of context.
- **Speed:** play runs three engine updates per rendered frame (MV's fixed
  update step, MZ's repeat count), so walking, waits and cutscenes cost a third
  of the time. Every update still goes through the engine.
- **Budget:** with the default driver, play gets half the run. The sweep then
  runs on the maps play never reached, and its findings are out of context.
  With `--driver play` alone, play gets the whole run.

Each issue's `seen.context` says `in-context` (seen in play) or
`out-of-context` (after a jump, or in the sweep). `run.json` adds maps
reached in play, maps reached after a jump, events interacted with, stuck,
jumps, restores, choices, and dialogue lines seen in context. The batch
tables show the same per game, and count each mechanism's in-context issues.

The P2 classifier also:

- treats a whole-line match to an asset name (a sound or image file name) as
  no data match, and files short lines (up to two words and twelve characters)
  that match unrelated data under their own `short-match` stage, instead of
  `not-extracted`;
- groups language and platform variants of one release by a text-free data
  fingerprint (map sizes, event places, database lengths), so "games affected"
  counts each release once (`runs_affected` keeps the raw count);
- gives a menu or other non-map scene's draw no map or position. Only draws on
  the map scene take the player's place.

## 6. Decisions

- **No automatic sending, ever** (2026-11-24). RPGMrt is standalone and never phones home (H1 stays as it is). The report is a file; the user decides whether to share it.
- The Windows visible fallback and the spoiler warning (2026-11-24) are described in §5.

## 7. Open questions

- Who keeps the public-plugin registry, and how is it updated?
- Is tier 2 wanted at all?
- How long would reports be kept?
