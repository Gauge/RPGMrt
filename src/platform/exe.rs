//! Choosing the game's Windows executable in a game folder.
//!
//! Both platforms use this: Windows starts the exe directly and Linux hands
//! it to Proton. Starting the wrong program (a crash reporter, an uninstaller,
//! the NW.js compiler) breaks Play, so an unclear folder is refused with the
//! candidates named instead of guessed.

use std::fmt;
use std::path::Path;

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
}

impl fmt::Display for ExeChoiceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Missing => write!(f, "no Windows executable found"),
            Self::Ambiguous(names) => write!(
                f,
                "{AMBIGUOUS_LEAD} ({}) and none is named Game.exe or after the game's title or folder, so RPGMrt won't guess which one to start",
                names.join(", ")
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

fn is_helper(name: &str) -> bool {
    let lower = name.to_lowercase();
    let stem = lower.strip_suffix(".exe").unwrap_or(&lower);
    HELPERS.contains(&lower.as_str())
        // Inno Setup (unins000.exe), NSIS and other uninstallers.
        || stem.starts_with("unins")
        || stem.starts_with("uninst")
        || stem.contains("uninstall")
        // Crash handlers and reporters under other names.
        || stem.contains("crashhandler")
        || stem.contains("crash_handler")
        || stem.contains("crashreport")
        || stem.starts_with("vcredist")
        || stem.starts_with("vc_redist")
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
        serde_json::from_slice(&std::fs::read(path).ok()?).ok()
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
    let names: Vec<String> = std::fs::read_dir(dir)
        .map_err(|_| ExeChoiceError::Missing)?
        .flatten()
        .filter(|entry| entry.path().is_file())
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect();
    let mut titles = declared_titles(dir);
    if let Some(folder) = dir.file_name().and_then(|name| name.to_str()) {
        titles.push(folder.to_owned());
    }
    choose(&names, &titles)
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
    fn choose_exe_reads_titles_from_the_folder() {
        let dir = crate::platform::tests::TestDir::new();
        let game = dir.0.join("Unrelated Folder");
        std::fs::create_dir_all(game.join("www/data")).unwrap();
        for name in ["Launcher.exe", "SampleQuest.exe"] {
            std::fs::write(game.join(name), b"MZ").unwrap();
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
