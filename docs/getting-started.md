# Getting started

This page takes you from install to a shared translation. Each step links
to the page with the details.

RPGMrt 1.0 is tuned for **Japanese → English**. Other language pairs work,
but their models and prompts are tuned in later versions.

## 1. Install

Extract the release archive for your system and run `rpgmrt` (Linux) or
`rpgmrt.exe` (Windows). See [Install](../README.md#install) for the menu
entry on Linux and the checksums. On Windows, extract the zip first (see
[Extracting the zip](install-guide.md#extracting-the-zip) and
[SmartScreen](install-guide.md#smartscreen)); for command-line use, type
`rpgmrt` in a terminal in that folder, which runs the `rpgmrt.com` console
launcher. RPGMrt keeps its data in `~/.rpg-translator` on Linux and
`%LOCALAPPDATA%\RPGMrt` on Windows.

On first start the **System check** looks for the software RPGMrt uses:
Proton, gamescope and Bubblewrap on Linux; the Visual C++ runtime and GPU
drivers on Windows; free disk space on both. If something is missing, a popup
lists it with a link to the built-in [install guide](install-guide.md),
which works offline. The same check is in **Settings → System check**.

## 2. First launch

The first launch has three steps:

1. **Choose your target language.** This is the language you want to play in.
2. **Choose your translator.** **Download a model for this PC** picks a
   catalogue model that fits your hardware and starts the download. If an AI
   service is already running on this PC, it is listed under **Detected on
   this PC**. You can change the translator later on the **Translator** page.
3. **Add game folders.** Add the folders that hold your RPG Maker MV and MZ
   games. They appear in the **Library**.

**Skip for now** leaves everything at its default. Change any of it later in
**Settings** and **Translator**.

## 3. Pick a model for your hardware

Open **Translator → Self Host** and choose your language pair. The table
shows each catalogue model's rating for that pair, whether it fits this PC,
and its speed on this PC. The model marked *best for this pair* is the best
rated model that runs here. Download it and click **Use**.

As a rough guide for Japanese → English on a typical game of about 5,000
lines:

| Your hardware | Model to start with | Rough time to translate |
|---|---|---|
| No dedicated GPU, a built-in GPU, or up to 4 GB of video memory | A small model: Index-Translate 2B or Hy-MT2 1.8B | About an hour or less |
| A 4–6 GB GPU | A small model | Under 20 minutes |
| An 8 GB GPU | Index-Translate 9B for the best quality, a small model for speed | 20–30 minutes |
| A 12 GB or larger GPU | Index-Translate 9B, or Gemma 4 12B or Qwen3.8 27B for the best quality | Under 20 minutes |

These are the project's targets, not promises. Your time depends on your
hardware, the game and the model. Self Host shows an estimated speed for
this PC and updates it after each finished translation. Translation works in rough play
order, so you can usually start playing within minutes (step 5).

Other ways to translate:
- **Local** uses an AI service already running on this PC, such as Ollama or
  LM Studio. **External** saves any OpenAI-compatible service. See
  [Translator connections](connections.md).
- **Your models** in Self Host runs a GGUF file you already have. RPGMrt
  hasn't measured most such files, so test one before you rely on it. See
  [Bring your own model](local-hosting.md#bring-your-own-model).

To test a model on your pair before you translate a game, use **Test** on its
row, or `rpgmrt models test <id> --pair ja:en`.

## 4. Translate

Select a game in the **Library**. The game page shows its source language and
translation progress. **Auto** detects the source language. If it can't,
choose it yourself.

Press **Translate**. RPGMrt translates every missing line, checks each answer
and saves it in its cache, then applies the cache to a separate working copy
of the game. The original game folder is only read, never written. You can
stop at any time: **Translate** carries on from where it stopped.

## 5. Play

Press **▶ Play** to run the working copy. You don't have to wait for the
translation to finish: **Play** stays available while **Translate** runs
(Translate becomes **Stop**), and while the game runs Play becomes **Close
game**. The button keeps you told while it works: **Copying… N%**
while the working copy is built or refreshed, **Starting…** while the game
comes up. MV and MZ games are translated in rough play
order (menus and the database first, then the maps near the start), and new
lines appear as the game redraws its text. See
[Play while translating](live-translation.md).

Your existing saves are copied into the working copy when it is created. See
[Saves](saves.md).

### Lines Translate couldn't do

A small model sometimes can't translate a line: it breaks a control code, or
leaves words in the source language. Translate already asks such a line
again in the same run. Whatever is still left, the game page reports, for
example, *"Translated, 46 lines are still untranslated. Switch to a larger
model and press Translate to retry them."* Every Translate asks only the
lines without a usable translation, so choosing a larger model under
**Translator** and pressing **Translate** again retries just those. Check the
speed shown for your PC before choosing a large model.

One model does everything: Translate, Auto fix and the editor's Improve all
use the model you select. You can switch at any time, even while Translate
runs; see [Switching models](live-translation.md#switching-models).

## 6. Fix a line

- **While playing:** leave **Auto fix** on (beside **Translate** on the game
  page; it uses **Active Translation Monitoring**, Settings → Playing games). Untranslated text you see is translated, together with the rest of
  that map or menu, and switches on screen within a few seconds. Lines that
  failed before are retried with the selected model. The **Auto fixed** and
  **Queued** tiles count its work (hover **Auto fixed** for this session),
  and Activity lists anything it couldn't translate. See
  [Auto fix](live-translation.md#auto-fix).
- **In the editor:** choose **Edit translations…** from the game page's **⋯**
  menu. Search for the line, choose **Edit**, type your fix, and
  **Mark reviewed**. Press **Translate** again to apply your edits to the
  working copy. See [Edit translations](editor.md).

A reviewed or hand-edited line is never replaced by a later Translate.

## 7. Share a translation pack

Choose **Export translation pack** from the game page's **⋯** menu. The
`.rpgmrt` file holds your translations, edits, glossary and per-game settings.
It holds no game files and no source text. Anyone with their own copy of the
game can choose **Import translation pack**, then press **Translate** to apply
it to their working copy.
See [Translation cache and packs](cache-format.md).

## If something goes wrong

- **Activity** in the top bar lists translations, AI requests, game popups,
  errors and app events.
- [Game boot diagnostics](boot-check.md) covers game errors at start-up.
- [Platforms](platforms.md) covers Proton, gamescope and GPU choice.
- **Run Diagnostics** in the game page's ▾ menu lets the game play itself
  for up to 20 minutes and saves a report of how text escaped translation.
  The report holds no game text, and you choose whether to share it; a
  detailed issue log with the text stays on this PC. From the command line,
  `rpgmrt diagnose <game> --driver play` plays from New Game like a player,
  then sweeps the maps it never reached. See
  [Coverage diagnostic reports](diagnostic-reports.md).
- [System check](platforms.md#system-check) and the
  [install guide](install-guide.md) cover missing software.
