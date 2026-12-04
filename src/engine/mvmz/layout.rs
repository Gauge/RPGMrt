//! MV/MZ layouts and asset references, including NW.js bundles.

use crate::detect::{has_copy_marker, is_windows_installer, Game, UnsupportedEngine};
use crate::engine::EngineKind;
use anyhow::{bail, Result};
use std::io::Read;
use std::path::{Path, PathBuf};

fn child_dirs(p: &Path) -> impl Iterator<Item = PathBuf> {
    std::fs::read_dir(p)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| entry.file_type().ok()?.is_dir().then(|| entry.path()))
}

fn files_in(p: &Path) -> impl Iterator<Item = PathBuf> {
    std::fs::read_dir(p)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            path.is_file().then_some(path)
        })
}

fn has_extension(path: &Path, ext: &str) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(ext))
}

/// Folders an MV/MZ game's web files may sit in, relative to the release.
/// Some releases keep the whole game in an unpacked `package.nw/` folder,
/// which NW.js loads beside its executable the way MV deployments use
/// `www/`.
pub(crate) const WEB_ROOTS: &[&str] = &["", "www", "package.nw", "package.nw/www"];

enum Layout {
    Web { engine: EngineKind, prefix: String },
    Older(UnsupportedEngine),
    VxAce,
}

fn web_layout(p: &Path, prefixes: &[&str]) -> Option<Layout> {
    for &prefix in prefixes {
        if !p.join(format!("{prefix}data")).is_dir() {
            continue;
        }
        for (engine, stem) in [(EngineKind::Mz, "rmmz"), (EngineKind::Mv, "rpg")] {
            if [
                "core", "managers", "objects", "scenes", "sprites", "windows",
            ]
            .iter()
            .any(|part| p.join(format!("{prefix}js/{stem}_{part}.js")).is_file())
            {
                return Some(Layout::Web {
                    engine,
                    prefix: prefix.into(),
                });
            }
        }
    }
    None
}

pub(super) fn has_launch_data(root: &Path) -> bool {
    web_layout(root, &["", "www/", "package.nw/", "package.nw/www/"]).is_some()
}

fn bundle_layout(p: &Path, bundle: &str) -> Option<Layout> {
    let app = format!("{bundle}Contents/Resources/app.nw/");
    web_layout(p, &[&format!("{app}www/"), &app])
}

fn direct_layout(p: &Path, selected: &str) -> Result<Option<Layout>> {
    if let Some(found) = web_layout(p, &["", "www/", "package.nw/", "package.nw/www/"]) {
        return Ok(Some(found));
    }
    // Keep the bundle and its parent as the copy root, including package
    // metadata and framework files. Only the content paths point into app.nw.
    if has_extension(p, "app") {
        return Ok(bundle_layout(p, ""));
    }
    let mut bundles = child_dirs(p)
        .filter(|dir| has_extension(dir, "app") && !excluded_dir(dir))
        .filter_map(|dir| {
            let name = dir.file_name()?.to_str()?;
            bundle_layout(p, &format!("{name}/"))
        });
    if let Some(found) = bundles.next() {
        if bundles.next().is_some() {
            bail!("multiple RPG Maker games in {selected}; select a game folder");
        }
        return Ok(Some(found));
    }

    if crate::engine::vxace::is_game_folder(p) {
        return Ok(Some(Layout::VxAce));
    }
    let root_files: Vec<_> = files_in(p).collect();
    let data_files: Vec<_> = files_in(&p.join("Data")).collect();
    for (kind, name, archive, ext, runtime) in [
        (EngineKind::Vx, "VX", "rgss2a", "rvdata", "RGSS2"),
        (EngineKind::Xp, "XP", "rgssad", "rxdata", "RGSS1"),
    ] {
        if root_files.iter().any(|path| {
            has_extension(path, archive)
                || has_extension(path, ext)
                || ((has_extension(path, "dll") || has_extension(path, "ade"))
                    && path
                        .file_stem()
                        .and_then(|stem| stem.to_str())
                        .is_some_and(|stem| stem.to_ascii_uppercase().starts_with(runtime)))
        }) || data_files.iter().any(|path| has_extension(path, ext))
        {
            return Ok(Some(Layout::Older(UnsupportedEngine { kind, name })));
        }
    }
    Ok(root_files
        .iter()
        .any(|path| is_2k_data(path))
        .then(layout_2k))
}

fn layout_2k() -> Layout {
    Layout::Older(UnsupportedEngine {
        kind: EngineKind::RpgMaker2k,
        name: "2000/2003",
    })
}

fn is_2k_data(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|name| name.eq_ignore_ascii_case("RPG_RT.ldb"))
        || (has_extension(path, "lmu")
            && path
                .file_stem()
                .and_then(|name| name.to_str())
                .and_then(|name| name.get(..3))
                .is_some_and(|prefix| prefix.eq_ignore_ascii_case("map")))
}

fn launcher_folder(root: &Path) -> Option<String> {
    let ini = files_in(root).find(|file| {
        file.file_name()
            .is_some_and(|name| name.eq_ignore_ascii_case("rpgexec.ini"))
            && file.symlink_metadata().is_ok_and(|m| m.is_file())
    })?;
    // RPGEXEC launchers in reference releases store a Windows relative path
    // in exe_name. Treat the INI as a hint and fall back to the disk layout
    // when the optional configuration cannot be read.
    let mut bytes = Vec::new();
    std::fs::File::open(ini)
        .ok()?
        .take(64 * 1024)
        .read_to_end(&mut bytes)
        .ok()?;
    let text = String::from_utf8_lossy(&bytes);
    let mut rpgexec = false;
    for line in text.trim_start_matches('\u{feff}').lines().map(str::trim) {
        if line.starts_with('[') {
            rpgexec = line.eq_ignore_ascii_case("[RPGEXEC]");
        }
        if let Some((key, value)) = line.split_once('=') {
            if rpgexec && key.trim().eq_ignore_ascii_case("exe_name") {
                let value = value.trim().trim_matches('"');
                let value = value
                    .strip_prefix(".\\")
                    .or_else(|| value.strip_prefix("./"))
                    .unwrap_or(value);
                let (folder, exe) = value.split_once(['\\', '/'])?;
                // Match only existing immediate child directories. In
                // particular, a config cannot make discovery leave the release.
                if !folder.is_empty()
                    && !matches!(folder, "." | "..")
                    && !exe.contains(['\\', '/'])
                    && has_extension(Path::new(exe), "exe")
                {
                    return Some(folder.into());
                }
            }
        }
    }
    None
}

fn layout(p: &Path, selected: &str) -> Result<Option<Layout>> {
    if let Some(found) = direct_layout(p, selected)? {
        return Ok(Some(found));
    }
    if excluded_dir(p) || has_extension(p, "app") {
        return Ok(None);
    }

    // Some legacy releases keep the database and maps beside the actual
    // runtime in a subfolder. Their launcher at the root may name that folder.
    let dirs: Vec<_> = child_dirs(p).filter(|dir| !excluded_dir(dir)).collect();
    let mut legacy = dirs
        .iter()
        .filter(|dir| !has_extension(dir, "app") && files_in(dir).any(|path| is_2k_data(&path)));
    let Some(first) = legacy.next() else {
        return Ok(None);
    };
    if let Some(configured) = launcher_folder(p) {
        if std::iter::once(first).chain(legacy).any(|dir| {
            dir.file_name()
                .is_some_and(|name| name.eq_ignore_ascii_case(&configured))
        }) {
            return Ok(Some(layout_2k()));
        }
    }
    for dir in dirs.iter().filter(|dir| *dir != first) {
        if !has_extension(dir, "app") && direct_layout(dir, selected)?.is_some() {
            bail!("multiple RPG Maker games in {selected}; select a game folder");
        }
    }
    Ok(Some(layout_2k()))
}

fn excluded_dir(path: &Path) -> bool {
    path.file_name().is_some_and(|name| {
        name.to_string_lossy().starts_with('.')
            || ["backup", "node_modules"]
                .iter()
                .any(|reserved| name.eq_ignore_ascii_case(reserved))
    }) || has_copy_marker(path)
}

fn is_sidecar(path: &Path) -> bool {
    if [
        "doc", "docx", "pdf", "rtf", "odt", "html", "htm", "md", "txt", "url", "ini", "nfo", "png",
        "jpg", "jpeg", "gif", "webp", "bmp", "svg", "tif", "tiff", "ico", "avif", "heic", "zip",
        "rar", "7z",
    ]
    .iter()
    .any(|ext| has_extension(path, ext))
    {
        return true;
    }
    path.extension().is_none()
        && path.file_name().is_some_and(|stem| {
            let name = stem.to_string_lossy().to_ascii_lowercase();
            ["readme", "read me", "license", "licence", "copying"]
                .iter()
                .any(|prefix| name.starts_with(prefix))
        })
}

fn excluded_wrapper_dir(path: &Path) -> bool {
    excluded_dir(path)
        || path
            .file_name()
            .is_some_and(|name| name.eq_ignore_ascii_case("data"))
}

fn contains_nested_layout(root: &Path, selected: &str, remaining: usize) -> Result<bool> {
    if remaining == 0 || has_extension(root, "app") {
        return Ok(false);
    }
    for child in child_dirs(root).filter(|path| !excluded_wrapper_dir(path)) {
        if layout(&child, selected)?.is_some()
            || contains_nested_layout(&child, selected, remaining - 1)?
        {
            return Ok(true);
        }
    }
    Ok(false)
}

fn discover(root: &Path, selected: &str) -> Result<Option<(PathBuf, Layout)>> {
    const MAX_DEPTH: usize = 3;
    let mut p = root.to_path_buf();
    for depth in 0..=MAX_DEPTH {
        if let Some(found) = layout(&p, selected)? {
            return Ok(Some((p, found)));
        }
        if excluded_wrapper_dir(&p) || has_extension(&p, "app") {
            break;
        }

        let mut dirs = Vec::new();
        let mut files = Vec::new();
        let mut other = false;
        for entry in std::fs::read_dir(&p)? {
            let entry = entry?;
            let kind = entry.file_type()?;
            let path = entry.path();
            if kind.is_dir() {
                if !excluded_wrapper_dir(&path) {
                    dirs.push(path);
                }
            } else if kind.is_file() {
                if !is_sidecar(&path) {
                    files.push(path);
                }
            } else {
                // A symlink is neither a wrapper nor proof of a safe installer.
                other = true;
            }
        }
        if let ([], [file], false) = (dirs.as_slice(), files.as_slice(), other) {
            if is_windows_installer(file)? {
                bail!("this is an installer, not a game folder: install or unpack it first");
            }
        }
        if depth == MAX_DEPTH {
            break;
        }
        if let ([child], [], false) = (dirs.as_slice(), files.as_slice(), other) {
            p = child.clone();
            continue;
        }
        // Preserve the ambiguity refusal when a wrapper chain reaches sibling
        // games. Only a launchable VX Ace layout can resolve this kind of wrapper.
        let mut candidate = None;
        for child in &dirs {
            if let Some(found) = layout(child, selected)? {
                if candidate.is_some() {
                    bail!("multiple RPG Maker games in {selected}; select a game folder");
                }
                candidate = Some((child, found));
            }
        }
        match candidate {
            Some((child, Layout::VxAce))
                if files.is_empty()
                    && !other
                    && crate::engine::vxace::is_launchable_game_folder(child) =>
            {
                for sibling in dirs.iter().filter(|path| *path != child) {
                    if contains_nested_layout(sibling, selected, MAX_DEPTH - depth - 1)? {
                        bail!("multiple RPG Maker games in {selected}; select a game folder");
                    }
                }
                return Ok(Some((child.clone(), Layout::VxAce)));
            }
            _ => {}
        }
        break;
    }
    Ok(None)
}

pub(super) fn detect(path: &str) -> Result<Game> {
    let root = std::fs::canonicalize(path)
        .map_err(|_| anyhow::anyhow!("game folder not found: {path}"))?;
    if !root.is_dir() {
        bail!("game folder not found: {path}");
    }
    let (p, engine, prefix) = match discover(&root, path)? {
        Some((p, Layout::Web { engine, prefix })) => (p, engine, prefix),
        Some((_, Layout::Older(engine))) => return Err(engine.into()),
        Some((p, Layout::VxAce)) => return Ok(crate::engine::vxace::game(p)),
        None => (root, EngineKind::Unknown, String::new()),
    };
    let js_base = format!("{prefix}js");
    let data_base = format!("{prefix}data");
    let exe = crate::runner::find_exe(&p);

    // Title: package.json -> System.json gameTitle -> folder name.
    let mut title = String::new();
    for package in [
        p.join("package.json"),
        p.join(format!("{prefix}package.json")),
    ] {
        if let Ok(raw) = super::data::read_data_bytes(&package) {
            if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&raw) {
                title = json_str(&v, "title");
                if !title.is_empty() {
                    break;
                }
            }
        }
    }
    if title.is_empty() {
        let mut sys = p.clone();
        for part in data_base.split('/') {
            sys = sys.join(part);
        }
        if let Ok(raw) = super::data::read_data_bytes(&sys.join("System.json")) {
            if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&raw) {
                title = json_str(&v, "gameTitle");
            }
        }
    }
    if title.is_empty() {
        title = p
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
    }

    Ok(Game {
        path: p,
        engine,
        exe,
        title,
        js_base,
        data_base,
    })
}

fn base_prefix(g: &Game) -> &str {
    g.data_base.strip_suffix("/data").unwrap_or_default()
}

pub(super) fn data_files(g: &Game) -> Vec<String> {
    let Ok(rd) = std::fs::read_dir(g.path.join(&g.data_base)) else {
        return Vec::new();
    };
    let (mut files, wrapped): (Vec<_>, Vec<_>) = rd
        .flatten()
        .filter(|e| e.path().is_file())
        .map(|e| e.file_name().to_string_lossy().to_string())
        .filter(|name| name.ends_with(".json") || name.ends_with(".js"))
        .partition(|name| name.ends_with(".json"));
    // MV's shipped DataManager loads JSON (rpg_managers.js, MV 1.6.1).
    // Keep the previous wrapper format for custom MV layouts with no JSON.
    if files.is_empty() && matches!(g.engine, crate::engine::EngineKind::Mv) {
        files = wrapped;
    }
    files.sort();
    files
}

pub(super) fn data_path(g: &Game, fname: &str) -> PathBuf {
    let mut j = g.path.clone();
    for part in g.data_base.split('/') {
        j = j.join(part);
    }
    j.join(fname)
}

pub(super) fn js_path(g: &Game, rel: &str) -> PathBuf {
    let mut j = g.path.clone();
    for part in g.js_base.split('/') {
        j = j.join(part);
    }
    j.join(rel)
}

fn json_str(v: &serde_json::Value, key: &str) -> String {
    v.get(key)
        .and_then(|t| t.as_str())
        .unwrap_or("")
        .trim()
        .to_string()
}

/// Every image / audio / font file name the game ships with. RPG Maker
/// references assets by bare name ("HitThunder", "Actor1!2"), and those names
/// sit in the same string fields as dialogue — a value that names a real
/// asset is a reference, and translating it breaks the lookup.
pub struct AssetIndex {
    names: std::collections::HashSet<String>,
    /// Lower-case base names (no extension) of every file under `img/`.
    image_stems: std::collections::BTreeSet<String>,
}

const ASSET_DIRS: [&str; 5] = ["img", "audio", "fonts", "icon", "effects"];

fn normalize_asset(value: &str) -> String {
    value.replace('\\', "/").to_lowercase()
}

fn walk_into(root: &Path, top: &Path, sub: &str, names: &mut std::collections::HashSet<String>) {
    let Ok(rd) = std::fs::read_dir(root) else {
        return;
    };
    for entry in rd.flatten() {
        let path = entry.path();
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            walk_into(&path, top, sub, names);
        } else if let Some(name) = path.file_name().and_then(|name| name.to_str()) {
            let parent = path
                .strip_prefix(top)
                .ok()
                .and_then(Path::parent)
                .unwrap_or_else(|| Path::new(""));
            let stem = name.rsplit_once('.').map(|(stem, _)| stem).unwrap_or(name);
            for value in [name, stem, stem.trim_start_matches(['!', '$'])] {
                let relative = parent.join(value);
                names.insert(normalize_asset(value));
                names.insert(normalize_asset(&relative.to_string_lossy()));
                names.insert(normalize_asset(
                    &Path::new(sub).join(relative).to_string_lossy(),
                ));
            }
        }
    }
}

fn image_stems_into(dir: &Path, stems: &mut std::collections::BTreeSet<String>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        let path = entry.path();
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            image_stems_into(&path, stems);
        } else if let Some(name) = path.file_name().and_then(|name| name.to_str()) {
            let stem = name.rsplit_once('.').map(|(stem, _)| stem).unwrap_or(name);
            stems.insert(normalize_asset(stem));
            stems.insert(normalize_asset(stem.trim_start_matches(['!', '$'])));
        }
    }
}

impl AssetIndex {
    pub fn build(game_path: &Path, base_prefix: &str) -> AssetIndex {
        let mut names = std::collections::HashSet::new();
        let mut image_stems = std::collections::BTreeSet::new();
        // Plugins can resolve relative to the web root or the package root.
        let roots: Vec<PathBuf> = if base_prefix.is_empty() {
            vec![game_path.to_path_buf()]
        } else {
            vec![game_path.join(base_prefix), game_path.to_path_buf()]
        };
        for root in roots {
            for sub in ASSET_DIRS {
                let top = root.join(sub);
                if top.is_dir() {
                    walk_into(&top, &top, sub, &mut names);
                    if sub == "img" {
                        image_stems_into(&top, &mut image_stems);
                    }
                }
            }
        }
        AssetIndex { names, image_stems }
    }
}

impl crate::engine::AssetIndex for AssetIndex {
    fn is_asset(&self, value: &str) -> bool {
        if self.names.is_empty() {
            return false;
        }
        let v = value.trim();
        if v.is_empty() || v.contains('\n') {
            return false;
        }
        let v = normalize_asset(v);
        if self.names.contains(&v) {
            return true;
        }
        let core = v.trim_start_matches(['!', '$']);
        if self.names.contains(core) {
            return true;
        }
        // MV combined names: "Actor1!2", "$$Sprite", "dir/name!3"
        for piece in core.split('/') {
            for part in piece.split('!') {
                if !part.is_empty() && self.names.contains(part) {
                    return true;
                }
            }
        }
        false
    }

    fn is_image_prefix(&self, value: &str) -> bool {
        let v = normalize_asset(value.trim());
        !v.is_empty()
            && !v.contains('\n')
            && self
                .image_stems
                .range(v.clone()..)
                .next()
                .is_some_and(|stem| stem.starts_with(&v))
    }
}

pub(super) fn assets(g: &Game) -> AssetIndex {
    AssetIndex::build(&g.path, base_prefix(g))
}

#[cfg(test)]
mod asset_tests {
    use super::*;
    use crate::engine::AssetIndex as _;

    #[test]
    fn asset_lookup_protects_nested_encrypted_paths_and_root_assets() {
        let root = crate::platform::tests::TestDir::new();
        let nested = root.0.join("www/img/pictures/Backgrounds");
        let root_audio = root.0.join("audio/bgm");
        std::fs::create_dir_all(&nested).unwrap();
        std::fs::create_dir_all(&root_audio).unwrap();
        let picture = "Ancient Garden".repeat(8);
        std::fs::write(nested.join(format!("{picture}.png_")), "").unwrap();
        std::fs::write(root_audio.join("Opening Theme.ogg_"), "").unwrap();
        let assets = AssetIndex::build(&root.0, "www");
        assert!(assets.is_asset(&format!("IMG\\PICTURES\\BACKGROUNDS\\{picture}")));
        assert!(assets.is_asset(&format!("pictures/Backgrounds/{picture}.png_")));
        assert!(assets.is_asset("audio/bgm/Opening Theme"));
        assert!(!assets.is_asset("An ordinary line of dialogue"));
    }
}
