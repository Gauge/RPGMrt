//! The "area" of a line for Auto fix (`docs/live-translation.md`): the
//! untranslated text a player is about to see next to the line they saw.
//!
//! - On a map: the map's events, plus the common events they call (Call
//!   Common Event, code 117), followed through common events that call others.
//! - On a menu or other scene: the database files that scene lists.
//!
//! Plugin text found by the lookahead pass joins an area through
//! [`Areas::add_candidates`]. Everything here reads the game's data once, at
//! the start of a play session; a missing or unreadable file only makes an
//! area smaller.

use super::data::load_data_file;
use crate::detect::Game;
use crate::extract::Seg;
use serde_json::Value;
use std::collections::{BTreeSet, HashMap};
use std::path::Path;

/// Event command code for Call Common Event.
const CALL_COMMON_EVENT: u64 = 117;

/// Where the player is: a map, or a scene that is not the map scene.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Area {
    Map(usize),
    Scene(String),
}

/// The database files a stock scene lists. Scenes RPGMrt does not know (a
/// plugin's own scene) have no database area; only the line itself is queued.
pub(crate) fn scene_files(scene: &str) -> &'static [&'static str] {
    match scene {
        "Scene_Item" => &["Items.json"],
        "Scene_Skill" => &["Skills.json"],
        "Scene_Equip" => &["Weapons.json", "Armors.json"],
        "Scene_Status" => &["Actors.json", "Classes.json"],
        "Scene_Shop" => &["Items.json", "Weapons.json", "Armors.json"],
        "Scene_Battle" => &["Skills.json", "Items.json", "States.json", "Enemies.json"],
        "Scene_Menu" | "Scene_Options" | "Scene_Save" | "Scene_Load" | "Scene_GameEnd"
        | "Scene_Title" => &["System.json"],
        _ => &[],
    }
}

#[derive(Default)]
pub(crate) struct Areas {
    maps: HashMap<usize, Vec<String>>,
    commons: HashMap<usize, Vec<String>>,
    files: HashMap<String, Vec<String>>,
    map_calls: HashMap<usize, BTreeSet<usize>>,
    common_calls: HashMap<usize, BTreeSet<usize>>,
    candidates: HashMap<Area, Vec<String>>,
}

fn file_name(file: &str) -> &str {
    file.rsplit(['/', '\\']).next().unwrap_or(file)
}

pub(crate) fn map_id(file: &str) -> Option<usize> {
    Path::new(file_name(file))
        .file_stem()?
        .to_str()?
        .strip_prefix("Map")?
        .parse()
        .ok()
}

fn read(data: &Path, stem: &str) -> Option<Value> {
    let json = data.join(format!("{stem}.json"));
    let path = if json.exists() {
        json
    } else {
        data.join(format!("{stem}.js"))
    };
    load_data_file(&path).ok().map(|(value, _)| value)
}

/// Common event ids called from one command list.
fn calls(list: &Value, out: &mut BTreeSet<usize>) {
    for command in list.as_array().into_iter().flatten() {
        if command.get("code").and_then(Value::as_u64) != Some(CALL_COMMON_EVENT) {
            continue;
        }
        if let Some(id) = command
            .get("parameters")
            .and_then(|p| p.get(0))
            .and_then(Value::as_u64)
            .and_then(|id| usize::try_from(id).ok())
            .filter(|id| *id > 0)
        {
            out.insert(id);
        }
    }
}

impl Areas {
    /// Index the extracted locations (`file`, path, text) of one game.
    pub(crate) fn new<'a>(
        game: &Game,
        locations: impl IntoIterator<Item = (&'a str, &'a [Seg], &'a str)>,
    ) -> Self {
        let mut areas = Self::default();
        for (file, path, text) in locations {
            let name = file_name(file);
            let push = |list: &mut Vec<String>| {
                if !list.iter().any(|known| known == text) {
                    list.push(text.to_owned());
                }
            };
            if let Some(id) = map_id(name) {
                push(areas.maps.entry(id).or_default());
            } else if name.starts_with("CommonEvents.") {
                if let Some(Seg::Idx(id)) = path.first() {
                    push(areas.commons.entry(*id).or_default());
                }
            }
            push(areas.files.entry(name.to_owned()).or_default());
        }
        let data = game.path.join(&game.data_base);
        if let Some(commons) = read(&data, "CommonEvents") {
            for (id, event) in commons.as_array().into_iter().flatten().enumerate() {
                let mut found = BTreeSet::new();
                calls(&event["list"], &mut found);
                if !found.is_empty() {
                    areas.common_calls.insert(id, found);
                }
            }
        }
        let ids: Vec<usize> = areas.maps.keys().copied().collect();
        for id in ids {
            areas.index_map_calls(&data, id);
        }
        areas
    }

    fn index_map_calls(&mut self, data: &Path, id: usize) {
        let Some(map) = read(data, &format!("Map{id:03}")) else {
            return;
        };
        let mut found = BTreeSet::new();
        for page in map["events"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|event| event.get("pages")?.as_array())
            .flatten()
        {
            calls(&page["list"], &mut found);
        }
        self.map_calls.insert(id, found);
    }

    /// Lookahead candidates tied to a map or a scene.
    pub(crate) fn add_candidates(&mut self, area: Area, texts: impl IntoIterator<Item = String>) {
        let list = self.candidates.entry(area).or_default();
        for text in texts {
            if !list.contains(&text) {
                list.push(text);
            }
        }
    }

    /// The common events a map calls, and every common event they call.
    pub(crate) fn called_commons(&self, map: usize) -> BTreeSet<usize> {
        let mut seen = BTreeSet::new();
        let mut stack: Vec<usize> = self
            .map_calls
            .get(&map)
            .into_iter()
            .flatten()
            .copied()
            .collect();
        while let Some(id) = stack.pop() {
            if seen.insert(id) {
                stack.extend(self.common_calls.get(&id).into_iter().flatten().copied());
            }
        }
        seen
    }

    /// Every text in an area, in the order a player meets it: the map's own
    /// events, then the common events it calls, then lookahead candidates.
    pub(crate) fn texts(&self, area: &Area) -> Vec<&str> {
        let mut out: Vec<&str> = Vec::new();
        match area {
            Area::Map(id) => {
                out.extend(self.maps.get(id).into_iter().flatten().map(String::as_str));
                for common in self.called_commons(*id) {
                    out.extend(
                        self.commons
                            .get(&common)
                            .into_iter()
                            .flatten()
                            .map(String::as_str),
                    );
                }
            }
            Area::Scene(scene) => {
                for file in scene_files(scene) {
                    out.extend(
                        self.files
                            .get(*file)
                            .into_iter()
                            .flatten()
                            .map(String::as_str),
                    );
                }
            }
        }
        out.extend(
            self.candidates
                .get(area)
                .into_iter()
                .flatten()
                .map(String::as_str),
        );
        let mut seen = std::collections::HashSet::new();
        out.retain(|text| seen.insert(*text));
        out
    }

    /// The map's own extracted lines only (map entry, before anything is seen).
    pub(crate) fn map_texts(&self, id: usize) -> Vec<&str> {
        let mut out: Vec<&str> = self
            .maps
            .get(&id)
            .into_iter()
            .flatten()
            .map(String::as_str)
            .collect();
        out.extend(
            self.candidates
                .get(&Area::Map(id))
                .into_iter()
                .flatten()
                .map(String::as_str),
        );
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::fs;

    fn call(id: u64) -> Value {
        json!({"code": CALL_COMMON_EVENT, "parameters": [id]})
    }

    fn game(name: &str, files: &[(&str, Value)]) -> Game {
        let root = std::env::temp_dir().join(format!("rpgmrt-areas-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("data")).unwrap();
        for (file, value) in files {
            fs::write(root.join("data").join(file), value.to_string()).unwrap();
        }
        Game {
            path: root,
            title: name.into(),
            engine: crate::engine::EngineKind::Mz,
            js_base: "js".into(),
            data_base: "data".into(),
            exe: None,
        }
    }

    #[test]
    fn a_map_area_follows_its_common_event_calls() {
        let g = game(
            "calls",
            &[
                (
                    "Map003.json",
                    json!({"events": [null, {"pages": [{"list": [call(2)]}]}]}),
                ),
                (
                    "CommonEvents.json",
                    json!([null, {"list": []}, {"list": [call(4)]}, {"list": []}, {"list": []}]),
                ),
            ],
        );
        let map = vec![Seg::Key("events".into())];
        let c1 = vec![Seg::Idx(1)];
        let c2 = vec![Seg::Idx(2)];
        let c4 = vec![Seg::Idx(4)];
        let items = [vec![Seg::Idx(1)], vec![Seg::Idx(2)]];
        let locations = [
            ("data/Map003.json", map.as_slice(), "map line"),
            ("data/Map003.json", map.as_slice(), "second map line"),
            ("data/Map004.json", map.as_slice(), "other map"),
            ("data/CommonEvents.json", c1.as_slice(), "uncalled common"),
            ("data/CommonEvents.json", c2.as_slice(), "called common"),
            ("data/CommonEvents.json", c4.as_slice(), "nested common"),
            ("data/Items.json", items[0].as_slice(), "Potion"),
            ("data/Items.json", items[1].as_slice(), "Ether"),
        ];
        let areas = Areas::new(&g, locations);
        assert_eq!(
            areas.texts(&Area::Map(3)),
            vec![
                "map line",
                "second map line",
                "called common",
                "nested common"
            ]
        );
        assert_eq!(areas.map_texts(3), vec!["map line", "second map line"]);
        assert_eq!(
            areas.texts(&Area::Scene("Scene_Item".into())),
            vec!["Potion", "Ether"]
        );
        assert!(areas.texts(&Area::Scene("Scene_Custom".into())).is_empty());
        let mut areas = areas;
        areas.add_candidates(Area::Map(4), ["plugin text".to_owned()]);
        assert_eq!(areas.texts(&Area::Map(4)), vec!["other map", "plugin text"]);
        let _ = fs::remove_dir_all(&g.path);
    }
}
