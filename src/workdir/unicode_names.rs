//! Asset names in both Unicode forms.
//!
//! A game can request `し\u{3099}` (NFD, decomposed) while its file on disk is
//! named `じ` (NFC, precomposed), or the reverse: an archive tool or a Mac
//! normalised one side. ext4, btrfs and NTFS keep the two as distinct names,
//! so the request misses, the XHR hands MZ's decrypter an empty buffer, and the
//! game dies in `Scene_Boot`. The working copy therefore carries every asset
//! name in both forms.
//!
//! * A file alias is a hard link to the copy's own file (a copy when linking
//!   fails). It shares the copy's inode, never the original's name set.
//! * A folder alias is a real folder populated the same way. Symlinks need a
//!   privilege on Windows and junctions are not portable to Wine, while a
//!   folder of hard links works on Linux, under Proton and on Windows alike.
//!   Children are aliased first, so a path that mixes forms per component
//!   still resolves.
//! * `data/` and `js/` are skipped: RPGMrt rewrites those atomically, which
//!   would leave a hard-linked alias holding the old content.
//! * Names the original already holds in both forms are left alone.
//!
//! The pass is idempotent and runs on every prepare, so existing copies get
//! the aliases on their next launch. Only names with non-ASCII characters whose
//! two forms differ cost anything beyond a directory read.

use anyhow::{Context, Result};
use std::ffi::OsStr;
use std::fs;
use std::path::Path;
use unicode_normalization::{is_nfc, is_nfd, UnicodeNormalization};

/// Web-root folders that RPGMrt writes or manages.
const SKIPPED: &[&str] = &["data", "js", "save", "savedata"];

/// The other Unicode form of `name`, when it differs.
fn other_form(name: &OsStr) -> Option<String> {
    let name = name.to_str()?;
    if name.is_ascii() {
        return None;
    }
    let nfc = is_nfc(name);
    let nfd = is_nfd(name);
    let other: String = match (nfc, nfd) {
        (true, true) => return None,
        (true, false) => name.nfd().collect(),
        (false, true) => name.nfc().collect(),
        // Mixed: offer the NFC form; its own pass will offer the NFD form.
        (false, false) => name.nfc().collect(),
    };
    (other != name).then_some(other)
}

fn exists(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}

fn entry_type(entry: &fs::DirEntry) -> std::io::Result<Option<fs::FileType>> {
    #[cfg(windows)]
    if crate::platform::is_link(&entry.metadata()?) {
        return Ok(None);
    }
    let kind = entry.file_type()?;
    Ok((!kind.is_symlink()).then_some(kind))
}

/// Make every asset name under the copy's web root available in both forms.
/// `web_root` is relative to both trees. Returns the number of names added.
pub(super) fn alias(copy: &Path, original: &Path, web_root: &Path) -> Result<usize> {
    crate::platform::verify_write(copy, web_root)?;
    let root = copy.join(web_root);
    if !root.is_dir() {
        return Ok(0);
    }
    let mut added = 0;
    for entry in
        fs::read_dir(&root).with_context(|| format!("could not read {}", root.display()))?
    {
        let entry = entry?;
        let name = entry.file_name();
        let skip = name.to_str().is_some_and(|n| {
            n.starts_with('.') || SKIPPED.iter().any(|s| n.eq_ignore_ascii_case(s))
        });
        if skip
            || !entry_type(&entry)?.is_some_and(|kind| kind.is_dir())
            || is_our_alias(copy, original, web_root, &name)
        {
            continue;
        }
        let rel = web_root.join(&name);
        added += alias_dir(copy, original, &rel)?;
        added += alias_entry(copy, original, web_root, &name)?;
    }
    Ok(added)
}

/// Alias the children of `copy/rel`, depth first.
fn alias_dir(copy: &Path, original: &Path, rel: &Path) -> Result<usize> {
    let dir = copy.join(rel);
    let mut names = Vec::new();
    for entry in fs::read_dir(&dir).with_context(|| format!("could not read {}", dir.display()))? {
        let entry = entry?;
        if let Some(kind) = entry_type(&entry)? {
            names.push((entry.file_name(), kind.is_dir()));
        }
    }
    let mut added = 0;
    for (name, is_dir) in &names {
        if *is_dir && !is_our_alias(copy, original, rel, name) {
            added += alias_dir(copy, original, &rel.join(name))?;
        }
    }
    for (name, _) in &names {
        added += alias_entry(copy, original, rel, name)?;
    }
    Ok(added)
}

/// A name in the copy that the original lacks while the original holds its
/// other form: an alias this pass made earlier.
fn is_our_alias(copy: &Path, original: &Path, rel: &Path, name: &OsStr) -> bool {
    let Some(other) = other_form(name) else {
        return false;
    };
    !exists(&original.join(rel).join(name))
        && exists(&original.join(rel).join(&other))
        && exists(&copy.join(rel).join(&other))
}

/// Give `copy/rel/name` its other form. Returns 1 when a new name appeared.
fn alias_entry(copy: &Path, original: &Path, rel: &Path, name: &OsStr) -> Result<usize> {
    let Some(other) = other_form(name) else {
        return Ok(0);
    };
    if is_our_alias(copy, original, rel, name) {
        return Ok(0);
    }
    let from = copy.join(rel).join(name);
    let to = copy.join(rel).join(&other);
    let meta = fs::symlink_metadata(&from)?;
    if crate::platform::is_link(&meta) {
        return Ok(0);
    }
    if exists(&to) {
        // Both forms are the original's own: leave them alone. Otherwise the
        // folder alias is ours; top up what an interrupted pass left out.
        let original_has_both =
            exists(&original.join(rel).join(name)) && exists(&original.join(rel).join(&other));
        if meta.is_dir() && !original_has_both {
            let dest = fs::symlink_metadata(&to)?;
            if dest.is_dir() && !crate::platform::is_link(&dest) {
                mirror(&from, &to)?;
            }
        }
        return Ok(0);
    }
    if meta.is_dir() {
        fs::create_dir(&to).with_context(|| format!("could not create {}", to.display()))?;
        mirror(&from, &to)?;
    } else if meta.is_file() {
        link_or_copy(&from, &to)?;
    } else {
        return Ok(0);
    }
    Ok(1)
}

/// Add to `to` every entry of `from` it lacks, as hard links and folders.
fn mirror(from: &Path, to: &Path) -> Result<()> {
    for entry in fs::read_dir(from).with_context(|| format!("could not read {}", from.display()))? {
        let entry = entry?;
        let source = entry.path();
        let target = to.join(entry.file_name());
        let Some(kind) = entry_type(&entry)? else {
            continue;
        };
        if kind.is_dir() {
            match fs::symlink_metadata(&target) {
                Ok(m) if m.is_dir() && !crate::platform::is_link(&m) => {}
                Ok(_) => continue,
                Err(_) => fs::create_dir(&target)
                    .with_context(|| format!("could not create {}", target.display()))?,
            }
            mirror(&source, &target)?;
        } else if kind.is_file() && !exists(&target) {
            link_or_copy(&source, &target)?;
        }
    }
    Ok(())
}

fn link_or_copy(from: &Path, to: &Path) -> Result<()> {
    if fs::hard_link(from, to).is_ok() {
        return Ok(());
    }
    fs::copy(from, to)
        .map(drop)
        .with_context(|| format!("could not copy {} to {}", from.display(), to.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;
    use std::path::PathBuf;

    const NFC: &str = "\u{3058}.png_"; // じ
    const NFD: &str = "\u{3057}\u{3099}.png_"; // し + combining voiced mark

    fn scratch(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("rpgmrt-uninames-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write(path: &Path, body: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, body).unwrap();
    }

    /// Every path and file body under `root`, sorted.
    fn snapshot(root: &Path) -> BTreeSet<(String, Option<Vec<u8>>)> {
        let mut out = BTreeSet::new();
        fn walk(root: &Path, dir: &Path, out: &mut BTreeSet<(String, Option<Vec<u8>>)>) {
            for e in fs::read_dir(dir).unwrap() {
                let e = e.unwrap();
                let rel = e
                    .path()
                    .strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .into_owned();
                if e.file_type().unwrap().is_dir() {
                    out.insert((rel, None));
                    walk(root, &e.path(), out);
                } else {
                    out.insert((rel, Some(fs::read(e.path()).unwrap())));
                }
            }
        }
        walk(root, root, &mut out);
        out
    }

    fn copy_of(original: &Path, copy: &Path) {
        crate::platform::copy_tree(original, copy).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn audit_refuses_to_alias_assets_below_a_linked_web_root() {
        let root = scratch("linked-web-root");
        let copy = root.join("copy");
        let original = root.join("original");
        write(&original.join("www/img/pictures").join(NFC), "asset");
        fs::create_dir(&copy).unwrap();
        std::os::unix::fs::symlink(original.join("www"), copy.join("www")).unwrap();
        assert!(alias(&copy, &original, Path::new("www")).is_err());
        assert!(!original.join("www/img/pictures").join(NFD).exists());
        fs::remove_dir_all(root).unwrap();
    }

    fn run(tag: &str, build: impl Fn(&Path)) -> (PathBuf, PathBuf, usize) {
        let root = scratch(tag);
        let original = root.join("original");
        build(&original);
        fs::create_dir_all(&original).unwrap();
        let copy = root.join("copy");
        copy_of(&original, &copy);
        let before = snapshot(&original);
        let added = alias(&copy, &original, Path::new("")).unwrap();
        assert_eq!(snapshot(&original), before, "the original changed");
        (original, copy, added)
    }

    #[test]
    fn nfc_file_gains_nfd_alias() {
        let (_, copy, added) = run("nfc-file", |o| {
            write(&o.join("img/pictures").join(NFC), "x")
        });
        assert_eq!(added, 1);
        assert_eq!(fs::read(copy.join("img/pictures").join(NFD)).unwrap(), b"x");
    }

    #[test]
    fn nfd_file_gains_nfc_alias() {
        let (_, copy, added) = run("nfd-file", |o| write(&o.join("audio/se").join(NFD), "y"));
        assert_eq!(added, 1);
        assert_eq!(fs::read(copy.join("audio/se").join(NFC)).unwrap(), b"y");
    }

    #[test]
    fn folders_gain_aliases_in_both_directions_with_mixed_paths() {
        let (_, copy, added) = run("folders", |o| {
            write(&o.join("img/pictures/\u{3058}").join(NFD), "a");
            write(
                &o.join("img/pictures/\u{3057}\u{3099}\u{3099}x/plain.png"),
                "b",
            );
        });
        // File alias inside, folder alias, and the second folder's alias.
        assert_eq!(added, 3);
        let p = copy.join("img/pictures");
        for dir in ["\u{3058}", "\u{3057}\u{3099}"] {
            for file in [NFC, NFD] {
                assert_eq!(
                    fs::read(p.join(dir).join(file)).unwrap(),
                    b"a",
                    "{dir}/{file}"
                );
            }
        }
        let nfc_dir: String = "\u{3057}\u{3099}\u{3099}x".nfc().collect();
        assert_eq!(fs::read(p.join(nfc_dir).join("plain.png")).unwrap(), b"b");
    }

    #[test]
    fn same_name_in_both_forms_is_skipped() {
        let (_, copy, added) = run("same", |o| {
            write(&o.join("img/pictures/plain.png"), "a");
            write(&o.join("img/pictures/\u{753b}\u{50cf}.png"), "b"); // 画像
        });
        assert_eq!(added, 0);
        assert_eq!(fs::read_dir(copy.join("img/pictures")).unwrap().count(), 2);
    }

    #[test]
    fn both_forms_in_the_original_stay_untouched() {
        let (_, copy, added) = run("both", |o| {
            write(&o.join("img/pictures").join(NFC), "nfc");
            write(&o.join("img/pictures").join(NFD), "nfd");
            write(&o.join("img/\u{3058}/a.png"), "1");
            write(&o.join("img/\u{3057}\u{3099}/b.png"), "2");
        });
        assert_eq!(added, 0);
        assert_eq!(
            fs::read(copy.join("img/pictures").join(NFC)).unwrap(),
            b"nfc"
        );
        assert_eq!(
            fs::read(copy.join("img/pictures").join(NFD)).unwrap(),
            b"nfd"
        );
        assert!(!copy.join("img/\u{3058}/b.png").exists());
        assert!(!copy.join("img/\u{3057}\u{3099}/a.png").exists());
    }

    #[test]
    fn data_and_js_are_excluded() {
        let (_, copy, added) = run("excluded", |o| {
            write(&o.join("data").join(NFC), "d");
            write(&o.join("js/plugins").join(NFC), "j");
        });
        assert_eq!(added, 0);
        assert!(!copy.join("data").join(NFD).exists());
        assert!(!copy.join("js/plugins").join(NFD).exists());
    }

    #[test]
    fn save_directories_are_excluded() {
        let (_, copy, added) = run("saves-excluded", |o| {
            write(&o.join("save").join(NFC), "one save");
            write(&o.join("SaveData").join(NFC), "another save");
        });
        assert_eq!(added, 0);
        for dir in ["save", "SaveData"] {
            assert!(!copy.join(dir).join(NFD).exists());
        }
    }

    #[test]
    fn web_root_under_www_is_honoured() {
        let root = scratch("www");
        let original = root.join("original");
        write(&original.join("www/img/pictures").join(NFD), "w");
        write(&original.join("www/data").join(NFD), "d");
        let copy = root.join("copy");
        copy_of(&original, &copy);
        assert_eq!(alias(&copy, &original, Path::new("www")).unwrap(), 1);
        assert!(copy.join("www/img/pictures").join(NFC).exists());
        assert!(!copy.join("www/data").join(NFC).exists());
    }

    #[test]
    fn existing_copies_are_refreshed_and_the_pass_is_idempotent() {
        let (original, copy, added) = run("refresh", |o| {
            write(&o.join("img/\u{3058}").join("a.png"), "a");
        });
        assert_eq!(added, 1);
        // An interrupted earlier pass: the alias folder lost a file.
        fs::remove_file(copy.join("img/\u{3057}\u{3099}/a.png")).unwrap();
        // And the game gained a new non-ASCII file since.
        write(&copy.join("img/\u{3058}").join(NFC), "n");
        let before = snapshot(&original);
        let added = alias(&copy, &original, Path::new("")).unwrap();
        assert_eq!(snapshot(&original), before);
        assert_eq!(added, 1, "only the new file's alias is a new name");
        let alias_dir = copy.join("img/\u{3057}\u{3099}");
        assert_eq!(fs::read(alias_dir.join("a.png")).unwrap(), b"a");
        assert_eq!(fs::read(alias_dir.join(NFC)).unwrap(), b"n");
        assert_eq!(fs::read(alias_dir.join(NFD)).unwrap(), b"n");
        assert_eq!(alias(&copy, &original, Path::new("")).unwrap(), 0);
        let settled = snapshot(&copy);
        assert_eq!(alias(&copy, &original, Path::new("")).unwrap(), 0);
        assert_eq!(snapshot(&copy), settled);
    }

    #[cfg(unix)]
    #[test]
    fn file_alias_is_a_hard_link_to_the_copy_not_the_original() {
        use std::os::unix::fs::MetadataExt;
        let (original, copy, _) = run("inode", |o| write(&o.join("img").join(NFC), "x"));
        let c = fs::metadata(copy.join("img").join(NFC)).unwrap().ino();
        assert_eq!(fs::metadata(copy.join("img").join(NFD)).unwrap().ino(), c);
        assert_ne!(
            fs::metadata(original.join("img").join(NFC)).unwrap().ino(),
            c
        );
    }
}
