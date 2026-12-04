# Build and check a release

Run `tools/release.sh` from a checkout on Linux x86-64. The script uses
the locked Cargo dependencies. Cargo runs offline, but the first run fetches the
pinned CTranslate2 and SentencePiece sources with git. Install the Rust targets
`x86_64-unknown-linux-gnu` and `x86_64-pc-windows-gnu`, and populate the
Cargo cache for both targets first. The packaging tools are
Bash, awk, jq, diff, flock, tar, gzip, zip and the standard GNU core utilities. Install
git, CMake, Ninja, a native C and C++ toolchain, and the MinGW-w64 x86-64 C and
C++ compilers and binutils for the
GNU Windows target. The Windows build uses MinGW's `windres` to embed the
icon. Set `RPGMRT_WINDRES` to override the executable name.

Use a Linux build host or target linker and sysroot with the oldest glibc
version you plan to support. Inspect the archive's binary with
`objdump -T rpgmrt` to determine its required glibc symbol versions.

The script writes these files under `target/release-artifacts/`:

| File | Contents |
| --- | --- |
| `rpgmrt-<version>-linux-x86_64.tar.gz` | Release-profile binary, the `rpgmrt-ct2` CPU engine, README, install guide, MIT license, third-party notices, desktop entry and icons |
| `rpgmrt-<version>-windows-x86_64.zip` | Release-profile Windows executable `rpgmrt.exe` with embedded icon, the `rpgmrt.com` console launcher, the `rpgmrt-ct2.exe` CPU engine, README, install guide, MIT license and third-party notices |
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
