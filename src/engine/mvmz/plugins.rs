//! MV/MZ plugin-list parsing, preserving each caller's accepted wrapper.

use super::data::{dump_plugins_js, set_all, write_file};
use super::layout;
use crate::cache::TranslationCache;
use crate::detect::Game;
use crate::extract::Seg;
use anyhow::{anyhow, Context, Result};
use serde_json::Value;
use std::{fs, io, path::Path};

/// `var $plugins = [...];` — the editor-generated plugin list.
pub(super) fn read(g: &Game) -> Option<Vec<Value>> {
    let p = layout::js_path(g, "plugins.js");
    let raw = std::fs::read_to_string(&p).ok()?;
    let re = fancy_regex::Regex::new(r"(?s)var\s+\$plugins\s*=\s*(\[.*\])\s*;\s*$").ok()?;
    let caps = re.captures(&raw).ok().flatten()?;
    serde_json::from_str(&caps[1]).ok()
}

/// Split a plugins.js file into (header, array body, tail).
pub(super) fn split(raw: &str) -> Option<(String, String, String)> {
    let re =
        fancy_regex::Regex::new(r"(?s)^([\s\S]*?var\s+\$plugins\s*=\s*)(\[.*\])(\s*;\s*)$").ok()?;
    let caps = re.captures(raw).ok().flatten()?;
    let (h, b, t) = (caps.get(1)?, caps.get(2)?, caps.get(3)?);
    Some((
        h.as_str().to_string(),
        b.as_str().to_string(),
        t.as_str().to_string(),
    ))
}

/// `plugins.js`: only the array itself is rewritten, spliced back into the
/// original text at the exact byte range it came from. Everything around it —
/// the `// plugintools` header the editor writes, the wrapper, the trailing
/// newline — is preserved untouched.
pub(super) fn apply(
    g: &Game,
    wd: &Path,
    locs: &[(&Vec<Seg>, String)],
    cache: &TranslationCache,
) -> Result<(usize, usize)> {
    let orig = layout::js_path(g, "plugins.js");
    let raw = std::fs::read_to_string(&orig).with_context(|| format!("no {}", orig.display()))?;
    let re = fancy_regex::Regex::new(r"(?s)var\s+\$plugins\s*=\s*(\[.*\])\s*;")
        .map_err(|e| anyhow!("plugins.js regex: {e}"))?;
    let caps = re
        .captures(&raw)
        .ok()
        .flatten()
        .ok_or_else(|| anyhow!("unrecognized plugins.js format"))?;
    let span = match caps.get(1) {
        Some(m) => m.start()..m.end(),
        None => return Ok((0, 0)),
    };
    let mut arr: Vec<Value> = serde_json::from_str(&raw[span.clone()])?;
    let (applied, refused) = set_all_in_plugins(&mut arr, locs, cache);
    // Load-time mode: the copy keeps the original parameters, and the
    // difference becomes `param` operations in the translation file.
    if super::data::capture(|files| files.plugins = Some(arr.clone())) {
        return Ok((applied, refused));
    }
    if applied > 0 {
        let relative = format!("{}/plugins.js", g.js_base);
        let current = match fs::read_to_string(wd.join(&relative)) {
            Ok(current) => current,
            Err(error) if error.kind() == io::ErrorKind::NotFound => String::new(),
            Err(error) => return Err(error).context("reading the working copy's plugin list"),
        };
        // Translation paths are indexed against the original. Carry forward
        // installed entries after applying them so the installers can reconcile
        // those entries.
        if let Some((_, body, _)) = split(&current) {
            if let Ok(installed) = serde_json::from_str::<Vec<Value>>(&body) {
                keep_installed(&mut arr, installed);
            }
        }
        let text = format!(
            "{}{}{}",
            &raw[..span.start],
            dump_plugins_js(&arr),
            &raw[span.end..]
        );
        if text != current {
            write_file(wd, &relative, &text)?;
        }
    }
    Ok((applied, refused))
}

fn keep_installed(entries: &mut Vec<Value>, installed: Vec<Value>) {
    for entry in installed {
        let name = &entry["name"];
        if entries.iter().any(|original| &original["name"] == name) {
            continue;
        }
        if name == super::boot_guard::NAME {
            entries.insert(0, entry);
        } else if name == super::textfit::PLUGIN_NAME || name == super::observer::PLUGIN_NAME {
            entries.push(entry);
        }
    }
}

/// Same rule as `set_all`, but over the plugin array: only the `parameters`
/// value at the recorded path is replaced.
fn set_all_in_plugins(
    arr: &mut Vec<Value>,
    locs: &[(&Vec<Seg>, String)],
    cache: &TranslationCache,
) -> (usize, usize) {
    let mut root = Value::Array(arr.clone());
    let (applied, refused) = set_all(&mut root, locs, cache, "plugins.js");
    if let Value::Array(a) = root {
        *arr = a;
    }
    (applied, refused)
}
