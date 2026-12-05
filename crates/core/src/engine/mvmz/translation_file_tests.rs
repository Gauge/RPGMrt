//! The translation file after Inject: live answers into its live section,
//! the seen list in its `seen` section in both modes, mismatches into the
//! issue log, and export and import (a translation file, or an old pack
//! converted). A synthetic MZ game in an isolated app home.

use super::*;
use crate::autofix::seen::{SeenList, Stretch};
use crate::autofix::Item;
use std::fs;
use std::process::Command;

const FIRST: &str = "村へようこそ。";
const SECOND: &str = "扉は北にある。";
const ITEM: &str = "薬草";
const ITEM_HELP: &str = "体力を回復する";

fn item(text: &str) -> Item {
    Item {
        text: text.into(),
        source: None,
        runtime_only: false,
        seen: true,
        shown: None,
    }
}

#[test]
fn merge_live_adds_only_what_changed() {
    let mut file = skeleton("MZ", "f", "Japanese", "English");
    file["files"]["data/Map001.json"] = json!([{"op": "set", "at": "/a", "was": "x", "to": "A"}]);
    file["labels"]["薬草"] = json!({"to": "Herb", "where": ["Items.json:/1/name"]});
    let same: BTreeMap<String, Value> = [(
        "data/Map001.json".to_owned(),
        json!([{"op": "set", "at": "/a", "was": "x", "to": "A"}]),
    )]
    .into();
    let labels = json!({"薬草": {"to": "Herb", "where": []}});
    let row = json!({"v": 1, "exact": ["扉", "Door"]});
    // Nothing new: no live section at all.
    assert_eq!(
        merge_live(&mut file, &same, &labels, &[]),
        LiveWritten::default()
    );
    assert!(file.get("live").is_none());
    // A changed file, a new label and a drawn row, each once.
    let changed: BTreeMap<String, Value> = [(
        "data/Map001.json".to_owned(),
        json!([{"op": "set", "at": "/a", "was": "x", "to": "B"}]),
    )]
    .into();
    let labels = json!({"薬草": {"to": "Healing herb", "where": []}});
    let written = merge_live(&mut file, &changed, &labels, &[row.clone(), row.clone()]);
    assert_eq!(
        written,
        LiveWritten {
            files: 1,
            labels: 1,
            drawn: 1
        }
    );
    assert_eq!(file["live"]["files"]["data/Map001.json"][0]["to"], "B");
    assert_eq!(file["live"]["labels"]["薬草"]["to"], "Healing herb");
    assert_eq!(file["live"]["drawn"], json!([row.clone()]));
    // The live section now says it: repeating changes nothing.
    assert_eq!(
        merge_live(&mut file, &changed, &labels, &[row]),
        LiveWritten::default()
    );
}

#[test]
fn the_translation_file_end_to_end() {
    let home = crate::runtime::tests::TestHome::new();
    let output = Command::new(std::env::current_exe().unwrap())
        .args([
            "--ignored",
            "--exact",
            "engine::mvmz::translation_file::tests::translation_file_child",
            "--nocapture",
        ])
        .env("RPGMRT_HOME", home.path())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn game_fixture(root: &Path) {
    write(&root.join("js/rmmz_core.js"), "// core\n");
    write(&root.join("js/rmmz_objects.js"), "// objects\n");
    write(
        &root.join("Game.exe"),
        include_str!("../../../../../tests/fixtures/windows_program.bin"),
    );
    write(
        &root.join("js/plugins.js"),
        "var $plugins =\n[\n{\"name\":\"Core\",\"status\":true,\"description\":\"\",\"parameters\":{}}\n];\n",
    );
    write(
        &root.join("data/System.json"),
        "{\"gameTitle\": \"題名\", \"terms\": {\"commands\": [\"アイテム\"], \"messages\": {}}}",
    );
    write(
        &root.join("data/Items.json"),
        &json!([null, {"id": 1, "name": ITEM, "description": ITEM_HELP, "note": ""}]).to_string(),
    );
    let list = json!([
        {"code": 101, "indent": 0, "parameters": ["", 0, 0, 2, ""]},
        {"code": 401, "indent": 0, "parameters": [FIRST]},
        {"code": 101, "indent": 0, "parameters": ["", 0, 0, 2, ""]},
        {"code": 401, "indent": 0, "parameters": [SECOND]},
        {"code": 0, "indent": 0, "parameters": []},
    ]);
    write(
        &root.join("data/Map001.json"),
        &json!({"displayName": "", "events": [null, {"name": "EV001", "pages": [{"list": list}]}]})
            .to_string(),
    );
}

fn snapshot(root: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut files = BTreeMap::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else {
                let name = path
                    .strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .into_owned();
                files.insert(name, fs::read(&path).unwrap());
            }
        }
    }
    files
}

fn replay(game: &Game, key: &str, ops: &Value) -> Value {
    let file = key.strip_prefix("data/").unwrap();
    let mut data = data::load_data_file(&layout::data_path(game, file))
        .unwrap()
        .0;
    let ops: Vec<loadtime::Op> = ops
        .as_array()
        .unwrap()
        .iter()
        .map(|op| loadtime::Op::from_json(op).unwrap())
        .collect();
    let (_, skipped) = loadtime::apply_ops(&mut data, &ops);
    assert!(skipped.is_empty());
    data
}

#[test]
#[ignore = "runs as a child with an isolated app home"]
fn translation_file_child() {
    let home = crate::config::app_dir();
    let root = home.join("originals/Sample");
    game_fixture(&root);
    let cfg: crate::config::Settings = serde_json::from_value(json!({
        "source_language": "Japanese", "target_language": "English",
        "translation_mode": "load_time",
    }))
    .unwrap();
    let game = Game::detect(root.to_str().unwrap()).unwrap();
    let mut log = |line: &str| eprintln!("{line}");
    let mut cache = TranslationCache::for_game(&game.path, "Japanese", "English").unwrap();
    cache.put(FIRST, "Welcome to the village.");
    cache.flush().unwrap();
    drop(cache);
    let before = snapshot(&root);
    let report = crate::flow::inject_game(
        &game,
        &cfg,
        "Japanese",
        "English",
        false,
        &mut log,
        &Default::default(),
    )
    .unwrap();
    let copy = report.workdir.clone();
    let place = Place::new(&game, "Japanese", "English");
    let path = place.existing().unwrap();
    assert_eq!(path.parent(), Some(root.as_path()));
    let built = fs::read(&path).unwrap();
    let copy_data = snapshot(&copy.join("data"));

    // ---- A live answer: operations, a label, drawn rows; atomic ----
    let mut cache = TranslationCache::for_game(&game.path, "Japanese", "English").unwrap();
    cache.put(SECOND, "The door is to the north.");
    cache.put(ITEM_HELP, "Restores health.");
    cache.put(ITEM, "Herb");
    cache.flush().unwrap();
    let scan_cfg = crate::flow::scan_cfg(&cfg, &game).unwrap();
    let assets = game.assets();
    let ex = crate::extract::extract(&game, scan_cfg.as_ref(), assets.as_ref()).unwrap();
    let answered: BTreeSet<&str> = [SECOND, ITEM_HELP, ITEM].into();
    let rows = vec![json!({"v": 1, "exact": [SECOND, "The door is to the north."]})];
    let written = write_live(&game, &copy, &ex, &cache, &answered, &rows, &mut log).unwrap();
    assert_eq!(written.files, 2, "{written:?}");
    assert_eq!(written.labels, 1, "{written:?}");
    assert_eq!(written.drawn, 1, "{written:?}");
    let file = read(&path).unwrap();
    // The map's new list carries the earlier answer and the new one.
    let map = replay(
        &game,
        "data/Map001.json",
        &file["live"]["files"]["data/Map001.json"],
    );
    let lines: Vec<&str> = map["events"][1]["pages"][0]["list"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|command| command["code"] == 401)
        .map(|command| command["parameters"][0].as_str().unwrap())
        .collect();
    assert_eq!(
        lines,
        ["Welcome to the village.", "The door is to the north."]
    );
    let items = replay(
        &game,
        "data/Items.json",
        &file["live"]["files"]["data/Items.json"],
    );
    assert_eq!(items[1]["description"], "Restores health.");
    assert_eq!(items[1]["name"], ITEM, "a label stays original in memory");
    assert_eq!(file["live"]["labels"][ITEM]["to"], "Herb");
    assert_eq!(file["live"]["drawn"], json!(rows));
    // Written atomically, the previous version kept as the backup, no
    // temporary file left, the copy and the original untouched.
    assert_eq!(
        fs::read(root.join(format!("{}.bak", place.name))).unwrap(),
        built
    );
    let mut after = snapshot(&root);
    after.remove(&place.name);
    after.remove(&format!("{}.bak", place.name));
    assert_eq!(after, before);
    assert_eq!(snapshot(&copy.join("data")), copy_data, "nothing injected");
    // The same answers again change nothing, not even the backup.
    let bytes = fs::read(&path).unwrap();
    let again = write_live(&game, &copy, &ex, &cache, &answered, &rows, &mut log).unwrap();
    assert_eq!(again, LiveWritten::default());
    assert_eq!(fs::read(&path).unwrap(), bytes);
    // Copy mode is unchanged: the live table.
    let mut copy_cfg = cfg.clone();
    copy_cfg.insert("translation_mode".into(), "copy".into());
    publish_live(
        &game, &copy_cfg, &copy, &ex, &cache, &answered, &rows, &mut log,
    )
    .unwrap();
    assert!(crate::game_store::copy_path(copy.as_ref(), crate::game_store::LIVE_TABLE).is_file());
    assert_eq!(fs::read(&path).unwrap(), bytes);
    fs::remove_file(crate::game_store::copy_path(
        copy.as_ref(),
        crate::game_store::LIVE_TABLE,
    ))
    .unwrap();
    drop(cache);

    // ---- The seen list in both modes, carried when the mode changes ----
    let mut list = SeenList::for_game(&game.path, "Japanese", "English", false).unwrap();
    list.add(&[item("一"), item("二")]).unwrap();
    list.set_stretch(Some(Stretch { done: 3, total: 5 }))
        .unwrap();
    list.flush();
    let seen_json = crate::observe::coverage_dir(&game.path, "Japanese", "English")
        .unwrap()
        .join(crate::autofix::seen::FILE_NAME);
    assert!(seen_json.is_file());
    drop(list);
    // A Translate-queued mismatch shares the section and is left alone.
    update(
        &place,
        || unreachable!(),
        |json| {
            json["seen"] =
                json!([{"where": "data/Map001.json:/events/1", "state": "queued", "tries": 1}]);
            Ok(true)
        },
    )
    .unwrap();
    let mut list = SeenList::for_game(&game.path, "Japanese", "English", true).unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!(list.stretch(), Some(Stretch { done: 3, total: 5 }));
    assert!(!seen_json.exists(), "moved out of seen.json");
    let seen = read(&path).unwrap()["seen"].clone();
    assert_eq!(seen.as_array().unwrap().len(), 3, "{seen}");
    assert_eq!(seen[1]["text"], "一");
    assert_eq!(seen[1]["state"], "queued");
    list.settle(&["一".into()], &["二".into()]).unwrap();
    list.flush();
    let seen = read(&path).unwrap()["seen"].clone();
    assert_eq!(seen.as_array().unwrap().len(), 2, "{seen}");
    assert_eq!(seen[1]["text"], "二");
    assert_eq!(seen[1]["state"], "failed");
    assert_eq!(seen[1]["tries"], 1);
    // Read back as after a restart, then a rebuild keeps it.
    drop(list);
    assert_eq!(
        SeenList::peek(&game.path, "Japanese", "English", true)
            .unwrap()
            .0,
        1
    );
    crate::flow::inject_game(
        &game,
        &cfg,
        "Japanese",
        "English",
        false,
        &mut log,
        &Default::default(),
    )
    .unwrap();
    let rebuilt = read(&path).unwrap();
    assert!(rebuilt.get("live").is_none(), "folded into the operations");
    assert!(rebuilt["files"]["data/Items.json"].is_array());
    assert_eq!(rebuilt["labels"][ITEM]["to"], "Herb");
    assert!(rebuilt["seen"]
        .as_array()
        .unwrap()
        .iter()
        .any(|entry| entry["text"] == "二"));
    // Back to copy mode: the list moves to seen.json.
    let list = SeenList::for_game(&game.path, "Japanese", "English", false).unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list.entries()[0].tries, 1);
    assert!(seen_json.is_file());
    assert!(!read(&path).unwrap()["seen"]
        .as_array()
        .unwrap()
        .iter()
        .any(|entry| entry.get("text").is_some()));
    drop(list);

    // ---- Mismatches reach the issue log, each once ----
    let plugin_log = crate::game_store::copy_path(copy.as_ref(), loadtime::LOG_FILE);
    fs::write(
        &plugin_log,
        concat!(
            "{\"v\":1,\"kind\":\"timing\",\"file\":\"data/Map001.json\",\"ms\":1}\n",
            "{\"v\":1,\"kind\":\"mismatch\",\"file\":\"data/Map001.json\",\"at\":\"/events/1/pages/0/list\",\"op\":\"splice\"}\n",
            "{\"v\":1,\"kind\":\"mismatch\",\"file\":\"data/Items.json\",\"at\":\"/1/description\",\"op\":\"set\",\"live\":true}\n",
        ),
    )
    .unwrap();
    assert_eq!(report_mismatches(&game.path, &copy).unwrap(), 2);
    assert_eq!(report_mismatches(&game.path, &copy).unwrap(), 0);
    let issues_path = crate::config::app_dir()
        .join("diagnostics/play")
        .join(crate::cache::game_key(&game.path).unwrap())
        .join("issues.jsonl");
    let issues: Vec<Value> = fs::read_to_string(&issues_path)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(issues.len(), 2);
    assert!(issues
        .iter()
        .all(|issue| issue["kind"] == "load-time-mismatch"));
    assert_eq!(issues[0]["source"]["data_file"], "data/Map001.json");
    assert_eq!(issues[1]["mechanism"]["stage"], "live-answer");
    assert_eq!(issues[0]["fingerprint"].as_str().unwrap().len(), 16);
    // The next rebuild queues them in `seen` and starts the log afresh.
    crate::flow::inject_game(
        &game,
        &cfg,
        "Japanese",
        "English",
        false,
        &mut log,
        &Default::default(),
    )
    .unwrap();
    assert!(!plugin_log.exists());
    assert!(read(&path).unwrap()["seen"]
        .as_array()
        .unwrap()
        .iter()
        .any(|entry| entry["where"] == "data/Items.json:/1/description"));

    // ---- A copy of the file, imported, installs it and fills the cache ----
    let out = home.join("shared/translation.json");
    fs::create_dir_all(out.parent().unwrap()).unwrap();
    fs::copy(&path, &out).unwrap();
    crate::cache::clear_pair("Japanese", "English").unwrap();
    fs::remove_file(&path).unwrap();
    let imported = import(&game.path, &out, &cfg).unwrap();
    assert_eq!(imported.path, path);
    assert!(imported.fingerprint_matches);
    assert_eq!(fs::read(&path).unwrap(), fs::read(&out).unwrap());
    let cache = TranslationCache::for_game(&game.path, "Japanese", "English").unwrap();
    assert_eq!(cache.get(ITEM), Some("Herb"), "labels come back");
    assert_eq!(
        cache.get(ITEM_HELP),
        Some("Restores health."),
        "whole-line sets come back"
    );
    assert_eq!(cache.get(FIRST), Some("Welcome to the village."));
    drop(cache);

    let mut after = snapshot(&root);
    after.remove(&place.name);
    after.remove(&format!("{}.bak", place.name));
    assert_eq!(
        after, before,
        "the original only gained the translation file"
    );
}
