//! Synthetic fixtures only: no game text.

use super::*;
use serde_json::json;
use std::fs;

struct Fixture {
    game: Game,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.game.path);
    }
}

fn fixture(name: &str, plugins: &[(&str, &str, bool, Value)], data: &[(&str, Value)]) -> Fixture {
    let root = std::env::temp_dir().join(format!("rpgmrt-lookahead-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("data")).unwrap();
    fs::create_dir_all(root.join("js/plugins")).unwrap();
    fs::create_dir_all(root.join("img/pictures")).unwrap();
    fs::write(root.join("img/pictures/タイトル画像.png"), b"").unwrap();
    let mut entries = Vec::new();
    for (plugin, source, status, parameters) in plugins {
        fs::write(root.join(format!("js/plugins/{plugin}.js")), source).unwrap();
        entries.push(json!({"name": plugin, "status": status, "parameters": parameters}));
    }
    fs::write(
        root.join("js/plugins.js"),
        format!("var $plugins =\n{};\n", Value::Array(entries)),
    )
    .unwrap();
    for (file, value) in data {
        let path = root.join("data").join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        match value {
            Value::String(raw) => fs::write(path, raw).unwrap(),
            other => fs::write(path, other.to_string()).unwrap(),
        }
    }
    Fixture {
        game: Game {
            path: root,
            title: name.into(),
            engine: crate::engine::EngineKind::Mz,
            js_base: "js".into(),
            data_base: "data".into(),
            exe: None,
        },
    }
}

fn run(f: &Fixture, extracted: &[&str]) -> Vec<Candidate> {
    run_pair(f, ("Japanese", "English"), extracted)
}

fn run_pair(f: &Fixture, pair: (&str, &str), extracted: &[&str]) -> Vec<Candidate> {
    let assets = layout::AssetIndex::build(&f.game.path, "");
    let known: HashSet<&str> = extracted.iter().copied().collect();
    candidates(&f.game, pair, &|text| known.contains(text), &assets)
}

fn texts(list: &[Candidate]) -> Vec<&str> {
    list.iter().map(|c| c.text.as_str()).collect()
}

fn script(lines: &[&str]) -> Vec<Value> {
    let mut out = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        out.push(
            json!({"code": if i == 0 { 355 } else { 655 }, "indent": 0, "parameters": [line]}),
        );
    }
    out.push(json!({"code": 0, "indent": 0, "parameters": []}));
    out
}

#[test]
fn plugin_literals_are_candidates_and_the_skips_hold() {
    let source = r#"
        Window_Custom.prototype.refresh = function() {
            this.drawText("テスト用の見出し", 0, 0, 200);
            this.drawText("抽出済みの文", 0, 36, 200);
            ImageManager.loadPicture("タイトル画像");
            console.log("デバッグ用の出力です");
            throw new Error("開発者向けのエラー");
            if (this._mode === "比較用の鍵") { return; }
            var key = "SwitchName";
            var english = "Plain English text";
        };
    "#;
    let f = fixture("skips", &[("TestPlugin", source, true, json!({}))], &[]);
    let found = run(&f, &["抽出済みの文"]);
    assert_eq!(texts(&found), vec!["テスト用の見出し"]);
    assert_eq!(found[0].source, Source::Plugin);
    assert!(!found[0].pattern);
}

#[test]
fn a_literal_also_drawn_is_not_developer_output() {
    let source = r#"
        console.log("共有された文言です");
        this.drawText("共有された文言です", 0, 0);
    "#;
    let f = fixture("shared", &[("TestPlugin", source, true, json!({}))], &[]);
    assert_eq!(texts(&run(&f, &[])), vec!["共有された文言です"]);
}

#[test]
fn disabled_plugins_are_not_read() {
    let f = fixture(
        "disabled",
        &[(
            "Off",
            r#"this.drawText("使われない文言", 0, 0);"#,
            false,
            json!({}),
        )],
        &[],
    );
    assert!(run(&f, &[]).is_empty());
}

#[test]
fn concatenations_become_patterns_with_anchors() {
    let source = r#"
        this.drawText("鍵を" + count + "個見つけた", 0, 0);
        this.drawText(`${actor.name()}は眠りについた`, 0, 0);
        this.drawText("所持金：" + $gameParty.gold() + "ゴールド", 0, 0);
        var a = "合計" + "の結果";
        this.drawText(total * "倍率" + bonus, 0, 0);
        this.drawText(a + b, 0, 0);
        this.drawText(first + "の" + second, 0, 0);
        this.drawText(first + second + "が来た", 0, 0);
        if (name + "様" === target) {}
    "#;
    let f = fixture("patterns", &[("TestPlugin", source, true, json!({}))], &[]);
    let found = run(&f, &[]);
    let got: Vec<_> = found.iter().map(|c| (c.text.as_str(), c.pattern)).collect();
    assert_eq!(
        got,
        vec![
            ("鍵を%1個見つけた", true),
            ("%1は眠りについた", true),
            ("所持金：%1ゴールド", true),
            ("合計の結果", false),
            // A chain that is not simple is not a pattern; its literal is
            // still a whole-line candidate on its own.
            ("倍率", false),
        ]
    );
}

#[test]
fn template_pieces_split_holes_and_decode_text() {
    assert_eq!(
        template_pieces(r"前${ {a:1}['a'] }後\n${x}"),
        Some(vec![
            Piece::Text("前".into()),
            Piece::Slot,
            Piece::Text("後\n".into()),
            Piece::Slot,
        ])
    );
}

#[test]
fn script_commands_join_their_lines_and_tie_to_the_map() {
    let lines = script(&[
        "var n = $gameVariables.value(3);",
        "$gameMessage.add(\"宝箱を\" + n + \"個開けた\");",
        "$gameMessage.add(\"地図の上の文\");",
    ]);
    let f = fixture(
        "scripts",
        &[],
        &[
            (
                "Map002.json",
                json!({"events": [null, {"pages": [{"list": lines}]}]}),
            ),
            (
                "CommonEvents.json",
                json!([null, {"list": script(&["$gameMessage.add('共通の文');"])}]),
            ),
            (
                "Troops.json",
                json!([null, {"pages": [{"list": script(&["$gameMessage.add('戦闘の文');"])}]}]),
            ),
        ],
    );
    let found = run(&f, &[]);
    let got: Vec<_> = found
        .iter()
        .map(|c| (c.text.as_str(), c.file.as_deref(), c.area.clone()))
        .collect();
    assert_eq!(
        got,
        vec![
            ("宝箱を%1個開けた", Some("Map002.json"), Some(Area::Map(2))),
            ("地図の上の文", Some("Map002.json"), Some(Area::Map(2))),
            ("共通の文", Some("CommonEvents.json"), None),
            (
                "戦闘の文",
                Some("Troops.json"),
                Some(Area::Scene("Scene_Battle".into()))
            ),
        ]
    );
    assert!(found.iter().all(|c| c.source == Source::Script));
}

#[test]
fn plugin_code_inside_a_scene_ties_to_that_scene() {
    let source = r#"
        Scene_Gallery.prototype.create = function() {
            this._label = new Sprite_Label("ギャラリーの見出し");
        };
        Window_Other.prototype.refresh = function() {
            this.drawText("どこにも属さない", 0, 0);
        };
    "#;
    let f = fixture("scene", &[("TestPlugin", source, true, json!({}))], &[]);
    let found = run(&f, &[]);
    assert_eq!(found[0].area, Some(Area::Scene("Scene_Gallery".into())));
    assert_eq!(found[1].area, None);
}

#[test]
fn parameters_and_text_files_are_read() {
    let f = fixture(
        "params",
        &[(
            "Params",
            r#"var files = ["Quests.csv", "texts/Help.txt", "Table.json"];
               DataManager.loadDataFile("$custom", "Custom.json");
               console.log("パラメータの見出し");"#,
            true,
            json!({
                "Title": "パラメータの見出し",
                "Nested": "{\"Label\":\"入れ子の見出し\"}",
                "Done": "抽出済みの見出し",
                "File": "タイトル画像",
                "Command": "{\"TextStr:str\":\"続きから\",\"Symbol:str\":\"continue\"}",
                "List": "Scene_A,Scene_B,12",
            }),
        )],
        &[
            (
                "Quests.csv",
                json!("id,name\r\n1,\"最初の依頼, 前編\"\r\n2,\"二行の\r\n説明文\"\r\n"),
            ),
            ("Unused.csv", json!("1,読み込まれない文")),
            ("texts/Help.txt", json!("ヘルプの一行目\r\n\r\nhelp_key\n")),
            ("texts/Table.json", json!({"rows": ["表の中の文"]})),
            ("Custom.json", json!({"line": "独自データの文"})),
        ],
    );
    let found = run(&f, &["抽出済みの見出し"]);
    let mut got: Vec<_> = found.iter().map(|c| (c.text.as_str(), c.source)).collect();
    got.sort();
    let mut want = vec![
        // Logged by the plugin and also a parameter: kept, first seen in code.
        ("パラメータの見出し", Source::Plugin),
        ("入れ子の見出し", Source::Parameter),
        ("続きから", Source::Parameter),
        ("最初の依頼, 前編", Source::TextFile),
        ("二行の\n説明文", Source::TextFile),
        ("ヘルプの一行目", Source::TextFile),
        ("表の中の文", Source::TextFile),
        ("独自データの文", Source::TextFile),
    ];
    want.sort();
    assert_eq!(got, want);
}

/// A word written in plain ASCII is a dispatch token in a game whose own text
/// uses another script, and a menu or option label in a Latin-script one
///.
#[test]
fn a_lone_ascii_word_is_a_candidate_only_for_a_latin_script_source() {
    let source = r#"
        Window_Custom.prototype.refresh = function() {
            this.drawText("Cancel", 0, 0, 100);
        };
    "#;
    let f = fixture(
        "ascii-word",
        &[("TestPlugin", source, true, json!({}))],
        &[],
    );
    let assets = layout::AssetIndex::build(&f.game.path, "");
    let offers = |pair: (&str, &str), word: &str, extracted: &[&str]| {
        let known: HashSet<&str> = extracted.iter().copied().collect();
        candidates(&f.game, pair, &|text| known.contains(text), &assets)
            .iter()
            .any(|candidate| candidate.text == word)
    };
    for language in [
        "English",
        "French",
        "German",
        "Spanish",
        "Portuguese",
        "Turkish",
    ] {
        assert!(
            offers((language, "Japanese"), "Cancel", &[]),
            "{language} writes its own labels in Latin script"
        );
    }
    for language in ["Japanese", "Chinese", "Korean", "Russian", "Greek"] {
        assert!(
            !offers((language, "English"), "Cancel", &[]),
            "{language} keeps the identifier skip"
        );
    }
    // A language this table does not know is not evidence of Latin script.
    assert!(!offers(("Klingon", "English"), "Cancel", &[]));
    // Text the extractor already reads stays out either way.
    assert!(!offers(("English", "Japanese"), "Cancel", &["Cancel"]));
}

#[test]
fn a_pattern_covers_only_lines_with_its_anchors() {
    let row = |text: &str, pattern| Candidate {
        text: text.into(),
        pattern,
        source: Source::Plugin,
        file: None,
        area: None,
    };
    let keys = row("鍵を%1個見つけた", true);
    assert!(keys.covers("鍵を3個見つけた"));
    assert!(keys.covers("鍵を十二個見つけた"));
    assert!(!keys.covers("鍵を個見つけた"), "a slot needs a value");
    assert!(!keys.covers("扉を3個見つけた"), "the anchors must match");
    assert!(!keys.covers("鍵を3個見つけた！"), "whole lines only");
    let two = row("%1が%2を拾った", true);
    assert!(two.covers("アダが鍵を拾った"));
    assert!(
        !two.covers("アダが鍵がを拾った"),
        "an ambiguous anchor keeps the line"
    );
    let plain = row("宝の地図を広げた", false);
    assert!(plain.covers("宝の地図を広げた"));
    assert!(!plain.covers("宝の地図を広げた。"));
}
