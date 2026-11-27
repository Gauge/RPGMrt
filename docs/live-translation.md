# Play while translating

The game page has two buttons, **▶ Play** and **Translate ▾**. The filled
one is the next step. While **Translate** runs it becomes **Stop**, and
**Play** stays available. While the game runs, **Play** becomes **Close
game**. You can also start **Translate** while the game's working copy is
running. The ▾ menu holds **Translate everything again** and **Run
Diagnostics**.
**Stop** finishes the current translation batch and keeps the answers it
accepted. The game continues running.

## Switching models

One model does everything: the model selected under **Translator** does
Translate, [Auto fix](#auto-fix) and the editor's Improve (owner,
2026-11-27). You can choose another model at any time, even while
Translate or Auto fix runs:

- **Translate** lets the request or batch in flight finish on the old model.
  For a Self Host model it then stops the old server, starts the new one and
  continues with the remaining lines. A Local or External connection takes
  over on the next batch with no server work. Lines already translated are
  not asked again, and the cache records which model answered each line.
- **Auto fix** uses the new model from its next batch.
- The game page and its progress bar read **Switching to &lt;model&gt;…**
  until the new model is connected.
- Self Host runs one model at a time: a switch never leaves two servers
  running.
- If the new model cannot start, Translate stops its server and pauses
  with the reason: *"Paused: &lt;model&gt; could not translate (…). Choose
  another model in Translator to continue, or press Stop."* Choosing a model
  continues the same run; **Stop** ends it and keeps every answer so far.

Choosing a model while other work runs (a download, a test, the editor)
waits for that work, as before.

**Play** is also where a launch tells you what it is doing (owner,
2026-11-26). Nothing opens as a panel while a game starts: the button itself
reads **Copying…** — with **N%** once there is anything to count —
while the working copy is built or refreshed, **Starting…** while the game
comes up, and **Close game** once it is running. It keeps its own width and
truncates instead of pushing the rest of the row along. An error says so
under the action row, the way every job's error does. The two tiles at the end
of the stats strip, **Auto fixed** and **Queued**, are described with
[Auto fix](#auto-fix).

For RPG Maker MV and MZ, Translate works in rough play order, so the start
of the game is ready first:
1. names, menus, system terms and the database;
2. common events;
3. maps reached from the start map by Transfer Player commands with a fixed
   map number, nearest first;
4. every other map, by map number.

Transfers chosen by a variable, a plugin or a script are not followed, so
those maps come in the last group. If the game's `System.json` or a map it
leads to cannot be read, Translate keeps the file order. Untranslated lines
show in the original language until their answer arrives.

While you play, Translate follows the game. Between batches it moves
forward:
1. the scenes of the map you most recently entered;
2. the maps that map leads to by Transfer Player commands with a fixed map
   number;
3. the whole scene of any extracted line the game showed untranslated, most
   recent first;
4. then everything else, in the play order above.

Names, labels and queued lines still go first. Only the order changes:
every batch is the same request it would have been, and a batch never moves
ahead of a batch whose answers its prompt uses. The log shows a line such
as `Playing: entered map 3; 12 batches moved forward`. Text that only a
script builds while the game runs is not affected.

The plugin picks up new answers every 2.5 seconds. Text drawn after that
uses them. Text already on screen is redrawn after the poll that brings
its answer, without the player pressing anything:
- **The message window.** The page the player is on is drawn again in the
  answer on the open window, with TextFit fitting, through the engine's own
  character drawing. The message is not started again, so plugins hooked on
  its start (a backlog, a voice) do not run twice. It keeps its face, name
  box, pause and input state: no wait or sound effect is replayed and no page
  is skipped. A page still typing out is redrawn when it reaches its pause
  or its end. A choice list or number input that is already open stays open.
  Only a page whose escape codes are all the engine's own display codes is
  redrawn (`\C \I \V \N \P \G \{ \} \\ \. \| \! \> \< \^`, and
  `\PX \PY \FS`). A page with any other code, which a plugin may give an
  effect such as a sound, a picture or a switch, keeps its text until the
  game draws it again and is reported like the cases below.
- **Other windows** (menus, help, status, choice lists, name boxes, plugin
  windows): a visible window whose own recorded draws now have a different
  answer is refreshed through the window's `refresh`. A choice list is placed
  again first, so a longer answer gets the wider box. Nothing else is
  refreshed.
- **Plugin labels** (PIXI text) are assigned again and show the answer.
- **What cannot be redrawn:** a window without `refresh`, or a bitmap a
  plugin painted directly. These keep the old text until the game draws them
  again. While Auto fix is on, each is recorded as a `not-redrawn` issue in
  the local issue log (see [Auto fix](#auto-fix)).

The running game's data files, variables, switches and message queues stay
as they were at launch.

After translation, the game page waits for the working copy to close before
applying the cache to the data files. The next launch then loads the
translations from those files. The live table stays in the copy until the
update succeeds. If applying fails, **Retry** applies the saved answers
again. If RPGMrt closes before it can apply them, run **Translate** again
after the game closes. Accepted answers are already in the cache.

## Auto fix

**Auto fix** sits beside **Translate** on the game page. While you play, it
translates the untranslated text you see, plus the rest of the same area, and
swaps the answers in live.

**What it watches.** Auto fix needs the screen monitor and turns it on for
the play session. It reads two signals:
- the plugin's `line` and `map` rows (see [Game events](#game-events)), which
  are written for the whole play session while Auto fix is on;
- runtime-only text from the monitor: source-language text drawn that matches
  no extracted line, such as plugin text or text a script builds.

**What it queues,** each line once per play session:
- the line itself;
- then the untranslated text in its area: on a map, the map's events plus the
  common events they call; on a menu or other scene, that scene's database
  entries (for example every item in the item menu);
- on entering a map, that map's untranslated lines, before anything is seen.

**Ready before you need it.** With a Self Host translator, the model
starts loading in the background as soon as the game launches, when this PC
can run the game and the model together (the same rule as the default
below). On the desktop RTX 5080 Index-Translate 2B is ready about 20 s after
launch, usually before the first map.

**How it translates.** One background job at a time, in batches of about two
seconds or eight lines, with the selected model. Lines that failed before (a
partial or unusable answer in the cache, or a recorded failure) are asked
again with it too; choosing a larger model helps those. Every answer passes
the normal checks. While **Translate** runs, Auto fix moves
what you see, and the rest of that map or menu, to the front of Translate's
queue instead; runtime-only lines wait until Translate ends.

**How answers reach the screen.** Extracted lines go to the live table and
are built into the data files when the game closes, as above. Runtime-only
lines become live [backstop](text-fit.md#runtime-backstop) rows (exact, or a
pattern with number or code slots), so the draw switches within one poll. At
the next inject they are written into the working copy's backstop table.
Text that is already on screen when its answer arrives is redrawn as
described at the top of this page.

**What you see.** There is no Auto fix panel: the last
two tiles under the action row carry the numbers. **Queued** is the lines
waiting right now, so it lives while the game runs and is 0 at other times;
**Auto fixed** is every line Auto fix has fixed for this game and language
pair, which survives restarting RPGMrt and resets with **Clear translations**.
Hovering **Auto fixed** splits the current or last session out of that total,
with what it couldn't do: *"This session: 27 fixed, 2 couldn't · Total:
132"*. Lines it couldn't fix count in neither tile. Activity has an entry for
each batch and, when the game closes, one **Auto fix session ended** entry
that lists every line it couldn't translate; **Translate** asks about those
lines again, and the [editor](editor.md) can fix them by hand. Every runtime-only line it catches is recorded, with the plugin
that drew it, in the local issue log
`<app dir>/diagnostics/play/<game key>/issues.jsonl` (the
[diagnostics](diagnostic-reports.md) `issues.jsonl` schema, kind
`runtime-only`). An answer that arrived for a draw the plugin could not
redraw is recorded there too, kind `not-redrawn`, with the window class or
`bitmap`. That log holds game text and stays on this PC.

**When it is on.** Each game remembers its own choice. A game without a
choice starts with Auto fix on once it has any translation, following
**Settings → Playing games → Auto fix by default**. On a PC in the low
hardware tier (no
dedicated GPU, or one with up to 4 GB) with a Self Host translator, it starts
off with an explanation: such a PC can't run the game and the model together.
Untranslated text you see is then only queued for the next Translate.

## Live table format

`rpgmrt-live.jsonl` sits beside the working copy's `.rpgmrt-source` marker,
including for games with a `www/` layout. RPGMrt flushes accepted
answers to the cache before appending and flushing the batch's live rows.
The format contains the answers eligible for runtime substitution. An
[Improve](improve.md) suggestion accepted in the editor or applied by
`rpgmrt improve --apply` is also published while the game runs, unless
another line in the same scene shares its wording.
Scene-specific differences take effect through data injection, which can
tell those locations apart.

Each UTF-8 line is one JSON object stamped `"v": 1`. Its single row is
a `rich` exact pair or an `exact`, `pattern`, or `numeric` pair in the shapes
defined by the [runtime backstop](text-fit.md#runtime-backstop).

```jsonl
{"v":1,"exact":["Take the lantern.","Prenez la lanterne."]}
{"v":1,"rich":["\\C[2]\\N[1] is here.","\\C[2]\\N[1] est ici."]}
{"v":1,"pattern":[["Found ",0," keys."],["Clés trouvées : ",0,"."]]}
{"v":1,"numeric":[["Paintings found ",0," / ",1,""],["Tableaux trouvés ",0," sur ",1,""]]}
```

For Show Text, the renderer matches each raw command 401 line and joins
the display lines before escape conversion. For Show Choices, it
matches each raw choice label when sizing and drawing the choices. The
rich mapping preserves control codes and line boundaries, and the engine
resolves actor names and variables at display time. A page with a rich
match applies that answer once, then lets the engine convert it. A
pattern can also have an exact row when the text is eligible for both.
Rows carry only the text being substituted and its answer, including the
literal parts and slot references needed for patterns. Later rows for the
same exact source or pattern replace the earlier mapping. The plugin reads
only appended bytes. It holds an incomplete row until the next poll, and
if a row is malformed or has an unknown version it logs one boot diagnostic
and stops reloading for that play session. Previously loaded translations
stay available.

The live file is derived from the cache. RPGMrt removes it after successful
GUI injection so it cannot reapply older answers over reviewed lines or a
later run.

## Game events

`rpgmrt-events.jsonl` sits beside the live table. RPGMrt creates it empty
when Translate starts with the game's working copy and removes it when
Translate ends. With Auto fix on, it exists for the whole play session
instead: RPGMrt creates it when the game starts and removes it when the game
closes, unless a Translate is still running. The TranslatorTextFit plugin appends to it only while it
exists, and checks for it every 2.5 seconds. Each UTF-8 line is one JSON
object stamped `"v": 1`:

```jsonl
{"v":1,"map":3}
{"v":1,"line":"扉を開けた。"}
{"v":1,"stale":"古い地図","draw":"window Window_TreasureHud"}
```

The plugin writes a `map` row when a map finishes loading, and for the
current map when a session starts. It writes a `line` row for each Show
Text line or choice that has no live answer, once per session. It writes a
`stale` row, once per text and session, when a live answer arrived for text
on screen that it could not redraw; `draw` is `window <class>`, `bitmap`, or
the PIXI route. Auto fix records each as a `not-redrawn` issue. Rows are
written at most every 2.5 seconds, except map rows, and the plugin stops
when the file passes 1 MiB. It reads nothing else from the game and makes
no network requests.

Translate reads only new bytes, between batches. It ignores rows that are
malformed, have an unknown version, or name a map or line with nothing left
to translate. It holds an incomplete last row until the plugin finishes it.
If the file is missing or unreadable, Translate keeps its order. Translate
from the command line has no game session and is unchanged.
