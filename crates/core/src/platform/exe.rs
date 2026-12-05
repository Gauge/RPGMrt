//! Choosing a game program without running it.
//!
//! Both platforms use this: Windows starts the exe directly and Linux hands
//! it to Proton. Starting the wrong program (a crash reporter, an uninstaller,
//! the NW.js compiler) breaks Play, so an unclear folder is refused with the
//! candidates named instead of guessed.

use std::fmt;
use std::io::Read;
use std::path::Path;
mod binary;
pub(crate) use binary::{Binary, Format};

/// Programs shipped next to games that are never the game itself.
const HELPERS: &[&str] = &[
    // NW.js and Chromium tools in MV/MZ deployments and the NW.js SDK flavour.
    "notification_helper.exe",
    "nwjc.exe",
    "chromedriver.exe",
    "crashpad_handler.exe",
    "nacl64.exe",
    "payload.exe",
    // Crash reporters bundled by other runtimes and storefront tools.
    "unitycrashhandler64.exe",
    "unitycrashhandler32.exe",
    "crashreporter.exe",
    "crashsender.exe",
    "crashsender1403.exe",
    // Redistributable installers copied beside the game.
    "dxsetup.exe",
    "dxwebsetup.exe",
    "oalinst.exe",
];

/// Why no executable was chosen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExeChoiceError {
    /// The folder has no `.exe` apart from known helpers.
    Missing,
    /// Several programs remain and none matches the title or folder name.
    Ambiguous(Vec<String>),
    /// Several native candidates have the same evidence.
    NativeAmbiguous(Vec<String>),
    /// Programs were found, but none is a supported game launcher.
    NoCandidate(Vec<String>),
}

impl fmt::Display for ExeChoiceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Missing => write!(f, "no Windows executable found"),
            Self::Ambiguous(names) => write!(
                f,
                "{AMBIGUOUS_LEAD} ({}) and none is named Game.exe or after the game's title or folder, so RPGT won't guess which one to start",
                names.join(", ")
            ),
            Self::NativeAmbiguous(names) => write!(
                f, "{AMBIGUOUS_LEAD} ({}), so RPGT won't guess which one to start", names.join(", ")
            ),
            Self::NoCandidate(names) => write!(
                f, "no supported game executable found among {}", names.join(", ")
            ),
        }
    }
}

impl std::error::Error for ExeChoiceError {}

const AMBIGUOUS_LEAD: &str = "several programs could be the game";

/// The ambiguous-executable reason inside a Play error message, for showing
/// it on the page rather than only under Details.
pub fn ambiguous_reason(message: &str) -> Option<&str> {
    message
        .find(AMBIGUOUS_LEAD)
        .map(|start| message[start..].trim_end())
}

fn is_runtime_helper(name: &str) -> bool {
    let lower = name.to_lowercase();
    let stem = lower.strip_suffix(".exe").unwrap_or(&lower);
    HELPERS.contains(&lower.as_str())
        || [".bak", ".old"]
            .iter()
            .any(|suffix| lower.ends_with(suffix))
        || stem.contains("crashhandler")
        || stem.contains("crash_handler")
        || stem.contains("crashreport")
        || stem.starts_with("vcredist")
        || stem.starts_with("vc_redist")
        || [
            "crashpad_handler",
            "chrome_crashpad_handler",
            "nwjc",
            "chromedriver",
            "notification_helper",
            "dxsetup",
            "nacl_helper",
            "nacl_helper_bootstrap",
            "chrome-sandbox",
            "nwjs-sdk",
            "minidump_stackwalk",
        ]
        .contains(&stem)
}

fn is_helper(name: &str) -> bool {
    let lower = name.to_lowercase();
    let stem = lower.strip_suffix(".exe").unwrap_or(&lower);
    is_runtime_helper(name)
        || stem.starts_with("uninst")
        || stem.starts_with("unins")
        || stem.contains("uninstall")
        || stem.rsplit([' ', '_', '-']).next().is_some_and(|word| {
            matches!(
                word,
                "setup"
                    | "install"
                    | "installer"
                    | "update"
                    | "updater"
                    | "settings"
                    | "config"
                    | "configuration"
            )
        })
}

/// Filter asset extensions before probing a header. Unknown and missing
/// extensions still get probed, including renamed native executables.
fn could_be_program(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|ext| ext.to_str()) else {
        return true;
    };
    ![
        "png", "jpg", "jpeg", "webp", "gif", "bmp", "ico", "svg", "avif", "ogg", "opus", "m4a",
        "mp3", "wav", "flac", "webm", "mp4", "json", "js", "html", "txt", "css", "csv", "ini",
        "desktop", "dat", "ttf", "otf", "woff", "woff2", "pak", "node", "dll", "so", "rpgmvp",
        "rpgmvo", "rpgmvm", "rvdata2", "rgss3a", "zip", "7z", "rar",
    ]
    .iter()
    .any(|known| ext.eq_ignore_ascii_case(known))
}

/// Letters and digits of any script, lower-cased, for loose name matching.
fn normalized(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// The titles the game declares: NW.js `package.json` and RPG Maker's
/// `System.json` `gameTitle`, read only.
fn declared_titles(dir: &Path) -> Vec<String> {
    let read = |path: &Path| -> Option<serde_json::Value> {
        let mut raw = Vec::new();
        std::fs::File::open(path)
            .ok()?
            .take(1 << 20)
            .read_to_end(&mut raw)
            .ok()?;
        serde_json::from_slice(&raw).ok()
    };
    let mut titles = Vec::new();
    if let Some(package) = read(&dir.join("package.json")) {
        for value in [&package["window"]["title"], &package["name"]] {
            if let Some(title) = value.as_str() {
                titles.push(title.to_owned());
            }
        }
    }
    for system in ["data/System.json", "www/data/System.json"] {
        if let Some(title) = read(&dir.join(system))
            .and_then(|system| system["gameTitle"].as_str().map(str::to_owned))
        {
            titles.push(title);
        }
    }
    titles
}

fn launcher_hints(root: &Path) -> Vec<String> {
    let Ok(entries) = root.read_dir() else {
        return Vec::new();
    };
    let mut hints = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let desktop = path.extension().is_some_and(|ext| ext == "desktop");
        let shell = path.extension().is_some_and(|ext| ext == "sh");
        if !(desktop || shell) || !entry.file_type().is_ok_and(|kind| kind.is_file()) {
            continue;
        }
        let mut text = String::new();
        if std::fs::File::open(path)
            .and_then(|file| file.take(64 * 1024).read_to_string(&mut text))
            .is_err()
        {
            continue;
        }
        for line in text.lines() {
            let Some(command) = line
                .trim()
                .strip_prefix(if desktop { "Exec=" } else { "exec " })
            else {
                continue;
            };
            let command = command.trim_start();
            let token = if let Some(quoted) = command.strip_prefix(['"', '\'']) {
                quoted.split(command.as_bytes()[0] as char).next()
            } else {
                command.split_ascii_whitespace().next()
            };
            if let Some(token) = token {
                hints.push(token.trim_start_matches("./").to_owned());
            }
        }
    }
    hints
}

/// Choose among the `.exe` names found in one folder.
///
/// `names` are the file names, `titles` the game's declared titles and its
/// folder name. RPG Maker names its player `Game.exe` in every version, and an
/// MV/MZ NW.js deployment's exe sits beside `nw.dll`, `package.json` or
/// `www/`, which is the folder being scanned; so `Game.exe` is taken first.
/// Otherwise the exe named after the title or folder wins, comparing letters
/// and digits only (a folder may add a version, "Sample Quest ver1.02").
pub(crate) fn choose(names: &[String], titles: &[String]) -> Result<String, ExeChoiceError> {
    let mut candidates: Vec<&String> = names
        .iter()
        .filter(|name| name.to_lowercase().ends_with(".exe") && !is_helper(name))
        .collect();
    candidates.sort();
    match candidates.as_slice() {
        [] => return Err(ExeChoiceError::Missing),
        [only] => return Ok((*only).clone()),
        _ => {}
    }
    if let Some(game) = candidates
        .iter()
        .find(|name| name.eq_ignore_ascii_case("game.exe"))
    {
        return Ok((*game).clone());
    }
    let titles: Vec<String> = titles
        .iter()
        .map(|title| normalized(title))
        .filter(|title| !title.is_empty())
        .collect();
    // The longest stem that the title equals or begins with; a tie between
    // two different programs is as unclear as no match.
    let score = |name: &str| -> Option<usize> {
        let stem = normalized(&name[..name.len() - ".exe".len()]);
        (stem.chars().count() >= 3
            && titles
                .iter()
                .any(|title| *title == stem || title.starts_with(&stem)))
        .then(|| stem.chars().count())
    };
    let mut scored: Vec<(usize, &String)> = candidates
        .iter()
        .filter_map(|name| score(name).map(|score| (score, *name)))
        .collect();
    scored.sort_by_key(|&(score, _)| std::cmp::Reverse(score));
    match scored.as_slice() {
        [(best, name), rest @ ..] if rest.first().is_none_or(|(next, _)| next < best) => {
            Ok((*name).clone())
        }
        _ => Err(ExeChoiceError::Ambiguous(
            candidates.into_iter().cloned().collect(),
        )),
    }
}

/// The game executable in a folder, or why none could be chosen safely.
pub fn choose_exe(dir: &Path) -> Result<String, ExeChoiceError> {
    if let Some(name) = crate::engine::unity::program(dir) {
        return Ok(name);
    }
    Inventory::read(dir)?.select(Format::Windows)
}

pub(super) struct Inventory {
    root: std::path::PathBuf,
    programs: Vec<(String, Binary)>,
}

impl Inventory {
    pub(super) fn read(dir: &Path) -> Result<Self, ExeChoiceError> {
        let root = dir.canonicalize().map_err(|_| ExeChoiceError::Missing)?;
        let mut folders = vec![root.clone()];
        if let Ok(entries) = root.read_dir() {
            folders.extend(entries.flatten().filter_map(|entry| {
                let name = entry.file_name();
                let name = name.to_str()?;
                (!name.starts_with('.') && entry.file_type().ok()?.is_dir()).then_some(entry.path())
            }));
        }
        let mut programs = Vec::new();
        for folder in folders {
            let Ok(entries) = folder.read_dir() else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if !could_be_program(&path) {
                    continue;
                }
                let Some(relative) = path.strip_prefix(&root).ok().and_then(Path::to_str) else {
                    continue;
                };
                let Ok(kind) = entry.file_type() else {
                    continue;
                };
                if !(kind.is_file()
                    || kind.is_symlink()
                        && path
                            .canonicalize()
                            .is_ok_and(|p| p.starts_with(&root) && p.is_file()))
                {
                    continue;
                }
                if let Some(bin) = Binary::read(&path) {
                    programs.push((relative.to_owned(), bin));
                }
            }
        }
        programs.sort_by(|left, right| left.0.cmp(&right.0));
        Ok(Self { root, programs })
    }

    pub(super) fn select(&self, format: Format) -> Result<String, ExeChoiceError> {
        let root = &self.root;
        let mut candidates = Vec::new();
        let mut discounted = Vec::new();
        for (relative, bin) in &self.programs {
            let path = Path::new(relative);
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or(relative);
            if bin.format != format
                || is_runtime_helper(name)
                || (format == Format::Windows
                    && crate::detect::has_windows_installer_signature(&root.join(path))
                        .unwrap_or(true))
            {
                continue;
            }
            let folder = root.join(path.parent().unwrap_or(Path::new("")));
            let at_root = folder == *root;
            let evidence = crate::engine::launcher_evidence(root, &folder, bin);
            if evidence == 0
                && !(format == Format::Windows
                    && at_root
                    && name.to_ascii_lowercase().ends_with(".exe"))
            {
                continue;
            }
            if is_helper(name) {
                if evidence > 0 {
                    discounted.push(relative);
                }
            } else {
                candidates.push((relative, evidence, at_root, folder, bin));
            }
        }
        if candidates.is_empty() {
            if let [only] = discounted.as_slice() {
                return Ok((*only).clone());
            }
            return if self.programs.is_empty() {
                Err(ExeChoiceError::Missing)
            } else {
                Err(ExeChoiceError::NoCandidate(
                    self.programs.iter().map(|(name, _)| name.clone()).collect(),
                ))
            };
        }

        let mut titles = declared_titles(root);
        if let Some(folder) = root.file_name().and_then(|name| name.to_str()) {
            titles.push(folder.to_owned());
        }
        if format == Format::Windows {
            // Keep the established choice when it is a real, safe PE at the root.
            let peers = candidates
                .iter()
                .filter(|(_, _, at_root, _, _)| *at_root)
                .map(|(name, _, _, _, _)| (*name).clone())
                .collect::<Vec<_>>();
            if let Ok(name) = choose(&peers, &titles) {
                return Ok(name);
            }
        }
        let launchers = launcher_hints(root);
        let hints = titles
            .iter()
            .map(|title| normalized(title))
            .collect::<Vec<_>>();
        let mut ranked = candidates
            .into_iter()
            .map(|(name, evidence, at_root, folder, bin)| {
                let stem = Path::new(name)
                    .file_stem()
                    .and_then(|stem| stem.to_str())
                    .map(normalized)
                    .unwrap_or_default();
                let hint = stem.len() >= 3 && hints.iter().any(|title| title == &stem);
                let launcher = launchers.iter().any(|target| target == name);
                ((evidence, launcher, hint, at_root), name, folder, bin)
            })
            .collect::<Vec<_>>();
        ranked.sort_by(|left, right| right.0.cmp(&left.0).then_with(|| left.1.cmp(right.1)));
        let (best, first, folder, bin) = &ranked[0];
        let tied: Vec<_> = ranked
            .iter()
            .take_while(|(score, ..)| score == best)
            .collect();
        // Both Linux candidates must link NW.js and resolve to the same app
        // argument. Reuse the same lookup as the actual command builder.
        let app = |folder: &Path, bin: &Binary| {
            (bin.format == Format::Linux && bin.libraries.iter().any(|lib| lib == "libnw.so"))
                .then(|| {
                    super::browser::app_path(folder).or_else(|| super::browser::app_path(root))
                })
                .flatten()
                .and_then(|app| app.canonicalize().ok())
        };
        if tied.len() == 1
            || app(folder, bin).is_some_and(|same| {
                tied.iter()
                    .all(|(_, _, folder, bin)| app(folder, bin).as_ref() == Some(&same))
            })
        {
            Ok((*first).clone())
        } else {
            let names = tied
                .into_iter()
                .map(|(_, name, _, _)| (*name).clone())
                .collect();
            Err(if format == Format::Linux {
                ExeChoiceError::NativeAmbiguous(names)
            } else {
                ExeChoiceError::Ambiguous(names)
            })
        }
    }
}

/// Preserve deployed NW.js bundles that supplied this conventional launcher,
/// including their executable shell wrappers.
#[cfg(target_os = "linux")]
pub(super) fn legacy_native(root: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    let launcher = root.join("nw");
    root.join("Game.desktop").is_file()
        && launcher
            .canonicalize()
            .is_ok_and(|exe| exe.starts_with(root))
        && launcher
            .metadata()
            .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
        && (Binary::read(&launcher).is_some_and(|bin| bin.format == Format::Linux)
            || std::fs::File::open(launcher).is_ok_and(|mut file| {
                let mut signature = [0; 2];
                file.read_exact(&mut signature).is_ok() && signature == *b"#!"
            }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pick(names: &[&str], titles: &[&str]) -> Result<String, ExeChoiceError> {
        let names: Vec<String> = names.iter().map(|&name| name.to_owned()).collect();
        let titles: Vec<String> = titles.iter().map(|&title| title.to_owned()).collect();
        choose(&names, &titles)
    }

    #[test]
    fn mz_deployment_picks_game_exe_over_nwjs_helpers() {
        // RPG Maker MZ 1.x "Deployment → Windows" output, names only.
        let layout = [
            "Game.exe",
            "notification_helper.exe",
            "nw.dll",
            "nw_elf.dll",
            "node.dll",
            "ffmpeg.dll",
            "libEGL.dll",
            "libGLESv2.dll",
            "d3dcompiler_47.dll",
            "package.json",
        ];
        assert_eq!(pick(&layout, &["Sample Title"]).unwrap(), "Game.exe");
    }

    #[test]
    fn mv_sdk_build_skips_compiler_and_driver() {
        // An MV game repacked with the NW.js SDK flavour.
        let layout = [
            "chromedriver.exe",
            "Game.exe",
            "nwjc.exe",
            "notification_helper.exe",
            "payload.exe",
            "nw.dll",
        ];
        assert_eq!(pick(&layout, &["Sample Title"]).unwrap(), "Game.exe");
    }

    #[test]
    fn renamed_nwjs_exe_is_the_only_program_left() {
        let layout = [
            "Sample Quest.exe",
            "notification_helper.exe",
            "nw.dll",
            "package.json",
        ];
        assert_eq!(pick(&layout, &[]).unwrap(), "Sample Quest.exe");
    }

    #[test]
    fn uninstallers_crash_handlers_and_redistributables_are_never_chosen() {
        let layout = [
            "unins000.exe",
            "Uninstall.exe",
            "UnityCrashHandler64.exe",
            "crashpad_handler.exe",
            "vcredist_x64.exe",
            "DXSETUP.exe",
            "SampleGame.exe",
        ];
        assert_eq!(pick(&layout, &[]).unwrap(), "SampleGame.exe");
        assert_eq!(
            pick(&["unins000.exe", "notification_helper.exe"], &[]),
            Err(ExeChoiceError::Missing)
        );
    }

    #[test]
    fn several_programs_prefer_the_title_or_folder_name() {
        let layout = ["Launcher.exe", "SampleQuest.exe", "Config.exe"];
        assert_eq!(pick(&layout, &["Sample Quest"]).unwrap(), "SampleQuest.exe");
        // A folder name with a version suffix still matches.
        assert_eq!(
            pick(&layout, &["Sample_Quest_ver1.02"]).unwrap(),
            "SampleQuest.exe"
        );
        // Non-Latin titles compare by letters too.
        assert_eq!(
            pick(&["設定.exe", "サンプル.exe"], &["サンプル ver1.0"]).unwrap(),
            "サンプル.exe"
        );
    }

    #[test]
    fn unclear_folders_are_refused_with_the_candidates() {
        let error = pick(&["Launcher.exe", "Editor.exe"], &["Sample Title"]).unwrap_err();
        assert_eq!(
            error,
            ExeChoiceError::Ambiguous(vec!["Editor.exe".into(), "Launcher.exe".into()])
        );
        let message = error.to_string();
        assert!(message.contains("Editor.exe, Launcher.exe"), "{message}");
        assert!(message.contains("won't guess"), "{message}");
        // The old "contains game" rule no longer decides between two programs.
        assert!(pick(&["Launcher.exe", "ExampleGame.EXE"], &["Other"]).is_err());
    }

    #[test]
    fn renamed_windows_players_are_found_for_both_nw_engines_and_vx_ace() {
        use std::fs::{create_dir_all, write};
        let fixture = include_bytes!("../../../../tests/fixtures/windows_program.bin");
        for core in ["rpg_core.js", "rmmz_core.js", "vxace"] {
            let dir = crate::platform::tests::TestDir::new();
            let root = &dir.0;
            create_dir_all(root.join("bin")).unwrap();
            write(root.join("bin/Player"), fixture).unwrap();
            write(root.join("updater.exe"), fixture).unwrap();
            write(root.join("settings.exe"), fixture).unwrap();
            write(root.join("Player Config.exe"), fixture).unwrap();
            if core == "vxace" {
                create_dir_all(root.join("Data")).unwrap();
                write(root.join("Data/System.rvdata2"), b"fixture").unwrap();
                write(root.join("RGSS301.dll"), b"fixture").unwrap();
                write(root.join("Game.ini"), "[Game]\nLibrary=RGSS301.dll").unwrap();
            } else {
                create_dir_all(root.join("www/js")).unwrap();
                create_dir_all(root.join("www/data")).unwrap();
                write(root.join("www/js").join(core), b"fixture").unwrap();
                write(
                    root.join("www/package.json"),
                    r#"{"name":"fixture","main":"index.html"}"#,
                )
                .unwrap();
                write(root.join("bin/nw.dll"), b"fixture").unwrap();
            }
            let selected = choose_exe(root).unwrap();
            assert_eq!(
                Path::new(&selected),
                Path::new("bin").join("Player"),
                "{core}"
            );
            assert_eq!(
                crate::runner::require_playable(root).unwrap(),
                selected,
                "{core}"
            );
        }
    }

    #[test]
    fn ignores_a_self_extracting_archive_with_a_game_like_name() {
        let dir = crate::platform::tests::TestDir::new();
        let mut archive = include_bytes!("../../../../tests/fixtures/windows_program.bin").to_vec();
        archive.extend_from_slice(b"Rar!\x1a\x07");
        std::fs::write(dir.0.join("Game.exe"), archive).unwrap();
        assert_eq!(
            choose_exe(&dir.0),
            Err(ExeChoiceError::NoCandidate(vec!["Game.exe".into()]))
        );
    }

    #[test]
    fn choose_exe_reads_titles_from_the_folder() {
        let dir = crate::platform::tests::TestDir::new();
        let game = dir.0.join("Unrelated Folder");
        std::fs::create_dir_all(game.join("www/data")).unwrap();
        for name in ["Launcher.exe", "SampleQuest.exe"] {
            std::fs::write(
                game.join(name),
                include_bytes!("../../../../tests/fixtures/windows_program.bin"),
            )
            .unwrap();
        }
        assert!(matches!(
            choose_exe(&game),
            Err(ExeChoiceError::Ambiguous(_))
        ));
        std::fs::write(
            game.join("www/data/System.json"),
            r#"{"gameTitle":"Sample Quest"}"#,
        )
        .unwrap();
        assert_eq!(choose_exe(&game).unwrap(), "SampleQuest.exe");
        // A directory named like an exe is not a program.
        std::fs::create_dir(game.join("Game.exe")).unwrap();
        assert_eq!(choose_exe(&game).unwrap(), "SampleQuest.exe");
    }

    #[test]
    fn the_ambiguous_reason_is_found_in_a_play_error() {
        let reason =
            ExeChoiceError::Ambiguous(vec!["Alpha.exe".into(), "Beta.exe".into()]).to_string();
        let message = format!(r"Cannot start the game in C:\games\Ambiguous Test: {reason}");
        assert_eq!(ambiguous_reason(&message), Some(reason.as_str()));
        assert!(reason.starts_with("several programs could be the game (Alpha.exe, Beta.exe)"));
        assert_eq!(ambiguous_reason("Play requires a Windows .exe."), None);
    }
}
