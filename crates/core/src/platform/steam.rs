use anyhow::{Context, Result};
use std::fs;
use std::io::Read;
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;
use std::sync::LazyLock;

mod cloud;

pub(super) struct Install {
    id: u64,
    root: PathBuf,
    #[cfg(target_os = "linux")]
    pub prefix: PathBuf,
    pub state: Option<u64>,
}

pub(super) fn installs(game: &Path) -> Result<Vec<Install>> {
    static INSTALL_DIR: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r#"(?mi)^\s*"installdir"\s+"([^"]+)""#).unwrap());
    static STATE: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r#"(?mi)^\s*"StateFlags"\s+"([0-9]+)""#).unwrap());
    let mut found = Vec::new();
    for installed in game.ancestors() {
        let Some(common) = installed.parent().filter(|path| {
            path.file_name()
                .is_some_and(|name| name.eq_ignore_ascii_case("common"))
        }) else {
            continue;
        };
        let Some(apps) = common.parent().filter(|path| {
            path.file_name()
                .is_some_and(|name| name.eq_ignore_ascii_case("steamapps"))
        }) else {
            continue;
        };
        for entry in fs::read_dir(apps)? {
            let entry = entry?;
            let name = entry.file_name();
            let Some(id) = name
                .to_str()
                .and_then(|name| name.strip_prefix("appmanifest_")?.strip_suffix(".acf"))
                .and_then(|id| id.parse::<u64>().ok())
            else {
                continue;
            };
            if id == 0 {
                continue;
            }
            let text = fs::read_to_string(entry.path())
                .with_context(|| format!("reading {}", entry.path().display()))?;
            if INSTALL_DIR.captures(&text).is_some_and(|m| {
                installed.file_name().is_some_and(|name| {
                    if cfg!(windows) {
                        name.eq_ignore_ascii_case(&m[1])
                    } else {
                        name == &m[1]
                    }
                })
            }) {
                found.push(Install {
                    id,
                    root: apps
                        .parent()
                        .context("Steam library has no parent folder.")?
                        .to_owned(),
                    #[cfg(target_os = "linux")]
                    prefix: apps.join("compatdata").join(id.to_string()).join("pfx"),
                    state: STATE.captures(&text).and_then(|m| m[1].parse().ok()),
                });
            }
        }
    }
    Ok(found)
}

pub(crate) fn check_update(game: &Path) -> Result<()> {
    for install in installs(game).context("Could not read Steam's install information.")? {
        let state = install
            .state
            .context("Could not read Steam's update status.")?;
        // Queued downloads and paused downloads can retain both the
        // UpdateStarted flag and files under steamapps/downloading. Neither
        // signals a change to common/. Always wait for install mutations.
        const INSTALLED: u64 = 4;
        const PAUSED: u64 = 512;
        const IDLE: u64 = INSTALLED | 2 | PAUSED | 1024 | 8192;
        const TRANSFER: u64 = 256 | 524288 | 1048576 | 2097152 | 8388608;
        let allowed = IDLE | if state & PAUSED != 0 { TRANSFER } else { 0 };
        anyhow::ensure!(
            state & INSTALLED != 0 && state & !allowed == 0,
            "Steam is updating the original"
        );
    }
    Ok(())
}

/// Tells a game from a Steam library which game it is, as Steam does when it
/// starts it. A game that isn't told may ask Steam to start it again, and Steam
/// starts the original.
pub(crate) fn identify(
    game: &mut Command,
    original: &Path,
    copy: &Path,
    program: &Path,
    current_build: bool,
    log: &mut dyn FnMut(&str),
) {
    let roots = steam_roots(game);
    identify_with(
        game,
        original,
        program,
        current_build,
        roots,
        |id, roots| {
            let backup = cloud::backup(&crate::config::app_dir(), original, id, roots)?;
            Ok((
                backup,
                crate::workdir::unity_build_is_current(original, copy),
            ))
        },
        log,
    );
}

fn steam_roots(_game: &Command) -> Vec<PathBuf> {
    #[cfg(target_os = "linux")]
    {
        let mut roots =
            dirs::home_dir().map_or_else(Vec::new, |home| super::linux::steam_roots(&home));
        let path = _game.get_envs().find_map(|(key, value)| {
            (key == "STEAM_COMPAT_CLIENT_INSTALL_PATH")
                .then_some(value)
                .flatten()
        });
        roots.extend(path.map(PathBuf::from));
        roots
    }
    #[cfg(target_os = "windows")]
    {
        use super::windows::desktop::{registry_string, steam_root};
        use windows_sys::Win32::System::Registry::HKEY_LOCAL_MACHINE;
        let machine = [r"Software\Valve\Steam", r"Software\WOW6432Node\Valve\Steam"];
        steam_root()
            .into_iter()
            .chain(machine.into_iter().filter_map(|key| {
                registry_string(HKEY_LOCAL_MACHINE, key, "InstallPath").map(PathBuf::from)
            }))
            .collect()
    }
}

fn identify_with(
    game: &mut Command,
    original: &Path,
    program: &Path,
    current_build: bool,
    mut roots: Vec<PathBuf>,
    prepare: impl FnOnce(u64, Vec<PathBuf>) -> Result<(Option<PathBuf>, bool)>,
    log: &mut dyn FnMut(&str),
) {
    game.env_remove("SteamAppId").env_remove("SteamGameId");
    let ids = match installs(original) {
        Ok(ids) => ids,
        Err(error) => {
            log(&format!("Starting without Steam Cloud because Steam's install information could not be read ({error})."));
            return;
        }
    };
    let Some(first) = ids.first() else { return };
    if !current_build {
        log("Starting without Steam Cloud because this copy is an older or unverified version.");
        return;
    }
    // Steam's copy protection decides for itself how its game starts.
    if !ids.iter().all(|install| install.id == first.id)
        || !matches!(is_protected(program), Ok(false))
    {
        return;
    }
    let id = first.id;
    roots.extend(ids.into_iter().map(|install| install.root));
    match prepare(id, roots) {
        Ok((destination, current)) => {
            if let Some(path) = destination {
                log(&format!(
                    "Backed up Steam Cloud saves to {}",
                    path.display()
                ));
            }
            if !current {
                log("Starting without Steam Cloud because this copy is an older or unverified version.");
                return;
            }
        }
        Err(error) => {
            log(&format!(
                "Starting without Steam Cloud because its saves could not be backed up ({}).",
                error.root_cause().to_string().trim_end_matches('.')
            ));
            return;
        }
    }
    let id = id.to_string();
    game.env("SteamAppId", &id).env("SteamGameId", &id);
}

/// Steam's copy protection adds a section to the program.
fn is_protected(program: &Path) -> std::io::Result<bool> {
    const SECTION: &[u8] = b".bind\0\0\0";
    let mut header = Vec::new();
    fs::File::open(program)?
        .take(4096)
        .read_to_end(&mut header)?;
    Ok(header.windows(SECTION.len()).any(|name| name == SECTION))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_game_from_a_steam_library_is_told_its_id() {
        let home = crate::runtime::tests::TestHome::new();
        let apps = home.path().join("steamapps");
        let game = apps.join("common/Fixture");
        fs::create_dir_all(&game).unwrap();
        for (id, folder) in [(123, "Fixture"), (456, "Other")] {
            let manifest = format!("\"AppState\"\n{{\n\"installdir\" \"{folder}\"\n}}");
            fs::write(apps.join(format!("appmanifest_{id}.acf")), manifest).unwrap();
        }
        let program = home.path().join("Game.exe");
        let told = |original: &Path| {
            let mut command = Command::new("game");
            identify_with(
                &mut command,
                original,
                &program,
                true,
                Vec::new(),
                |_, _| Ok((None, true)),
                &mut |_| {},
            );

            let envs = command.get_envs();
            let text = |text: &std::ffi::OsStr| text.to_str().unwrap().to_owned();
            envs.filter_map(|(name, value)| Some((text(name), text(value?))))
                .collect::<Vec<_>>()
        };
        fs::write(&program, b"MZ .text\0\0\0").unwrap();
        let id = |name: &str| (name.to_owned(), "123".to_owned());
        assert_eq!(told(&game), [id("SteamAppId"), id("SteamGameId")]);
        assert_eq!(told(home.path()), []);
        fs::write(&program, b"MZ .text\0\0\0.bind\0\0\0").unwrap();
        assert_eq!(told(&game), [], "Steam's copy protection");
    }
    struct Fixture {
        home: crate::runtime::tests::TestHome,
        steam: PathBuf,
        original: PathBuf,
        app: PathBuf,
        program: PathBuf,
    }

    impl Fixture {
        fn new() -> Self {
            let home = crate::runtime::tests::TestHome::new();
            let steam = home.path().join("SteamA");
            let original = steam.join("steamapps/common/Fixture");
            fs::create_dir_all(&original).unwrap();
            fs::write(
                steam.join("steamapps/appmanifest_123.acf"),
                r#""installdir" "Fixture"
"StateFlags" "4"
"#,
            )
            .unwrap();
            let app = home.path().join("RPGT");
            let copy = app.join("games/Fixture.french");
            fs::create_dir_all(&copy).unwrap();
            let program = copy.join("Game.exe");
            fs::write(&program, b"MZ .text").unwrap();
            Self {
                home,
                steam,
                original,
                app,
                program,
            }
        }

        fn backup_root(&self) -> PathBuf {
            let key = crate::cache::game_key(&self.original).unwrap();
            self.app.join("state/unity-save-backups").join(key)
        }

        fn identify(&self, current: bool, roots: Vec<PathBuf>) -> (bool, Vec<String>) {
            let mut command = Command::new("game");
            command.env("SteamAppId", "1").env("SteamGameId", "1");
            let mut messages = Vec::new();
            identify_with(
                &mut command,
                &self.original,
                &self.program,
                current,
                roots,
                |id, roots| Ok((cloud::backup(&self.app, &self.original, id, roots)?, true)),
                &mut |message| messages.push(message.to_owned()),
            );
            let assigned = |name: &str| command.get_envs().find(|(key, _)| *key == name).unwrap().1;
            assert_eq!(assigned("SteamAppId"), assigned("SteamGameId"));
            (
                assigned("SteamAppId").is_some_and(|id| id == "123"),
                messages,
            )
        }
    }

    fn save(steam: &Path, account: u32, bytes: &[u8]) -> PathBuf {
        let file = steam.join(format!("userdata/{account}/123/remote/slot.sav"));
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, bytes).unwrap();
        file
    }

    #[test]
    fn steam_id_follows_a_one_time_backup_of_every_account_and_installation() {
        let fixture = Fixture::new();
        let other = fixture.home.path().join("SteamB");
        let a = save(&fixture.steam, 1, b"first user");
        save(&fixture.steam, 2, b"second user");
        save(&other, 1, b"other installation");
        let local = fixture.program.with_file_name("local-save.dat");
        fs::write(&local, b"local progress").unwrap();
        let root = fixture.backup_root();
        fs::create_dir_all(root.join("first-play")).unwrap();
        fs::write(root.join("first-play/PlayerPrefs.reg"), b"existing backup").unwrap();

        let (assigned, notes) = fixture.identify(true, vec![other.clone(), fixture.steam.clone()]);
        assert!(assigned);
        assert!(notes[0].contains("Backed up Steam Cloud saves"));
        let first = root.join("SteamCloud/123/first-play");
        let read = |path| fs::read(first.join(path)).unwrap();
        assert_eq!(read("steam-1/1/remote/slot.sav"), b"first user");
        assert_eq!(read("steam-1/2/remote/slot.sav"), b"second user");
        assert_eq!(read("steam-2/1/remote/slot.sav"), b"other installation");
        assert_eq!(fs::read(&a).unwrap(), b"first user");
        assert_eq!(fs::read(&local).unwrap(), b"local progress");
        assert_eq!(
            fs::read(root.join("first-play/PlayerPrefs.reg")).unwrap(),
            b"existing backup"
        );

        fs::write(a, b"later progress").unwrap();
        assert_eq!(fixture.identify(true, vec![other]), (true, Vec::new()));
        assert_eq!(read("steam-1/1/remote/slot.sav"), b"first user");
    }

    #[test]
    fn a_failed_cloud_backup_leaves_out_the_steam_id_and_can_retry() {
        let fixture = Fixture::new();
        let good = save(&fixture.steam, 1, b"keep intact");
        let large = save(&fixture.steam, 2, b"");
        fs::File::options()
            .write(true)
            .open(&large)
            .unwrap()
            .set_len(super::super::unity_backups::FILE_BYTES + 1)
            .unwrap();
        let (assigned, notes) = fixture.identify(true, Vec::new());
        assert!(!assigned);
        assert!(notes[0].contains("Starting without Steam Cloud"));
        assert!(notes[0].contains("save backup limit reached"));
        let app = fixture.backup_root().join("SteamCloud/123");
        assert_eq!(fs::read_dir(&app).unwrap().count(), 0);
        assert_eq!(fs::read(&good).unwrap(), b"keep intact");

        fs::remove_file(large).unwrap();
        assert!(fixture.identify(true, Vec::new()).0);
        assert!(app.join("first-play/steam-1/1/remote/slot.sav").is_file());
    }

    #[test]
    fn an_old_copy_gets_no_steam_id_even_with_a_backup_available() {
        let fixture = Fixture::new();
        save(&fixture.steam, 1, b"newer saves");
        assert!(fixture.identify(true, Vec::new()).0);
        let (assigned, notes) = fixture.identify(false, Vec::new());
        assert!(!assigned);
        assert!(notes[0].contains("older or unverified version"));
    }

    #[test]
    fn a_game_without_cloud_saves_can_still_get_its_steam_id() {
        let fixture = Fixture::new();
        fs::create_dir_all(fixture.steam.join("userdata/1/123/remote")).unwrap();
        assert_eq!(fixture.identify(true, Vec::new()), (true, Vec::new()));
        assert!(!fixture.backup_root().exists());
        save(&fixture.steam, 1, b"progress from a later session");
        assert!(fixture.identify(true, Vec::new()).0);
        assert!(fixture
            .backup_root()
            .join("SteamCloud/123/first-play")
            .is_dir());
    }

    #[test]
    fn a_backup_never_writes_inside_a_steam_installation() {
        let fixture = Fixture::new();
        save(&fixture.steam, 1, b"keep intact");
        let nested = fixture.steam.join("RPGT");
        fs::create_dir(&nested).unwrap();
        let error =
            cloud::backup(&nested, &fixture.original, 123, vec![fixture.steam]).unwrap_err();
        assert!(error.to_string().contains("inside the game or a save area"));
        assert_eq!(fs::read_dir(nested).unwrap().count(), 0);
    }
}
