//! RPGT's files in a game copy, with a record of each one.

use crate::copy::Kind;
use crate::packages::Files;
use crate::{corlibs, detect, launch, sha256, text, GameCopy, Launch};
use anyhow::{bail, ensure, Context as _, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::path::Path;

const RECORD: &str = "rpgt-unity.json";
const PROXY: &str = "winhttp.dll";
const CONFIG: &str = "BepInEx/config/AutoTranslatorConfig.ini";

/// The loader writes it last, once it has read an IL2CPP game's code.
pub const PREPARED: &str = "BepInEx/interop/assembly-hash.txt";
const BASE_LIBRARIES: &str = "BepInEx/unity-libs";
const LOADER_CONFIG: &str = "BepInEx/config/BepInEx.cfg";

/// What the loader and XUnity make while the game runs.
const GENERATED: [&str; 7] = [
    "BepInEx/interop",
    BASE_LIBRARIES,
    "BepInEx/cache",
    "BepInEx/LogOutput.log",
    "BepInEx/ErrorLog.log",
    LOADER_CONFIG,
    "BepInEx/config/gravydevsupreme.xunity.resourceredirector.cfg",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Record {
    v: u32,
    /// The SHA-256 of each installed file. `None` for files that change in use.
    files: BTreeMap<String, Option<String>>,
}

impl Record {
    fn read(copy: &GameCopy) -> Result<Option<Self>> {
        let Some(bytes) = copy.read(RECORD)? else {
            return Ok(None);
        };
        let record: Self =
            serde_json::from_slice(&bytes).with_context(|| format!("reading {RECORD}"))?;
        ensure!(record.v == 1, "{RECORD} is from a newer RPGT");
        Ok(Some(record))
    }

    fn write(&self, copy: &GameCopy) -> Result<bool> {
        copy.write(RECORD, &serde_json::to_vec_pretty(self)?, Kind::Synced)
    }
}

/// What changed in the copy. Both lists are empty when nothing had to.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Changes {
    pub written: Vec<String>,
    pub removed: Vec<String>,
}

/// Whether RPGT's files are in this folder.
pub fn is_installed(root: &Path) -> bool {
    root.join(RECORD).is_file()
}

/// Installs, repairs or updates. Writes nothing if anything in the way isn't RPGT's.
pub fn install(copy: &GameCopy, files: &Files) -> Result<Changes> {
    let old = Record::read(copy)?;
    if old.is_none() && detect::loader_in(copy.root())?.is_some() {
        bail!("The game copy already has a mod loader that RPGT didn't install.");
    }
    let old = old.map(|record| record.files).unwrap_or_default();
    for path in files.keys().filter(|path| !old.contains_key(*path)) {
        ensure!(
            copy.read(path)?.is_none(),
            "{path} is already in the game copy and isn't RPGT's."
        );
    }

    if files
        .keys()
        .any(|name| name.starts_with("BepInEx/rpgt-mono/"))
    {
        let folder = copy.path(corlibs::FOLDER)?;
        if folder.try_exists()? {
            for entry in std::fs::read_dir(folder)? {
                let entry = entry?;
                let name = format!(
                    "{}/{}",
                    corlibs::FOLDER,
                    entry.file_name().to_string_lossy()
                );
                ensure!(
                    files.contains_key(&name),
                    "{name} isn't a Mono core library."
                );
            }
        }
    }

    let new: BTreeMap<_, _> = files
        .iter()
        .map(|(path, bytes)| (path.clone(), Some(sha256(bytes))))
        .chain(
            old.iter()
                .filter(|(_, hash)| hash.is_none())
                .map(|(path, _)| (path.clone(), None)),
        )
        .collect();
    // Claim every path first, so that an install cut short can be finished or removed.
    let mut claimed = old.clone();
    claimed.extend(new.clone());
    Record {
        v: 1,
        files: claimed,
    }
    .write(copy)?;

    let mut changes = Changes::default();
    for (path, bytes) in files {
        if copy.write(path, bytes, Kind::Plain)? {
            changes.written.push(path.clone());
        }
    }
    for (path, hash) in old.iter().filter(|(path, _)| !new.contains_key(*path)) {
        if remove_unchanged(copy, path, hash.as_deref())? {
            changes.removed.push(path.clone());
        }
    }
    Record { v: 1, files: new }.write(copy)?;
    Ok(changes)
}

/// Removes the exact proxy RPGT installed. Windows otherwise loads this DLL
/// from beside the executable, even if RPGT supplies no environment overrides.
pub fn disable_loader(copy: &GameCopy<'_>) -> Result<()> {
    let Some(record) = Record::read(copy)? else {
        return Ok(());
    };
    let proxy = copy.read(PROXY).context(
        "RPGT couldn't check the translation loader in this working copy. Choose Rebuild for this game, then try Play again.",
    )?;
    if let Some(bytes) = proxy {
        ensure!(
            record.files.get(PROXY).and_then(Option::as_deref) == Some(&sha256(&bytes)),
            "The translation loader in this working copy was changed. Choose Rebuild for this game, then try Play again."
        );
        copy.remove(PROXY)?;
    }
    Ok(())
}

/// Removes what RPGT and the loader wrote. Returns RPGT's files that someone
/// else has changed since; they stay, as does everything else.
pub fn uninstall(copy: &GameCopy) -> Result<Vec<String>> {
    let Some(record) = Record::read(copy)? else {
        return Ok(Vec::new());
    };
    let mut kept = Vec::new();
    for (path, hash) in &record.files {
        if !remove_unchanged(copy, path, hash.as_deref())? && copy.read(path)?.is_some() {
            kept.push(path.clone());
        }
    }
    for path in GENERATED {
        copy.remove(path)?;
    }
    copy.remove_empty("BepInEx")?;
    copy.remove(RECORD)?;
    Ok(kept)
}

fn remove_unchanged(copy: &GameCopy, path: &str, hash: Option<&str>) -> Result<bool> {
    let Some(bytes) = copy.read(path)? else {
        return Ok(false);
    };
    if hash.is_some_and(|hash| hash != sha256(&bytes)) {
        return Ok(false);
    }
    copy.remove(path)?;
    copy.prune(path)?;
    Ok(true)
}

/// Records files that change in use, before they are first written.
fn claim(copy: &GameCopy, paths: &[&str]) -> Result<()> {
    let mut record =
        Record::read(copy)?.context("The game copy isn't prepared for translation.")?;
    for path in paths {
        record.files.insert((*path).to_owned(), None);
    }
    record.write(copy)?;
    Ok(())
}

/// Sets the XUnity options RPGT relies on. Returns whether the file changed.
/// `from` and `to` are the language codes XUnity uses, such as `ja`.
pub fn configure(copy: &GameCopy, from: &str, to: &str) -> Result<bool> {
    check_language(from)?;
    check_language(to)?;
    // XUnity makes the other three on its first start.
    let made = ["Substitutions", "Preprocessors", "Postprocessors"]
        .map(|name| format!("BepInEx/Translation/{to}/Text/_{name}.txt"));
    claim(copy, &[CONFIG, &made[0], &made[1], &made[2]])?;
    // A window full of log lines would open before the game.
    let quiet = set(
        copy,
        LOADER_CONFIG,
        &[("Logging.Console", "Enabled", "false")],
    )?;
    let changed = set(
        copy,
        CONFIG,
        &[
            ("Service", "Endpoint", "RPGTTranslate"),
            ("Service", "FallbackEndpoint", ""),
            ("General", "Language", to),
            ("General", "FromLanguage", from),
            ("Behaviour", "UseStaticTranslations", "False"),
            ("Behaviour", "HandleRichText", "False"),
            ("Behaviour", "HtmlEntityPreprocessing", "False"),
            ("Behaviour", "TranslationPostProcessing", "None"),
            ("Behaviour", "IgnoreWhitespaceInDialogue", "False"),
            ("Behaviour", "MaxCharactersPerTranslation", "2500"),
            // One translation for `Level 1`, `Level 2` and so on.
            ("Behaviour", "TemplateAllNumberAway", "True"),
        ],
    )?;
    Ok(quiet || changed)
}

fn set(copy: &GameCopy, file: &str, values: &[(&str, &str, &str)]) -> Result<bool> {
    let old = copy.read(file)?.unwrap_or_default();
    let old = String::from_utf8(old).with_context(|| format!("reading {file}"))?;
    copy.write(file, text::set_ini(&old, values).as_bytes(), Kind::Plain)
}

/// Writes the known translations and discards XUnity's generated answers.
/// RPGT's cache supplies any live answers that are still valid.
/// Returns whether anything changed.
pub fn translations<'t>(
    copy: &GameCopy,
    to: &str,
    lines: impl IntoIterator<Item = (&'t str, &'t str)>,
) -> Result<bool> {
    check_language(to)?;
    let folder = format!("BepInEx/Translation/{to}/Text");
    let (known, saved) = (
        format!("{folder}/rpgt.txt"),
        format!("{folder}/_AutoGeneratedTranslations.txt"),
    );
    let mut text = String::new();
    for (original, translation) in lines {
        if let Some(line) = text::translation_line(original, translation) {
            text.push_str(&line);
            text.push('\n');
        }
    }
    claim(copy, &[&known, &saved])?;
    let cleared = clear_generated(copy, to, &saved, &text)?;
    Ok(copy.write(&known, text.as_bytes(), Kind::Plain)? || cleared)
}

fn clear_generated(copy: &GameCopy, to: &str, saved: &str, known: &str) -> Result<bool> {
    let Some(bytes) = copy.read(saved)? else {
        return Ok(false);
    };
    let current: HashSet<_> = known.lines().collect();
    let reproducible = std::str::from_utf8(&bytes).is_ok_and(|text| {
        text.trim_start_matches('\u{feff}')
            .lines()
            .all(|line| line.is_empty() || current.contains(line))
    });
    if !reproducible {
        // The bridge can answer while the cache is locked. Preserve any rows
        // missing from the current snapshot outside XUnity's search path.
        let backup = format!(".rpgmrt-backup/xunity/{to}/{}.txt", sha256(&bytes));
        match copy.read(&backup)? {
            None => {
                copy.move_file(saved, &backup)?;
                return Ok(true);
            }
            Some(existing) => ensure!(existing == bytes, "different contents at {backup}"),
        }
    }
    copy.remove_file(saved)
}

fn check_language(code: &str) -> Result<()> {
    ensure!(
        !code.is_empty() && code.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'),
        "not a language code: {code}"
    );
    Ok(())
}

/// Tells the plugin where the bridge is. Call it before the game starts, and
/// again if the bridge restarts while the game runs.
pub fn start_session(copy: &GameCopy, launch: &Launch) -> Result<()> {
    let (path, content) = &launch.session_file;
    let unfit = launch::unfit_path();
    claim(copy, &[path, &unfit])?;
    copy.remove(&unfit)?;
    if copy.read(PREPARED)?.is_none_or(|hash| hash.is_empty()) {
        // The loader would trust half a download, left by a stopped start.
        copy.remove(BASE_LIBRARIES)?;
    }
    copy.write(path, content.as_bytes(), Kind::Private)?;
    Ok(())
}

/// Removes the session's token from the copy. Returns the translations that
/// were larger than their place in the game, even at the smallest size.
pub fn end_session(copy: &GameCopy) -> Result<Vec<String>> {
    copy.remove(&launch::session_path())?;
    let unfit = copy.read(&launch::unfit_path())?.unwrap_or_default();
    copy.remove(&launch::unfit_path())?;
    let lines = unfit.split(|byte| *byte == b'\n');
    // The game may have been stopped while writing the last one.
    Ok(lines
        .filter_map(|line| serde_json::from_slice(line).ok())
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    const ANY: fn(&Path) -> Result<()> = |_| Ok(());

    fn files(list: &[(&str, &str)]) -> Files {
        list.iter()
            .map(|(path, text)| ((*path).into(), (*text).into()))
            .collect()
    }

    fn tree(root: &Path) -> BTreeMap<String, Vec<u8>> {
        fn walk(root: &Path, folder: &Path, found: &mut BTreeMap<String, Vec<u8>>) {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    walk(root, &path, found);
                } else {
                    let name = path
                        .strip_prefix(root)
                        .unwrap()
                        .to_string_lossy()
                        .replace('\\', "/");
                    found.insert(name, fs::read(&path).unwrap());
                }
            }
        }
        let mut found = BTreeMap::new();
        walk(root, root, &mut found);
        found
    }

    #[test]
    fn a_session_ends_with_the_texts_that_did_not_fit() {
        let dir = tempfile::tempdir().unwrap();
        let copy = GameCopy::new(dir.path(), &ANY);
        install(&copy, &files(&[("winhttp.dll", "1")])).unwrap();
        let launch = Launch {
            program: "Game.exe".into(),
            dll_overrides: Vec::new(),
            remove_env: ["", ""],
            session_file: (launch::session_path(), "{}".into()),
        };
        let report = dir.path().join(launch::unfit_path());
        start_session(&copy, &launch).unwrap();
        fs::write(&report, "\"a\\u00e9\"\n\"b\"\n\"cut sho").unwrap();
        assert_eq!(end_session(&copy).unwrap(), ["aé", "b"]);
        assert!(!report.exists());

        fs::write(&report, "\"left by a crash\"\n").unwrap();
        start_session(&copy, &launch).unwrap();
        assert!(end_session(&copy).unwrap().is_empty());

        // A start that was stopped is made ready from the beginning.
        let library = dir.path().join(BASE_LIBRARIES).join("1.zip");
        fs::create_dir_all(library.parent().unwrap()).unwrap();
        fs::write(&library, "half").unwrap();
        fs::create_dir_all(dir.path().join(PREPARED).parent().unwrap()).unwrap();
        fs::write(dir.path().join(PREPARED), "hash").unwrap();
        start_session(&copy, &launch).unwrap();
        assert!(library.exists());
        fs::write(dir.path().join(PREPARED), "").unwrap();
        start_session(&copy, &launch).unwrap();
        assert!(!library.exists());
    }

    #[test]
    fn installs_repairs_updates_and_removes() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("Game.exe"), "game").unwrap();
        let before = tree(dir.path());
        let copy = GameCopy::new(dir.path(), &ANY);
        let first = files(&[
            ("winhttp.dll", "1"),
            ("BepInEx/core/a.dll", "a"),
            ("BepInEx/core/b.dll", "b"),
        ]);
        assert_eq!(install(&copy, &first).unwrap().written.len(), 3);
        let installed = tree(dir.path());

        let locked = |_: &Path| -> Result<()> { bail!("a write") };
        let again = install(&GameCopy::new(dir.path(), &locked), &first).unwrap();
        assert_eq!(
            again,
            Changes::default(),
            "a second run writes nothing at all"
        );

        fs::write(dir.path().join("BepInEx/core/a.dll"), "damaged").unwrap();
        fs::remove_file(dir.path().join("winhttp.dll")).unwrap();
        assert_eq!(
            install(&copy, &first).unwrap().written,
            ["BepInEx/core/a.dll", "winhttp.dll"]
        );
        assert_eq!(tree(dir.path()), installed);

        let second = files(&[("winhttp.dll", "2"), ("BepInEx/core/a.dll", "a")]);
        let changes = install(&copy, &second).unwrap();
        assert_eq!(
            (changes.written, changes.removed),
            (
                vec!["winhttp.dll".into()],
                vec!["BepInEx/core/b.dll".into()]
            )
        );

        configure(&copy, "ja", "en").unwrap();
        translations(&copy, "en", [("a", "b")]).unwrap();
        // As seen after a real game session.
        for made in [
            "interop/x.dll",
            "config/gravydevsupreme.xunity.resourceredirector.cfg",
            "Translation/en/Text/_AutoGeneratedTranslations.txt",
            "Translation/en/Text/_Substitutions.txt",
            "Translation/en/Text/_Preprocessors.txt",
            "Translation/en/Text/_Postprocessors.txt",
        ] {
            let path = dir.path().join("BepInEx").join(made);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "x").unwrap();
        }
        fs::create_dir_all(dir.path().join("BepInEx/Translation/en/Texture")).unwrap();
        assert!(uninstall(&copy).unwrap().is_empty());
        assert_eq!(tree(dir.path()), before);
        assert!(!dir.path().join("BepInEx").exists());
    }

    #[test]
    fn disabling_removes_only_the_installed_proxy_and_allows_reinstall() {
        let dir = tempfile::tempdir().unwrap();
        let copy = GameCopy::new(dir.path(), &ANY);
        let loader = files(&[(PROXY, "loader"), ("BepInEx/core/a.dll", "library")]);
        install(&copy, &loader).unwrap();
        disable_loader(&copy).unwrap();
        assert!(!dir.path().join(PROXY).exists());
        assert!(dir.path().join("BepInEx/core/a.dll").exists());
        install(&copy, &loader).unwrap();
        assert!(dir.path().join(PROXY).exists());

        fs::write(dir.path().join(PROXY), "changed by player").unwrap();
        assert!(disable_loader(&copy).is_err());
        assert_eq!(
            fs::read(dir.path().join(PROXY)).unwrap(),
            b"changed by player"
        );
    }

    #[test]
    fn never_touches_what_is_not_ours() {
        for theirs in ["winhttp.dll", "BepInEx/plugins/mod.dll", "dotnet/x.dll"] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join(theirs);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, "theirs").unwrap();
            let before = tree(dir.path());
            let wanted = files(&[("a.txt", "a"), ("dotnet/x.dll", "x"), ("winhttp.dll", "1")]);
            let copy = GameCopy::new(dir.path(), &ANY);
            assert!(install(&copy, &wanted).is_err(), "{theirs}");
            assert!(configure(&copy, "ja", "en").is_err());
            assert!(translations(&copy, "en", [("a", "b")]).is_err());
            assert!(uninstall(&copy).unwrap().is_empty());
            assert_eq!(tree(dir.path()), before, "{theirs}");
        }

        // Added or changed by the player after the install.
        let dir = tempfile::tempdir().unwrap();
        let copy = GameCopy::new(dir.path(), &ANY);
        install(&copy, &files(&[("BepInEx/core/a.dll", "a")])).unwrap();
        fs::create_dir_all(dir.path().join("BepInEx/plugins")).unwrap();
        fs::write(dir.path().join("BepInEx/plugins/mod.dll"), "theirs").unwrap();
        fs::write(dir.path().join("BepInEx/core/a.dll"), "theirs").unwrap();
        assert_eq!(uninstall(&copy).unwrap(), ["BepInEx/core/a.dll"]);
        assert_eq!(tree(dir.path()).len(), 2);
    }

    #[test]
    fn an_install_cut_short_can_be_finished() {
        let dir = tempfile::tempdir().unwrap();
        let wanted = files(&[("BepInEx/core/a.dll", "a"), ("winhttp.dll", "1")]);
        let stops = |path: &Path| -> Result<()> {
            ensure!(path != Path::new("winhttp.dll"), "full disk");
            Ok(())
        };
        assert!(install(&GameCopy::new(dir.path(), &stops), &wanted).is_err());
        let copy = GameCopy::new(dir.path(), &ANY);
        assert_eq!(install(&copy, &wanted).unwrap().written, ["winhttp.dll"]);
    }

    #[test]
    fn saved_answers_are_cleared_even_when_ours_are_unchanged() {
        let dir = tempfile::tempdir().unwrap();
        let copy = GameCopy::new(dir.path(), &ANY);
        install(&copy, &files(&[("winhttp.dll", "1")])).unwrap();
        let saved = dir
            .path()
            .join("BepInEx/Translation/en/Text/_AutoGeneratedTranslations.txt");
        assert!(translations(&copy, "en", [("a=b", "c"), ("r:x", "y")]).unwrap());
        assert_eq!(
            fs::read_to_string(saved.with_file_name("rpgt.txt")).unwrap(),
            "a\\=b=c\n"
        );
        fs::write(&saved, "old=answer").unwrap();
        assert!(translations(&copy, "en", [("a=b", "c")]).unwrap());
        assert!(!saved.exists());
        let backups = dir.path().join(".rpgmrt-backup/xunity/en");
        let archived = backups.join(format!("{}.txt", sha256(b"old=answer")));
        assert_eq!(fs::read(archived).unwrap(), b"old=answer");
        assert!(!translations(&copy, "en", [("a=b", "c")]).unwrap());
        fs::write(&saved, "old=answer").unwrap();
        assert!(translations(&copy, "en", [("a=b", "new")]).unwrap());
        assert!(!saved.exists());
        assert_eq!(fs::read_dir(&backups).unwrap().count(), 1);
        fs::write(&saved, "a\\=b=new\r\n").unwrap();
        assert!(translations(&copy, "en", [("a=b", "new")]).unwrap());
        assert_eq!(fs::read_dir(&backups).unwrap().count(), 1);
        fs::create_dir(&saved).unwrap();
        fs::write(saved.join("player-data"), "keep").unwrap();
        assert!(translations(&copy, "en", []).is_err());
        assert_eq!(fs::read(saved.join("player-data")).unwrap(), b"keep");
        assert!(translations(&copy, "../x", []).is_err());
    }

    #[test]
    fn settings_keep_what_xunity_adds_and_then_settle() {
        let dir = tempfile::tempdir().unwrap();
        let copy = GameCopy::new(dir.path(), &ANY);
        install(&copy, &files(&[("winhttp.dll", "1")])).unwrap();
        assert!(configure(&copy, "ja", "en").unwrap());
        let path = dir.path().join(CONFIG);
        let text = fs::read_to_string(&path)
            .unwrap()
            .replace("[General]", "[General]\nOther=1");
        // Else the game asks again for each number a counter shows.
        assert!(text.contains("TemplateAllNumberAway=True"));
        fs::write(
            &path,
            text.replace("HandleRichText=False", "HandleRichText=True"),
        )
        .unwrap();
        assert!(configure(&copy, "ja", "en").unwrap());
        assert_eq!(fs::read_to_string(&path).unwrap(), text);
        assert!(!configure(&copy, "ja", "en").unwrap());

        // The loader's own file, as it writes it.
        let path = dir.path().join(LOADER_CONFIG);
        let theirs = "[Logging.Console]\n\nEnabled = true\n\n[Other]\nA = 1\n";
        fs::write(&path, theirs).unwrap();
        assert!(configure(&copy, "ja", "en").unwrap());
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            theirs.replace("Enabled = true", "Enabled=false")
        );
    }
}
