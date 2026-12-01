# Saves

This document defines how saves move between an original game and its working
copy.

## Policy

1. **Each target language gets its own working copy and Proton prefix.**
   At creation, each copy starts with the original's existing in-folder
   saves and any browser save stores that RPGMrt can identify. After creation, each copy and the original store their own progress.
2. **A rebuild offers to replace the copy's saves with the original's.** A
   rebuild recreates the copy from the original, for example after a game
   update. The option is off by default, and the copy's current saves are
   backed up before they are replaced:
   `<copy>/.rpgmrt-backup/saves-<timestamp>/`.
3. **Saves never move between target copies or back to the original.**
   RPGMrt writes player progress to the copy being played.

## Why saves are not shared

Pointing the copy at the original's save folder would make playing the
translated game write into the original's folder. That breaks the first
safety rule. It is also unsafe for the saves themselves:

- **Saves contain text.** Actor names, nicknames and profiles are copied into
  the save when the game starts, so a shared save flips between languages.
- **Some plugins compare saved text against game data.** Quest and crafting
  plugins can store item or quest *names* in the save and later compare them
  with the data files. A name saved by the translated copy no longer matches
  the original's data, so a quest can break silently.
- **Two copies running at once** can corrupt the same file. Both also rewrite
  the shared slot index (`global.rpgsave` / `global.rmmzsave`).

## Where saves live

| Storage | Where | Copy at creation |
|---|---|---|
| Save folder in the game | `save/` (MZ), `www/save/` (MV), `package.nw/save/` (unpacked NW.js package) | already copied, because the whole tree is copied |
| NW.js browser storage | An NW.js user-data folder indexed by the package's `name` | `Local Storage` and `IndexedDB` from a single identifiable profile |

RPGMrt passes `--user-data-dir` pointing to `<copy>/.rpgmrt/nw-profile` for
NW.js builds. It uses the native path on Windows and Linux and the
`Z:\…` path under Proton. The package name remains intact. When the
manifest specifies a relative user-data directory, RPGMrt looks there for
the original's browser saves and redirects that flag to the managed
profile when launching the copy. The other manifest arguments remain in
place. An absolute or escaping directory needs inspection before RPGMrt
can isolate its saves.

The original profile lookup uses the package name under `%LOCALAPPDATA%` on
Windows and the XDG config directory on native Linux. On Linux with Proton,
it checks a game-local Proton prefix, the selected Wine prefix (or
`~/.wine`), and the Steam prefix tied to the original's install directory.
The lookup recognizes both root-level stores and Chromium's `Default`
profile, including those inside a `User Data` directory. Several candidates
produce a message with their paths and skip browser-save copying. Close the
original game before copying its saves.

RPGMrt seeds the private profile once at copy creation. Before launching
an older translated Proton copy that has no private profile, RPGMrt can seed
it from that copy's own prefix. A normal rebuild retains the copy's full
profile. With the replace-saves option, a single identifiable original
profile seeds the new copy after the previous copy's full profile is
preserved in the saves backup. If the original has no unique candidate, the
rebuild retains the previous browser profile.

The two Windows NW.js sample builds use local files for game saves. In the MV
1.6.1 build, `StorageManager.isLocalMode` checks `Utils.isNwjs` and
`StorageManager.localFileDirectoryPath` resolves to `www/save/`. An enabled
global-state plugin also writes a separate file under the game's top-level
`save/` when running in NW.js. In the MZ 1.3.3 build,
`StorageManager.isLocalMode` likewise checks `Utils.isNwjs` and
`StorageManager.fileDirectoryPath` resolves to the top-level `save/`, where the
sample already has `.rmmzsave` files. Inspection of the enabled plugins found
no override that redirects game slots into browser storage in either build.
Other builds still need verification.

## Current code versus the policy

- Each new target copy includes the original's in-folder saves, including
  `save/`, `www/save/`, `package.nw/save/` and `savedata/`, with case
  variants supported.
- `rpgmrt inject <game> --fresh` rebuilds the selected target's game files and
  carries over that copy's current saves, Proton prefix and existing backups.
  It stages the old copy on the same filesystem and checks each move before
  discarding it. If a rebuild fails after staging, the next operation tries to
  restore the previous copy. If it cannot identify a safe restore, it gives the
  staging folder and manual recovery instructions.
- `rpgmrt inject <game> --fresh --replace-saves` uses the original's in-folder
  saves and backs up the copy's previous saves under
  `<copy>/.rpgmrt-backup/saves-<timestamp>/`. Relative paths are preserved,
  so `save/` and `www/save/` stay distinct in a backup.
- The GUI's **Rebuild working copy** dialog has the same default-off
  **Use the original’s saves** option.
- Switching a game between load-time translation and **Write translations
  into a game copy** (the game page's **⋯** menu, or `--mode` on `translate`
  and `inject`) changes the working copy in place and never touches its
  saves, in either direction. Data files in the copy that were changed outside
  RPGMrt are backed up under `<copy>/.rpgmrt-backup/data-<timestamp>/` before
  a switch back to load-time translation replaces them.

The `.rpgmrt-source` marker records the original path and target language in
v1 JSON. Older copies may have a marker containing only the original path.
A rebuild's staging area contains `rebuild.json`, which records each
preservation move in v1 JSON. Newer marker or journal versions stop recovery
with the existing files intact. New sessions in a copy's
`translator_launch.log` have a `[v1]` marker in the launch header.
