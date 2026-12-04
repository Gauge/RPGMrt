mod pin;
use rpgmrt::cache::{location_key, TranslationCache};
use rpgmrt::extract::Seg;
use rpgmrt::rpgmaker::text_key;
use serde_json::{json, Value};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

const SOURCE: &str = "扉を開けてください。";
const KEEP: &str = "名前を保持してください。";
const SCRIPT: &str = "砂漠の町に着きました。";
const EXTRA: &str = "パックに含めない別のゲームの文";
const MAP: &str = "data/Map001.json";
const PAIR: &str = "cache/japanese_english.json";

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let root = std::env::temp_dir().join(format!(
            "rpgmrt-pack-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        Self(root)
    }

    fn game(&self) -> PathBuf {
        let game = self.0.join("SyntheticGame");
        write(&game.join("js/rmmz_core.js"), "// fixture");
        write(&game.join("js/plugins.js"), "var $plugins = [];\n");
        write_json(
            &game.join("data/System.json"),
            &json!({"gameTitle": "合成タイトル"}),
        );
        write_json(
            &game.join(MAP),
            &json!({
                "events": [null, {"pages": [{"list": [
                    {"code":401, "parameters":[SOURCE]},
                    {"code":401, "parameters":[SOURCE]},
                    {"code":401, "parameters":[KEEP]},
                    {"code":355, "parameters":[format!("$gameMessage.add({})", json!(SCRIPT))]}
                ]}]}]
            }),
        );
        write_json(
            &game.join("rpgmrt-text-policy.json"),
            &json!({
                "policy_version": 1,
                "never": [{"sink":"unsafeSetter", "evidence":SOURCE}],
            }),
        );
        game
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn write(path: &Path, contents: impl AsRef<[u8]>) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, contents).unwrap();
}

fn write_json(path: &Path, value: &Value) {
    write(path, serde_json::to_vec(value).unwrap());
}

fn read_json(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

#[test]
fn audit_refuses_vx_ace_pack_export() {
    let fixture = Fixture::new();
    let game = fixture.0.join("ExampleAce");
    let home = fixture.0.join("home");
    write(
        &game.join("Game.exe"),
        include_str!("fixtures/windows_program.bin"),
    );
    write(
        &game.join("Game.ini"),
        "[Game]\nLibrary=System\\RGSS301.dll\n",
    );
    write(&game.join("Data/System.rvdata2"), b"\x04\x08o:\x06A\0");
    write(
        &home.join("config.json"),
        r#"{"source_language":"Japanese","target_language":"English"}"#,
    );
    let pack = fixture.0.join("ace.rpgmrt");
    let out = cli(&home, &["pack", "export"], &game, Some(&pack), "");
    let error = String::from_utf8_lossy(&out.stderr);
    assert!(
        !out.status.success() && error.contains("pack export requires MV or MZ"),
        "{error}"
    );
    assert!(!pack.exists());
}

fn cli(home: &Path, action: &[&str], game: &Path, file: Option<&Path>, input: &str) -> Output {
    pin::copy_mode(home);
    let mut command = Command::new(env!("CARGO_BIN_EXE_rpgmrt"));
    command
        .env("RPGMRT_HOME", home)
        .args(action)
        .arg(game)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(file) = file {
        command.arg(file);
    }
    let mut child = command.spawn().unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

fn success(output: Output) -> String {
    assert!(output.status.success(), "{output:?}");
    String::from_utf8(output.stdout).unwrap()
}

fn entry(text: Option<&str>, pass: &str, reviewed: bool) -> Value {
    json!({
        "t": text,
        "meta": {
            "pass": pass, "model": "fixture-model",
            "time":"2026-11-22T10:00:00Z", "reviewed": reviewed
        }
    })
}

fn location(index: usize, offset: Option<usize>) -> String {
    use Seg::{Idx, Key};
    location_key(
        "Map001.json",
        &[
            Key("events".into()),
            Idx(1),
            Key("pages".into()),
            Idx(0),
            Key("list".into()),
            Idx(index),
            Key("parameters".into()),
            Idx(0),
        ],
        offset,
    )
}

#[test]
fn cli_pack_round_trip_preserves_injection_bytes_and_omits_source_text() {
    let test = Fixture::new();
    let game = test.game();
    let sender = test.0.join("sender");
    let receiver = test.0.join("receiver");
    let initial = test.0.join("initial.rpgmrt");
    let exported = test.0.join("exported.rpgmrt");
    let reexport = test.0.join("reexport.rpgmrt");
    write_json(
        &sender.join("config.json"),
        &json!({"source_language":"Japanese"}),
    );
    write_json(
        &sender.join(PAIR),
        &json!({
            "$version": 2,
            text_key(SOURCE): entry(Some("Please open the door."), "quality", true),
            text_key(KEEP): entry(Some(KEEP), "manual", true),
            text_key("合成タイトル"): entry(Some("Synthetic title"), "manual", true),
            text_key(EXTRA): entry(Some("Foreign cache content"), "fast", false),
        }),
    );

    success(cli(&sender, &["pack", "export"], &game, Some(&initial), ""));
    let mut seed = read_json(&initial);
    seed["overrides"][location(1, None)] = json!({
        "source": text_key(SOURCE),
        "entry": entry(Some("Open the side door."), "manual", true)
    });
    let script_offset = "$gameMessage.add(\"".len();
    seed["overrides"][location(3, Some(script_offset))] = json!({
        "source": text_key(SCRIPT),
        "entry": entry(Some("We arrived at the desert town."), "manual", true)
    });
    seed["resources"]["glossary"][text_key("合成タイトル")] = json!("Synthetic title");
    seed["resources"]["character_sheet"][text_key("架空の人物")] = json!({
        "target_name":"Fictional Person", "speech_style":"Formal"
    });
    write_json(&initial, &seed);
    let first_import = success(cli(&sender, &["pack", "import"], &game, Some(&initial), ""));
    assert!(
        first_import.contains("5 of 5 lines. 2 new, 0 replaced, 3 kept"),
        "{first_import}"
    );

    success(cli(&sender, &["inject"], &game, None, ""));
    success(cli(
        &sender,
        &["pack", "export"],
        &game,
        Some(&exported),
        "",
    ));
    let file = fs::read_to_string(&exported).unwrap();
    for secret in [
        SOURCE,
        KEEP,
        SCRIPT,
        EXTRA,
        "合成タイトル",
        "Foreign cache content",
        "Map001.json",
        "SyntheticGame",
    ] {
        assert!(!file.contains(secret), "pack contains {secret:?}");
    }
    let packed = read_json(&exported);
    assert_eq!(packed["translations"][text_key(KEEP)]["t"], Value::Null);
    assert_eq!(
        packed["resources"]["policy"]["never"][0]["sink"],
        "unsafeSetter"
    );
    assert_eq!(
        packed["translations"][text_key(SOURCE)]["meta"]["pass"],
        "quality"
    );

    let imported = success(cli(
        &receiver,
        &["pack", "import"],
        &game,
        Some(&exported),
        "",
    ));
    assert!(
        imported.contains("5 of 5 lines. 5 new, 0 replaced, 0 kept"),
        "{imported}"
    );
    success(cli(&receiver, &["inject"], &game, None, ""));
    for path in [MAP, "data/System.json", "js/plugins.js"] {
        let copy = |home: &Path| home.join("games/SyntheticGame.english").join(path);
        assert_eq!(
            fs::read(copy(&sender)).unwrap(),
            fs::read(copy(&receiver)).unwrap(),
            "{path}"
        );
    }
    let injected = read_json(&receiver.join("games/SyntheticGame.english").join(MAP));
    let lines = &injected["events"][1]["pages"][0]["list"];
    assert_eq!(lines[0]["parameters"][0], "Please open the door.");
    assert_eq!(lines[1]["parameters"][0], "Open the side door.");
    assert_eq!(lines[2]["parameters"][0], KEEP);
    assert_eq!(
        lines[3]["parameters"][0],
        "$gameMessage.add(\"We arrived at the desert town.\")"
    );
    let other_game = test.0.join("OtherGame");
    for path in [MAP, "data/System.json", "js/rmmz_core.js", "js/plugins.js"] {
        write(&other_game.join(path), fs::read(game.join(path)).unwrap());
    }
    success(cli(
        &receiver,
        &["inject", "--lang", "Japanese"],
        &other_game,
        None,
        "",
    ));
    let other = read_json(&receiver.join("games/OtherGame.english").join(MAP));
    assert_eq!(
        other["events"][1]["pages"][0]["list"][1]["parameters"][0],
        "Please open the door."
    );

    // The fourth line only has a reviewed override, so a rerun must not seek an
    // endpoint even though the shared cache has no answer for it.
    let improved = success(cli(&receiver, &["translate", "--again"], &game, None, ""));
    assert!(improved.contains("4 left alone as reviewed"), "{improved}");

    success(cli(
        &receiver,
        &["pack", "export"],
        &game,
        Some(&reexport),
        "",
    ));
    assert_eq!(fs::read(&reexport).unwrap(), fs::read(&exported).unwrap());

    let existing = cli(&sender, &["pack", "export"], &game, Some(&exported), "");
    assert!(
        !existing.status.success()
            && String::from_utf8_lossy(&existing.stderr).contains("already exists")
    );
    assert_eq!(fs::read_to_string(&exported).unwrap(), file);
    let inside = game.join("unsafe.rpgmrt");
    assert!(!cli(&sender, &["pack", "export"], &game, Some(&inside), "")
        .status
        .success());
    assert!(!inside.exists());
}

#[test]
fn cli_pack_import_confirms_fingerprint_mismatch_and_keeps_ties() {
    let test = Fixture::new();
    let game = test.game();
    let sender = test.0.join("sender");
    let receiver = test.0.join("receiver");
    let file = test.0.join("fixture.rpgmrt");
    write_json(
        &sender.join("config.json"),
        &json!({"source_language":"Japanese"}),
    );
    write_json(
        &sender.join(PAIR),
        &json!({
            "$version": 2,
            text_key(SOURCE): entry(Some("Quality imported answer."), "quality", false),
            text_key(KEEP): entry(Some("Tie was supplied remotely."), "fast", false),
            text_key(SCRIPT): entry(Some("Lower than a local review."), "quality", false),
        }),
    );
    success(cli(&sender, &["pack", "export"], &game, Some(&file), ""));

    let path = receiver.join(PAIR);
    write_json(
        &path,
        &json!({
            text_key(SOURCE): "Older Fast answer.",
            text_key(KEEP): "Local tie stays.",
            text_key(SCRIPT): entry(Some("Local review stays."), "manual", true),
            text_key(EXTRA): "Unrelated local work stays.",
        }),
    );
    let local = fs::read(&path).unwrap();
    let mut map = read_json(&game.join(MAP));
    map["width"] = 50.into();
    write_json(&game.join(MAP), &map);

    let cancelled = cli(&receiver, &["pack", "import"], &game, Some(&file), "no\n");
    assert!(String::from_utf8_lossy(&cancelled.stderr).contains("different game or version"));
    assert!(success(cancelled).contains("Import cancelled"));
    assert_eq!(fs::read(&path).unwrap(), local);
    assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);

    let imported = cli(&receiver, &["pack", "import"], &game, Some(&file), "yes\n");
    assert!(String::from_utf8_lossy(&imported.stderr).contains("Continue importing?"));
    let report = success(imported);
    assert!(
        report.contains("4 of 5 lines. 0 new, 1 replaced, 2 kept"),
        "{report}"
    );
    let saved = TranslationCache::at(path.clone(), "ja", "en").unwrap();
    assert_eq!(
        saved.get_with_meta(SOURCE).unwrap().0,
        "Quality imported answer."
    );
    assert_eq!(saved.get_with_meta(KEEP).unwrap().0, "Local tie stays.");
    assert_eq!(
        saved.get_with_meta(SCRIPT).unwrap().0,
        "Local review stays."
    );
    assert_eq!(
        saved.get_with_meta(EXTRA).unwrap().0,
        "Unrelated local work stays."
    );
    let backup = fs::read_dir(path.parent().unwrap())
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| path.to_string_lossy().contains("before-import"))
        .unwrap();
    assert_eq!(fs::read(backup).unwrap(), local);

    let mut future = read_json(&file);
    future["manifest"]["version"] = 42.into();
    write_json(&file, &future);
    let refused = cli(
        &receiver,
        &["pack", "import", "--yes"],
        &game,
        Some(&file),
        "",
    );
    assert!(!refused.status.success());
    assert!(String::from_utf8_lossy(&refused.stderr).contains("translation pack version 42"));
}

#[test]
fn imported_title_cannot_inject_html_markup() {
    let test = Fixture::new();
    let game = test.game();
    let sender = test.0.join("sender");
    let receiver = test.0.join("receiver");
    let file = test.0.join("title.rpgmrt");
    let source = "架空の冒険";
    let html = format!("<html><head><title>{source}</title></head><body></body></html>");
    write(&game.join("index.html"), &html);
    write_json(
        &sender.join("config.json"),
        &json!({"source_language":"Japanese"}),
    );
    success(cli(&sender, &["pack", "export"], &game, Some(&file), ""));
    let mut pack = read_json(&file);
    pack["overrides"][location_key("index.html", &[Seg::Key("__title__".into())], None)] = json!({
        "source":text_key(source),
        "entry": entry(Some("Added markup </title><b>unsafe</b>"), "manual", true),
    });
    write_json(&file, &pack);
    success(cli(&receiver, &["pack", "import"], &game, Some(&file), ""));
    let copy = receiver.join("games/SyntheticGame.english/index.html");
    success(cli(&receiver, &["inject"], &game, None, ""));
    let translated = fs::read_to_string(&copy).unwrap();
    assert!(translated.contains("<title>Added markup &lt;/title>&lt;b>unsafe&lt;/b></title>"));
    success(cli(&receiver, &["inject"], &game, None, ""));
    assert_eq!(fs::read_to_string(copy).unwrap(), translated);
    assert_eq!(fs::read_to_string(game.join("index.html")).unwrap(), html);
}

/// Every file of a working copy, relative path → bytes.
fn tree(root: &Path) -> std::collections::BTreeMap<String, Vec<u8>> {
    let mut files = std::collections::BTreeMap::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else {
                let rel = path
                    .strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .into_owned();
                // The translation file is written in both modes; the
                // comparison is about what the pack carries.
                if rel.starts_with("rpgmrt-translation.") || rel == ".rpgmrt-copy.json" {
                    continue;
                }
                files.insert(rel, fs::read(&path).unwrap());
            }
        }
    }
    files
}

fn assert_same_tree(left: &Path, right: &Path) {
    let (a, b) = (tree(left), tree(right));
    assert_eq!(
        a.keys().collect::<Vec<_>>(),
        b.keys().collect::<Vec<_>>(),
        "file lists differ"
    );
    for (path, bytes) in &a {
        assert!(bytes == &b[path], "{path} differs");
    }
}

/// A pack carries the lookahead answers, the engine error-page
/// answers and the monitor's runtime answers, so the receiver's working copy
/// matches the sender's file for file, `plugins.js` included.
#[test]
fn pack_round_trip_carries_lookahead_error_page_and_runtime_answers() {
    let test = Fixture::new();
    let game = test.game();
    let heading = "テスト用の見出し";
    let drawn = "画面だけに出る文";
    write(
        &game.join("js/plugins/TestPlugin.js"),
        format!(
            "Window_Custom.prototype.refresh = function() {{ this.drawText({}, 0, 0, 200); }};\n",
            json!(heading)
        ),
    );
    write(
        &game.join("js/plugins.js"),
        "var $plugins =\n[{\"name\":\"TestPlugin\",\"status\":true,\"description\":\"\",\"parameters\":{}}];\n",
    );
    let sender = test.0.join("sender");
    let receiver = test.0.join("receiver");
    let file = test.0.join("display.rpgmrt");
    write_json(
        &sender.join("config.json"),
        &json!({"source_language":"Japanese"}),
    );
    write_json(
        &sender.join(PAIR),
        &json!({
            "$version": 2,
            text_key(SOURCE): entry(Some("Please open the door."), "quality", false),
            text_key(heading): entry(Some("Test heading"), "quality", false),
            text_key(drawn): entry(Some("Text only on screen"), "quality", false),
        }),
    );
    let ledger = |home: &Path| {
        write(
            &home.join("observe/合成タイトル/strings.jsonl"),
            format!(
                "{}\n",
                json!({"v":1, "kind":"drawn", "text":drawn, "where":"Map"})
            ),
        )
    };
    ledger(&sender);
    success(cli(&sender, &["inject"], &game, None, ""));
    let sent = sender.join("games/SyntheticGame.english");
    let plugins = fs::read_to_string(sent.join("js/plugins.js")).unwrap();
    assert!(plugins.contains("Test heading") && plugins.contains("Text only on screen"));

    success(cli(&sender, &["pack", "export"], &game, Some(&file), ""));
    let packed = fs::read_to_string(&file).unwrap();
    assert!(!packed.contains(heading) && !packed.contains(drawn));
    let packed = read_json(&file);
    assert_eq!(packed["manifest"]["version"], 2);
    assert_eq!(
        packed["translations"][text_key(heading)]["t"],
        "Test heading"
    );
    assert_eq!(
        packed["runtime"][text_key(drawn)]["t"],
        "Text only on screen"
    );

    success(cli(
        &receiver,
        &["pack", "import", "--yes"],
        &game,
        Some(&file),
        "",
    ));
    // The receiver has not played yet: the runtime answer waits in the cache
    // until its own monitor sees the line.
    ledger(&receiver);
    success(cli(&receiver, &["inject"], &game, None, ""));
    assert_same_tree(&sent, &receiver.join("games/SyntheticGame.english"));
}

/// The engine error-page answers travel too (B lost
/// `rpgmrt-diagnostic-text.json`), and a format-1 pack still imports.
#[test]
fn pack_round_trip_keeps_error_page_text_and_reads_format_one() {
    let test = Fixture::new();
    let game = test.0.join("EnglishGame");
    write(
        &game.join("js/rmmz_core.js"),
        "Graphics._makeErrorHtml = function() { return 'Loading Error'; };\nGraphics.showRetryButton = function() { this._button = 'Retry'; };\n",
    );
    write(&game.join("js/plugins.js"), "var $plugins = [];\n");
    write_json(
        &game.join("data/System.json"),
        &json!({"gameTitle": "Synthetic Title"}),
    );
    write_json(
        &game.join(MAP),
        &json!({"events": [null, {"pages": [{"list": [
            {"code":401, "parameters":["Please open the door."]}
        ]}]}]}),
    );
    let pair = "cache/english_spanish.json";
    let sender = test.0.join("sender");
    let receiver = test.0.join("receiver");
    let old = test.0.join("receiver-old");
    let file = test.0.join("es.rpgmrt");
    for home in [&sender, &receiver, &old] {
        write_json(
            &home.join("config.json"),
            &json!({"source_language":"English", "target_language":"Spanish"}),
        );
    }
    write_json(
        &sender.join(pair),
        &json!({
            "$version": 2,
            text_key("Please open the door."): entry(Some("Abre la puerta, por favor."), "quality", false),
            text_key("Synthetic Title"): entry(Some("Título sintético"), "quality", false),
            text_key("Loading Error"): entry(Some("Error de carga"), "quality", false),
            text_key("Retry"): entry(Some("Reintentar"), "quality", false),
            text_key("Failed to load: %1"): entry(Some("No se pudo cargar: %1"), "quality", false),
        }),
    );
    success(cli(&sender, &["inject"], &game, None, ""));
    let sent = sender.join("games/EnglishGame.spanish");
    assert!(sent.join("rpgmrt-diagnostic-text.json").is_file());
    success(cli(&sender, &["pack", "export"], &game, Some(&file), ""));
    success(cli(
        &receiver,
        &["pack", "import", "--yes"],
        &game,
        Some(&file),
        "",
    ));
    success(cli(&receiver, &["inject"], &game, None, ""));
    assert_same_tree(&sent, &receiver.join("games/EnglishGame.spanish"));

    // Format 1: no runtime section, located lines only. It still imports.
    let mut v1 = read_json(&file);
    v1["manifest"]["version"] = 1.into();
    for key in ["Loading Error", "Retry", "Failed to load: %1"] {
        v1["translations"]
            .as_object_mut()
            .unwrap()
            .remove(&text_key(key));
    }
    let v1_file = test.0.join("es-v1.rpgmrt");
    write_json(&v1_file, &v1);
    let report = success(cli(
        &old,
        &["pack", "import", "--yes"],
        &game,
        Some(&v1_file),
        "",
    ));
    assert!(report.contains("2 of 2 lines"), "{report}");
    // A format-1 pack with a runtime section is not a real format-1 pack.
    v1["runtime"] = json!({text_key("x"): entry(Some("y"), "quality", false)});
    let bad = test.0.join("es-bad.rpgmrt");
    write_json(&bad, &v1);
    assert!(
        !cli(&old, &["pack", "import", "--yes"], &game, Some(&bad), "")
            .status
            .success()
    );
}
