//! Install the internal explorer in the launch copy's MV/MZ plugin list.

use super::{boot_guard, data, plugins, plugins_meta};
use crate::{detect::Game, observe, platform, workdir};
use anyhow::{ensure, Context, Result};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::ErrorKind,
    path::Path,
};

const NAME: &str = "RPGMrtExplorer";
/// The play controller first, then the sweep driver that hosts it.
const SCRIPT: &str = concat!(
    include_str!("../../../../../assets/RPGMrtPlayer.js"),
    "\n",
    include_str!("../../../../../assets/RPGMrtExplorer.js")
);

pub(crate) fn extracted_document(game: &Game, root: &Path, file: &str) -> Result<Value> {
    let path = match file {
        "plugins.js" => root.join(&game.js_base).join(file),
        file if file.ends_with("package.json") => root.join(file),
        file => root.join(&game.data_base).join(file),
    };
    data::load_data_file(&path).map(|(value, _)| value)
}

/// A same-text string literal is a lead for investigation. Its presence
/// does not establish that a particular draw reached it or that rewriting
/// the literal is safe.
pub(crate) fn code_matches(
    game: &Game,
    sought: &BTreeSet<&str>,
) -> BTreeMap<String, BTreeSet<(String, &'static str)>> {
    let mut matches = BTreeMap::<String, BTreeSet<(String, &'static str)>>::new();
    if sought.is_empty() {
        return matches;
    }
    let mut index = |file: String, kind, doc: crate::jslex::Doc| {
        for literal in doc.lits.into_iter().filter(|literal| !literal.substitution) {
            for line in literal.value.lines() {
                let key = observe::sighting_key(line);
                if sought.contains(key.as_str()) {
                    matches.entry(key).or_default().insert((file.clone(), kind));
                }
            }
        }
    };
    let js = game.path.join(&game.js_base);
    for entry in plugins::read(game)
        .into_iter()
        .flatten()
        .filter(plugins_meta::enabled)
    {
        let Some(name) = entry["name"].as_str() else {
            continue;
        };
        if let Some(plugin) = plugins_meta::Plugin::load(&js, name) {
            index(
                format!("{}/{}", game.js_base, plugin.relfile),
                "plugin source literal",
                plugin.doc,
            );
        }
    }
    let prefix = if matches!(game.engine, crate::engine::EngineKind::Mv) {
        "rpg"
    } else {
        "rmmz"
    };
    for module in [
        "core", "managers", "objects", "scenes", "sprites", "windows",
    ] {
        let rel = format!("{}/{prefix}_{module}.js", game.js_base);
        if let Ok(source) = fs::read_to_string(game.path.join(&rel)) {
            index(rel, "engine source literal", crate::jslex::lex(&source));
        }
    }
    matches
}

pub(crate) fn install(game: &Game, copy: &Path, enable: bool) -> Result<()> {
    if !game.engine.is_mv_mz() {
        return Ok(());
    }
    workdir::guard_copy(copy, &game.path)?;
    let list = format!("{}/plugins.js", game.js_base);
    let script = format!("{}/plugins/{NAME}.js", game.js_base);
    platform::verify_write(copy, Path::new(&list))?;
    platform::verify_write(copy, Path::new(&script))?;
    let existing = match fs::read_to_string(copy.join(&script)) {
        Ok(text) => Some(text),
        Err(error) if error.kind() == ErrorKind::NotFound => None,
        Err(error) => return Err(error).context("reading explorer plugin script"),
    };
    let managed = existing.as_deref() == Some(SCRIPT);
    if !enable && !managed {
        return Ok(());
    }
    ensure!(
        !enable || existing.is_none() || managed,
        "a different script already uses the explorer's plugin filename"
    );
    let raw = fs::read_to_string(copy.join(&list)).context("reading explorer plugin list")?;
    let (prefix, body, suffix) =
        plugins::split(&raw).context("unrecognized explorer plugin list")?;
    let mut entries: Vec<Value> = serde_json::from_str(&body)?;
    ensure!(
        !enable || managed || entries.iter().all(|entry| entry["name"] != NAME),
        "a game entry already uses the explorer's plugin name"
    );
    let count = entries.len();
    entries.retain(|entry| entry["name"] != NAME);
    if enable {
        ensure!(
            entries
                .first()
                .is_some_and(|entry| entry["name"] == boot_guard::NAME && entry["status"] == true),
            "the explorer needs the boot guard first in the plugin list"
        );
        data::write_file(copy, &script, SCRIPT)?;
        entries.insert(
            1,
            json!({
                "name": NAME, "status": true, "description": "Internal RPGT content explorer",
                "parameters": {}
            }),
        );
    }
    if enable || entries.len() != count {
        data::write_file(
            copy,
            &list,
            &format!("{prefix}{}{suffix}", data::dump_plugins_js(&entries)),
        )?;
    }
    if !enable {
        observe::remove_if_present(&copy.join(script))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_provenance_uses_enabled_plugins_and_engine_literals() {
        let dir = crate::platform::tests::TestDir::new();
        let js = dir.0.join("js");
        fs::create_dir_all(js.join("plugins")).unwrap();
        fs::write(
            js.join("plugins.js"),
            r#"var $plugins = [{"name":"Enabled","status":true},{"name":"Disabled","status":false}];"#,
        )
        .unwrap();
        fs::write(
            js.join("plugins/Enabled.js"),
            r#"draw("The lantern is lit.");"#,
        )
        .unwrap();
        fs::write(js.join("plugins/Disabled.js"), r#"draw("Hidden text");"#).unwrap();
        fs::write(js.join("rpg_windows.js"), r#"draw("Engine label");"#).unwrap();
        let game = Game {
            path: dir.0.clone(),
            engine: crate::engine::EngineKind::Mv,
            exe: None,
            title: String::new(),
            js_base: "js".into(),
            data_base: "data".into(),
        };
        let evidence = code_matches(
            &game,
            &BTreeSet::from(["The lantern is lit.", "Hidden text", "Engine label"]),
        );
        assert_eq!(
            evidence["The lantern is lit."],
            BTreeSet::from([("js/plugins/Enabled.js".into(), "plugin source literal")])
        );
        assert_eq!(
            evidence["Engine label"],
            BTreeSet::from([("js/rpg_windows.js".into(), "engine source literal")])
        );
        assert!(!evidence.contains_key("Hidden text"));
    }

    #[test]
    fn extracted_documents_use_the_games_data_and_script_layout() {
        let dir = crate::platform::tests::TestDir::new();
        let data_dir = dir.0.join("www/data");
        let js_dir = dir.0.join("www/js");
        fs::create_dir_all(&data_dir).unwrap();
        fs::create_dir_all(&js_dir).unwrap();
        fs::write(dir.0.join("System.json"), r#"{"message":"wrong root"}"#).unwrap();
        fs::write(
            data_dir.join("System.json"),
            r#"{"message":"correct data"}"#,
        )
        .unwrap();
        fs::write(
            js_dir.join("plugins.js"),
            r#"var $plugins = [{"name":"Fixture"}];"#,
        )
        .unwrap();
        let game = Game {
            path: dir.0.clone(),
            engine: crate::engine::EngineKind::Mv,
            exe: None,
            title: String::new(),
            js_base: "www/js".into(),
            data_base: "www/data".into(),
        };
        assert_eq!(
            extracted_document(&game, &dir.0, "System.json").unwrap()["message"],
            "correct data"
        );
        assert_eq!(
            extracted_document(&game, &dir.0, "plugins.js").unwrap()[0]["name"],
            "Fixture"
        );
    }
}
