//! Copy NW.js save stores into an isolated user-data directory.

use super::{copy_tree, os};
use anyhow::{ensure, Context, Result};
use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

pub(crate) use crate::game_store::PROFILE;
const STORES: [&str; 2] = ["Local Storage", "IndexedDB"];

fn directory(path: &Path) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(meta) => {
            ensure!(
                meta.is_dir() && !os::is_link(&meta),
                "expected a real NW.js storage directory at {}",
                path.display()
            );
            Ok(true)
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => {
            Err(error).with_context(|| format!("checking NW.js storage at {}", path.display()))
        }
    }
}

fn manifest_with_path(root: &Path) -> Result<Option<(&'static str, serde_json::Value)>> {
    for relative in [
        "package.json",
        "www/package.json",
        "package.nw/package.json",
        "package.nw/www/package.json",
    ] {
        match fs::read(root.join(relative)) {
            Ok(raw) => {
                return Ok(serde_json::from_slice(
                    raw.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&raw),
                )
                .ok()
                .map(|package| (relative, package)))
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => (),
            Err(error) => {
                return Err(error)
                    .with_context(|| format!("reading {}", root.join(relative).display()))
            }
        }
    }
    Ok(None)
}

fn manifest(root: &Path) -> Result<Option<serde_json::Value>> {
    Ok(manifest_with_path(root)?.map(|(_, manifest)| manifest))
}

pub(crate) fn uses_nw(root: &Path) -> Result<bool> {
    Ok(has_nw_app(root)? || os::native_linux_executable(root).is_some())
}

pub(super) fn has_nw_app(root: &Path) -> Result<bool> {
    let package = manifest(root)?;
    Ok(["nw.dll", "nw_elf.dll", "nw.pak", "package.nw"]
        .iter()
        .any(|name| root.join(name).is_file())
        || package
            .as_ref()
            .is_some_and(|value| value["name"].is_string() && value["main"].is_string()))
}

/// NW.js merges chromium-args into its command line. Move an explicit
/// relative profile into the managed profile so rebuilds preserve its saves.
fn custom_profile(args: &str, windows: bool) -> Result<Option<(std::ops::Range<usize>, String)>> {
    let flag = "--user-data-dir";
    if !args.contains(flag) {
        return Ok(None);
    }
    let mut quote = None;
    let mut start = 0;
    let mut profile = None;
    for (end, ch) in args
        .char_indices()
        .chain(std::iter::once((args.len(), ' ')))
    {
        if let Some(delimiter) = quote {
            if ch == delimiter {
                quote = None;
            }
        } else if matches!(ch, '"' | '\'') {
            quote = Some(ch);
        } else if ch.is_whitespace() {
            let span = start..end;
            let token = &args[span.clone()];
            start = end + ch.len_utf8();
            let token_arg = token.trim_matches('"').trim_matches('\'');
            let value = token_arg
                .strip_prefix("--user-data-dir=")
                .or_else(|| (token_arg == flag).then_some(""));
            if let Some(value) = value {
                ensure!(
                    profile.is_none(),
                    "NW.js declares more than one user-data directory"
                );
                let value = value.trim_start_matches(['"', '\'']);
                let value = if windows {
                    value.replace('\\', "/")
                } else {
                    value.to_owned()
                };
                let value = value.trim_start_matches("./");
                let path = relative_profile_name(value, windows)
                    .context("NW.js user-data directory must be relative to the game folder to isolate its saves")?;
                profile = Some((span, path));
            }
        }
    }
    ensure!(
        quote.is_none(),
        "NW.js chromium-args contains an unclosed quote"
    );
    Ok(profile)
}

pub(crate) fn isolate_manifest(copy: &Path) -> Result<()> {
    let Some((relative, mut package)) = manifest_with_path(copy)? else {
        return Ok(());
    };
    let Some(args) = package["chromium-args"].as_str() else {
        return Ok(());
    };
    let windows = os::native_linux_executable(copy).is_none();
    let Some((argument, _)) = custom_profile(args, windows)? else {
        return Ok(());
    };
    let mut isolated = args.to_owned();
    isolated.replace_range(argument, "");
    package["chromium-args"] = isolated.trim().into();
    super::verify_write(copy, Path::new(relative))?;
    crate::config::atomic_write(&copy.join(relative), &serde_json::to_vec_pretty(&package)?)?;
    Ok(())
}

/// NW.js interprets its manifest name relative to the user-data root. Split
/// explicitly because Path::components would discard repeated separators and
/// interior dots before they could be rejected.
fn relative_profile_name(name: &str, windows: bool) -> Option<String> {
    let name = if windows {
        name.replace('\\', "/")
    } else {
        name.to_owned()
    };
    name.split('/')
        .all(|part| {
            matches!(
                Path::new(part).components().next(),
                Some(Component::Normal(_))
            ) && !part.ends_with(['.', ' '])
                && !part.contains('\0')
                && !(windows && part.contains(':'))
        })
        .then_some(name)
}

fn app_name(root: &Path, log: &mut dyn FnMut(&str)) -> Result<Option<String>> {
    let Some(package) = manifest(root)? else {
        return Ok(None);
    };
    let Some(name) = package["name"].as_str() else {
        return Ok(None);
    };
    // Games running under Proton use Windows path rules even though their
    // profile is discovered through the host filesystem.
    let windows = os::native_linux_executable(root).is_none();
    if let Some(name) = relative_profile_name(name, windows) {
        return Ok(Some(name));
    }
    let message = format!(
        "Skipping browser-save seeding for {} because the NW.js profile name is invalid.",
        super::shown_path(root)
    );
    log(&message);
    use crate::activity::{self, GameRef, Severity};
    let path = crate::workdir::source_of(root).map_or_else(|| root.to_owned(), PathBuf::from);
    let title = path
        .file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned();
    activity::problem(
        Some(&GameRef { path, title }),
        Severity::Warning,
        &message,
        "continuing with an isolated browser profile",
    );
    Ok(None)
}

pub(super) fn profile_argument(path: &Path) -> OsString {
    let mut argument = OsString::from("--user-data-dir=");
    argument.push(path);
    argument
}

/// The app NW.js should open when its executable is stored beside or below it.
pub(super) fn app_path(dir: &Path) -> Option<PathBuf> {
    if dir.join("package.json").is_file() {
        return Some(dir.to_path_buf());
    }
    let packed = dir.join("package.nw");
    if packed.is_dir() || packed.is_file() {
        return Some(packed);
    }
    let web = dir.join("www");
    web.join("package.json").is_file().then_some(web)
}

#[derive(Debug)]
pub(crate) struct Seed {
    source: PathBuf,
    /// Chromium has used both root-level stores and a Default profile.
    layout: PathBuf,
    stores: Vec<&'static str>,
}

fn select(roots: Vec<PathBuf>, name: &str, log: &mut dyn FnMut(&str)) -> Result<Option<Seed>> {
    let name_parents = name.split('/').count() - 1;
    let mut found = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for root in roots {
        if !directory(&root)? {
            continue;
        }
        // Inspect the extra directories introduced by a nested package name.
        // A link must not redirect the seed into another profile.
        for parent in root.ancestors().skip(1).take(name_parents) {
            ensure!(
                directory(parent)?,
                "NW.js profile parent disappeared at {}",
                parent.display()
            );
        }
        for (relative, layout) in [
            ("", ""),
            ("Default", "Default"),
            ("User Data", ""),
            ("User Data/Default", "Default"),
        ] {
            let path = root.join(relative);
            if !directory(&path)? || !seen.insert(path.canonicalize()?) {
                continue;
            }
            let mut stores = Vec::new();
            for store in STORES {
                if directory(&path.join(store))? {
                    stores.push(store);
                }
            }
            if !stores.is_empty() {
                found.push(Seed {
                    source: path,
                    layout: layout.into(),
                    stores,
                });
            }
        }
    }
    if found.len() > 1 {
        found.sort_by(|a, b| a.source.cmp(&b.source));
        let paths = found
            .iter()
            .map(|seed| seed.source.display().to_string())
            .collect::<Vec<_>>();
        log(&format!(
            "Several NW.js save profiles were found. No browser saves were copied.\n  {}",
            paths.join("\n  ")
        ));
        return Ok(None);
    }
    Ok(found.pop())
}

pub(crate) fn find_original(root: &Path, log: &mut dyn FnMut(&str)) -> Result<Option<Seed>> {
    if !uses_nw(root)? {
        return Ok(None);
    }
    if let Some(package) = manifest(root)? {
        if let Some(args) = package["chromium-args"].as_str() {
            let windows = os::native_linux_executable(root).is_none();
            if let Some((_, name)) = custom_profile(args, windows)? {
                return select(vec![root.join(&name)], &name, log);
            }
        }
    }
    let Some(name) = app_name(root, log)? else {
        return Ok(None);
    };
    select(os::browser_roots(root, &name)?, &name, log)
}

/// Refuse links in the managed profile's path, including an intermediate
/// directory. Profile children can legitimately contain Chromium lock links.
pub(crate) fn managed_profile_exists(copy: &Path) -> Result<bool> {
    if !directory(&crate::game_store::copy_path(
        copy,
        crate::game_store::PRIVATE_DIR,
    ))? {
        return Ok(false);
    }
    directory(&crate::game_store::copy_path(copy, PROFILE))
}

pub(crate) fn initialize(copy: &Path, seed: Option<&Seed>) -> Result<()> {
    let profile = crate::game_store::copy_path(copy, PROFILE);
    ensure!(
        !managed_profile_exists(copy)?,
        "NW.js profile already exists at {}",
        profile.display()
    );
    let parent = profile.parent().context("NW.js profile has no parent")?;
    fs::create_dir_all(parent)?;
    // Publish the directory only when the seed is complete. Its existence
    // records that this copy has already been provisioned.
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let stage = loop {
        let stage = parent.join(format!(
            "nw-profile-part-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        match fs::create_dir(&stage) {
            Ok(()) => break stage,
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error.into()),
        }
    };
    let outcome = (|| {
        if let Some(seed) = seed {
            let destination = stage.join(&seed.layout);
            fs::create_dir_all(&destination)?;
            for store in &seed.stores {
                copy_tree(&seed.source.join(store), &destination.join(store))?;
            }
        }
        fs::rename(&stage, &profile)?;
        Ok(())
    })();
    if let Err(error) = outcome {
        if let Err(cleanup) = fs::remove_dir_all(&stage) {
            return Err(error)
                .context(format!("could not clean up {}: {cleanup}", stage.display()));
        }
        return Err(error);
    }
    Ok(())
}

pub(crate) fn initialize_existing(copy: &Path, log: &mut dyn FnMut(&str)) -> Result<()> {
    if managed_profile_exists(copy)? {
        return Ok(());
    }
    let seed = if let Some(name) = app_name(copy, log)? {
        let roots = os::legacy_browser_roots(copy, &name)?;
        let mut ambiguous = false;
        let seed = select(roots, &name, &mut |message| {
            ambiguous = true;
            log(message);
        })?;
        ensure!(
            !ambiguous,
            "could not migrate this copy's old NW.js profile because several profiles matched"
        );
        seed
    } else {
        None
    };
    initialize(copy, seed.as_ref())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::activity::{self, ActivityKind, Filter, Severity};
    use crate::platform::tests::TestDir;

    #[test]
    fn profile_names_use_the_games_path_rules() {
        for name in [
            "", "/Root", ".", "..", "a/./b", "a/../b", "a//b", "a/", "a/b.", "a/b ",
        ] {
            assert_eq!(relative_profile_name(name, true), None, "{name:?}");
        }
        for name in ["C:/Profile", "\\Root", r"\\server\Profile", "a/b:c"] {
            assert_eq!(relative_profile_name(name, true), None, "{name:?}");
        }
        assert_eq!(
            relative_profile_name(r"KADOKAWA\RPGMV", true).as_deref(),
            Some("KADOKAWA/RPGMV")
        );
        #[cfg(target_os = "linux")]
        assert_eq!(
            relative_profile_name("studio:example/Profile", false).as_deref(),
            Some("studio:example/Profile")
        );
    }

    #[test]
    fn invalid_profile_names_warn_in_activity_and_allow_existing_copies_to_launch() {
        let copy = TestDir::new();
        fs::write(
            copy.0.join("package.json"),
            r#"{"name":"..","main":"index.html"}"#,
        )
        .unwrap();
        activity::with_test_session(|activity| {
            let mut messages = Vec::new();
            initialize_existing(&copy.0, &mut |message| messages.push(message.to_owned())).unwrap();
            assert!(messages
                .iter()
                .any(|m| m.contains("Skipping browser-save seeding")));
            let events = activity.query(&Filter::default());
            assert!(events.iter().any(|event| matches!(
                &event.kind,
                ActivityKind::Problem(problem)
                    if problem.severity == Severity::Warning
                        && problem.detail.contains("Skipping browser-save seeding")
            )));
            assert!(managed_profile_exists(&copy.0).unwrap());
        });
    }
}
