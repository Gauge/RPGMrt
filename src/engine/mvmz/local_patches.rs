//! Reconcile user-supplied plugins after the game's and RPGMrt's plugins.

use super::{data, plugins};
use crate::activity::{self, ActivityKind, AppEvent};
use crate::detect::Game;
use crate::patches::{self, Store};
use anyhow::{ensure, Context, Result};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::Path;

const PREFIX: &str = "RPGMrtLocal_";
const DESCRIPTION: &str = "RPGMrt local patch";

fn installed_file(entry: &Value) -> Option<String> {
    let name = entry["name"].as_str()?;
    let original_name = format!("{}.js", name.strip_prefix(PREFIX)?);
    (entry["description"] == DESCRIPTION && patches::validate_name(&original_name).is_ok())
        .then(|| format!("{name}.js"))
}

pub(super) fn is_local_patch(entry: &Value) -> bool {
    installed_file(entry).is_some()
}

pub(crate) fn install(game: &Game, copy: &Path, operation: &str, log: &mut dyn FnMut(&str)) {
    let report = &mut |error: anyhow::Error| {
        let error = error.context(format!("{operation}: local patches"));
        log(&format!("Error: {error:#}"));
        activity::game_problem(game, &error, "Continuing with the remaining plugins.");
    };
    let selected = (|| {
        let store = Store::for_game(&game.path)?;
        let Some(lock) = store.lock_if_present()? else {
            return Ok(None);
        };
        let list = store.list()?;
        Ok(Some((store, lock, list)))
    })();
    let selection = match selected {
        Ok(selection) => selection,
        Err(error) => {
            report(error);
            None
        }
    };
    let enabled = selection.as_ref().filter(|(_, _, list)| list.enabled);
    let desired = enabled
        .filter(|(_, _, list)| !list.files.is_empty())
        .map(|(store, _, list)| (store, list.files.as_slice()));
    match reconcile(game, copy, desired, report) {
        Ok(files) if enabled.is_some() => {
            let event = ActivityKind::App(AppEvent::LocalPatchesInstalled {
                operation: operation.into(),
                files,
            });
            log(&event.to_string());
            activity::emit(Some(&game.into()), || event);
        }
        Err(error) => report(error),
        Ok(_) => {}
    }
}

fn reconcile(
    game: &Game,
    copy: &Path,
    desired: Option<(&Store, &[String])>,
    report: &mut dyn FnMut(anyhow::Error),
) -> Result<Vec<String>> {
    crate::workdir::guard_copy(copy, &game.path)?;
    let js = Path::new(&game.js_base);
    let list = js.join("plugins.js");
    let folder = js.join("plugins");
    let raw = match fs::read_to_string(copy.join(&list)) {
        Ok(raw) if desired.is_some() || raw.contains(DESCRIPTION) => raw,
        Ok(_) => return Ok(Vec::new()),
        Err(error) if error.kind() == io::ErrorKind::NotFound && desired.is_none() => {
            return Ok(Vec::new());
        }
        Err(error) => return Err(error).context("reading plugins.js"),
    };
    crate::platform::verify_write(copy, &list)?;
    let (header, body, tail) = plugins::split(&raw).context("unrecognized plugins.js format")?;
    let previous: Vec<Value> = serde_json::from_str(&body)?;
    let originals = plugins::read(game).context("could not read the original plugin list")?;
    let mut previous_files = HashSet::new();
    let mut entries = Vec::with_capacity(previous.len());
    for entry in &previous {
        if let Some(file) = installed_file(entry).filter(|_| {
            !originals
                .iter()
                .any(|original| original["name"] == entry["name"])
        }) {
            previous_files.insert(file);
        } else {
            entries.push(entry.clone());
        }
    }

    let mut files = Vec::new();
    let mut active = HashSet::new();
    let mut created = Vec::new();
    if let Some((store, names)) = desired {
        for file in names {
            let installed = (|| {
                let stem = patches::validate_name(file)?;
                let name = format!("{PREFIX}{stem}");
                let installed = format!("{name}.js");
                let name_key = name.to_lowercase();
                ensure!(
                    !entries.iter().any(|entry| entry["name"]
                        .as_str()
                        .is_some_and(|other| other.to_lowercase() == name_key)),
                    "plugin name {name} is already in use"
                );
                let relative = folder.join(&installed);
                crate::platform::verify_write(copy, &relative)?;
                let bytes = store.script(file)?;
                let path = copy.join(&relative);
                let existing = patches::read_regular(&path)?;
                let already_managed = previous_files.contains(&installed);
                ensure!(
                    already_managed || existing.is_none(),
                    "a file named {installed} already exists in the working copy"
                );
                if existing.as_deref() != Some(&bytes) {
                    fs::create_dir_all(copy.join(&folder))?;
                    crate::config::atomic_write(&path, &bytes)?;
                    if existing.is_none() && !already_managed {
                        created.push(installed.clone());
                    }
                }
                Ok((
                    installed,
                    json!({
                        "name": name, "status": true, "description": DESCRIPTION, "parameters": {}
                    }),
                ))
            })();
            match installed {
                Ok((installed, entry)) => {
                    active.insert(installed);
                    entries.push(entry);
                    files.push(file.clone());
                }
                Err(error) => report(error.context(format!("skipped {file:?}"))),
            }
        }
    }

    if entries != previous {
        let updated = format!("{header}{}{tail}", data::dump_plugins_js(&entries));
        if let Err(error) = data::write_file(
            copy,
            list.to_str().context("non-Unicode plugin list path")?,
            &updated,
        ) {
            // These files were absent from the running copy before this
            // attempt. Leave no unregistered install that would block retry.
            for file in created {
                remove_script(copy, &folder, &file, report);
            }
            return Err(error);
        }
    }
    // Disable entries before deleting scripts: a failed cleanup can leave a
    // file behind, but cannot leave the engine pointing at a deleted script.
    for file in previous_files.difference(&active) {
        remove_script(copy, &folder, file, report);
    }
    Ok(files)
}

fn remove_script(copy: &Path, folder: &Path, file: &str, report: &mut dyn FnMut(anyhow::Error)) {
    let removed = (|| -> Result<()> {
        let relative = folder.join(file);
        crate::platform::verify_write(copy, &relative)?;
        match fs::remove_file(copy.join(&relative)) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error.into()),
        }
    })();
    if let Err(error) = removed {
        report(error.context(format!("could not remove installed {file}")));
    }
}
