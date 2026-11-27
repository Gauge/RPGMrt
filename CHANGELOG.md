# Changelog

Every build handed to anyone, including the developers' own machines, has its own
version number and an entry here (CONTRIBUTING I8). Versions follow semantic
versioning. Before 1.0, the minor number goes up when a build adds features
and the patch number goes up for a fixes-only build. The app shows the
version and the commit it was built from (`rpgmrt --version`, and the status
bar).

## Unreleased

### Fixed
- `rpgmrt scan` on Windows shows the game folder without the `\\?\` prefix.

## 1.0.0 — 2026-11-27

RPGMrt 1.0 is the first release. It is tuned for **Japanese → English**. Other language pairs work;
their models and prompts are tuned in later versions.

### Added
- **A new app icon,** the "tome of tongues", shown in the app window, the taskbar, Windows Explorer and Linux app menus.
- **Auto fix.** A toggle beside Translate on the game page. While you play,
  it notices text still shown in the original language and translates it,
  together with the rest of that map or menu. The answers appear on screen
  a few seconds later, including on a message you have stopped on. Lines
  that failed before are retried with your model. With a local
  model, the model starts loading when the game launches, so the first fix
  comes quickly. Two tiles on the game page count what it did: **Auto
  fixed** (every line it fixed for this game, kept across restarts; hover
  it for this session, including what it couldn't fix) and **Queued** (what
  it is working on right now). Activity lists the lines it couldn't
  translate.
- **Play has its own button,** next to Translate, so you can play while a
  translation runs. The button shows what it is doing (**Copying… 42%**,
  **Starting…**) and becomes **Close game** while the game runs.
- **Translate during play.** The map you walk into is translated next,
  followed by the maps it leads to, and any line you see untranslated moves
  its scene to the front.
- **One model for everything, switchable at any time.** The model you
  select under **Translator** does Translate, Auto fix and the editor's
  Improve. RPGMrt shows how fast each model runs on your PC and never picks
  or swaps one for you. You can switch models even while translating: the
  requests in flight finish, the new model starts (**Switching to
  <model>…**), and Translate carries on without redoing finished lines.
  Lines Translate couldn't do are asked again on the next Translate; switch
  to a larger model first if you like.
- **Faster translation on Self Host.** Small scenes and single lines share
  requests with their neighbours, in order, and Index-Translate 2B runs up to
  four requests at once when graphics memory allows (one when it runs low,
  for example while a game shares the GPU). Activity shows how many requests
  are in flight.
- **Plugin text prepared in advance.** After the game data, Translate
  prepares the text drawn by the game's plugins and scripts ("Preparing
  plugin text"). It never edits that code; the finished text is swapped in
  when it is drawn.
- **System check and install guide.** On first start, RPGMrt checks for the
  software it needs (Proton, gamescope and Bubblewrap on Linux; the Visual
  C++ runtime, GPU drivers and disk space on Windows) and links each missing
  item to a built-in install guide that works offline. The same check is in
  **Settings → System check**.
- **Run Diagnostics** keeps a local issue log for each run that says what
  went wrong and where. Runs default to 20 minutes. The command line can
  also replay one issue, compare two runs and check a whole folder. By
  default a run plays from New Game like a player for the first half, then
  sweeps the maps it didn't reach.
- **Windows:** typing `rpgmrt` in a terminal now runs `rpgmrt.com`, a
  console launcher that waits for the command and returns its exit code.
  Double-clicking `rpgmrt.exe` opens only the window.
- The Library recognises RPG Maker MV and MZ games packed in a `package.nw`
  folder, and names the engine of folders it can't translate (for example
  "Unity — not supported").

### Changed
- **Active Translation Monitoring** and **Auto fix by default** are in
  **Settings → Playing games**.
- **Windows:** RPGMrt's data lives in `%LOCALAPPDATA%\RPGMrt`. The Visual
  C++ runtime the local model server needs is set up with it; without
  internet, RPGMrt explains how to install it from another PC.
- A game moves to **Translated** as soon as you press Translate, with its
  progress shown, and its translated title replaces the original in the
  list. Library rows are text only.
- The name-entry screen's commands are shown in English (**Page** and
  **OK**) in Japanese games played in English.
- **Translation packs** include plugin and script text, so importing a pack
  gives the same result as the original translation.
- Every file RPGMrt saves carries a format version, and older files still
  load.

### Removed
- **"Improve text on screen"** and its F8 key. Auto fix covers what it was
  for. The editor's Improve stays.

### Fixed
- **Translated text fits message windows that plugins enlarge.** Some games make the
  message window's drawing area wider than the part the frame shows (for
  example with the NRP_MessageWindow plugin). Long answers then wrapped to
  the wider area and their last letters ran past the right edge, also on
  centred lines. Messages now wrap and shrink to the area you can see, the
  same way for a page redrawn when its answer arrives and for a page shown
  later.
- The Translate log said "Improve: re-asking …" when you translate
  everything again; it now says "Translating again: …".
- Translation no longer changes how a game behaves: item names that a
  game's script compares stay as they are in the game files (menus still
  show them translated), and plugin settings that name a font, a file or an
  identifier are left alone.
- **Windows:** RPGMrt's window no longer reopens tiny after it was closed
  while minimised, and a Visual C++ runtime file that went missing is put
  back automatically.
- Text fits its window everywhere: windows that never shrank text now do,
  and message pages with their own font size and position fit too, down to
  8 px and never shortened.
- Games that crashed at startup with a "Decryption error", because a file
  name wrote a Japanese character differently, now start.
- **Windows:** the window opens on PCs without a graphics driver (it uses
  Windows' built-in renderer), and no empty console window appears. A game
  that hands off to a launcher is tracked until everything it started has
  closed, and **Close game** closes them all. RPGMrt picks the right
  program in games with several, and says so when it can't tell. The Steam
  library is found from the registry, a `config.json` saved by Notepad or
  PowerShell is read, and paths no longer show a `\\?\` prefix.
- **Linux:** Windows builds played through Proton in gamescope fill the
  window without a Windows title bar. Without gamescope or Proton, Play
  starts a normal window or says what is missing instead of failing.
- The game window's title is translated wherever it comes from.
- A Turkish game is no longer detected as Spanish.
- **Run Diagnostics** works with Valve's Proton, starts a new game on custom
  title screens, restarts and carries on after a freeze, says in plain words
  why a run ended early, no longer stops early on games whose maps start
  their own events, and no longer reports text that was shown translated as
  missed.

- An RPG Maker MV game page no longer shows "Game popups and warnings"
  with warnings from RPGMrt's own plugins after every play.
- `rpgmrt system-check` points to the install guide that ships beside the
  program.
- **Windows:** `rpgmrt.exe` carries its name, version and copyright
  (Properties → Details), and the taskbar names the app "RPGMrt".

### Known limits
- Run Diagnostics: on some games, the sweep that follows the play phase
  can fail and leave the rest of the run unswept. The run still produces a
  report.
- Windows is verified in a Windows 11 virtual machine without a GPU. Local
  models on CUDA or Vulkan and RPG Maker MZ games have not been tested on
  real Windows hardware.

## 1.0.0-rc.1 — 2026-11-27

Release candidate for 1.0.0. Its changes are listed under 1.0.0 above.

## 0.18.0 — 2026-11-27

### Changed
- **Game page:** the tiles now show **Auto fixed** (lines Auto fix has
  translated for this game, kept across sessions) and **Queued** (lines
  waiting for Auto fix right now). They replace "On-screen coverage" and
  "Needs attention".
- **Play button:** while a game starts, the button itself shows the
  progress ("Copying… 42%", then "Starting…"), instead of a separate
  Launching panel.
- **Library:** rows are text only, without the coloured icons.

### Fixed
- Some games compare item or other database names inside their event
  scripts. Translating those names stopped the game's own checks from
  matching. Those names now stay as they are in the game files and are still
  shown in English on screen.
- Font names in plugin settings are no longer translated, so the game's
  fonts keep working.
- A message page using font-size codes now shrinks to fit its window.
- **Translation packs** now include plugin and script text, so importing a
  pack gives the same result as the original.
- Every file RPGMrt saves now carries a format version, and older files
  still load.
- A Turkish game is no longer detected as Spanish.
- **Run diagnostics** no longer stops early on games whose maps start their
  own events.
- **Windows:**
  - RPGMrt now opens on PCs without OpenGL, such as virtual machines and
    PCs without a vendor graphics driver. If it still can't open, a message
    explains why, instead of nothing happening.
  - There's no stray console window.
  - The default games folder comes from Steam.
  - Settings files saved by Notepad load.
  - If the Visual C++ runtime can't be set up automatically, for example
    without internet, RPGMrt asks you to install Microsoft's Visual C++
    Redistributable and links to it.

## 0.17.1 — 2026-11-27

### Fixed
- **Auto fix** now switches text that is already on screen. Before, a
  message you had stopped on stayed in the original language until the game
  drew it again, and only later lines appeared in English. The message page
  is redrawn in place: no sound replays, choices stay open, and plugins'
  message logs and voices aren't triggered again. A page containing a
  plugin's own effect code is left as drawn and noted in the local issue log
  instead.
- Auto fix no longer refreshes the Library after every batch.
- **Run diagnostics** reads message pages drawn in proportional fonts as
  whole lines, and no longer reports translations that were shown on screen
  as lost.

## 0.17.0 — 2026-11-27

### Added
- **Auto fix.** A toggle on the game page that replaces "Improve text on
  screen". While you play, it notices text still shown in the original
  language and translates it, along with the rest of that map or menu. The
  answers switch in on screen a few seconds later. Lines that failed before
  are retried with your Improve model. Text drawn by plugins or scripts,
  which can't be written into the game files, is swapped in on screen
  through a lookup table. The model starts loading when the game launches,
  so the first fix comes quickly.
- **Play has its own button,** next to Translate, so you can play while a
  translation runs. While the game runs, the button becomes **Close game**.
- **Plugin text prepared in advance.** After the game data, Translate
  prepares the text in the game's plugins and scripts ("Preparing plugin
  text"). It never edits that code; it only swaps the finished text in at
  the moment it's drawn.
- **System check.** On first start, RPGMrt checks for the software it needs.
  On Linux that's Proton, gamescope and Bubblewrap; on Windows, free disk
  space and GPU drivers. If something is missing, a popup links to a built-in
  install guide that works offline. The same check is in **Settings → System
  check**.
- **Run diagnostics** keeps a local issue log for each run (`issues.md` and
  `issues.jsonl`, kept only on this PC): what went wrong, where, and which
  part of RPGMrt would fix it. Runs default to 20 minutes. Untranslated games
  are checked with placeholder text, so no model is needed. The command line
  adds `--repro`, `--compare`, `--batch` and an opt-in `--driver play` that
  walks through the game like a player.

### Changed
- "Measure coverage" is now **Active Translation Monitoring**, in
  **Settings → Playing games**, next to **Auto fix by default**.
- **Windows:** RPGMrt's data and working copies now live in
  `%LOCALAPPDATA%\RPGMrt`. They're moved there from the old roaming folder on
  first start, and checked before the old copy is removed. The Microsoft
  Visual C++ runtime the model server needs now comes with it, so there's
  nothing extra to install.

### Removed
- **"Improve text on screen"** and its F8 key. Auto fix covers what it was
  for. The Improve model setting stays: finishing and Auto fix use it.

### Fixed
- The game window's title is now translated wherever it comes from
  (`System.json`, `package.json` and the launch page).
- **Windows:** a game that hands off to a launcher or a second program is
  now tracked until everything it started has closed. **Stop game** closes
  them all.
- RPGMrt picks the right program to start in games with several. If it
  can't tell, it says so instead of guessing.
- Without gamescope, the gamescope setting is unavailable, and games start
  without it instead of failing. Without Proton, Play explains what's missing
  for Windows-build games.

## 0.16.1 — 2026-11-25

### Fixed
- Some games crashed at startup with a "Decryption error" because they
  couldn't find one of their own picture or sound files. The file's name
  wrote a Japanese character differently from how the game asked for it (it
  looks identical, but the computer treats it as a different name). This
  can happen when a game is unpacked with certain tools. RPGMrt's copy of the
  game now holds both forms of such names. The original game folder is not
  changed.
- **Run diagnostics:**
  - On games with their own title or splash screen, it now starts a new game
    directly instead of giving up at the title.
  - When a game freezes, it now restarts the game, skips the map where the
    freeze happened and carries on. Before, it waited 10 minutes and stopped.
  - When a run ends early, it now says why in plain words and how far it got
    (menus done, maps explored).

## 0.16.0 — 2026-11-25

### Added
- **Translate during play** (RPG Maker MV and MZ). With **Play while
  translating**, the map you walk into comes next in the queue, followed by
  the maps it connects to. Any line that shows up untranslated on screen
  moves its scene to the front too. Only the order changes; the translations
  themselves are the same.
- **Improve model.** In **Translator**, choose the model that Improve uses;
  RPGMrt shows how fast each one runs on this PC and never picks one for you.
  At the end of Translate, lines that were left untranslated or incomplete
  are retried with that model, using the same checks, and filled in when
  they pass. A change to a line that already has a translation always stays
  a suggestion. **Improve text on screen** and the editor's Improve use the
  same model to judge. If no Improve model is chosen, or it's the same model
  that translated the game, Translate asks you to choose a different one.
- **Library list.**
  - A game moves to **Translated** as soon as you press Translate, even
    before it's finished. It shows its progress there (for example "62% ·
    3,100 of 5,000 lines"), most recent first. It goes back to **Not
    translated** only when you use **Clear translations**.
  - The game's title is translated first, and the translated title replaces
    the original in the list and on the game page right away. Hover over it
    to see the original.
  - RPG Maker MV and MZ games whose files sit in a `package.nw` folder are
    now recognised and translated like any other game.
  - Folders RPGMrt can't translate now say which engine they use, for example
    "Unity — not supported", or "Not a game".

### Fixed
- Windows builds played through Proton inside gamescope showed a Windows
  title bar at the top, and the bottom of the game was cut off. The game now
  fills the gamescope window. Play without gamescope is unchanged.
- **Run diagnostics** did nothing useful with Valve's Proton (for example
  Proton 10.0). The game never started, and the report looked clean. It now
  runs with Valve's Proton. If a game can't start, the report says so and
  shows the error.
- **Run diagnostics** reported text running off the bottom of message
  windows in games that use YEP Message Core's word wrap. That text was never
  cut off; the report no longer counts it.

## 0.15.1 — 2026-11-25

### Fixed
- In some RPG Maker MZ games, RPGMrt translated plugin-command settings that
  are really names, such as a font name or the first part of a picture file
  name. That could break the feature that used them. These values are now
  left alone: single-word identifiers, values the plugin's own settings refer
  to, and names that match picture files.
- Some windows never shrank translated text to fit, so long lines could run
  past the window edge. They now fit like every other window: shrinking to
  8 px at the smallest, then squeezing only as far as stays readable, never
  shortening the text.

## 0.15.0 — 2026-11-25

### Added
- **Bring your own model.** In **Translator → Self Host → Your models**, add a
  GGUF model file of your own (or use `rpgmrt models add`). RPGMrt checks
  that it loads, reads what kind of model it is, and labels it:
  **RPGMrt-tested** (it's exactly one of the catalogue models, so it uses
  those tested settings), **based on <model>** (another file of a catalogue
  model, using that model's settings), or **not tested by RPGMrt** (a safe
  general setup). Try it on your language pair with **Test** before relying
  on it. Nothing is downloaded or sent anywhere to recognise it.
- **Translation follows the game's flow** (RPG Maker MV and MZ): menus and the
  database come first, then common events, then maps starting from where the
  game begins. With **Play while translating**, the opening of a game is
  ready sooner. Games that move the player in unusual ways simply finish in
  the usual order.
- A **Getting started** guide, and a **Privacy** section in the README.

### Changed
- **The first-run model choice now fits your PC.** PCs without a dedicated
  graphics card, with built-in graphics, or with 6 GB of graphics memory or
  less get Index-Translate 2B; Index-Translate 9B is suggested from 8 GB of
  dedicated graphics memory. Before, a PC without a suitable graphics card
  could be offered the 9B, which takes hours on the processor.
- RPGMrt 1.0 is tuned for Japanese → English. Other language pairs keep
  working and are tuned in later versions.

### Fixed
- Lines with control codes (colours, pauses, icons) that a small model
  garbled were left untranslated more often than necessary. RPGMrt now
  repairs an obviously garbled code marker when the fix is certain, and
  retries the line in two safer ways before giving up. With the small models
  this roughly halves the lines left untranslated; lines that already
  translated are unchanged. About 1–2% of such lines can still stay
  untranslated with the small models (never with a broken code).
- `rpgmrt translate --lang` help now describes how the language is detected.

## 0.14.3 — 2026-11-24

### Fixed
- A line the model handed back untranslated could be saved as "kept
  unchanged" (as if it were a name or sound effect), counted as done and
  never retried, so whole untranslated sentences could stay in the game.
  RPGMrt now only keeps a line unchanged when nothing translatable remains:
  names or terms on the keep list, codes, numbers, short repeated sounds,
  or text already in the target language. Other unchanged lines are
  retried, and show as untranslated in the editor until they succeed.
  Lines kept this way by mistake are retried on the next Translate; lines
  you kept or reviewed yourself are left alone.

## 0.14.2 — 2026-11-24

### Fixed
- Some translations ended in leftover pieces of the request format, such
  as a stray `]`, `]]} else: {`, or invisible zero-width characters, and
  were accepted. They are now rejected and translated again. About 1 in 100
  saved translations in our sample games had one; yours are redone
  automatically on the next Translate (lines you reviewed are left alone).

## 0.14.1 — 2026-11-24

### Fixed
- More text is found and translated:
  - text that a plugin reads from multi-line event comments and draws on
    screen (only where the plugin is shown to display it);
  - capitalised labels and passages (common in German, and in title-case
    menus) that the language check used to skip; names stay protected;
  - the engine's own load-error messages (heading, Retry), keeping the file
    path exactly as it is.
- Plugin text codes made only of letters (such as YEP's `\fb`) followed
  directly by a translated word: translations are no longer rejected for
  plugins known to read these codes safely. For plugins that would misread
  them, RPGMrt adds one space after the code, and the editor shows where.

## 0.14.0 — 2026-11-24

### Changed
- **Text fitting.** Translated text wraps where the game allows, then
  shrinks to an 8 px minimum by default (was 12 px). Change it under
  **Settings → Playing games → Smallest font size**. RPGMrt always shrinks
  before squeezing letters narrower, and only squeezes as far as stays
  readable for that size and script (measured; managed automatically). Text
  that still doesn't fit is cut at the box edge, never shortened, and Run
  Diagnostics reports it as "overflow at limits".
- **Name box.** A longer translated speaker name can widen the standard name
  box above the message window (RPG Maker MZ, or YEP Message Core) up to the
  message window's width, keeping its position. Games whose plugins control
  that box are left alone. No other part of a game's layout is resized.
- **Speakers.** A speaker is now only taken from clear evidence (a name box,
  an explicit name, or a face that belongs to one character). Where a game
  reuses faces or moves portraits by script, the speaker is left unknown
  rather than guessed wrongly, which gives the translator better context.

### Fixed
- Speaker names inside YEP Message Core name boxes (`\n<Name>`) were never
  translated; they now are, consistently with the character list.
- More on-screen text is found and translated: text that plugins draw
  directly on a canvas, with Pixi text or bitmap fonts, or in HTML overlays
  is now seen by the screen monitor and, where safe, replaced as it's drawn.
  The window title is tracked separately.
- A rejected API key on a Local or External connection now says so clearly.

## 0.13.0 — 2026-11-24

### Added
- **Run Diagnostics** (game page ▾ menu, RPG Maker MV and MZ). RPGMrt plays
  a throwaway copy of the game by itself, hidden, silent and offline on
  Linux, and writes a report of crashes, missed text and text that doesn't
  fit. The report contains no text from the game, no title and no file
  paths, so it is safe to share; RPGMrt never sends it anywhere. When it's
  done, a link opens the folder with the report selected. Where a hidden run
  isn't possible (Windows), the game runs in a normal window after a spoiler
  warning, which can be turned off ("Don't show this again", and a switch in
  Settings → Playing games).
- The ▾ menu lists Play, Translate, Translate everything again and Run
  Diagnostics, in that order.

### Fixed
- **Playing while translating:** dialogue with colour, name or other control
  codes now switches to the translation as soon as it's ready. Before, only
  lines without codes changed live; the rest waited until the game was
  closed.
- Qwen3.8 27B could stall a translation for up to 10 minutes when an answer
  ran away; its answers are now capped, and it translates about 2.5× faster
  (four requests at once on NVIDIA GPUs with enough memory).

## 0.12.0 — 2026-11-23

### Added
- **Choose the GPU.** RPGMrt lists every graphics card by name, memory and
  type (built-in or separate). Settings → Translation hardware picks the one
  that translates (Automatic, a specific GPU, or CPU only); the fit marks,
  parallel requests and speed estimates follow that choice, and measured
  speeds are kept per GPU. Settings → Playing games picks the GPU that draws
  the game; on Automatic, a light game can be drawn on the built-in graphics
  while a translation uses the separate card. The choice is remembered across
  restarts even if the cards are listed in a different order; if the chosen
  GPU is missing, RPGMrt uses Automatic and says so in Activity.
- The status bar and Activity say which GPU is translating.
  `rpgmrt hardware` lists the GPUs; `--gpu` chooses one from the command line.

## 0.11.3 — 2026-11-23

### Fixed
- When a game quits, its gamescope window now closes within a few seconds.
  Before, a leftover Wine helper could keep the window (and the game's
  processes) open indefinitely after the game had exited. Games that restart
  themselves or start through a launcher keep running.

### Internal
- The benchmark has a graded fan-translation reference set (each file rated
  usable or poor before use) and a second, independent grading model.

## 0.11.2 — 2026-11-23

### Fixed
- Parallel translation no longer switches off when other programs use a lot
  of memory. RPGMrt kept a quarter of the PC's memory free (23 GB on a 91 GB
  PC) before running more than one request; it now keeps 4 GB plus what each
  extra request really needs (about 110 MB for Index-Translate 9B). When
  memory does limit it, Activity and the run summary say so ("Using 2 of 4
  parallel requests: low free memory").

## 0.11.1 — 2026-11-23

### Fixed
- More translated labels fit their window. Text is fitted against the part of
  the window you can see; a label that is too long can go onto two lines, and
  as a last step the font can get up to two pixels smaller than the minimum.
  Labels are never shortened.
- Text measured with a plugin's own width figures is fitted using the font
  the game actually draws with.

### Internal
- Automated game launches (the start-the-game check, the explorer and tests)
  are silent and never connect to the desktop's sound or display. Play is
  unchanged.
- The explorer keeps the game's own timing, recovers from maps that restart
  their events or refuse transfers, and reports stalls separately from game
  errors.

## 0.11.0 — 2026-11-23

### Changed
- The Self Host model list is sorted by quality for the selected language
  pair, best first; models that can't run on this PC go to the bottom.
- Each model shows one speed for this PC. A value with `~` is an estimate
  (from measurements on a reference GPU, scaled to your hardware); after you
  translate with a model it shows the measured speed, and that measurement also
  corrects the estimates for the other models.
- The language-pair ratings are calibrated against human reference
  translations, and Qwen3.8 27B (about 11 GB of GPU memory) joins the
  catalogue in place of Hy-MT2 7B; 140 of 156 tested language directions now
  have a model rated Good.

### Fixed
- Text that still did not fit its window is now measured, and more of it is
  wrapped or fitted (help windows, status cells, gauges, positioned text).
- Quoted Show Choices labels are translated.

## 0.10.0 — 2026-11-23

### Changed
- **Runaway answers are cut off.** When the model starts repeating itself in a
  batch, RPGMrt stops the answer at a length no real translation reaches,
  re-asks the batch in smaller pieces, and never keeps the cut-off answer.
  Measured on an RTX 5080 with the reference game:
  - Index-Translate 9B (default): about **41 % faster**, fewer failed lines;
    the accuracy score is about 0.9 points lower on average.
  - Hy-MT2 1.8B: about 62 % faster and more accurate.
  - Index-Translate 2B: unchanged (it rarely loops).

## 0.9.0 — 2026-11-22

### Changed
- **Translation tuning is managed by RPGMrt.** Batch size, characters per
  batch, reasoning, temperature, time-out and parallel requests are no longer
  in Settings (request logging stays under Advanced). Values already in
  `config.json` still apply to Local and External connections as expert
  overrides.
- **Parallel translation.** RPGMrt's own server translates up to four batches
  at once when the GPU has room (measured on an RTX 5080: about 16 % faster
  overall, with accuracy unchanged). GPUs with 8 GB keep one at a time.
  Local and External connections start at one request at a time and add more
  while the service keeps up, backing off on rate limits.
- Progress and the run summary show how many requests ran at once and the
  measured lines per minute.

## 0.8.2 — 2026-11-22

### Fixed
- Games using the ExternMessage plugin showed a popup at every new game or
  load ("command101 is overridden by another plugin…"), caused by RPGMrt's
  text-fit plugin. RPGMrt now hooks in without tripping that check.

## 0.8.1 — 2026-11-22

### Fixed
- Dialogue lines written entirely in quotation marks were skipped by the scan.
- A pause code (`\!`) in front of bracketed text hid that text from
  translation.
- RPG Maker MV name-box codes could be altered by a translation; the whole
  speaker code is now protected.
- Text a plugin draws with colour or other formatting codes is now picked up
  and replaced at draw time.

### Internal
- `tools/explore.sh` (internal): an automatic explorer that pushes through a
  game's maps, events, menus and battles headless to sample translation
  coverage. On 8 sample games, coverage of visible text rose from 51 % to
  99.7 % (most of the earlier gap was the test translator itself).

## 0.8.0 — 2026-11-22

### Added
- Games always fill the gamescope window (scaled to fit, no small window in a
  corner).
- **Settings → Playing games:** "Start games full screen" (opens the gamescope
  window full screen), a **resolution** menu with common sizes up to your
  screen's native resolution (default 1280×720), and a **frame rate** menu
  (30, 60, 90, 120, 144, 165; default: your screen's native rate).

### Changed
- Once you have translated a game, **Play** is the main button even when it is
  not 100 % translated; Translate stays in the ▾ menu, and the help line shows
  how much is left.
- The ▾ menu is plain buttons; their explanations are tooltips.

### Fixed
- Closing the gamescope window now ends the whole game quickly and cleanly
  (gamescope, its helpers and Wine/Proton, under a second in tests), and
  leftovers from earlier launches are cleaned up on the next Play.

## 0.7.0 — 2026-11-22

### Added
- Text a game stores in a game variable and later shows on screen is
  translated when every use of that variable is provably display-only.
- Speakers are recognised from more evidence: CSV face tags, a portrait
  picture shown just before a message, and plugin commands that set a
  speaker's face or name. Unknown speakers stay unknown.
- The Characters list says which characters to set pronouns for.

### Fixed
- A name you chose to keep in its original form no longer makes a line count
  as partly translated.

### Measured
- Pronouns: Index-Translate 9B makes fewer pronoun mistakes than the general
  models tried (Qwen3.5 9B and 4B, Gemma 4 12B), so it stays the default.
  Set pronouns in the Characters list and use Improve for the rest.

## 0.6.0 — 2026-11-22

### Added
- **Speakers and pronouns.** Translate sends each scene in order with its
  speakers, plus a short list of the characters in it and their pronouns.
  The advanced editor has a **Characters** list where you set pronouns
  (he / she / they / custom); your choice always wins, and that character's
  lines are queued for another pass. `rpgmrt characters <game> --list | --set`.
  Improve uses the same list.
- Text a game's scripts build in a local variable and then show (for example
  `str = "…"` passed to a message) is now translated.
- Comment tags whose value a plugin visibly draws are translated (only the
  value; the tag stays as it was).
- Log and status lines that plugins compose while you play (with live names
  or numbers inserted) are translated after the next Translate and replaced
  as they are drawn.

### Fixed
- The screen monitor recorded every half-typed version of a line (and some
  messages one letter at a time); it now records each finished line once.
- A translation that left source-language text inside quotation brackets
  (for example 『…』) was accepted as complete; it is now marked partly
  translated.

## 0.5.0 — 2026-11-22

### Changed
- **One translation method.** Translate does every line in one pass; the Fast /
  Heavy choice is gone. Translations made by the old Heavy pass stay valid and
  show as Improved. `translate --again` replaces the old "improve" flag (the
  old flag still works).

### Added
- **Improve text on screen** (while playing with Measure coverage on, or F8 in
  the game): RPGMrt re-checks the lines currently on screen with their scene,
  speaker and the game's names, and lists suggested changes with a reason.
  Nothing changes until you press **Use** or **Use all**; then the game shows
  the new text the next time each line is drawn. The best results come with
  Gemma 4 12B as the reviewing model (download it on the Translator page).
- **Improve in the advanced editor:** a suggestion with its reason, and Use
  suggestion / Keep current.
- `rpgmrt improve <game> --line …` prints suggestions; `--apply` applies only
  what the reviewing model prefers.
- **Language-pair ratings** on the Translator page: pick a from → to pair to
  see each model's rating (Good / OK / Poor), speed and quality for it, with a
  "best for this pair" badge; recommendations follow the pair. Local and
  External models can be tested on a pair. `rpgmrt models --pair ja:en` and
  `rpgmrt models test … --pair …` do the same from the command line.

## 0.4.1 — 2026-11-22

### Fixed
- A copy translated by an older version keeps its broken plugin settings
  until it is rewritten: Inject and Play now restore the original value for
  everything that is no longer offered for translation.
- The start-the-game check (`rpgmrt launch --check`, `tools/boot-check.sh`)
  now also opens the main menu and its screens, so a broken menu is caught
  before a release.

## 0.4.0 — 2026-11-22

### Added
- **Activity is kept between sessions.** A session picker in the Activity
  drawer shows earlier sessions (sessions that ended in a crash are marked).
  Old sessions are removed after 30 days or 200 MB; Settings can turn saving
  off or delete saved activity. `rpgmrt activity --list` and
  `rpgmrt activity --show last` read them from the command line.
- **Game popups and error messages are logged:** alerts, confirmations and
  prompts (with your answer), console errors from the game's plugins, the
  engine's error screens, and Wine/Proton error dialogs. They appear in
  Activity and in the game's error log. The game behaves exactly as before.
- **Text drawn by plugins is translated at draw time.** Menu, title and HUD
  text that a plugin draws from its own code is replaced at the moment it is
  drawn when a translation exists, including labels with live numbers.
- **Text the screen monitor saw but nobody found** is translated on the next
  Translate (or live while playing) and shown at draw time.

## 0.3.1 — 2026-11-22

### Fixed
- Opening a menu crashed some games ("Window [...] is not found"). Plugin
  settings that are window or template IDs, cross-referenced names, key
  bindings, or JavaScript code and expressions were translated. They are no
  longer offered; the next Inject writes the originals back.
- Answers that contained RPGMrt's own instructions, its "before: … | after: …"
  context, or text copied from another line were accepted. They are now
  rejected, and saved ones are redone on the next Translate.

## 0.3.0 — 2026-11-22

### Added
- **Local patches** (opt-in, for your own copy): per-game JavaScript patches kept in
  your RPGMrt data folder, managed only from the command line
  (`rpgmrt patches <game> --add | --enable | --disable | --list | --remove`).
  Enabled patches are installed after all other plugins on every Inject and
  Play, survive Translate, are listed on the game page and in Activity, and
  their errors are logged under the patch's file name. Off by default;
  RPGMrt ships no patches.

### Fixed
- Heavy accepted answers that contained bits of its own request; they are
  rejected, and saved ones are redone.
- A Heavy run could stop on a truncated reply while building its glossary.

## 0.2.0 — 2026-11-22

The first versioned build after the MVP. The laptop received several
unversioned interim builds of this work earlier on 2026-11-22, all reporting
"0.1.0".

### Added
- **Advanced editor:** search, filter, edit with protected engine codes,
  mark reviewed, re-translate one line, "change everywhere or only here".
- **Heavy (Quality) pass:** scene-aware editing over Fast drafts, a glossary
  and character sheet you can review, and a consistency check.
- **Play while translating:** new lines reach the running game as they are
  translated, through a live table read at draw time. The game's data files
  are built in when the game exits.
- **Dialogue in plugin CSV files** (ExternMessage and evidence-gated CSV/TXT).
- **Text in comment tags and plugin source files,** each only with proof that
  the game displays it.
- **Coverage:** on-screen coverage %, a queue of lines seen while playing, and
  a coverage report.
- **Runtime display:** draw-time backstop, Unicode line wrapping, fallback fonts
  for the target script, right-to-left drawing.
- **Connections:** Local service discovery, explicit network scan, saved
  connections with keys in the OS keychain, rate-limit and refusal handling,
  and a visible "text leaves this PC" indicator.
- **Translation packs:** export and import a `.rpgmrt` file (cache format v2
  with provenance).
- **Windows:** platform layer, Windows GPU detection, and native Linux game
  builds launched natively.
- **Game error log and boot check:** every working copy records load errors and
  crashes, shown on the game page. `rpgmrt launch --check` and
  `tools/boot-check.sh` boot games headless.
- Every disabled control says why it is disabled.

### Fixed
- Encrypted games failed to load images: the encryption key and other runtime
  settings were offered for translation. A broken copy is repaired on the next
  Inject or Play.
- Translated values used as code, sprite-type keys or window-size expressions
  stopped some games from starting.
- Model answers that echoed the request format, looped, or copied text from
  another line were accepted. Saved bad answers are redone automatically.
- The library check at startup blocked Translate for minutes. It now runs in
  the background and is cached (a full library check takes about 16 s, later
  starts 0.2 s).
- The NW.js manifest name `KADOKAWA/RPGMV` blocked preparing a game.
- The fallback font failed to load on RPG Maker MV 1.5.

### Changed
- Managed Fast profiles tuned on the RTX 5080: Index-Translate 9B translates
  the reference game in 14 min 45 s with 1 failed line.

## 0.1.0 — 2026-11-22

MVP for Japanese → English on a single test laptop: managed local models
(Index-Translate 9B recommended, 2B fast), the redesigned GUI, Translate and
Play under Proton, and command-line equivalents.
