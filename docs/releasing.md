# Build and check a release

Run `tools/release.sh` from a checkout on Linux x86-64. The script uses
the locked Cargo dependencies and runs offline. Install the Rust targets
`x86_64-unknown-linux-gnu` and `x86_64-pc-windows-gnu`, and populate the
Cargo cache for both targets before going offline. The packaging tools are
Bash, awk, jq, diff, flock, tar, gzip, zip and the standard GNU core utilities. Install a
native C toolchain and the MinGW-w64 x86-64 compiler and binutils for the
GNU Windows target. The Windows build uses MinGW's `windres` to embed the
icon. Set `RPGMRT_WINDRES` to override the executable name.

Use a Linux build host or target linker and sysroot with the oldest glibc
version you plan to support. Inspect the archive's binary with
`objdump -T rpgmrt` to determine its required glibc symbol versions.

The script writes these files under `target/release-artifacts/`:

| File | Contents |
| --- | --- |
| `rpgmrt-<version>-linux-x86_64.tar.gz` | Release-profile binary, README, install guide, MIT license, third-party notices, desktop entry and SVG icon |
| `rpgmrt-<version>-windows-x86_64.zip` | Release-profile Windows executable `rpgmrt.exe` with embedded icon, the `rpgmrt.com` console launcher, README, install guide, MIT license and third-party notices |
| `rpgmrt-<version>-SHA256SUMS` | SHA-256 digest of each archive |

The archives use the version from `Cargo.toml`. The command `rpgmrt --version`
and the GUI status bar add the short Git commit hash when building in a Git
checkout. Build from the commit you intend to ship.

Each archive's `THIRD-PARTY-LICENSES` lists the target's normal dependencies
from offline Cargo metadata, including local license texts where available.
It also covers the embedded fonts and other assets. Review the generated
notices for copyleft obligations before publishing.

## Release checks

Run the full gate, `tools/gate.sh full` (fmt, clippy and every test tier).
Replace `<version>` with the package version in the following
commands. Run from the checkout with Wine available.

```sh
version='<version>'
repo="$PWD"
artifacts="$repo/target/release-artifacts"
(cd "$artifacts" && sha256sum -c "rpgmrt-$version-SHA256SUMS")

scratch=$(mktemp -d "$repo/target/release-smoke.XXXXXXXX")
mkdir "$scratch/home"
tar -xzf "$artifacts/rpgmrt-$version-linux-x86_64.tar.gz" -C "$scratch"
linux="$scratch/rpgmrt-$version-linux-x86_64/rpgmrt"
RPGMRT_HOME="$scratch/home" "$linux" --version
RPGMRT_HOME="$scratch/home" "$linux" hardware
RPGMRT_HOME="$scratch/home" "$linux" models

unzip -q "$artifacts/rpgmrt-$version-windows-x86_64.zip" -d "$scratch"
WINEPREFIX="$repo/target/wine-prefix" WINEDLLOVERRIDES='mscoree,mshtml,winemenubuilder.exe=' \
    WINEDEBUG=-all wine "$scratch/rpgmrt-$version-windows-x86_64/rpgmrt.com" --version
rm -rf -- "$scratch"
```

`rpgmrt.com` is the console launcher; it runs `rpgmrt.exe` beside it, so the
Windows command checks both. Check that both version commands name the intended commit and that the Linux
commands can enumerate hardware and the embedded model catalogue. Use
[`tools/windows-gate.sh`](../tools/windows-gate.sh) for the broader Windows test
suite and Wine prefix setup.

## Publishing to the public repo

The public repository, `https://github.com/Gauge/RPGMrt`, is published from
release tags of this repository. It has its own history: each release is one
commit of the exported tree, never a push of this repository's history.

1. **Export the tag.** From a checkout of this repository:

   ```sh
   tools/export-public.sh vX.Y.Z ../rpgmrt-public-vX.Y.Z
   ```

   The script runs `git archive` on the tag, removes every path listed in the
   tag's `tools/public-exclude.txt`, and removes the export's own private
   inputs (`tools/public-exclude.txt`, `tools/public-guard.txt`) and
   `.git-blame-ignore-revs`. It then scans the tree and exits with status 1
   if it finds a task id, owner phrasing, a private term from
   `tools/public-guard.txt`, a relative link that does not resolve (reported
   separately when it points at an excluded file), a mention of an excluded
   file, or a file over 20 MB. It prints the file count, the size, the
   excluded paths and each check's hit count; all hits are written next to
   the tree as `<dest-dir>.guard.txt`. Fix every hit in this repository,
   tag again, and re-export. Never edit the exported tree by hand.

2. **Commit the tree in a separate clone of the public repository.** Replace
   the clone's contents with the exported tree, keeping only its `.git`:

   ```sh
   git clone https://github.com/Gauge/RPGMrt.git ../rpgmrt-public
   cd ../rpgmrt-public
   git rm -rq --ignore-unmatch .
   cp -a ../rpgmrt-public-vX.Y.Z/. .
   git add -A
   git status --short   # review: only the expected changes
   git commit -m "RPGMrt X.Y.Z"
   git tag vX.Y.Z
   ```

   The first publish is a single commit on an empty repository. Check that the
   clone builds and passes the gate before pushing; the exported tree has no
   Git metadata, so set `RPGMRT_BUILD_COMMIT` to the short commit the export
   printed when building from it outside the clone.

3. **Push** the branch and the tag: `git push origin main vX.Y.Z`.

4. **Create the release** with both packages and the checksums built by
   `tools/release.sh` from the same tag:

   ```sh
   artifacts=<private checkout>/target/release-artifacts
   gh release create vX.Y.Z --repo Gauge/RPGMrt --title "RPGMrt X.Y.Z" \
       --notes-file <release notes from CHANGELOG.md> \
       "$artifacts/rpgmrt-X.Y.Z-linux-x86_64.tar.gz" \
       "$artifacts/rpgmrt-X.Y.Z-windows-x86_64.zip" \
       "$artifacts/rpgmrt-X.Y.Z-SHA256SUMS"
   ```

   Verify the uploaded files against `SHA256SUMS` after the release is up.

5. **Check the download page**, <https://gauge.github.io/RPGMrt/>. The
   `Download page` workflow publishes `site/` again for each release and links
   the new packages. It finds them by the end of their names
   (`tools/site_release.py`), so keep the `-windows-x86_64.zip` and
   `-linux-x86_64.tar.gz` endings.

## Package contents and sizes

Built with `tools/release.sh` from a clean detached worktree of
`1767a53` (version 0.18.0, so `--version` prints `0.18.0+1767a53`) on
2026-11-27. Both archives verified with `sha256sum -c`. Smoke: the Linux
binary ran `--version` and `hardware`; under Wine, the zip's `rpgmrt.com
--version` printed `rpgmrt 0.18.0+1767a53`.

| Archive | Bytes |
| --- | ---: |
| `rpgmrt-0.18.0-linux-x86_64.tar.gz` | 45,239,657 |
| `rpgmrt-0.18.0-windows-x86_64.zip` | 43,068,478 |

`rpgmrt-0.18.0-linux-x86_64/`:

| File | Bytes |
| --- | ---: |
| `rpgmrt` (mode 755) | 92,549,736 |
| `THIRD-PARTY-LICENSES` | 2,994,018 |
| `README.md` | 26,969 |
| `install-guide.md` | 9,892 |
| `LICENSE` | 1,080 |
| `rpgmrt.svg` | 353 |
| `rpgmrt.desktop` | 135 |

`rpgmrt-0.18.0-windows-x86_64/`:

| File | Bytes |
| --- | ---: |
| `rpgmrt.exe` | 85,476,828 |
| `THIRD-PARTY-LICENSES` | 2,256,515 |
| `rpgmrt.com` (console launcher) | 456,608 |
| `README.md` | 26,969 |
| `install-guide.md` | 9,892 |
| `LICENSE` | 1,080 |

Each `THIRD-PARTY-LICENSES` lists the bundled fonts (OFL), every bundled
game plugin (`RPGMrtBootGuard.js`, `RPGMrtExplorer.js`, `RPGMrtObserve.js`,
`RPGMrtPlayer.js`, `TranslatorTextFit.js`) and the target's crates with
their licence texts.

## 1.0 draft

The CHANGELOG entry for 1.0, drafted for players. It summarises
every release since 0.15.0 (0.15.1 to 0.18.0) and the work merged after
0.18.0. `CHANGELOG.md` and the version are unchanged until the release.

```markdown
## 1.0.0 — <date>

RPGMrt 1.0 is tuned for **Japanese → English**. Other language pairs work;
their models and prompts are tuned in later versions.

### Added
- **Auto fix.** A toggle beside Translate on the game page. While you play,
  it notices text still shown in the original language and translates it,
  together with the rest of that map or menu. The answers appear on screen
  a few seconds later, including on a message you have stopped on. Lines
  that failed before are retried with your Improve model. With a local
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
- **Improve model.** Choose the model in **Translator** that finishes the
  lines Translate couldn't do. RPGMrt shows how fast each model runs on
  your PC and never picks one for you.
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
  also replay one issue, compare two runs, check a whole folder, and play
  from New Game like a player before sweeping the rest (`--driver play`).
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
- Translation no longer changes how a game behaves: item names that a
  game's script compares stay as they are in the game files (menus still
  show them translated), and plugin settings that name a font, a file or an
  identifier are left alone.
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

### Known limits
- Windows is verified in a Windows 11 virtual machine without a GPU. Local
  models on CUDA or Vulkan and RPG Maker MZ games have not been tested on
  real Windows hardware.
```

