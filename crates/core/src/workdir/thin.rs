//! The thin working copy: a copy that shares the original's bytes instead of
//! duplicating them.
//!
//! Every file is linked unless something writes it: a reflink (btrfs, XFS,
//! ReFS) when the file system can clone it, else a hard link when both trees
//! are on one volume, else a plain copy. Real files (their own inode) are
//! only what RPGT or the game writes:
//!
//! * RPGT: the plugin list, the translation file and its backup, every
//!   `rpgmrt-*` and dot file, `package.json` and the title page, and in copy
//!   mode the data files the injector edits (JSON, wrapped JS, CSV and text
//!   under the data folder) and the game's plugin sources;
//! * the game: save folders, dot folders (the browser profile, the Proton
//!   prefix, RPGT's state), and any file a session was seen writing.
//!
//! Every RPGT write goes through `platform::verify_write`, which gives a
//! hard-linked file its own inode first. A game writing into a linked file
//! would change the original, so each hard link's size and modification time
//! are recorded at build time and checked after every session
//! (`after_session`); a changed file is reported, unlinked and kept as a real
//! file from then on.
//!
//! Load-time translation uses a thin copy and a game copy a full one
//! (`game_mode::layout`); `working_copy` set by hand overrides both.

use crate::platform::{self, PlacedCounts};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs;
use std::path::{Component, Path, PathBuf};

/// Written at the root of every copy: how it was built.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Layout {
    Full,
    Thin,
}

impl Layout {
    pub fn from_setting(value: &str) -> Layout {
        if value.eq_ignore_ascii_case("thin") {
            Layout::Thin
        } else {
            Layout::Full
        }
    }
}

use crate::game_store::{read_manifest, write_manifest, LinkedFile, Manifest, MANIFEST_VERSION};

/// How a copy is built: the layout, the translation mode and the game folders.
pub(crate) struct Plan {
    pub unity: bool,
    pub layout: Layout,
    pub load_time: bool,
    pub js_base: PathBuf,
    pub data_base: PathBuf,
    /// Files a session was seen writing, relative to the game root.
    pub written: BTreeSet<String>,
    /// The game's engine: its save files and the data files it rewrites.
    pub engine: &'static dyn crate::engine::DataAdapter,
}

impl Plan {
    /// The plan for the game's own mode (`game_mode`): its per-game
    /// choice, the Settings default or what its existing copy says.
    pub fn for_game(g: &crate::detect::Game) -> Plan {
        Plan::for_settings(&crate::config::load_config(), g)
    }

    pub fn for_settings(cfg: &crate::config::Settings, g: &crate::detect::Game) -> Plan {
        Plan::for_mode(
            g,
            crate::game_mode::layout(cfg, g),
            crate::game_mode::mode(cfg, g).uses_file(),
        )
    }

    pub fn for_mode(g: &crate::detect::Game, layout: Layout, load_time: bool) -> Plan {
        Plan {
            unity: g.engine == crate::engine::EngineKind::Unity,
            layout,
            load_time,
            js_base: PathBuf::from(&g.js_base),
            data_base: PathBuf::from(&g.data_base),
            written: written_files(&g.path),
            engine: crate::engine::data_for(g),
        }
    }

    /// Whether `relative` (from the game root) may share the original's bytes.
    pub fn may_link(&self, relative: &Path) -> bool {
        !real_file(
            relative,
            &self.js_base,
            &self.data_base,
            self.load_time,
            &self.written,
            self.engine,
        )
    }
}

fn slashed(relative: &Path) -> String {
    relative
        .components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

/// Whether `relative` must be a file of its own in the copy.
pub(crate) fn real_file(
    relative: &Path,
    js_base: &Path,
    data_base: &Path,
    load_time: bool,
    written: &BTreeSet<String>,
    engine: &dyn crate::engine::DataAdapter,
) -> bool {
    // A save the game writes in place must never share the original's inode.
    if engine.is_save_path(relative) && !engine.is_built(relative, data_base) {
        return true;
    }
    let mut parts = Vec::new();
    for component in relative.components() {
        let Component::Normal(name) = component else {
            return true;
        };
        let name = name.to_string_lossy();
        if name.starts_with('.')
            || name.eq_ignore_ascii_case("save")
            || name.eq_ignore_ascii_case("savedata")
        {
            return true;
        }
        parts.push(name.into_owned());
    }
    let Some(name) = parts.last().map(|n| n.to_ascii_lowercase()) else {
        return true;
    };
    if crate::game_store::written_by_rpgt(&name)
        || name == crate::game_store::POLICY_FILE
        || name == "translator_launch.log"
        || name == "package.json"
        || name == "index.html"
        || written.contains(&slashed(relative))
    {
        return true;
    }
    if let Some(rest) = strip_ignore_case(relative, js_base) {
        let mut inner = rest.components();
        match (inner.next(), inner.next()) {
            (Some(first), None) if first.as_os_str().eq_ignore_ascii_case("plugins.js") => {
                return true
            }
            (Some(first), Some(_))
                if !load_time && first.as_os_str().eq_ignore_ascii_case("plugins") =>
            {
                return true
            }
            _ => {}
        }
    }
    if !load_time && strip_ignore_case(relative, data_base).is_some() {
        let extension = relative
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase());
        if extension.is_some_and(|e| engine.injected_data_types().contains(&e.as_str())) {
            return true;
        }
    }
    false
}

/// `path` without `prefix`, comparing components without ASCII case (a
/// game's `js` may be `JS` on Windows). An empty prefix matches nothing.
fn strip_ignore_case<'a>(path: &'a Path, prefix: &Path) -> Option<&'a Path> {
    if prefix.as_os_str().is_empty() {
        return None;
    }
    let mut parts = path.components();
    for want in prefix.components() {
        let got = parts.next()?;
        if !got
            .as_os_str()
            .to_string_lossy()
            .eq_ignore_ascii_case(&want.as_os_str().to_string_lossy())
        {
            return None;
        }
    }
    Some(parts.as_path())
}

fn modified_nanos(meta: &fs::Metadata) -> u128 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos())
}

/// Drop `relative` from a copy's list of hard links, after the copy removed
/// its own link to that file. A copy without a manifest has nothing to drop.
pub(crate) fn forget_linked(copy: &Path, relative: &Path) -> Result<()> {
    let Some(mut manifest) = read_manifest(copy)? else {
        return Ok(());
    };
    if manifest.linked.remove(&slashed(relative)).is_some() {
        write_manifest(copy, &manifest)?;
    }
    Ok(())
}

/// Build `to` from `original` with `plan`, then record how.
pub(crate) fn build(original: &Path, to: &Path, plan: &Plan) -> Result<PlacedCounts> {
    let may_link = |relative: &Path| plan.layout == Layout::Thin && plan.may_link(relative);
    let tree = if plan.unity {
        let skip: &[&str] = if crate::engine::unity::files::loose_prefix(original)? {
            &[".proton", "pfx"]
        } else {
            &[".proton"]
        };
        platform::thin_copy_tree_skipping(original, to, &may_link, skip)?
    } else {
        platform::thin_copy_tree(original, to, &may_link)?
    };
    let mut linked = BTreeMap::new();
    for relative in &tree.linked {
        let meta = fs::metadata(to.join(relative))?;
        linked.insert(
            slashed(relative),
            LinkedFile {
                size: meta.len(),
                modified: modified_nanos(&meta),
            },
        );
    }
    let manifest = Manifest {
        version: MANIFEST_VERSION,
        layout: plan.layout,
        load_time: plan.load_time,
        built: tree.counts,
        linked,
    };
    write_manifest(to, &manifest)?;
    Ok(tree.counts)
}

use crate::game_store::written_list;

// Written paths are relative. A reserved absolute entry keeps the JSON a list
// of strings so older readers still learn every real path after a downgrade.
const WRITTEN_LIST_VERSION: &str = "/rpgmrt-copy-written-v1";

fn written_files(original: &Path) -> BTreeSet<String> {
    written_list(original).map_or_else(BTreeSet::new, |list| read_written(&list))
}

fn read_written(list: &Path) -> BTreeSet<String> {
    fs::read(list)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<BTreeSet<String>>(&bytes).ok())
        .map(|mut paths| {
            paths.remove(WRITTEN_LIST_VERSION);
            paths
        })
        .unwrap_or_default()
}

/// After a session: every hard link whose size or modification time moved
/// since the build was written through, which changed the original too.
/// Each is recorded as a file of its own for the next build, given its own
/// inode now, and returned (relative to the copy).
pub(crate) fn after_session(copy: &Path, original: &Path) -> Result<Vec<String>> {
    after_session_at(copy, original, written_list(original).as_deref())
}

fn after_session_at(copy: &Path, original: &Path, list: Option<&Path>) -> Result<Vec<String>> {
    let Ok(Some(mut manifest)) = read_manifest(copy) else {
        return Ok(Vec::new());
    };
    let mut changed = Vec::new();
    for (relative, built) in &manifest.linked {
        let path = copy.join(relative);
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        // A link RPGT broke before writing has its own inode now.
        let still_linked = platform::file_inode(&path).ok().is_some_and(|inode| {
            platform::file_inode(&original.join(relative)).ok() == Some(inode)
        });
        if !still_linked {
            continue;
        }
        if meta.len() != built.size || modified_nanos(&meta) != built.modified {
            changed.push(relative.clone());
        }
    }
    if changed.is_empty() {
        return Ok(changed);
    }
    if let Some(list) = list {
        let mut written = read_written(list);
        written.extend(changed.iter().cloned());
        written.insert(WRITTEN_LIST_VERSION.into());
        if let Some(parent) = list.parent() {
            fs::create_dir_all(parent)?;
        }
        crate::config::atomic_write(list, &serde_json::to_vec(&written)?)?;
    }
    for relative in &changed {
        platform::break_link(&copy.join(relative))?;
        manifest.linked.remove(relative);
    }
    write_manifest(copy, &manifest)?;
    Ok(changed)
}

/// The after-session check as the player sees it: each file written through
/// a link goes into the issue log, and the returned lines say what happened.
pub(crate) fn report_after_session(copy: &Path) -> Vec<String> {
    let Ok(Some(source)) = super::read_source(copy) else {
        return Vec::new();
    };
    let changed = match after_session(copy, &source.original) {
        Ok(changed) => changed,
        Err(error) => {
            return vec![format!(
                "Could not check the files the working copy shares with the original: {error:#}"
            )]
        }
    };
    if !changed.is_empty() {
        match crate::diagnostics::PlayIssues::for_game(&source.original, copy) {
            Ok(mut issues) => {
                for relative in &changed {
                    if let Err(error) = issues.written_through_link(relative) {
                        eprintln!("could not record a write through a link: {error:#}");
                    }
                }
            }
            Err(error) => eprintln!("could not open the issue log: {error:#}"),
        }
    }
    changed
        .iter()
        .map(|relative| {
            format!(
                "The game wrote into {relative}, which the working copy shared with the \
                 original game, so the original file changed too. Verify the game's files \
                 (for example in Steam) to restore it. The working copy now keeps its own \
                 copy of this file."
            )
        })
        .collect()
}

/// The layout recorded when the copy was built or last changed.
pub fn recorded_layout(copy: &Path) -> Option<Layout> {
    read_manifest(copy)
        .ok()
        .flatten()
        .map(|manifest| manifest.layout)
}

/// Change an existing copy's layout in place for `plan` (see
/// `workdir::relayout`): a file the plan keeps real that still shares the
/// original's inode gets its own; a file the plan may link that matches the
/// original is linked (or cloned) again. The manifest is rewritten with the
/// new layout, mode and every hard link's size and time, so the
/// after-session check covers the relaid copy.
pub(crate) fn relayout(
    original: &Path,
    copy: &Path,
    plan: &Plan,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<PlacedCounts> {
    let original = original.canonicalize()?;
    let mut files = Vec::new();
    collect(&original, Path::new(""), &mut files)?;
    let same_volume = platform::same_volume(&original, copy).unwrap_or(false);
    let total = files.len() as u64;
    let mut counts = PlacedCounts::default();
    let mut linked = BTreeMap::new();
    for (done, relative) in files.iter().enumerate() {
        progress(done as u64, total);
        let from = original.join(relative);
        let to = copy.join(relative);
        let Ok(meta) = fs::symlink_metadata(&to) else {
            continue;
        };
        if !meta.is_file() || platform::is_link(&meta) {
            continue;
        }
        let shared = platform::file_inode(&from).ok() == platform::file_inode(&to).ok();
        let may_link = plan.layout == Layout::Thin && plan.may_link(relative);
        if !may_link {
            if shared && platform::break_link(&to)? {
                counts.copied += 1;
            }
            continue;
        }
        if !shared && platform::unshared_bytes(&to) != Some(0) {
            let same = fs::metadata(&from).map(|m| m.len()).ok() == Some(meta.len())
                && fs::read(&from)? == fs::read(&to)?;
            // A file changed in the copy stays as it is.
            if same {
                match platform::replace_from(&from, &to, same_volume)? {
                    platform::Placed::Cloned => counts.cloned += 1,
                    platform::Placed::Linked => counts.linked += 1,
                    platform::Placed::Copied => counts.copied += 1,
                }
            }
        }
        if platform::file_inode(&from).ok() == platform::file_inode(&to).ok() {
            let meta = fs::metadata(&to)?;
            linked.insert(
                slashed(relative),
                LinkedFile {
                    size: meta.len(),
                    modified: modified_nanos(&meta),
                },
            );
        }
    }
    progress(total, total);
    let built = read_manifest(copy)
        .ok()
        .flatten()
        .map(|manifest| manifest.built)
        .unwrap_or_default();
    write_manifest(
        copy,
        &Manifest {
            version: MANIFEST_VERSION,
            layout: plan.layout,
            load_time: plan.load_time,
            built,
            linked,
        },
    )?;
    Ok(counts)
}

/// Every regular file under `dir`, as paths from the root, skipping RPGT's
/// own dot folders, saves and links.
fn collect(root: &Path, relative: &Path, out: &mut Vec<std::path::PathBuf>) -> Result<()> {
    let dir = root.join(relative);
    for entry in fs::read_dir(&dir).with_context(|| format!("reading {}", dir.display()))? {
        let entry = entry?;
        let name = entry.file_name();
        let lossy = name.to_string_lossy();
        if lossy.starts_with('.')
            || lossy.eq_ignore_ascii_case("save")
            || lossy.eq_ignore_ascii_case("savedata")
        {
            continue;
        }
        let kind = entry.file_type()?;
        let path = relative.join(&name);
        if kind.is_dir() {
            collect(root, &path, out)?;
        } else if kind.is_file() {
            out.push(path);
        }
    }
    Ok(())
}

/// What a copy costs on disk now.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct CopyInfo {
    pub layout: Option<Layout>,
    /// The counts recorded when the copy was built.
    pub built: Option<PlacedCounts>,
    /// Files that still share the original's inode.
    pub linked: u64,
    /// Files of their own that share extents with another file.
    pub cloned: u64,
    /// Files of their own whose bytes are all their own.
    pub copied: u64,
    /// The sum of the copy's file sizes.
    pub apparent_bytes: u64,
    /// Bytes only this copy holds: linked files count nothing, cloned files
    /// count their unshared extents where the file system reports them.
    pub used_bytes: u64,
    /// Whether every cloned byte could be measured; false on file systems
    /// that cannot report shared extents, where own files count in full.
    pub measured: bool,
}

/// Measure the copy at `copy` against the original it was made from.
pub fn info(copy: &Path, original: &Path) -> Result<CopyInfo> {
    let mut info = CopyInfo {
        measured: true,
        ..CopyInfo::default()
    };
    if let Ok(Some(manifest)) = read_manifest(copy) {
        info.layout = Some(manifest.layout);
        info.built = Some(manifest.built);
    }
    let mut seen = HashSet::new();
    walk(copy, copy, original, &mut seen, &mut info)?;
    Ok(info)
}

fn walk(
    dir: &Path,
    copy: &Path,
    original: &Path,
    seen: &mut HashSet<(u64, u64)>,
    info: &mut CopyInfo,
) -> Result<()> {
    for entry in fs::read_dir(dir).with_context(|| format!("could not read {}", dir.display()))? {
        let path = entry?.path();
        let meta = fs::symlink_metadata(&path)?;
        if platform::is_link(&meta) {
            continue;
        }
        if meta.is_dir() {
            walk(&path, copy, original, seen, info)?;
            continue;
        }
        if !meta.is_file() {
            continue;
        }
        info.apparent_bytes += meta.len();
        let identity = platform::file_inode(&path)?;
        let relative = path.strip_prefix(copy)?;
        let shared_with_original = platform::link_count(&path)? > 1
            && platform::file_inode(&original.join(relative)).is_ok_and(|o| o == identity);
        if shared_with_original {
            info.linked += 1;
            continue;
        }
        // Unicode-name aliases inside the copy share one inode: count it once.
        if !seen.insert(identity) {
            continue;
        }
        match platform::unshared_bytes(&path) {
            Some(own) => {
                info.used_bytes += own;
                if own < meta.len() && meta.len() > 0 {
                    info.cloned += 1;
                } else {
                    info.copied += 1;
                }
            }
            None => {
                info.measured = false;
                info.used_bytes += meta.len();
                info.copied += 1;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Scratch(PathBuf);

    impl Scratch {
        /// A fresh folder under `parent`, removed on drop.
        fn under(parent: &Path, tag: &str) -> Scratch {
            fs::create_dir_all(parent).unwrap();
            let pid = std::process::id();
            for index in 0.. {
                let path = parent.join(format!("rpgt-thin-{tag}-{pid}-{index}"));
                match fs::create_dir(&path) {
                    Ok(()) => return Scratch(path),
                    Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                    Err(error) => panic!("creating {}: {error}", path.display()),
                }
            }
            unreachable!()
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// The system temp folder, and one beside the build output. On a
    /// typical Linux box these are tmpfs and the home file system, which
    /// gives the test one root with hard links only and one with reflinks.
    fn roots() -> Vec<PathBuf> {
        vec![
            std::env::temp_dir(),
            Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../..")).join("target/thin-tests"),
        ]
    }

    fn write(path: &Path, bytes: &[u8]) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }

    const FILES: &[&str] = &[
        "Game.exe",
        "nw.dll",
        "resources.pak",
        "icudtl.dat",
        "package.json",
        "www/index.html",
        "www/js/rpg_core.js",
        "www/js/libs/pixi.js",
        "www/js/plugins.js",
        "www/js/plugins/Talk.js",
        "www/data/Map001.json",
        "www/data/Messages.csv",
        "www/data/Completed/Title.png_",
        "www/img/pictures/Title.png",
        "www/img/system/Window.rpgmvp",
        "www/audio/bgm/Theme.ogg",
        "www/movies/Intro.webm",
        "www/fonts/mplus.ttc",
        "www/effects/Blast.efkefc",
        "www/notes.txt",
        "www/save/file1.rpgsave",
        "rpgmrt-translation.japanese_english.json",
        "rpgmrt-translation.japanese_english.json.bak",
        ".proton/pfx/icon.png",
    ];

    fn game(root: &Path) {
        for (index, name) in FILES.iter().enumerate() {
            // Larger than one block so a clone shares real extents.
            write(&root.join(name), &vec![b'a' + index as u8; 64 * 1024]);
        }
    }

    fn hash_tree(root: &Path) -> Vec<(PathBuf, [u8; 32], u128, u64)> {
        use sha2::{Digest, Sha256};
        fn visit(root: &Path, dir: &Path, out: &mut Vec<(PathBuf, [u8; 32], u128, u64)>) {
            let mut entries: Vec<_> = fs::read_dir(dir).unwrap().map(|e| e.unwrap()).collect();
            entries.sort_by_key(|e| e.file_name());
            for entry in entries {
                let path = entry.path();
                let meta = fs::symlink_metadata(&path).unwrap();
                let relative = path.strip_prefix(root).unwrap().to_path_buf();
                if meta.is_dir() {
                    out.push((relative, [0; 32], 0, 0));
                    visit(root, &path, out);
                } else {
                    let digest = Sha256::digest(fs::read(&path).unwrap());
                    out.push((relative, digest.into(), modified_nanos(&meta), meta.len()));
                }
            }
        }
        let mut out = Vec::new();
        visit(root, root, &mut out);
        out
    }

    fn plan(load_time: bool) -> Plan {
        Plan {
            unity: false,
            layout: Layout::Thin,
            load_time,
            js_base: PathBuf::from("www/js"),
            data_base: PathBuf::from("www/data"),
            written: BTreeSet::new(),
            engine: crate::engine::default_data(),
        }
    }

    /// Whether a reflink works between two files in `dir`.
    fn reflinks_in(dir: &Path) -> bool {
        let probe = Scratch::under(dir, "probe");
        write(&probe.0.join("from/a"), &[7; 64 * 1024]);
        let tree = platform::thin_copy_tree(&probe.0.join("from"), &probe.0.join("to"), &|_| false)
            .unwrap();
        tree.counts.cloned == 1
    }

    #[test]
    fn only_what_is_written_is_a_real_file() {
        let copy_mode = plan(false);
        let load_time = plan(true);
        for linked in [
            "Game.exe",
            "nw.dll",
            "resources.pak",
            "icudtl.dat",
            "locales/en-US.pak",
            "www/js/rpg_core.js",
            "www/js/libs/pixi.js",
            "www/JS/main.js",
            "www/data/Completed/Title.png_",
            "www/data/pictures.png",
            "www/img/pictures/Title.png",
            "www/fonts/mplus.ttc",
            "www/effects/Blast.efkefc",
            "www/js/libs/effekseer.wasm",
            "www/notes.txt",
        ] {
            assert!(
                copy_mode.may_link(Path::new(linked)),
                "{linked} (copy mode)"
            );
            assert!(
                load_time.may_link(Path::new(linked)),
                "{linked} (load time)"
            );
        }
        for real in [
            "www/js/plugins.js",
            "www/save/file1.rpgsave",
            "www/save/shot.png",
            "www/SaveData/shot.png",
            ".proton/pfx/icon.png",
            ".rpgmrt/nw-profile/Default/a.png",
            ".rpgmrt-source",
            "rpgmrt-translation.japanese_english.json",
            "rpgmrt-translation.japanese_english.json.bak",
            "rpgmrt-game-errors.jsonl",
            "package.json",
            "www/index.html",
        ] {
            assert!(!copy_mode.may_link(Path::new(real)), "{real} (copy mode)");
            assert!(!load_time.may_link(Path::new(real)), "{real} (load time)");
        }
        // The injector's files: real in copy mode, linked at load time.
        for injected in [
            "www/data/Map001.json",
            "www/data/Backup/Map001.json",
            "www/data/Messages.csv",
            "www/data/Messages.txt",
            "www/data/Custom.js",
            "www/js/plugins/Talk.js",
        ] {
            assert!(
                !copy_mode.may_link(Path::new(injected)),
                "{injected} (copy mode)"
            );
            assert!(
                load_time.may_link(Path::new(injected)),
                "{injected} (load time)"
            );
        }
        // A file a session was seen writing stays real from then on.
        let mut learned = plan(true);
        learned.written.insert("www/notes.txt".into());
        assert!(!learned.may_link(Path::new("www/notes.txt")));
        // A game without the www folder.
        let plain = Plan {
            js_base: "js".into(),
            data_base: "data".into(),
            ..plan(false)
        };
        assert!(plain.may_link(Path::new("js/rmmz_core.js")));
        assert!(!plain.may_link(Path::new("js/plugins.js")));
        assert!(!plain.may_link(Path::new("data/System.json")));
    }

    #[test]
    fn a_thin_copy_clones_when_it_can_and_links_the_rest_when_it_cannot() {
        for root in roots() {
            for load_time in [false, true] {
                let scratch = Scratch::under(&root, "chain");
                let original = scratch.0.join("Game");
                let copy = scratch.0.join("Game.english");
                game(&original);
                let reflinks = reflinks_in(&scratch.0);
                let plan = plan(load_time);
                let counts = build(&original, &copy, &plan).unwrap();
                let total = FILES.len() as u64;
                let linkable = FILES
                    .iter()
                    .filter(|name| plan.may_link(Path::new(name)))
                    .count() as u64;
                assert_eq!(counts.cloned + counts.linked + counts.copied, total);
                for name in FILES {
                    let a = platform::file_inode(&original.join(name)).unwrap();
                    let b = platform::file_inode(&copy.join(name)).unwrap();
                    if a == b {
                        assert!(plan.may_link(Path::new(name)), "{name} must be real");
                        assert!(!reflinks, "{name} was linked although reflinks work");
                    } else if !reflinks {
                        assert!(!plan.may_link(Path::new(name)), "{name} was copied");
                    }
                    assert_eq!(
                        fs::read(original.join(name)).unwrap(),
                        fs::read(copy.join(name)).unwrap()
                    );
                }
                if reflinks {
                    assert_eq!(counts.cloned, total, "{}: {counts:?}", root.display());
                } else {
                    assert_eq!(counts.linked, linkable, "{}: {counts:?}", root.display());
                    assert_eq!(counts.copied, total - linkable);
                }
                let manifest = read_manifest(&copy).unwrap().unwrap();
                assert_eq!(manifest.layout, Layout::Thin);
                assert_eq!(manifest.load_time, load_time);
                assert_eq!(manifest.built, counts);
                assert_eq!(manifest.linked.len() as u64, counts.linked);
                let info = info(&copy, &original).unwrap();
                assert_eq!(info.linked, counts.linked);
                eprintln!(
                    "{} load_time={load_time}: reflinks {reflinks}, {counts:?}, used {} of {}",
                    root.display(),
                    info.used_bytes,
                    info.apparent_bytes
                );
            }
        }
    }

    #[test]
    fn a_full_copy_never_hard_links() {
        for root in roots() {
            let scratch = Scratch::under(&root, "full");
            let original = scratch.0.join("Game");
            let copy = scratch.0.join("Game.english");
            game(&original);
            let plan = Plan {
                layout: Layout::Full,
                ..plan(true)
            };
            let counts = build(&original, &copy, &plan).unwrap();
            assert_eq!(counts.linked, 0);
            for name in FILES {
                assert_ne!(
                    platform::file_inode(&original.join(name)).unwrap(),
                    platform::file_inode(&copy.join(name)).unwrap()
                );
            }
        }
    }

    #[test]
    fn writes_into_a_thin_copy_never_reach_the_original() {
        for root in roots() {
            for load_time in [false, true] {
                let scratch = Scratch::under(&root, "writes");
                let original = scratch.0.join("Game");
                let copy = scratch.0.join("Game.english");
                game(&original);
                let before = hash_tree(&original);
                build(&original, &copy, &plan(load_time)).unwrap();
                assert_eq!(hash_tree(&original), before, "building wrote the original");

                // RPGT's writes: verify_write gives a shared file its own
                // inode first, whatever the mode linked.
                for name in [
                    "www/js/rpg_core.js",
                    "www/img/pictures/Title.png",
                    "www/data/Map001.json",
                    "www/data/Messages.csv",
                    "www/js/plugins/Talk.js",
                    "www/js/plugins.js",
                    "nw.dll",
                ] {
                    platform::verify_write(&copy, Path::new(name)).unwrap();
                    assert_eq!(platform::link_count(&copy.join(name)).unwrap(), 1, "{name}");
                    // In place, the way a careless writer would.
                    let mut file = fs::OpenOptions::new()
                        .write(true)
                        .open(copy.join(name))
                        .unwrap();
                    std::io::Write::write_all(&mut file, b"changed").unwrap();
                }
                // The game writing in place into what it writes: saves, its
                // profile and the files RPGT keeps real.
                for name in [
                    "www/save/file1.rpgsave",
                    ".proton/pfx/icon.png",
                    "package.json",
                ] {
                    let mut file = fs::OpenOptions::new()
                        .append(true)
                        .open(copy.join(name))
                        .unwrap();
                    std::io::Write::write_all(&mut file, b"plugin").unwrap();
                }
                write(&copy.join("www/save/file2.rpgsave"), b"new save");
                fs::remove_file(copy.join("www/movies/Intro.webm")).unwrap();
                assert_eq!(hash_tree(&original), before, "{}", root.display());
                assert!(after_session_at(&copy, &original, None).unwrap().is_empty());
            }
        }
    }

    #[test]
    fn a_plugin_writing_through_a_link_is_caught_after_the_session() {
        let scratch = Scratch::under(&std::env::temp_dir(), "after");
        let original = scratch.0.join("Game");
        let copy = scratch.0.join("Game.english");
        let list = scratch.0.join("state/written.json");
        fs::create_dir(list.parent().unwrap()).unwrap();
        fs::write(&list, br#"["previous.txt"]"#).unwrap();
        game(&original);
        let counts = build(&original, &copy, &plan(true)).unwrap();
        if counts.linked == 0 {
            eprintln!("no hard links on this file system; nothing to catch");
            return;
        }
        assert!(after_session_at(&copy, &original, Some(&list))
            .unwrap()
            .is_empty());
        // A plugin appends to a linked file in place: the original changes.
        let target = "www/notes.txt";
        assert_eq!(
            platform::file_inode(&copy.join(target)).unwrap(),
            platform::file_inode(&original.join(target)).unwrap()
        );
        let mut file = fs::OpenOptions::new()
            .append(true)
            .open(copy.join(target))
            .unwrap();
        std::io::Write::write_all(&mut file, b"log line").unwrap();
        drop(file);

        let changed = after_session_at(&copy, &original, Some(&list)).unwrap();
        assert_eq!(changed, vec![target.to_owned()]);
        // The link is broken now, and the next session finds nothing new.
        assert_eq!(platform::link_count(&copy.join(target)).unwrap(), 1);
        assert!(after_session_at(&copy, &original, Some(&list))
            .unwrap()
            .is_empty());
        // The next build keeps the file real.
        let written = read_written(&list);
        assert!(written.contains(target));
        assert!(written.contains("previous.txt"));
        let legacy_reader: BTreeSet<String> =
            serde_json::from_slice(&fs::read(&list).unwrap()).unwrap();
        assert!(legacy_reader.contains("/rpgmrt-copy-written-v1"));
        let rebuilt = scratch.0.join("Game.rebuilt");
        let next = Plan {
            written,
            ..plan(true)
        };
        build(&original, &rebuilt, &next).unwrap();
        assert_ne!(
            platform::file_inode(&rebuilt.join(target)).unwrap(),
            platform::file_inode(&original.join(target)).unwrap()
        );
        assert!(!read_manifest(&rebuilt)
            .unwrap()
            .unwrap()
            .linked
            .contains_key(target));
    }

    #[test]
    fn breaking_a_link_keeps_the_bytes_and_time() {
        let scratch = Scratch::under(&std::env::temp_dir(), "break");
        let original = scratch.0.join("a.png");
        write(&original, b"image bytes");
        let linked = scratch.0.join("b.png");
        if fs::hard_link(&original, &linked).is_err() {
            return;
        }
        let modified = fs::metadata(&original).unwrap().modified().unwrap();
        assert!(platform::break_link(&linked).unwrap());
        assert_ne!(
            platform::file_inode(&original).unwrap(),
            platform::file_inode(&linked).unwrap()
        );
        assert_eq!(fs::read(&linked).unwrap(), b"image bytes");
        assert_eq!(fs::metadata(&linked).unwrap().modified().unwrap(), modified);
        assert_eq!(platform::link_count(&original).unwrap(), 1);
        // A file with one name is left alone.
        assert!(!platform::break_link(&linked).unwrap());
        assert!(!platform::break_link(&scratch.0.join("missing.png")).unwrap());
    }

    #[test]
    fn another_volume_falls_back_to_plain_copies() {
        let [first, second] = <[PathBuf; 2]>::try_from(roots()).unwrap();
        let a = Scratch::under(&first, "volume-from");
        let b = Scratch::under(&second, "volume-to");
        if platform::same_volume(&a.0, &b.0).unwrap() {
            eprintln!("both scratch roots share one volume; nothing to check here");
            return;
        }
        let original = a.0.join("Game");
        let copy = b.0.join("Game.english");
        game(&original);
        let before = hash_tree(&original);
        let counts = build(&original, &copy, &plan(true)).unwrap();
        assert_eq!(counts.linked, 0);
        assert_eq!(counts.copied + counts.cloned, FILES.len() as u64);
        let info = info(&copy, &original).unwrap();
        assert_eq!(info.linked, 0);
        assert_eq!(hash_tree(&original), before);
    }

    #[cfg(windows)]
    #[test]
    fn ntfs_hard_links_need_one_volume_and_are_detected() {
        let scratch = Scratch::under(&std::env::temp_dir(), "ntfs");
        assert!(platform::same_volume(&scratch.0, &std::env::temp_dir()).unwrap());
        let original = scratch.0.join("Game");
        let copy = scratch.0.join("Game.english");
        game(&original);
        let before = hash_tree(&original);
        let plan = plan(true);
        let counts = build(&original, &copy, &plan).unwrap();
        // NTFS cannot clone, so everything but the real files is a hard link.
        if counts.cloned == 0 {
            let linkable = FILES
                .iter()
                .filter(|name| plan.may_link(Path::new(name)))
                .count() as u64;
            assert_eq!(counts.linked, linkable, "{counts:?}");
            assert_eq!(platform::link_count(&copy.join("nw.dll")).unwrap(), 2);
        }
        platform::verify_write(&copy, Path::new("www/img/pictures/Title.png")).unwrap();
        fs::write(copy.join("www/img/pictures/Title.png"), b"changed").unwrap();
        assert_eq!(hash_tree(&original), before);
    }

    fn vx_ace_game(root: &Path, packed: bool) -> crate::detect::Game {
        write(&root.join("Game.exe"), &[b'x'; 8192]);
        write(&root.join("Save01.rvdata2"), &[b's'; 64 * 1024]);
        write(
            &root.join("Graphics/Pictures/Title.png"),
            &[b'p'; 64 * 1024],
        );
        if packed {
            let archive = crate::engine::vxace::archive::tests::build(&[
                ("Data\\System.rvdata2", b"\x04\x080"),
                ("Data\\Map001.rvdata2", b"\x04\x08T"),
            ]);
            write(&root.join("Game.rgss3a"), &archive);
        } else {
            write(&root.join("Data/System.rvdata2"), &[b'd'; 64 * 1024]);
            write(&root.join("Data/Map001.rvdata2"), &[b'm'; 64 * 1024]);
        }
        crate::detect::Game {
            path: root.canonicalize().unwrap(),
            engine: crate::engine::EngineKind::VxAce,
            exe: Some("Game.exe".into()),
            title: "x".into(),
            js_base: String::new(),
            data_base: "Data".into(),
        }
    }

    #[test]
    fn vx_ace_saves_and_data_are_never_shared_with_the_original() {
        for root in roots() {
            for layout in [Layout::Thin, Layout::Full] {
                let dir = Scratch::under(&root, "vxace");
                let game = vx_ace_game(&dir.0.join("Game"), false);
                let copy = dir.0.join("copy");
                let plan = Plan::for_mode(&game, layout, false);
                assert!(!plan.may_link(Path::new("Save01.rvdata2")));
                assert!(!plan.may_link(Path::new("Data/Map001.rvdata2")));
                if layout == Layout::Thin {
                    assert!(plan.may_link(Path::new("Graphics/Pictures/Title.png")));
                }
                build(&game.path, &copy, &plan).unwrap();
                let before = hash_tree(&game.path);
                for relative in ["Save01.rvdata2", "Data/Map001.rvdata2"] {
                    assert_ne!(
                        platform::file_inode(&game.path.join(relative)).unwrap(),
                        platform::file_inode(&copy.join(relative)).unwrap(),
                        "{relative} ({layout:?})"
                    );
                }
                // The game writes its save in place.
                fs::OpenOptions::new()
                    .write(true)
                    .open(copy.join("Save01.rvdata2"))
                    .and_then(|mut file| std::io::Write::write_all(&mut file, b"written"))
                    .unwrap();
                fs::write(copy.join("Data/Map001.rvdata2"), b"translated").unwrap();
                assert_eq!(hash_tree(&game.path), before, "{layout:?}");
            }
        }
    }

    #[test]
    fn unpacking_a_thin_copy_leaves_the_original_archive_alone() {
        for root in roots() {
            let dir = Scratch::under(&root, "vxace-packed");
            let game = vx_ace_game(&dir.0.join("Game"), true);
            let copy = dir.0.join("copy");
            build(
                &game.path,
                &copy,
                &Plan::for_mode(&game, Layout::Thin, false),
            )
            .unwrap();
            let before = hash_tree(&game.path);
            crate::engine::vxace::unpack_copy(&copy, &mut |_| {}).unwrap();
            assert!(!copy.join("Game.rgss3a").exists());
            assert_eq!(
                fs::read(copy.join("Data/Map001.rvdata2")).unwrap(),
                b"\x04\x08T"
            );
            assert_eq!(hash_tree(&game.path), before);
            let manifest = read_manifest(&copy).unwrap().unwrap();
            assert!(!manifest.linked.contains_key("Game.rgss3a"));
        }
    }

    fn mz_game(root: &Path) -> crate::detect::Game {
        write(&root.join("js/plugins.js"), b"var $plugins =\n[\n];\n");
        write(&root.join("js/rmmz_core.js"), &[b'c'; 4096]);
        write(&root.join("data/Map001.json"), b"{\"events\":[]}");
        write(&root.join("data/System.json"), b"{\"gameTitle\":\"x\"}");
        write(&root.join("img/pictures/Title.png"), &[b'p'; 8192]);
        write(&root.join("save/file1.rmmzsave"), b"save");
        crate::detect::Game {
            path: root.canonicalize().unwrap(),
            engine: crate::engine::EngineKind::Mz,
            exe: None,
            title: "x".into(),
            js_base: "js".into(),
            data_base: "data".into(),
        }
    }

    #[test]
    fn the_plan_follows_each_games_own_mode() {
        let dir = Scratch::under(&std::env::temp_dir(), "plan-mode");
        let game = mz_game(&dir.0.join("Game"));
        let data = Path::new("data/Map001.json");
        // A new game: load-time translation, a thin copy that links data/.
        let cfg = crate::config::defaults();
        let plan = Plan::for_settings(&cfg, &game);
        assert_eq!((plan.layout, plan.load_time), (Layout::Thin, true));
        assert!(plan.may_link(data));
        // "Write translations into a game copy": a full copy, data files real.
        let mut cfg = cfg;
        crate::game_mode::record_fixture(
            &mut cfg,
            &game.path,
            crate::game_mode::GameMode::GameCopy,
        );
        let plan = Plan::for_settings(&cfg, &game);
        assert_eq!((plan.layout, plan.load_time), (Layout::Full, false));
        assert!(!plan.may_link(data));
        // The Settings default does the same for a game without a choice.
        let mut cfg = crate::config::defaults();
        cfg.insert(crate::game_mode::DEFAULT_KEY.into(), true.into());
        let plan = Plan::for_settings(&cfg, &game);
        assert_eq!((plan.layout, plan.load_time), (Layout::Full, false));
        // Set by hand, working_copy = thin with copy mode keeps the
        // injector's files real.
        let mut cfg = crate::config::defaults();
        cfg.insert("translation_mode".into(), "copy".into());
        cfg.insert("working_copy".into(), "thin".into());
        let plan = Plan::for_settings(&cfg, &game);
        assert_eq!((plan.layout, plan.load_time), (Layout::Thin, false));
        assert!(!plan.may_link(data));
        assert!(plan.may_link(Path::new("img/pictures/Title.png")));
    }

    #[test]
    fn relayout_unlinks_for_a_game_copy_and_links_back_for_load_time() {
        for root in roots() {
            let dir = Scratch::under(&root, "relayout");
            let game = mz_game(&dir.0.join("Game"));
            let copy = dir.0.join("copy");
            let thin = Plan::for_mode(&game, Layout::Thin, true);
            build(&game.path, &copy, &thin).unwrap();
            let before = hash_tree(&game.path);
            let shares = |relative: &str| {
                platform::file_inode(&game.path.join(relative)).ok()
                    == platform::file_inode(&copy.join(relative)).ok()
            };
            let hard_links = !reflinks_in(&root);
            if hard_links {
                assert!(shares("data/Map001.json") && shares("img/pictures/Title.png"));
            }

            // To a game copy: nothing shares an inode, the manifest lists no link.
            let full = Plan::for_mode(&game, Layout::Full, false);
            relayout(&game.path, &copy, &full, &mut |_, _| {}).unwrap();
            for relative in [
                "data/Map001.json",
                "data/System.json",
                "img/pictures/Title.png",
            ] {
                assert!(!shares(relative), "{relative}");
            }
            let manifest = read_manifest(&copy).unwrap().unwrap();
            assert_eq!((manifest.layout, manifest.load_time), (Layout::Full, false));
            assert!(manifest.linked.is_empty());
            fs::write(copy.join("data/Map001.json"), b"{\"events\":[\"written\"]}").unwrap();
            assert_eq!(
                hash_tree(&game.path),
                before,
                "a write reached the original"
            );

            // Back to load-time: matching files share the original again;
            // the changed one stays, and saves are never touched.
            relayout(&game.path, &copy, &thin, &mut |_, _| {}).unwrap();
            let manifest = read_manifest(&copy).unwrap().unwrap();
            assert_eq!((manifest.layout, manifest.load_time), (Layout::Thin, true));
            assert_eq!(
                fs::read(copy.join("data/Map001.json")).unwrap(),
                b"{\"events\":[\"written\"]}"
            );
            assert_eq!(fs::read(copy.join("save/file1.rmmzsave")).unwrap(), b"save");
            if hard_links {
                assert!(shares("data/System.json") && shares("img/pictures/Title.png"));
                assert!(!shares("data/Map001.json"));
                assert!(manifest.linked.contains_key("data/System.json"));
                assert!(manifest.linked.contains_key("img/pictures/Title.png"));
                assert!(!manifest.linked.contains_key("data/Map001.json"));
            }
            assert_eq!(hash_tree(&game.path), before);
        }
    }
}
