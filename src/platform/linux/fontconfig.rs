//! A plain fontconfig file for native NW.js builds that need one.
//!
//! Some Linux NW.js bundles carry their own copy of fontconfig inside
//! `libnw.so`. An old copy fails on the configuration of current
//! distributions: fontconfig 2.15 and later ship `/etc/fonts/conf.d` files
//! with an `xsi:nil` attribute, which the old parser rejects as an error.
//! It then loads no font at all, and Chromium aborts at start-up with
//! "Could not find the default font".
//!
//! The launcher detects that case from evidence on disk: the system
//! configuration uses `xsi:nil`, and one of the bundle's libraries embeds
//! fontconfig (it carries fontconfig's own "Fontconfig warning:" messages)
//! without knowing that attribute. Only then does it point the build at a plain
//! configuration that lists the system's existing font folders and generic
//! families, which every fontconfig version reads. A bundle that uses the
//! system's fontconfig, or a configuration without the attribute, is left
//! alone, as is a `FONTCONFIG_FILE` the person has set. Fonts the game loads
//! through its own CSS are unaffected.

use std::ffi::OsString;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

pub(super) const ENV: &str = "FONTCONFIG_FILE";
/// fontconfig's own variable for the folder that holds `fonts.conf`.
const PATH_ENV: &str = "FONTCONFIG_PATH";
const SYSTEM_CONFIG: &str = "/etc/fonts";
const NEWER_SYNTAX: &[u8] = b"xsi:nil";
const EMBEDDED_MARKER: &[u8] = b"Fontconfig warning:";

/// The configuration file inside a working copy.
pub(crate) fn file(copy: &Path) -> PathBuf {
    crate::game_store::copy_path(copy, crate::game_store::FONTCONFIG).join("fonts.conf")
}

fn system_config_dir() -> PathBuf {
    std::env::var_os(PATH_ENV)
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(SYSTEM_CONFIG))
}

/// The system configuration's own files: `fonts.conf` and `conf.d/*.conf`.
fn system_config_files(dir: &Path) -> Vec<PathBuf> {
    let mut files = vec![dir.join("fonts.conf")];
    if let Ok(entries) = fs::read_dir(dir.join("conf.d")) {
        let mut confs: Vec<_> = entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "conf"))
            .collect();
        confs.sort();
        files.extend(confs);
    }
    files
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}

/// Whether a file contains each needle, read in chunks so a large library
/// is never held in memory at once.
fn file_contains(path: &Path, needles: &[&[u8]]) -> std::io::Result<Vec<bool>> {
    let mut found = vec![false; needles.len()];
    let longest = needles.iter().map(|needle| needle.len()).max().unwrap_or(0);
    let mut file = fs::File::open(path)?;
    let mut buffer = vec![0; 1 << 20];
    let mut carry = Vec::new();
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            return Ok(found);
        }
        carry.extend_from_slice(&buffer[..read]);
        for (index, needle) in needles.iter().enumerate() {
            found[index] |= contains(&carry, needle);
        }
        let keep = carry.len().saturating_sub(longest.saturating_sub(1));
        carry.drain(..keep);
    }
}

/// The bundle's own libraries, where an embedded fontconfig would live.
fn bundle_libraries(bundle: &Path, executable: &Path) -> Vec<PathBuf> {
    let mut libraries = vec![executable.to_owned()];
    let binary_dir = executable.parent().unwrap_or(bundle);
    for dir in [
        bundle.to_path_buf(),
        bundle.join("lib"),
        binary_dir.to_path_buf(),
        binary_dir.join("lib"),
    ] {
        if let Ok(entries) = fs::read_dir(&dir) {
            libraries.extend(
                entries
                    .flatten()
                    .map(|entry| entry.path())
                    .filter(|path| path.extension().is_some_and(|ext| ext == "so")),
            );
        }
    }
    libraries
}

/// Whether this native build needs the plain configuration (see the module
/// documentation for the evidence).
pub(super) fn needed(bundle: &Path, executable: &Path) -> bool {
    needed_with(bundle, executable, &system_config_dir())
}

fn needed_with(bundle: &Path, executable: &Path, system: &Path) -> bool {
    let newer = system_config_files(system)
        .iter()
        .any(|file| fs::read(file).is_ok_and(|text| contains(&text, NEWER_SYNTAX)));
    newer
        && bundle_libraries(bundle, executable).iter().any(|library| {
            file_contains(library, &[EMBEDDED_MARKER, NEWER_SYNTAX])
                .is_ok_and(|found| found[0] && !found[1])
        })
}

/// Font folders that exist on this system: those the system configuration
/// names, the XDG data folders' `fonts`, and the usual fixed places.
fn font_dirs(system: &Path, home: Option<&Path>) -> Vec<PathBuf> {
    let data_home = std::env::var_os("XDG_DATA_HOME")
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
        .or_else(|| home.map(|home| home.join(".local/share")));
    let data_dirs = std::env::var_os("XDG_DATA_DIRS")
        .filter(|dirs| !dirs.is_empty())
        .unwrap_or_else(|| OsString::from("/usr/local/share:/usr/share"));
    let mut dirs = Vec::new();
    let entry = regex::bytes::Regex::new(r"<dir(\s[^>]*)?>([^<]+)</dir>").expect("valid pattern");
    for file in system_config_files(system) {
        let Ok(text) = fs::read(&file) else { continue };
        for capture in entry.captures_iter(&text) {
            let Ok(value) = std::str::from_utf8(&capture[2]) else {
                continue;
            };
            let value = value.trim();
            let xdg = capture
                .get(1)
                .is_some_and(|attributes| contains(attributes.as_bytes(), b"prefix=\"xdg\""));
            if xdg {
                if let Some(base) = &data_home {
                    dirs.push(base.join(value));
                }
            } else if let Some(rest) = value.strip_prefix("~/") {
                if let Some(home) = home {
                    dirs.push(home.join(rest));
                }
            } else if value.starts_with('/') {
                dirs.push(PathBuf::from(value));
            }
        }
    }
    if let Some(base) = &data_home {
        dirs.push(base.join("fonts"));
    }
    dirs.extend(std::env::split_paths(&data_dirs).map(|dir| dir.join("fonts")));
    if let Some(home) = home {
        dirs.push(home.join(".fonts"));
    }
    dirs.extend(["/usr/share/fonts", "/usr/local/share/fonts"].map(PathBuf::from));
    let mut seen = std::collections::HashSet::new();
    dirs.retain(|dir| dir.is_dir() && seen.insert(dir.clone()));
    dirs
}

/// Generic families with fallbacks for Latin, Cyrillic, Greek and the CJK
/// scripts; fontconfig takes the first installed family with the glyph.
const FAMILIES: &[(&str, &[&str])] = &[
    (
        "sans-serif",
        &[
            "DejaVu Sans",
            "Noto Sans",
            "Liberation Sans",
            "Noto Sans CJK SC",
            "Noto Sans CJK TC",
            "Noto Sans CJK JP",
            "Noto Sans CJK KR",
            "Droid Sans Fallback",
        ],
    ),
    (
        "serif",
        &[
            "DejaVu Serif",
            "Noto Serif",
            "Liberation Serif",
            "Noto Serif CJK SC",
            "Noto Serif CJK TC",
            "Noto Serif CJK JP",
            "Noto Serif CJK KR",
            "Droid Sans Fallback",
        ],
    ),
    (
        "monospace",
        &[
            "DejaVu Sans Mono",
            "Noto Sans Mono",
            "Liberation Mono",
            "Noto Sans Mono CJK SC",
            "Noto Sans Mono CJK JP",
            "Droid Sans Fallback",
        ],
    ),
];

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// The configuration text, and the folders left out because their paths
/// are not UTF-8 (an XML file cannot name them reliably).
pub(super) fn config(dirs: &[PathBuf], cache: &Path) -> (String, Vec<PathBuf>) {
    let mut skipped = Vec::new();
    let mut text = String::from(
        "<?xml version=\"1.0\"?>\n<!DOCTYPE fontconfig SYSTEM \"fonts.dtd\">\n<fontconfig>\n",
    );
    for dir in dirs {
        match dir.to_str() {
            Some(path) => text += &format!("  <dir>{}</dir>\n", escape(path)),
            None => skipped.push(dir.clone()),
        }
    }
    if let Some(cache) = cache.to_str() {
        text += &format!("  <cachedir>{}</cachedir>\n", escape(cache));
    }
    for (generic, preferred) in FAMILIES {
        text += &format!("  <alias>\n    <family>{generic}</family>\n    <prefer>\n");
        for family in *preferred {
            text += &format!("      <family>{family}</family>\n");
        }
        text += "    </prefer>\n  </alias>\n";
    }
    text += "</fontconfig>\n";
    (text, skipped)
}

/// Write the configuration into a guarded working copy. Called by the
/// launcher after the copy has been checked, never while planning a launch.
pub(crate) fn install(copy: &Path, log: &mut dyn FnMut(&str)) -> anyhow::Result<()> {
    let relative = Path::new(crate::game_store::FONTCONFIG);
    crate::platform::verify_write(copy, &relative.join("cache"))?;
    crate::platform::verify_write(copy, &relative.join("fonts.conf"))?;
    let dir = crate::game_store::copy_path(copy, crate::game_store::FONTCONFIG);
    let cache = dir.join("cache");
    fs::create_dir_all(&cache)?;
    // fontconfig resolves a relative cachedir against the configuration
    // file's folder, so name it absolutely even for a copy given relatively.
    let cache = cache.canonicalize()?;
    let home = dirs::home_dir();
    let (text, skipped) = config(&font_dirs(&system_config_dir(), home.as_deref()), &cache);
    for dir in skipped {
        log(&format!(
            "Font folder left out of the game's font configuration (its path is not UTF-8): {}",
            dir.display()
        ));
    }
    let path = file(copy);
    if fs::read_to_string(&path).ok().as_deref() != Some(text.as_str()) {
        crate::config::atomic_write(&path, text.as_bytes())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Scratch(PathBuf);

    impl Scratch {
        fn new(tag: &str) -> Self {
            let dir = std::env::temp_dir()
                .join(format!("rpgmrt-fontconfig-{tag}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn write(&self, relative: &str, bytes: &[u8]) {
            let path = self.0.join(relative);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes).unwrap();
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn only_an_embedded_fontconfig_without_the_newer_syntax_needs_the_plain_file() {
        let scratch = Scratch::new("needed");
        let newer = scratch.0.join("newer");
        let older = scratch.0.join("older");
        scratch.write(
            "newer/fonts.conf",
            b"<fontconfig><include>conf.d</include></fontconfig>",
        );
        scratch.write(
            "newer/conf.d/48-guess.conf",
            b"<match><edit xsi:nil=\"true\"/></match>",
        );
        scratch.write(
            "older/fonts.conf",
            b"<fontconfig><dir>/usr/share/fonts</dir></fontconfig>",
        );

        // An old bundle: fontconfig's messages inside libnw.so, split across
        // the read chunks, and no knowledge of the attribute.
        let mut library = vec![0u8; (1 << 20) - 5];
        library.extend_from_slice(b"Fontconfig warning: unknown element");
        scratch.write("old/lib/libnw.so", &library);
        scratch.write("old/nw", b"\x7fELF");
        assert!(needed_with(
            &scratch.0.join("old"),
            &scratch.0.join("old/nw"),
            &newer
        ));
        assert!(!needed_with(
            &scratch.0.join("old"),
            &scratch.0.join("old/nw"),
            &older
        ));

        // A bundle whose fontconfig knows the attribute, and one that uses
        // the system's fontconfig, are left alone.
        scratch.write("new/lib/libnw.so", b"Fontconfig warning: ... xsi:nil ...");
        scratch.write("system/lib/libnw.so", b"FcInit FcFontMatch");
        assert!(!needed_with(
            &scratch.0.join("new"),
            &scratch.0.join("new/nw"),
            &newer
        ));
        assert!(!needed_with(
            &scratch.0.join("system"),
            &scratch.0.join("system/nw"),
            &newer
        ));
    }

    #[test]
    fn the_configuration_names_folders_a_private_cache_and_neutral_families() {
        let dirs = [
            PathBuf::from("/fonts/a&b"),
            PathBuf::from("/usr/share/fonts"),
        ];
        let (text, skipped) = config(&dirs, Path::new("/copy/.rpgmrt/fontconfig/cache"));
        assert!(skipped.is_empty());
        assert!(text.contains("<dir>/fonts/a&amp;b</dir>"));
        assert!(text.contains("<dir>/usr/share/fonts</dir>"));
        assert!(text.contains("<cachedir>/copy/.rpgmrt/fontconfig/cache</cachedir>"));
        for generic in ["sans-serif", "serif", "monospace"] {
            assert!(
                text.contains(&format!("<family>{generic}</family>")),
                "{generic}"
            );
        }
        for script in ["CJK SC", "CJK TC", "CJK JP", "CJK KR"] {
            assert!(text.contains(script), "{script}");
        }
        // Only elements every fontconfig version reads.
        for newer in ["<include", "<description", "xsi:", "prefix="] {
            assert!(!text.contains(newer), "{newer}");
        }
    }

    #[test]
    fn a_folder_whose_path_is_not_utf8_is_left_out() {
        use std::os::unix::ffi::OsStringExt as _;
        let odd = PathBuf::from(OsString::from_vec(b"/fonts/\xff".to_vec()));
        let (text, skipped) = config(&[odd.clone(), PathBuf::from("/ok")], Path::new("/c"));
        assert_eq!(skipped, [odd]);
        assert!(text.contains("<dir>/ok</dir>"));
        assert!(!text.contains('\u{fffd}'));
    }

    #[test]
    fn font_folders_come_from_the_system_configuration_and_must_exist() {
        let scratch = Scratch::new("dirs");
        let system = scratch.0.join("etc");
        let named = scratch.0.join("store/fonts");
        let home = scratch.0.join("home");
        fs::create_dir_all(&named).unwrap();
        fs::create_dir_all(home.join(".fonts")).unwrap();
        scratch.write(
            "etc/fonts.conf",
            format!(
                "<fontconfig><dir>{}</dir><dir>/nowhere/fonts</dir><dir>~/.fonts</dir></fontconfig>",
                named.display()
            )
            .as_bytes(),
        );
        let dirs = font_dirs(&system, Some(&home));
        assert!(dirs.contains(&named), "{dirs:?}");
        assert!(dirs.contains(&home.join(".fonts")), "{dirs:?}");
        assert!(!dirs.contains(&PathBuf::from("/nowhere/fonts")));
        assert_eq!(
            dirs.iter()
                .filter(|dir| **dir == home.join(".fonts"))
                .count(),
            1
        );
    }

    #[test]
    fn install_writes_into_the_copy_and_keeps_an_unchanged_file() {
        let scratch = Scratch::new("install");
        let copy = scratch.0.join("copy");
        fs::create_dir_all(&copy).unwrap();
        install(&copy, &mut |_| {}).unwrap();
        let path = file(&copy);
        assert_eq!(path, copy.join(".rpgmrt/fontconfig/fonts.conf"));
        assert!(copy.join(".rpgmrt/fontconfig/cache").is_dir());
        let first = fs::metadata(&path).unwrap().modified().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        install(&copy, &mut |_| {}).unwrap();
        assert_eq!(fs::metadata(&path).unwrap().modified().unwrap(), first);
    }

    #[test]
    fn a_copy_given_by_a_relative_path_gets_an_absolute_cache_folder() {
        let scratch = Scratch::new("relative");
        let copy = scratch.0.join("copy");
        fs::create_dir_all(&copy).unwrap();
        // The same copy, named relative to the current directory.
        let cwd = std::env::current_dir().unwrap().canonicalize().unwrap();
        let absolute = copy.canonicalize().unwrap();
        let mut relative = PathBuf::new();
        for _ in cwd.components().skip(1) {
            relative.push("..");
        }
        relative.push(absolute.strip_prefix("/").unwrap());
        assert!(relative.is_relative() && relative.is_dir());
        install(&relative, &mut |_| {}).unwrap();
        let text = fs::read_to_string(file(&copy)).unwrap();
        let cache = absolute.join(".rpgmrt/fontconfig/cache");
        assert!(
            text.contains(&format!("<cachedir>{}</cachedir>", cache.display())),
            "{text}"
        );
    }

    #[test]
    fn install_refuses_a_linked_folder() {
        let scratch = Scratch::new("link");
        let copy = scratch.0.join("copy");
        let outside = scratch.0.join("outside");
        fs::create_dir_all(&copy).unwrap();
        fs::create_dir_all(&outside).unwrap();
        std::os::unix::fs::symlink(&outside, copy.join(".rpgmrt")).unwrap();
        assert!(install(&copy, &mut |_| {}).is_err());
        assert_eq!(fs::read_dir(&outside).unwrap().count(), 0);
    }
}
