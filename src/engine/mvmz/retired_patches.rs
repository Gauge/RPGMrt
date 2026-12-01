//! One-way cleanup of local patches installed by RPGMrt before 1.1.1.
//!
//! Earlier versions copied user-supplied scripts into a working copy as
//! `js/plugins/RPGMrtLocal_<name>.js`, listed with a fixed description. RPGMrt
//! no longer supports local patches: this takes those entries and files out of
//! a working copy. The old patch store under the app folder is left alone.

use super::{data, plugins};
use crate::detect::Game;
use anyhow::{Context, Result};
use serde_json::Value;
use std::fs;
use std::io;
use std::path::Path;

const PREFIX: &str = "RPGMrtLocal_";
const DESCRIPTION: &str = "RPGMrt local patch";

/// The script file of an entry the old installer wrote, if it is one.
fn installed_file(entry: &Value) -> Option<String> {
    let name = entry["name"].as_str()?;
    let stem = name.strip_prefix(PREFIX)?;
    let portable = !stem.is_empty()
        && !stem
            .chars()
            .any(|ch| ch.is_control() || "/\\:<>|\"?*#%".contains(ch))
        && !stem.starts_with('.');
    (entry["description"] == DESCRIPTION && portable).then(|| format!("{name}.js"))
}

/// Remove installed local patches from a working copy: their plugin list
/// entries first, then their scripts. Other entries keep their order.
/// Returns how many entries were removed.
pub(crate) fn remove(game: &Game, copy: &Path) -> Result<usize> {
    if !matches!(game.engine.as_str(), "MV" | "MZ") {
        return Ok(0);
    }
    crate::workdir::guard_copy(copy, &game.path)?;
    let js = Path::new(&game.js_base);
    let list = js.join("plugins.js");
    let raw = match fs::read_to_string(copy.join(&list)) {
        Ok(raw) if raw.contains(DESCRIPTION) => raw,
        Ok(_) => return Ok(0),
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(0),
        Err(error) => return Err(error).context("reading plugins.js"),
    };
    let Some((header, body, tail)) = plugins::split(&raw) else {
        return Ok(0);
    };
    let entries: Vec<Value> = serde_json::from_str(&body)?;
    // A game that ships a plugin under the same name keeps it.
    let originals = plugins::read(game).unwrap_or_default();
    let mut files = Vec::new();
    let kept: Vec<Value> = entries
        .iter()
        .filter(|entry| {
            let file = installed_file(entry).filter(|_| {
                !originals
                    .iter()
                    .any(|original| original["name"] == entry["name"])
            });
            file.map(|file| files.push(file)).is_none()
        })
        .cloned()
        .collect();
    if files.is_empty() {
        return Ok(0);
    }
    crate::platform::verify_write(copy, &list)?;
    data::write_file(
        copy,
        list.to_str().context("non-Unicode plugin list path")?,
        &format!("{header}{}{tail}", data::dump_plugins_js(&kept)),
    )?;
    // The list no longer names them, so a failure here leaves an unused file.
    let folder = js.join("plugins");
    for file in &files {
        let relative = folder.join(file);
        crate::platform::verify_write(copy, &relative)?;
        match fs::remove_file(copy.join(&relative)) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => {
                return Err(error).with_context(|| format!("removing {}", relative.display()));
            }
            _ => {}
        }
    }
    Ok(files.len())
}

/// `remove`, logging the outcome. A failure is reported and never stops the
/// caller: a leftover script does not make the copy unusable.
pub(crate) fn remove_logged(game: &Game, copy: &Path, log: &mut dyn FnMut(&str)) {
    match remove(game, copy) {
        Ok(0) => {}
        Ok(count) => log(&format!(
            "Removed {count} local patch{} installed by an earlier RPGMrt",
            if count == 1 { "" } else { "es" }
        )),
        Err(error) => {
            let error = error.context("removing local patches installed by an earlier RPGMrt");
            log(&format!("Error: {error:#}"));
            crate::activity::game_problem(game, &error, "Continuing with the working copy.");
        }
    }
}
