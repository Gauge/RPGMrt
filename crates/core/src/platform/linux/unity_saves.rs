//! A Unity game keeps its saves in the Wine prefix it runs in: a folder under
//! AppData/LocalLow, and PlayerPrefs in the registry. The game copy has a
//! prefix of its own, which starts with the original's saves.

use super::{steam_game_prefixes, steam_roots};
use anyhow::{bail, ensure, Context, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

const COPY_PREFIX: &str = ".proton/pfx";
const IMPORT: &str = ".proton/rpgt-saves.reg";
/// Kept by a rebuild, as the whole Proton folder is.
const RECORD: &str = ".proton/rpgt-unity-saves.json";
const RESTORE: &str = ".proton/rpgt-restore-saves";
const VERSION: u32 = 1;
const WINE_LIMIT: Duration = Duration::from_secs(180);

/// The company and the product, which name both places.
struct Names {
    company: String,
    product: String,
}

impl Names {
    /// From the text of the game's `app.info`.
    fn read(info: &str) -> Option<Self> {
        let (company, product) = crate::engine::unity::save_identity::names(info)?;
        Some(Self {
            company: company.to_owned(),
            product: product.to_owned(),
        })
    }
}

struct Saves {
    prefix: PathBuf,
    /// Its path inside `AppData/LocalLow`.
    folder: Option<(PathBuf, PathBuf)>,
    preferences: Vec<(String, String)>,
}

impl Saves {
    fn read(prefix: &Path, names: &Names) -> Result<Self> {
        Ok(Self {
            prefix: prefix.to_owned(),
            folder: folder(prefix, names)?,
            preferences: preferences(prefix, names)?,
        })
    }

    fn is_empty(&self) -> bool {
        self.folder.is_none() && self.preferences.is_empty()
    }
}

/// What a copy has had. A player who deletes it doesn't want the original's.
#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Had {
    version: u32,
    files: bool,
    preferences: bool,
}

impl Had {
    fn read(copy: &Path) -> Result<Self> {
        match fs::read(copy.join(RECORD)) {
            Ok(bytes) => {
                crate::config::parse_versioned(&bytes, "record of the copy's saves", VERSION.into())
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(error).context("reading the record of the copy's saves"),
        }
    }

    /// Adds what the copy has now.
    fn update(copy: &Path, names: &Names) -> Result<Self> {
        let before = Self::read(copy)?;
        let now = Saves::read(&copy.join(COPY_PREFIX), names)?;
        let had = Self {
            files: before.files || now.folder.is_some(),
            preferences: before.preferences || !now.preferences.is_empty(),
            ..before
        };
        if had != before {
            had.write(copy)?;
        }
        Ok(had)
    }

    fn write(self, copy: &Path) -> Result<()> {
        crate::platform::verify_write(copy, Path::new(RECORD))?;
        let record = Self {
            version: VERSION,
            ..self
        };
        crate::config::atomic_write(&copy.join(RECORD), &serde_json::to_vec(&record)?)
    }
}

/// Where a game started from this copy keeps its data.
pub(crate) fn unity_data(copy: &Path) -> Vec<PathBuf> {
    let users = folders(&copy.join(COPY_PREFIX).join("drive_c/users")).unwrap_or_default();
    let data = users.into_iter().map(|user| user.join("AppData/LocalLow"));
    data.collect()
}

/// Remembers, after a game, that its copy has had saves.
pub(crate) fn note_unity_saves(copy: &Path, info: &str) -> Result<()> {
    match Names::read(info) {
        Some(names) => Had::update(copy, &names).map(drop),
        None => Ok(()),
    }
}

/// Copies the original's saves into a copy that has had none. `info` is the text
/// of the game's `app.info`, and `game` Proton with the command that starts it.
pub(crate) fn bring_unity_saves(
    original: &Path,
    copy: &Path,
    info: &str,
    (proton, game): (&Path, &Command),
    log: &mut dyn FnMut(&str),
) -> Result<()> {
    let import = |file: &Path| import(proton, game, file);
    if unity_replacement_pending(copy)? {
        restore_staged(copy, &import)?;
        log("Restored the original game's Proton saves.");
        return Ok(());
    }
    if !original.is_dir() {
        return Ok(());
    }
    let Some(names) = Names::read(info) else {
        return Ok(());
    };
    let clients = dirs::home_dir().map_or_else(Vec::new, |home| steam_roots(&home));
    let sources = prefixes(original, &clients)?;
    bring_from(sources, copy, &names, &import, log)
}

pub(crate) fn unity_replacement_pending(copy: &Path) -> Result<bool> {
    match fs::symlink_metadata(copy.join(RESTORE)) {
        Ok(meta) if meta.is_dir() && !meta.file_type().is_symlink() => Ok(true),
        Ok(_) => bail!("The staged Proton saves are not a regular folder."),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error.into()),
    }
}

/// Take a snapshot of the identifiable original saves before moving the old
/// copy. Wine initializes the new prefix and imports this snapshot at Play.
pub(crate) fn stage_unity_replacement(
    original: &Path,
    data: &Path,
    stage: &Path,
    log: &mut dyn FnMut(&str),
) -> Result<bool> {
    let info = crate::engine::unity::save_identity::info(original, data)?;
    let Some(names) = info.as_deref().and_then(Names::read) else {
        log("Could not identify the original Proton saves. Kept the copy's Proton folder.");
        return Ok(false);
    };
    let clients = dirs::home_dir().map_or_else(Vec::new, |home| steam_roots(&home));
    stage_from(prefixes(original, &clients)?, &names, stage, log)
}

fn stage_from(
    sources: Vec<PathBuf>,
    names: &Names,
    stage: &Path,
    log: &mut dyn FnMut(&str),
) -> Result<bool> {
    let mut found = None;
    for prefix in sources {
        let saves = Saves::read(&prefix, names)?;
        if saves.is_empty() {
            continue;
        }
        if found.is_some() {
            log("Several Proton folders have original saves. Kept the copy's Proton folder.");
            return Ok(false);
        }
        found = Some(saves);
    }
    let Some(saves) = found else {
        log("No original Proton saves found. Kept the copy's Proton folder.");
        return Ok(false);
    };
    let restore = stage.join(RESTORE);
    fs::create_dir_all(&restore)?;
    if let Some((source, inner)) = &saves.folder {
        let target = restore.join("files").join(inner);
        fs::create_dir_all(
            target
                .parent()
                .context("the staged save folder has a parent")?,
        )?;
        crate::platform::copy_tree(source, &target)?;
    }
    fs::write(
        restore.join("settings.reg"),
        registry_file(names, &saves.preferences),
    )?;
    Ok(true)
}

fn restore_staged(copy: &Path, import: &dyn Fn(&Path) -> Result<()>) -> Result<()> {
    let restore = copy.join(RESTORE);
    let registry = Path::new(RESTORE).join("settings.reg");
    crate::platform::verify_write(copy, &registry)?;
    ensure!(
        copy.join(&registry).is_file(),
        "The staged Proton settings are missing."
    );
    import(&copy.join(registry)).context("Could not restore the original Proton settings.")?;
    let files = restore.join("files");
    for company in folders(&files)? {
        for product in folders(&company)? {
            place(&product, product.strip_prefix(&files)?, copy)?;
        }
    }
    Had {
        version: VERSION,
        files: true,
        preferences: true,
    }
    .write(copy)?;
    fs::remove_dir_all(restore)?;
    Ok(())
}

/// `import` hands a registry file to the copy's Wine, which makes the prefix
/// if there is none.
fn bring_from(
    prefixes: Vec<PathBuf>,
    copy: &Path,
    names: &Names,
    import: &dyn Fn(&Path) -> Result<()>,
    log: &mut dyn FnMut(&str),
) -> Result<()> {
    let prefix = copy.join(COPY_PREFIX);
    let had = Had::update(copy, names)?;
    if had.files {
        return Ok(());
    }
    let mut found = Vec::new();
    for source in prefixes {
        let mut saves = Saves::read(&source, names)?;
        if had.preferences {
            saves.preferences.clear();
        }
        if !saves.is_empty() {
            found.push(saves);
        }
    }
    if found.len() > 1 {
        let paths: Vec<_> = found
            .iter()
            .map(|saves| saves.prefix.display().to_string())
            .collect();
        log(&format!(
            "Several Proton folders have saves of this game. None were copied.\n  {}",
            paths.join("\n  ")
        ));
        return Ok(());
    }
    let Some(saves) = found.pop() else {
        return Ok(());
    };
    // Proton makes a new prefix itself, so the files can only follow.
    if !saves.preferences.is_empty() || !prefix.join("user.reg").is_file() {
        crate::platform::verify_write(copy, Path::new(IMPORT))?;
        let file = copy.join(IMPORT);
        fs::create_dir_all(copy.join(".proton"))?;
        fs::write(&file, registry_file(names, &saves.preferences))?;
        let imported = import(&file);
        let _ = fs::remove_file(&file);
        imported.context("Proton could not take over the game's settings")?;
    }
    if let Some((source, inner)) = &saves.folder {
        place(source, inner, copy)?;
    }
    Had {
        files: true,
        preferences: true,
        ..had
    }
    .write(copy)?;
    log(&format!(
        "Copied the game's saves from {}",
        saves.prefix.display()
    ));
    Ok(())
}

/// Nothing is replaced, and nothing appears before all of it is copied.
fn place(source: &Path, inner: &Path, copy: &Path) -> Result<()> {
    let low = Path::new(COPY_PREFIX).join("drive_c/users/steamuser/AppData/LocalLow");
    let target = low.join(inner);
    crate::platform::verify_write(copy, &target)?;
    let target = copy.join(target);
    let parent = target.parent().context("a save folder has a parent")?;
    fs::create_dir_all(parent)?;
    let stage = parent.join(format!(".rpgt-saves-{}", std::process::id()));
    let copied = crate::platform::copy_tree(source, &stage).and_then(|()| merge(&stage, &target));
    let _ = fs::remove_dir_all(&stage);
    copied.with_context(|| format!("copying saves from {}", source.display()))
}

fn merge(from: &Path, to: &Path) -> Result<()> {
    let meta = match to.symlink_metadata() {
        Ok(meta) => meta,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(fs::rename(from, to)?)
        }
        Err(error) => return Err(error.into()),
    };
    if from.symlink_metadata()?.is_dir() && meta.is_dir() {
        for entry in fs::read_dir(from)? {
            let entry = entry?;
            merge(&entry.path(), &to.join(entry.file_name()))?;
        }
    }
    Ok(())
}

/// The prefixes that belong to this game and no other.
fn prefixes(game: &Path, clients: &[PathBuf]) -> Result<Vec<PathBuf>> {
    let mut found = vec![game.join(COPY_PREFIX), game.join("pfx")];
    found.extend(steam_game_prefixes(game)?);
    found.extend(shortcut_prefixes(game, clients));
    let mut seen = std::collections::HashSet::new();
    let mut prefixes = Vec::new();
    for prefix in found {
        match prefix.canonicalize() {
            Ok(prefix) if seen.insert(prefix.clone()) => prefixes.push(prefix),
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                return Err(error).with_context(|| format!("reading {}", prefix.display()))
            }
        }
    }
    Ok(prefixes)
}

/// Games the player added to Steam: each has a prefix under its shortcut's id.
fn shortcut_prefixes(game: &Path, clients: &[PathBuf]) -> Vec<PathBuf> {
    let Ok(game) = game.canonicalize() else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for client in clients {
        for user in fs::read_dir(client.join("userdata"))
            .into_iter()
            .flatten()
            .flatten()
        {
            let file = user.path().join("config/shortcuts.vdf");
            let Ok(data) = fs::read(file) else { continue };
            for (id, program) in shortcuts(&data) {
                let program = Path::new(program.trim_matches('"')).canonicalize();
                if program.is_ok_and(|program| program.starts_with(&game)) {
                    let prefix = format!("steamapps/compatdata/{id}/pfx");
                    found.push(client.join(prefix));
                }
            }
        }
    }
    found
}

/// Each shortcut's id and program. A binary VDF is a tree of maps (0), strings
/// (1) and 32-bit numbers (2); 8 ends a map.
fn shortcuts(data: &[u8]) -> Vec<(u32, String)> {
    fn text<'a>(rest: &mut &'a [u8]) -> Option<&'a [u8]> {
        let end = rest.iter().position(|byte| *byte == 0)?;
        let text = &rest[..end];
        *rest = &rest[end + 1..];
        Some(text)
    }
    let mut rest = data;
    let mut depth = 0;
    let mut found = Vec::new();
    let (mut id, mut program) = (None, None);
    while let Some((kind, after)) = rest.split_first() {
        rest = after;
        if *kind == 8 {
            if depth == 2 {
                found.extend(id.take().zip(program.take()));
            }
            depth -= 1;
            if depth <= 0 {
                break;
            }
            continue;
        }
        let Some(name) = text(&mut rest) else { break };
        match kind {
            0 => depth += 1,
            1 => {
                let Some(value) = text(&mut rest) else { break };
                if depth == 2 && name.eq_ignore_ascii_case(b"exe") {
                    program = Some(String::from_utf8_lossy(value).into_owned());
                }
            }
            2 => {
                let Some((value, after)) = rest.split_first_chunk() else {
                    break;
                };
                rest = after;
                if depth == 2 && name.eq_ignore_ascii_case(b"appid") {
                    id = Some(u32::from_le_bytes(*value));
                }
            }
            _ => break,
        }
    }
    found
}

/// The game's save folder and its path inside `LocalLow`, if it has files of
/// the game's own.
fn folder(prefix: &Path, names: &Names) -> Result<Option<(PathBuf, PathBuf)>> {
    let mut found = Vec::new();
    for user in folders(&prefix.join("drive_c/users"))? {
        let low = user.join("AppData/LocalLow");
        for company in named(&low, &names.company)? {
            for product in named(&company, &names.product)? {
                if has_saves(&product)? {
                    let inner = product.strip_prefix(&low)?.to_owned();
                    found.push((product, inner));
                }
            }
        }
    }
    ensure!(
        found.len() < 2,
        "several users of {} have saves of this game",
        prefix.display()
    );
    Ok(found.pop())
}

fn has_saves(folder: &Path) -> Result<bool> {
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let engine = [
            "Player.log",
            "Player-prev.log",
            "output_log.txt",
            "Unity",
            "steam_autocloud.vdf",
        ];
        if engine.iter().any(|own| own.eq_ignore_ascii_case(&name)) {
            continue;
        }
        if !entry.file_type()?.is_dir() || has_saves(&entry.path())? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The folders directly inside, without links: `users` holds some.
fn folders(parent: &Path) -> Result<Vec<PathBuf>> {
    let entries = match fs::read_dir(parent) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error).with_context(|| format!("reading {}", parent.display())),
    };
    let mut found = Vec::new();
    for entry in entries {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            found.push(entry.path());
        }
    }
    Ok(found)
}

fn named(parent: &Path, name: &str) -> Result<Vec<PathBuf>> {
    let mut found = folders(parent)?;
    found.retain(|path| {
        path.file_name()
            .is_some_and(|file| file_key(&file.to_string_lossy()) == file_key(name))
    });
    Ok(found)
}

/// Windows allows fewer characters in a folder than a company has in its name.
fn file_key(name: &str) -> String {
    name.trim_end_matches(['.', ' '])
        .chars()
        .filter(|c| !r#"<>:"/\|?*_"#.contains(*c))
        .flat_map(char::to_lowercase)
        .collect()
}

/// The game's PlayerPrefs: the values' names and their data, as Wine writes them.
fn preferences(prefix: &Path, names: &Names) -> Result<Vec<(String, String)>> {
    let file = prefix.join("user.reg");
    let data = match fs::read(&file) {
        Ok(data) => data,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error).with_context(|| format!("reading {}", file.display())),
    };
    let key = format!(r"Software\{}\{}", names.company, names.product).to_lowercase();
    let data = String::from_utf8_lossy(&data).replace("\\\n", "");
    let mut found = Vec::new();
    let mut inside = false;
    for line in data.lines() {
        if let Some(section) = line.strip_prefix('[') {
            let end = section.rfind(']').unwrap_or(section.len());
            inside = unescape(&section[..end]).to_lowercase() == key;
        } else if inside {
            let Some((name, value)) = line.strip_prefix('"').and_then(|l| l.rsplit_once("\"="))
            else {
                continue;
            };
            let engine = ["Screenmanager ", "unity.", "Unity"];
            let plain = value.starts_with("dword:") || value.starts_with("hex");
            if plain && !engine.iter().any(|own| name.starts_with(own)) {
                found.push((unescape(name), value.replace(' ', "")));
            }
        }
    }
    Ok(found)
}

/// Wine writes characters outside ASCII as `\x` and up to four hex digits.
fn unescape(text: &str) -> String {
    let mut units = Vec::new();
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        rest = &rest[c.len_utf8()..];
        let next = rest.chars().next();
        match next.filter(|_| c == '\\') {
            Some('x') => {
                let digits = rest[1..]
                    .bytes()
                    .take(4)
                    .take_while(u8::is_ascii_hexdigit)
                    .count();
                units.push(u16::from_str_radix(&rest[1..1 + digits], 16).unwrap_or(0xfffd));
                rest = &rest[1 + digits..];
            }
            Some(escaped) => {
                units.extend(escaped.encode_utf16(&mut [0; 2]).iter());
                rest = &rest[escaped.len_utf8()..];
            }
            None => units.extend(c.encode_utf16(&mut [0; 2]).iter()),
        }
    }
    String::from_utf16_lossy(&units)
}

fn registry_file(names: &Names, values: &[(String, String)]) -> Vec<u8> {
    let mut text = String::from("\u{feff}Windows Registry Editor Version 5.00\r\n\r\n");
    if !values.is_empty() {
        let key = format!(r"Software\{}\{}", names.company, names.product);
        text.push_str(&format!("[HKEY_CURRENT_USER\\{key}]\r\n"));
    }
    for (name, value) in values {
        let name = name.replace('\\', r"\\").replace('"', "\\\"");
        text.push_str(&format!("\"{name}\"={value}\r\n"));
    }
    text.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

/// Runs Wine's registry editor in the copy's prefix, with the game's settings.
fn import(proton: &Path, game: &Command, file: &Path) -> Result<()> {
    let mut cmd = Command::new(proton);
    cmd.args(["run", "regedit", "/S"])
        .arg(format!("Z:{}", file.display()).replace('/', r"\"))
        .process_group(0);
    if let Some(folder) = game.get_current_dir() {
        cmd.current_dir(folder);
    }
    for (name, value) in game.get_envs() {
        match value {
            Some(value) => cmd.env(name, value),
            None => cmd.env_remove(name),
        };
    }
    cmd.stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    let mut running = cmd.spawn()?;
    let started = Instant::now();
    loop {
        if let Some(status) = running.try_wait()? {
            ensure!(status.success(), "regedit ended with {status}");
            return Ok(());
        }
        if started.elapsed() > WINE_LIMIT {
            let _ = running.kill();
            let _ = running.wait();
            bail!("regedit did not finish");
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::tests::TestDir;

    const REGISTRY: &str = "WINE REGISTRY Version 2\n\n[Software\\\\Other\\\\Game] 1\n\"gone_h1\"=dword:00000009\n\n[Software\\\\St\\x00fcdio\\\\Sample: Game] 1700000000\n#time=1\n\"Screenmanager Fullscreen mode_h3\"=dword:00000001\n\"na\\\"me_h2\"=hex:41,\\\n  42,00\n\"volume_h4\"=hex(4):00,00,00,00,00,00,f0,3f\n\n[Software\\\\Zed] 1\n\"gone_h5\"=dword:00000001\n";

    fn names() -> Names {
        Names::read("Stüdio\nSample: Game").unwrap()
    }

    fn save_folder(prefix: &Path) -> PathBuf {
        prefix.join("drive_c/users/steamuser/AppData/LocalLow/Stüdio/Sample_ Game")
    }

    fn write(path: &Path, text: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn filled(root: &Path) -> PathBuf {
        write(&root.join("user.reg"), REGISTRY);
        write(&save_folder(root).join("slots/1.sav"), "original");
        write(&save_folder(root).join("Player.log"), "log");
        root.to_owned()
    }

    /// Runs `bring_from` and returns the registry texts and the messages.
    fn bring_into(copy: &Path, sources: &[&Path]) -> (Vec<String>, Vec<String>) {
        let imported = std::cell::RefCell::new(Vec::new());
        let import = |file: &Path| {
            let data = fs::read(file)?;
            let units: Vec<u16> = data
                .chunks(2)
                .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
                .collect();
            imported.borrow_mut().push(String::from_utf16(&units)?);
            Ok(())
        };
        let mut messages = Vec::new();
        let sources = sources.iter().map(|path| path.to_path_buf()).collect();
        bring_from(sources, copy, &names(), &import, &mut |message| {
            messages.push(message.to_owned())
        })
        .unwrap();
        (imported.into_inner(), messages)
    }

    #[test]
    fn a_new_copy_starts_with_the_games_saves_and_preferences() {
        let dir = TestDir::new();
        let source = filled(&dir.0.join("steam"));
        let copy = dir.0.join("copy");
        fs::create_dir_all(&copy).unwrap();
        let (imported, messages) = bring_into(&copy, &[&source, &dir.0.join("empty")]);
        assert_eq!(
            imported,
            ["\u{feff}Windows Registry Editor Version 5.00\r\n\r\n[HKEY_CURRENT_USER\\Software\\Stüdio\\Sample: Game]\r\n\"na\\\"me_h2\"=hex:41,42,00\r\n\"volume_h4\"=hex(4):00,00,00,00,00,00,f0,3f\r\n"]
        );
        assert_eq!(messages.len(), 1);
        let saved = save_folder(&copy.join(COPY_PREFIX));
        assert_eq!(
            fs::read_to_string(saved.join("slots/1.sav")).unwrap(),
            "original"
        );
        assert!(!copy.join(IMPORT).exists());
        assert_eq!(
            fs::read_to_string(save_folder(&source).join("slots/1.sav")).unwrap(),
            "original"
        );
        assert_eq!(
            fs::read_to_string(source.join("user.reg")).unwrap(),
            REGISTRY
        );
    }

    #[test]
    fn staged_replacement_can_retry_and_uses_the_snapshot_from_rebuild() {
        let dir = TestDir::new();
        let source = filled(&dir.0.join("source"));
        let copy = dir.0.join("copy");
        assert!(stage_from(vec![source.clone()], &names(), &copy, &mut |_| {}).unwrap());
        write(&save_folder(&source).join("slots/1.sav"), "later change");
        assert!(restore_staged(&copy, &|_| bail!("Proton failed")).is_err());
        assert!(unity_replacement_pending(&copy).unwrap());
        restore_staged(&copy, &|file| {
            assert_eq!(
                fs::read(file)?,
                registry_file(&names(), &preferences(&source, &names())?)
            );
            Ok(())
        })
        .unwrap();
        assert_eq!(
            fs::read_to_string(save_folder(&copy.join(COPY_PREFIX)).join("slots/1.sav")).unwrap(),
            "original"
        );
        assert!(!unity_replacement_pending(&copy).unwrap());
        assert!(Had::read(&copy).unwrap().files);
    }

    #[test]
    fn a_copys_own_saves_are_never_replaced() {
        let dir = TestDir::new();
        let source = filled(&dir.0.join("steam"));
        let copy = dir.0.join("copy");
        let own = save_folder(&copy.join(COPY_PREFIX));
        write(&own.join("slots/1.sav"), "copy");
        assert_eq!(bring_into(&copy, &[&source]), Default::default());
        assert_eq!(fs::read_to_string(own.join("slots/1.sav")).unwrap(), "copy");
    }

    #[test]
    fn an_existing_copy_without_saves_gets_them() {
        let dir = TestDir::new();
        let source = filled(&dir.0.join("steam"));
        let copy = dir.0.join("copy");
        let prefix = copy.join(COPY_PREFIX);
        // Left by the engine, and a preference the game set itself.
        write(&save_folder(&prefix).join("Player.log"), "copy's log");
        fs::create_dir_all(save_folder(&prefix).join("slots")).unwrap();
        write(&prefix.join("user.reg"), REGISTRY);
        let (imported, _) = bring_into(&copy, &[&source]);
        assert_eq!(imported, Vec::<String>::new());
        let saved = save_folder(&prefix);
        assert_eq!(
            fs::read_to_string(saved.join("slots/1.sav")).unwrap(),
            "original"
        );
        assert_eq!(
            fs::read_to_string(saved.join("Player.log")).unwrap(),
            "copy's log"
        );
    }

    #[test]
    fn deleted_saves_do_not_come_back() {
        let dir = TestDir::new();
        let source = filled(&dir.0.join("steam"));
        let copy = dir.0.join("copy");
        let prefix = copy.join(COPY_PREFIX);
        fs::create_dir_all(&copy).unwrap();
        bring_into(&copy, &[&source]);
        fs::remove_dir_all(&prefix).unwrap();
        assert_eq!(bring_into(&copy, &[&source]), Default::default());
        assert!(!prefix.exists());

        // Its own, made in one session and deleted before the next.
        let copy = dir.0.join("other");
        let prefix = copy.join(COPY_PREFIX);
        write(&save_folder(&prefix).join("1.sav"), "copy");
        note_unity_saves(&copy, "Stüdio\nSample: Game").unwrap();
        fs::remove_dir_all(&prefix).unwrap();
        assert_eq!(bring_into(&copy, &[&source]), Default::default());
    }

    #[test]
    fn saves_in_several_prefixes_are_left_alone() {
        let dir = TestDir::new();
        let (one, two) = (filled(&dir.0.join("one")), filled(&dir.0.join("two")));
        let copy = dir.0.join("copy");
        fs::create_dir_all(&copy).unwrap();
        let (imported, messages) = bring_into(&copy, &[&one, &two]);
        assert!(imported.is_empty() && messages[0].contains("None were copied"));
        assert!(!copy.join(".proton").exists());
    }

    #[test]
    fn a_game_added_to_steam_is_found_by_its_shortcut() {
        let dir = TestDir::new();
        let client = dir.0.join("client");
        for game in ["game", "other"] {
            write(&dir.0.join(game).join("Game.exe"), "");
        }
        let mut data = b"\0shortcuts\0".to_vec();
        for (index, (id, game)) in [(3_000_000_001_u32, "other"), (3_000_000_002, "game")]
            .into_iter()
            .enumerate()
        {
            data.extend(format!("\0{index}\0\x02appid\0").bytes());
            data.extend(id.to_le_bytes());
            let program = dir.0.join(game).join("Game.exe");
            data.extend(format!("\x01Exe\0\"{}\"\0", program.display()).bytes());
            data.extend(b"\0tags\0\x010\0kind\0\x08\x08");
        }
        data.extend(b"\x08\x08");
        let file = client.join("userdata/1/config/shortcuts.vdf");
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, data).unwrap();
        assert_eq!(
            shortcut_prefixes(&dir.0.join("game"), std::slice::from_ref(&client)),
            [client.join("steamapps/compatdata/3000000002/pfx")]
        );
    }
}
