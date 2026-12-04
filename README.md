<p align="center"><img src="assets/icons/rpgmrt-128.png" width="128" height="128" alt="RPGMrt icon: a blue tome with a gold ring holding あ and A"></p>

# RPGMrt

RPGMrt translates RPG Maker games **from any language to any language** with
a large language model, and gives you a playable translated copy. The original
game is never modified.

**[Download RPGMrt](https://gauge.github.io/RPGMrt/)** for Windows or Linux, with short setup steps.

> **What to expect**
> - **Best results:** Japanese → English. Other pairs work, with their own
>   recommended models.
> - **Windows:** tested in a Windows 11 virtual machine. **Known limit:** there
>   is no testing on real Windows hardware with a GPU. Self Host on CUDA or
>   Vulkan and RPG Maker MZ games (which need WebGL) have not been run on
>   Windows.
>
> Features below are marked **today** or **planned**.
>
> **New here?** Start with [Getting started](docs/getting-started.md).

## What RPGMrt is

RPGMrt is a translation tool for RPG Maker games. Its core is written in Rust
and it ships as one program for Linux and Windows. It translates every piece of
text a player can read, from any language to any language, and produces a
playable translated copy for each target language. It never modifies the
original game files. The only file it writes in the game's folder is its
[translation file](docs/translation-file.md), beside `Game.exe`.

It works out of the box:
- it finds AI model servers running on this machine;
- it connects to any OpenAI-compatible endpoint you give it;
- or it downloads and runs a hand-picked local model for you on llama.cpp,
  using your GPU when you have one.

**Translate** fills in missing and failed lines in a single batched pass.
**Play** is its own button, because playing while translating is the normal
way to use RPGMrt. While you play, **Auto fix** translates the untranslated
text you see, and the rest of that map or menu, and swaps the answers in live
within a few seconds. Lines that failed before are retried with the selected
model. The game page's **Auto fixed** and **Queued** tiles count
its work, and Activity lists anything it couldn't translate. See
[Auto fix](docs/live-translation.md#auto-fix). The
advanced editor can also ask for a suggestion for one line. See
[Improve](docs/improve.md).

Text the scanner missed, which the screen monitor detects while you play, is
queued for the next run automatically. A finished translation exports as one
file that anyone can import and apply to their own copy of the game.

## Priorities

**Hard constraints.** These are never traded for anything:

1. **Never break the game.** A translation that could change how the game
   behaves is not written.
2. **Never lose the user's work.** Translations, saves and settings survive
   every operation.

**Primary goals.** These are of equal weight, and pursued inside the
constraints:

3. **Language-agnostic.** No source or target language is special. Nothing in
   the tool assumes a language or a writing system, and every supported pair
   is tested.
4. **All player-facing text is translated**, except text drawn into images.
   Coverage is measured, and a gap is a bug.

**The quality bar that follows from them:**

5. **It reads well on screen.** Text fits, wraps by each language's rules, and
   uses a font that has the target language's characters.

How these are enforced is in [`CONTRIBUTING.md`](CONTRIBUTING.md).

## Features

### Games
- RPG Maker **MV and MZ**, in root, `www/` and unpacked `package.nw/`
  layouts, including games inside up to three single-folder wrappers:
  **today**.
- RPG Maker **VX Ace**, packed (`Game.rgss3a`) or with a loose `Data/`
  folder, always translated in a game copy, with message text wrapped as
  it is written: **today**. Script sections are not translated.
- Folders RPGMrt cannot translate are listed under **Not supported** with
  their engine when the file names show it (Unity, Unreal, Godot, Ren'Py,
  TyranoBuilder, Kirikiri, Wolf RPG, GameMaker, RPG Maker XP/VX and
  2000/2003, HTML5), or as **Not a game** when there is nothing to start.
- Each engine is its own module, so XP, VX and 2000/2003 can be evaluated
  after VX Ace: **planned**.

### Platforms
- **Linux**, including Steam Deck. Supports native Linux NW.js builds and
  Windows builds through Proton.
- **Windows** runs the game executable directly.
- See [platform behavior and verification](docs/platforms.md).
- macOS is not supported.

### Models
- Any **OpenAI-compatible endpoint** (Ollama, LM Studio, llama.cpp, vLLM,
  hosted gateways): **today**. The endpoint is probed and its capabilities are
  measured, not guessed: [`docs/model-selection.md`](docs/model-selection.md).
- **Detects local AI services** on this machine automatically: **today**.
  In **External**, add a server by address or use **Scan network** to find
  servers on your private network.
- **Managed local models** on Linux x64 and Windows x64: **today**.
  - A hand-picked catalogue of CPU-capable models and options for dedicated GPUs.
  - The app downloads them, checks them, runs them on llama.cpp and stops them
    again.
  - RPGMrt chooses a GPU automatically. Choose a specific GPU or CPU only in Settings.
  - Each model has its own tuned prompting.
  - Compare model ratings by language pair, and test Local or External models
    with synthetic lines before choosing one for a game.
  - Which model suits which hardware: [Getting started](docs/getting-started.md#3-pick-a-model-for-your-hardware).
  - Bring your own GGUF: **Your models** in Self Host checks that it loads and
    labels it **RPGMrt-tested** (the same file as a catalogue model),
    **based on &lt;model&gt;** (another file of a catalogue model) or
    **not tested by RPGMrt**.
  - Details: [`docs/local-hosting.md`](docs/local-hosting.md).
- **Saved connection profiles**, OS keychain storage, and token estimates and
  rate-limit handling for hosted APIs: **today**. See [Connections](docs/connections.md).

### Translation
- **Translate** batches strings, keeps the game's names consistent, and
  protects and verifies control codes. It caches completed work so a run
  can resume at any time. For RPG Maker MV and MZ it works in rough play
  order: names, menus and the database first, then common events, then the
  maps reachable from the start map, then the rest. While you play during
  Translate, the map you are on and lines shown untranslated go first.
- **Plugin text prepared in advance:** after the game data, Translate reads
  the text the game's plugins and scripts draw ("Preparing plugin text") and
  translates it too. It never edits that code; the answers are swapped in
  when the text is drawn. See [the lookahead pass](docs/text-fit.md#plugin-text-found-before-play-the-lookahead-pass).
- **One model for everything:** the model you select in **Translator** does
  Translate, Auto fix and the editor's Improve. You can switch models at any
  time, even while Translate runs: the lines being asked finish, then the
  rest go to the new model. Lines Translate couldn't do are asked again on
  the next Translate; the run ends saying how many are left. See
  [Switching models](docs/live-translation.md#switching-models).
- **Improve** in the advanced editor uses the scene and a judge to suggest a
  better translation for one line. See [Improve](docs/improve.md).
- **One shared cache per language pair**, so a string translated once is
  never paid for twice, in any game: **today**. Per-location overrides, so
  the same line can read differently where context demands it: **today**.
- **Supported languages**: Japanese, Chinese (Simplified and Traditional),
  Korean, English, Spanish, Portuguese (Brazil), French, German, Russian,
  Vietnamese, Indonesian and Thai, in any pair. Other languages can be chosen
  but are unsupported for now, and the app says so. Japanese → English gets
  the best results.

### Coverage
- **Translated today:**
  - data files, dialogue, choices, names, menus and system terms;
  - plugin settings that hold text;
  - dialogue in supported plugin data files ([format and evidence rules](docs/plugin-data-files.md));
  - names, nicknames and profiles that events change during the game;
  - text inside Script commands, only where the game's code is proven to
    display it ([`docs/script-text.md`](docs/script-text.md));
  - opt-in and off by default: display text inside plugin source files,
    rewritten in the working copy only after whole-file verification
    (`translate_plugin_sources`, see [plugin source files](docs/script-text.md#plugin-source-files)).
- **Planned:**
  - plugin settings learned from the game rather than configured;
- **Runtime backstop today:** cached answers for observed text that the scanner
  cannot safely place, and for plugin text prepared in advance, are used when
  the text is drawn. The engine's own name-entry commands are drawn in the
  target language's core words (for example **Page** and **OK** in English).
  See [runtime text display](docs/text-fit.md).
- **Active Translation Monitoring** (Settings → Playing games): while you
  play, the monitor measures the share of on-screen text that was translated,
  and **Auto fix** uses it to find untranslated text. Gaps the tool can fix are
  queued for the next **Translate**, and gaps it can't fix go into a
  diagnostics report. See [`docs/observe.md`](docs/observe.md).
- **Never translated:** text inside images and editor-only names and notes.
  Event comment tags documented or observed as display text contribute only
  their display values.

### On screen
- Text that would overflow is shrunk to fit, including cells inside status
  screens: **today**. See [`docs/text-fit.md`](docs/text-fit.md).
- Message windows and bounded rich-text blocks wrap using Unicode line-break
  properties. The working copy uses target-script fallback fonts. The drawing
  plugin supports RTL runs; RTL game pairs remain outside the tested set.

- **Game popups and errors** appear in Activity and the game page's Details.
  See [game diagnostics](docs/boot-check.md).

### Saves
- When the translated copy is created, the original's existing saves are
  copied into it. From then on they are separate.
- A rebuild offers to replace the copy's saves with the original's again, and
  backs up the copy's saves first.
- Saves never move from the copy to the original.
- **Today**: in-folder saves and identifiable NW.js browser saves are copied
  at creation, and **Rebuild working copy…** keeps or replaces them as above.
  See [`docs/saves.md`](docs/saves.md).

### Sharing
- **Share the translation file**: **today**. The translation file beside
  `Game.exe` is the whole translation, in both modes: copy it next to the
  other copy's `Game.exe`, and RPGMrt takes it in when it scans that game,
  keeping any line edited there. See
  [The translation file](docs/translation-file.md).
- `.rpgmrt` packs: `rpgmrt pack export` / `pack import` on the command line
  only, deprecated, for one more release. See
  [Translation cache and packs](docs/cache-format.md).
- An **advanced editor** for reviewing translations.
  See [Edit translations](docs/editor.md) for search, editing, review,
  Improve, and the CLI commands.

## Out of scope, permanently

- Playing the game for you. The only automatic play is **Run Diagnostics**,
  which plays a disposable copy to check the translation; there is no
  cheating, botting or auto-play of your own game.
- Engines other than RPG Maker (Unity and others).
- Screen overlays and OCR. RPGMrt changes the text inside the game's own
  working copy (in its files, and at draw time for text no file holds); it
  never reads the screen or draws over it.
- Modifying original game files. The only file RPGMrt writes in a game's
  folder is its [translation file](docs/translation-file.md), beside
  `Game.exe`.
- Moving saves from a translated copy back to the original.
- Distributing whole translated games.

## How it works

```
detect → scan → translate (LLM, cached, resumable) → inject → launch
```

- **detect**: recognize the game's engine and layout. Anything unsupported is
  refused cleanly.
- **scan**: collect every player-facing string with its exact location. Data
  files are read by an engine-derived spec. Event commands are read by their
  roles. Script text is read by what it is handed to.
- **translate**: replace each control code with a numbered marker such as `§1§`,
  batch the strings with their context, call the model, then verify every
  code survived and the answer is really in the target language. The result
  goes into the cache.
- **inject**: build the working copy `<app dir>/games/<game>.<target>/` (one
  per target language) and write the [translation file](docs/translation-file.md)
  that the copy applies as the game loads. With **Write translations into a
  game copy**, the translations are written into the copy's files instead, at
  their exact locations. Both start from the untouched original every time.
- **launch**: run the translated copy using the local [platform integration](docs/platforms.md).

## Install

Download the latest release from
[GitHub Releases](https://github.com/Gauge/RPGMrt/releases): the Linux
tarball (`rpgmrt-<version>-linux-x86_64.tar.gz`) or the Windows zip
(`rpgmrt-<version>-windows-x86_64.zip`), and `rpgmrt-<version>-SHA256SUMS`.
Check the download before you extract it:

```sh
sha256sum -c --ignore-missing rpgmrt-<version>-SHA256SUMS
```

On Windows, compare the output of
`Get-FileHash rpgmrt-<version>-windows-x86_64.zip` in PowerShell with the
line in `SHA256SUMS`.

**Linux x86-64.** Extract the release tarball and run `./rpgmrt` from the
extracted folder. To add an application menu entry, install the binary on
your `PATH` and copy the included desktop entry and icons into your user data
directories.

```sh
data="${XDG_DATA_HOME:-$HOME/.local/share}"
install -Dm755 rpgmrt "$HOME/.local/bin/rpgmrt"
install -Dm755 rpgmrt-ct2 "$HOME/.local/bin/rpgmrt-ct2"
install -Dm644 rpgmrt.desktop "$data/applications/rpgmrt.desktop"
cp -r icons "$data/"
```

**Windows x86-64.** Extract the release zip to a folder and open
`rpgmrt.exe`. For command-line use, run `.\rpgmrt` in PowerShell or
`rpgmrt` in a Command Prompt in that folder: that runs `rpgmrt.com`, the
console launcher, which waits for the command and returns its exit code.

To build from source instead, see [`CONTRIBUTING.md`](CONTRIBUTING.md#building).

RPGMrt checks for the software it uses when it starts (Proton, gamescope and
Bubblewrap on Linux; the Visual C++ runtime and GPU drivers on Windows; free
disk space on both) and links each missing item to the
[install guide](docs/install-guide.md), which also ships in both archives.

## Usage (today)

**GUI.** Run `rpgmrt` with no subcommand. First launch offers setup for
your target language, translator and game folders. Use **Settings** to add more
folders or change how games launch. **Translator** selects one translator for
the app. In **Self Host**, choose a language pair to compare ratings and pick
the best measured model that fits your PC. Download it and click **Use**.
RPGMrt starts its server when you translate and stops it when you quit or
change translator. **Local** finds AI services on this PC. In **External**,
enter a name, the endpoint address and any required key, then click **Test
and save**. Use the saved profiles to switch translators. In either tab,
**Test** runs the selected pair on synthetic text and shows the result in
the table.

Search the **Library** and select a game to see translation progress for its
language pair. A game moves to **Translated**, at the top, as soon as you
press Translate on it, with its progress shown until it is complete, and
leaves only when you clear its translations. The game's title is the first
thing Translate asks for, and the translated title replaces the original in
the list (hover for the original). **Auto** identifies the source on your PC first. If it needs
help, RPGMrt can ask a general chat model. Choose the source yourself if
neither can decide. Games already in the target language can go straight to
**Play**. **Translate** fills in missing and failed lines, then writes the
game's translation file, which a thin working copy applies as the game loads
(or, with **Write translations into a game copy** in the ⋯ menu, writes the
translations into a full working copy's files). **Play** launches that copy and creates it if
needed, including for games you have yet to translate. You can play during
translation and see new answers as the game redraws its text. See
[Play while translating](docs/live-translation.md). With **Active
Translation Monitoring** on (Settings → Playing games), **Auto fix** fixes
untranslated text as you see it, and the game page's **Auto fixed** and
**Queued** tiles count its work. The coverage measurement itself is in
`rpgmrt coverage` and the ⋯ menu's coverage report.
Open **Activity** in the top bar to see translations, AI requests, gameplay
sightings, problems and app events. Choose **This session** or an earlier
session, filter by type or game, and search messages. Copy the filtered view
or all events, or use **Save to file** to export the selected session.
Control local Activity history under [Settings → Activity](docs/configuration.md#saved-activity).

**CLI.** The same operations, for scripts and for terminals without a display.

```
rpgmrt                        # open the window
rpgmrt hardware               # list GPUs and their IDs, and the selected backend
rpgmrt models                 # list managed models, fit, and download state
rpgmrt models --pair ja:en    # compare ratings for Japanese → English
rpgmrt models test <id|connection> --pair ja:en [--gpu <id|auto|cpu>]
                              # test a downloaded or added model, or a saved endpoint
rpgmrt models download <id>   # download or resume, then verify the model
       [--accept-licence]     # accept its licence conditions without asking
rpgmrt models use <id>        # select a downloaded or added model for the app
rpgmrt models inspect <file.gguf>  # show what RPGMrt reads from a GGUF, without loading it
rpgmrt models add <file.gguf> # check a GGUF of your own and add it to Self Host
rpgmrt models remove <id>     # forget an added GGUF (the file stays on disk)
rpgmrt scan <game>            # list translatable strings
rpgmrt literals <game>        # text typed inside Script commands, by sink
       [--grep <text>]        # every display-sink literal containing <text>
rpgmrt translate <game>       # use the selected translator and inject into the working copy
       [--lang <language>]    # pin the source language (default: local-first auto-detect)
       [--gpu <id|auto|cpu>]  # managed translation device for this run
       [--limit 24]           # translate at most N pending strings (trial run)
       [--again]              # translate everything again and keep reviewed lines
       [--mode load_time|draw_time|copy]  # how this game gets its translation (also inject, launch)
rpgmrt improve <game> --line <location-or-hash> …
       [--apply]              # apply judge-preferred changes unattended
rpgmrt edit <game> --list | --set <location-or-hash> <text>
                              # list or edit translations (see docs/editor.md)
rpgmrt characters <game> --list | --set <name> <pronouns>
rpgmrt pack export <game> <file.rpgmrt>
rpgmrt pack import <game> <file.rpgmrt> [--yes]
rpgmrt inject <game>          # apply the cache to the working copy (no API)
       [--lang <source>]      # source language of the cache
       [--target <language>]  # target language (default is target_language in config)
       [--fresh]              # rebuild the selected copy from the original first
       [--replace-saves]      # with --fresh: back up the copy's saves, use the original's
rpgmrt launch <game>          # run the selected translated copy
       [--target <language>]  # override the configured target when passing the original path
       [--proton "Proton 10.0"|/path/to/Proton-GE] [--gamescope]
       [--gpu <id|auto>]      # game display GPU for this launch (Linux)
       [--check [--seconds N]]  # check start-up and the main menu, fail on a game error
rpgmrt copy-info <game>       # how the working copy was built, and its size on disk
rpgmrt protons                # list installed Proton versions
rpgmrt system-check           # what's missing on this PC, and the install-guide section
rpgmrt activity --list        # list saved Activity sessions and their IDs
rpgmrt activity --show <session|last> [--type <type>] [--game <title-or-path>] [--search <text>]
rpgmrt library [--path <dir>] # list the game library and each folder's state
rpgmrt observe <game> [--learn]  # run the game with Active Translation Monitoring; --learn also learns display literals
rpgmrt coverage <game> [--save <file>]  # view or save the latest coverage report
rpgmrt autofix-explain <game> # what Auto fix did with a session's untranslated text (counts only)
rpgmrt diagnose <game>        # run headless diagnostics: a shareable report and a local issue log
       [--mode marker|real] [--minutes 20] [--seed 1]
       [--driver play-then-sweep|play|sweep]  # play from New Game, visit every map, or both (default)
rpgmrt diagnose --batch <folder> [--jobs N]   # every MV/MZ game; text-free batch tables
rpgmrt diagnose --repro <issue-id> | --compare <run-a> <run-b>
```

For `launch`, `observe` and `coverage`, `--lang` is an alias for `--target`.
An explicit versioned copy path selects the target recorded in its marker.

## Where RPGMrt keeps things

The data directory is `~/.rpg-translator` on Linux and
`%LOCALAPPDATA%\RPGMrt` on Windows. Set `RPGMRT_HOME` to use
another location.

- `config.json`: one user-facing config. Saving merges, so unknown keys are
  kept. Every key is listed in
  [`docs/configuration.md`](docs/configuration.md).
- `cache/`: shared translations, per-game overrides, and the list of games
  each pair has produced text for. See [Translation cache and packs](docs/cache-format.md).
- `games/<game>.<target>/`: one working copy per game and target language.
  The folder uses the canonical language key, so `en` and `English` select
  the same copy. Each copy holds its injected data, Proton prefix, saves,
  and a versioned `.rpgmrt-source` marker with its original path and target.
  On first use with the configured target, RPGMrt moves an older
  `games/<game>/` or `<original>_EN/` copy to the target folder. If the target
  folder already exists, RPGMrt stops and keeps both copies.
- `models/`, `runtime/`: downloaded catalogue models and the pinned
  llama.cpp server. `user-models.json` remembers GGUF files you added; the
  files themselves stay where they are.
- `activity/`: saved Activity history. See
  [Settings → Activity](docs/configuration.md#saved-activity).
- `diagnostics/`: reports saved by **Run Diagnostics** and `rpgmrt diagnose`, each with a local issue-log folder (`<run>/issues.md`, `issues.jsonl`; these contain game text and stay on this computer), and `batch-*/` tables from `rpgmrt diagnose --batch` (no game text).
- `providers.json`, `state/`, `telemetry/`, `observe/`: written automatically.
  Telemetry stays on this machine.

## Privacy

RPGMrt never sends anything anywhere by itself. It makes network calls only
for these:

- the translator you chose: game text goes to that service, and the app
  shows when the service is off this computer;
- checking the standard AI ports on this computer (**Local**);
- **Scan network**, only when you press it;
- downloading a catalogue model and the llama.cpp server from their pinned
  addresses, when you download or first use a managed model;
- on Windows, downloading Microsoft's Visual C++ runtime files from
  Microsoft's pinned address, when Self Host is first set up;
- opening a link in your web browser when you press it (for example
  **Download it from Microsoft** in the System check).

There are no update checks and no telemetry uploads. The System check only
looks at files and settings on this PC. Activity history,
telemetry and logs are files on this computer. API keys are kept in the
system keychain and never written to logs.

Diagnostic and coverage reports are files you save and choose whether to
share. **Run Diagnostics** reports are built to hold no game text; see
[Coverage diagnostic reports](docs/diagnostic-reports.md). Coverage reports,
Activity exports and request logs (`trace_api`) can contain game text, so
read them before you share them.

## Documentation

**Using RPGMrt**

| Document | What it covers |
|---|---|
| [`docs/getting-started.md`](docs/getting-started.md) | from install to a shared translation, and which model suits your hardware |
| [`docs/local-hosting.md`](docs/local-hosting.md) | managed local models and bringing your own GGUF |
| [`docs/connections.md`](docs/connections.md) | Local and External translator connections |
| [`docs/model-selection.md`](docs/model-selection.md) | how endpoint models are probed, and testing a language pair |
| [`docs/live-translation.md`](docs/live-translation.md) | the Play button, playing while a translation runs, and Auto fix |
| [`docs/install-guide.md`](docs/install-guide.md) | installing what the System check reports missing |
| [`docs/improve.md`](docs/improve.md) | Improve in the editor and the CLI, and lines Translate couldn't do |
| [`docs/editor.md`](docs/editor.md) | the advanced editor and `rpgmrt edit` |
| [`docs/characters.md`](docs/characters.md) | character names and pronouns |
| [`docs/translation-file.md`](docs/translation-file.md) | the translation file beside `Game.exe`, sharing it, and the three translation modes |
| [`docs/cache-format.md`](docs/cache-format.md) | cache, migration and translation packs |
| [`docs/configuration.md`](docs/configuration.md) | every config key |
| [`docs/saves.md`](docs/saves.md) | save handling |
| [`docs/platforms.md`](docs/platforms.md) | platform behavior, GPU choice and verification |
| [`docs/boot-check.md`](docs/boot-check.md) | game popups, errors and the launch check |
| [`docs/observe.md`](docs/observe.md) | the screen monitor and coverage measurement |
| [`docs/diagnostic-reports.md`](docs/diagnostic-reports.md) | what a diagnostic report contains |
| [`docs/text-fit.md`](docs/text-fit.md) | the overflow plugin and the runtime backstop |
| [`docs/translation-checks.md`](docs/translation-checks.md) | how answers are checked before they are saved |
| [`docs/script-text.md`](docs/script-text.md) | text inside Script commands |
| [`docs/plugin-data-files.md`](docs/plugin-data-files.md) | plugin data-file discovery and dialogue formats |

**Developing RPGMrt**

| Document | What it owns |
|---|---|
| [`CONTRIBUTING.md`](CONTRIBUTING.md) | development rules, build and test |
| [`CHANGELOG.md`](CHANGELOG.md) | released builds and their changes |
| [`docs/releasing.md`](docs/releasing.md) | building and checking a release |
| [`docs/model-catalogue.md`](docs/model-catalogue.md) | the model catalogue, its policy, ratings and prompt profiles |
| [`docs/harness.md`](docs/harness.md) | how a model is asked to translate |
| [`docs/explorer.md`](docs/explorer.md) | the internal content explorer |

## Contributing

Bug reports, ideas and pull requests are welcome. Read
[`CONTRIBUTING.md`](CONTRIBUTING.md) for building, the test gate and the
project's rules, and follow the [Code of Conduct](CODE_OF_CONDUCT.md). Please
never paste game text or other copyrighted content into an issue or pull
request. Report security problems privately, as described in
[`SECURITY.md`](SECURITY.md).

## License

RPGMrt is free software under the [MIT License](LICENSE). It bundles fonts
under the SIL Open Font License and other third-party material; see
[`NOTICE`](NOTICE). Each release archive includes the full
`THIRD-PARTY-LICENSES`.
