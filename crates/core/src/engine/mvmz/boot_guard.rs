//! Installation of the launch diagnostics plugin in a verified working copy.

use super::{data, plugins};
use crate::detect::Game;
use anyhow::{Context, Result};
use serde_json::{json, Value};
use std::path::Path;

pub(super) const NAME: &str = "RPGMrtBootGuard";
const SCRIPT: &str = include_str!("../../../../../assets/RPGMrtBootGuard.js");
use crate::game_store::DIAGNOSTIC_FILE;
/// `"$version"` in the diagnostic-text file. BootGuard reads a file
/// without one as version 1 and leaves the stock page for any other.
const DIAGNOSTIC_VERSION: u64 = 1;
const DIAGNOSTIC_KEYS: [&str; 3] = ["Loading Error", "Retry", "Failed to load: %1"];

fn diagnostic_keys(game: &Game) -> &'static [&'static str] {
    let core = if matches!(game.engine, crate::engine::EngineKind::Mz) {
        "rmmz_core.js"
    } else {
        "rpg_core.js"
    };
    let source = std::fs::read_to_string(super::layout::js_path(game, core)).unwrap_or_default();
    if source.contains("Graphics._makeErrorHtml")
        && source.contains("Retry")
        && (source.contains("Loading Error") || source.contains("Graphics.showRetryButton"))
    {
        &DIAGNOSTIC_KEYS
    } else {
        &[]
    }
}

pub(crate) fn add_diagnostic_candidates(
    game: &Game,
    target: &str,
    ex: &mut crate::extract::Extraction<'_>,
) {
    if !crate::lang::selection::same_language("English", target) {
        for &key in diagnostic_keys(game) {
            if ex.seen.insert(key.into()) {
                ex.unique.push(key.into());
            }
        }
    }
}

pub(super) fn install_diagnostic_text(
    game: &Game,
    copy: &Path,
    target: &str,
    cache: Option<&crate::cache::TranslationCache>,
) -> Result<()> {
    crate::workdir::guard_copy(copy, &game.path)?;
    let mut rows = serde_json::Map::new();
    if !crate::lang::selection::same_language("English", target) {
        for &key in diagnostic_keys(game) {
            if let Some(value) = cache.and_then(|cache| cache.get(key)).filter(|value| {
                *value != key
                    && !value.trim().is_empty()
                    && value.len() <= 1024
                    && !value.chars().any(char::is_control)
                    && crate::scriptcheck::safe_to_inject(key, value)
                    && value.matches("%1").count() == usize::from(key.contains("%1"))
            }) {
                rows.insert(key.into(), value.into());
            }
        }
    }
    if !rows.is_empty() || crate::game_store::copy_path(copy, DIAGNOSTIC_FILE).exists() {
        rows.insert("$version".into(), DIAGNOSTIC_VERSION.into());
        crate::platform::verify_write(copy, Path::new(DIAGNOSTIC_FILE))?;
        crate::config::atomic_write(
            &crate::game_store::copy_path(copy, DIAGNOSTIC_FILE),
            &serde_json::to_vec(&rows)?,
        )?;
    }
    Ok(())
}

pub(crate) fn install(game: &Game, copy: &Path) -> Result<()> {
    if !game.engine.is_mv_mz() {
        return Ok(());
    }
    crate::workdir::guard_copy(copy, &game.path)?;
    repair_encryption_key(game, copy)?;
    data::repair_plugin_parameters(game, copy)?;
    let js = Path::new(&game.js_base);
    let list = js.join("plugins.js");
    crate::platform::verify_write(copy, &list)?;
    let raw = match std::fs::read_to_string(copy.join(&list)) {
        Ok(raw) => raw,
        // Loose Web exports and engine-only fixtures can lack a plugin list.
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error).context("reading plugin list for game diagnostics"),
    };
    let (prefix, body, suffix) = plugins::split(&raw).context("unrecognized plugins.js format")?;
    let mut entries: Vec<Value> = serde_json::from_str(&body)?;
    // Stock editor entries carry a description. Plugins also inspect all
    // descriptions to find their own metadata marker before boot.
    let entry = json!({
        "name": NAME, "status": true, "description": "RPGT game boot diagnostics",
        "parameters": {}
    });
    let already_first =
        entries.first() == Some(&entry) && entries.iter().skip(1).all(|item| item["name"] != NAME);
    let script = js.join("plugins/RPGMrtBootGuard.js");
    crate::platform::verify_write(copy, &script)?;
    let script = script.to_str().context("non-Unicode guard plugin path")?;
    if std::fs::read_to_string(copy.join(script)).ok().as_deref() != Some(SCRIPT) {
        data::write_file(copy, script, SCRIPT)?;
    }
    if !already_first {
        entries.retain(|item| item["name"] != NAME);
        entries.insert(0, entry);
        let text = format!("{prefix}{}{suffix}", data::dump_plugins_js(&entries));
        data::write_file(copy, &format!("{}/plugins.js", game.js_base), &text)?;
    }
    Ok(())
}

/// Old copies may already hold a translated key, including copies whose
/// current translation cache has nothing to apply. Preserve every other edit.
fn repair_encryption_key(game: &Game, copy: &Path) -> Result<()> {
    let relative = format!("{}/System.json", game.data_base);
    let original = game.path.join(&relative);
    let target = copy.join(&relative);
    if !original.is_file() || !target.is_file() {
        return Ok(());
    }
    // Let the engine and its guard report malformed data at boot.
    let Ok((source, _)) = data::load_data_file(&original) else {
        return Ok(());
    };
    if source["hasEncryptedImages"] != true && source["hasEncryptedAudio"] != true {
        return Ok(());
    }
    let Some(key) = source.get("encryptionKey").filter(|key| key.is_string()) else {
        return Ok(());
    };
    let Ok((mut current, _)) = data::load_data_file(&target) else {
        return Ok(());
    };
    if current.get("encryptionKey") != Some(key) {
        current
            .as_object_mut()
            .context("System.json must be an object")?
            .insert("encryptionKey".into(), key.clone());
        data::write_file(copy, &relative, &data::dump_json(&current, " "))?;
    }
    Ok(())
}
