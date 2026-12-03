//! Auto fix batches against what the screen shows: every line the queue
//! holds is asked unless the cache answers it, an answered line counts as
//! fixed only once its live row is written, drawn text with its codes
//! resolved is asked as its extracted line, text a plugin assembles becomes
//! a backstop row (a numeric pattern for a template), text that is not in
//! the source language is never asked, and only the session's first batch
//! reads the game. A synthetic MZ game, a fake model on a loopback server,
//! an isolated app home.

use super::super::*;
use crate::gui::test_server::{Reply, Request, Script};
use serde_json::{json, Value};
use std::fs;
use std::process::Command;
use std::sync::Mutex;

const NEW: &str = "扉の鍵を探してください。";
const NAMED: &str = r"\N[1]は剣を手に入れた！";
const NAMED_SHOWN: &str = "ハロルドは剣を手に入れた！";
const CACHED: &str = "村の宿屋で休みましょう。";
const LIST: &str = "特製スープを作った";
const LOG: &str = "スライムに12のダメージ！";
const LATER: &str = "井戸の水は冷たかった。";
const ENGLISH: &str = "Let's rest at the village inn.";

fn answer(text: &str) -> String {
    if let Some(name) = text.strip_suffix("は剣を手に入れた！") {
        return format!("{name} got a sword!");
    }
    match text {
        NEW => "Please look for the door key.",
        LIST => "Made the special soup",
        LOG => "The slime took 12 damage!",
        LATER => "The well water was cold.",
        other => other,
    }
    .into()
}

/// Answers each request shape the pipeline sends, and notes every line.
fn responder(
    asked: Arc<Mutex<Vec<String>>>,
    calls: Arc<std::sync::atomic::AtomicUsize>,
) -> impl FnMut(&Request) -> Reply + Send + 'static {
    move |request| {
        let user = request.user();
        if user.starts_with("Reply with exactly: OK") {
            return Reply::chat("OK");
        }
        calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let note = |text: &str| asked.lock().unwrap().push(text.to_owned());
        if let Some(line) = user
            .lines()
            .find_map(|line| line.strip_prefix("STRING TO TRANSLATE: "))
        {
            note(line.trim());
            return Reply::chat(&answer(line.trim()));
        }
        let last = user.lines().last().unwrap_or_default();
        if let Ok(Value::Array(items)) = serde_json::from_str::<Value>(last) {
            let answers: Vec<Value> = items
                .iter()
                .map(|item| {
                    let text = item
                        .as_str()
                        .or_else(|| item["t"].as_str())
                        .unwrap_or_default();
                    note(text);
                    answer(text).into()
                })
                .collect();
            return Reply::chat(&Value::Array(answers).to_string());
        }
        let numbered: Vec<String> = user
            .lines()
            .filter_map(|line| {
                let (number, text) = line.split_once('\t')?;
                number.parse::<usize>().ok()?;
                let text: String = serde_json::from_str(text).ok()?;
                note(&text);
                Some(format!("{number}\t{}", Value::from(answer(&text))))
            })
            .collect();
        if !numbered.is_empty() {
            return Reply::chat(&numbered.join("\n"));
        }
        panic!("unexpected request shape: {user}")
    }
}

#[test]
fn auto_fix_asks_every_untranslated_line_and_fixes_only_what_it_shows() {
    let home = crate::runtime::tests::TestHome::new();
    let output = Command::new(std::env::current_exe().unwrap())
        .args([
            "--ignored",
            "--exact",
            "autofix::tests::batch::auto_fix_batch_child",
            "--nocapture",
        ])
        .env("RPGMRT_HOME", home.path())
        .env("NO_PROXY", "127.0.0.1")
        .env("no_proxy", "127.0.0.1")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

fn live_rows(copy: &Path) -> Vec<Value> {
    fs::read_to_string(crate::game_store::copy_path(
        copy,
        crate::game_store::LIVE_TABLE,
    ))
    .unwrap_or_default()
    .lines()
    .map(|line| serde_json::from_str(line).unwrap())
    .collect()
}

fn write_events(events: &Path, rows: &[Value]) {
    use std::io::Write;
    let mut file = fs::OpenOptions::new().append(true).open(events).unwrap();
    for row in rows {
        writeln!(file, "{row}").unwrap();
    }
}

#[test]
#[ignore = "runs as a child with an isolated app home"]
fn auto_fix_batch_child() {
    let asked = Arc::new(Mutex::new(Vec::new()));
    let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let requests = || calls.load(std::sync::atomic::Ordering::SeqCst);
    let mut script = Script::default();
    script.chat(Reply::chat(r#"["uno","dos","tres","cuatro"]"#));
    script.chat(Reply::chat(r#"{"a":"ok"}"#));
    script.respond(responder(asked.clone(), calls.clone()));
    let server = script.start();
    let home = config::app_dir();
    let cfg = json!({
        "config_version": 4,
        "connections": [{"id": "mt", "name": "MT", "address": server.url(), "model": "mt"}],
        "active_connection": "mt",
        "source_language": "Japanese",
        "target_language": "English",
    });
    fs::write(home.join("config.json"), cfg.to_string()).unwrap();
    let cfg = config::try_load_config().unwrap();

    let root = home.join("originals/Batches");
    fs::create_dir_all(root.join("data")).unwrap();
    fs::create_dir_all(root.join("js/plugins")).unwrap();
    fs::write(root.join("js/rmmz_core.js"), "// synthetic MZ core").unwrap();
    let list: Vec<Value> = [NEW, NAMED, CACHED]
        .iter()
        .map(|text| json!({"code": 401, "parameters": [text]}))
        .collect();
    let map = json!({"events": [null, {"pages": [{"list": list}]}]});
    fs::write(root.join("data/Map001.json"), map.to_string()).unwrap();
    let game = Game::detect(root.to_str().unwrap()).unwrap();
    // Translate answered CACHED before this session; the copy was not built
    // again since, so the game still draws it in Japanese.
    let mut cache = TranslationCache::for_game(&game.path, "Japanese", "English").unwrap();
    cache.put(CACHED, ENGLISH);
    cache.flush().unwrap();
    drop(cache);

    let mut log = |line: &str| eprintln!("{line}");
    let copy = crate::workdir::prepare_with_mode(
        &game,
        "English",
        "English",
        crate::workdir::CopyMode::Reuse,
        &mut log,
    )
    .unwrap();
    let mut collector =
        Collector::with_languages(home.join("observe/Batches"), "Japanese", "English").unwrap();
    collector
        .track_activity(&game, &cfg, "Japanese", "English")
        .unwrap();
    collector.coverage_started();
    let mut session = Session::start(
        &game,
        &copy,
        ("Japanese", "English"),
        false,
        &collector,
        &mut log,
    )
    .unwrap();
    let events = crate::game_store::copy_path(copy.as_ref(), play_events::EVENTS_FILE);

    // The plugin reports the message lines it drew without a live row:
    // two untranslated ones, and one the copy already shows in English.
    write_events(
        &events,
        &[
            json!({"v": 1, "line": NEW}),
            json!({"v": 1, "line": CACHED}),
            json!({"v": 1, "line": ENGLISH}),
        ],
    );
    // The monitor sees a message with the actor's name resolved, a custom
    // list row coloured inside, and a log line built from a template.
    let snapshot = json!({
        "v": 3, "ts": 1, "scene": "Scene_Map", "mapId": 1, "rendered_windows": true,
        "visible": [
            {"t": NAMED_SHOWN, "window": "message window", "cls": "Window_Message"},
            {"t": "\u{1b}C[2]特製スープ\u{1b}C[0]を作った", "window": "window",
                "cls": "Window_CustomMenuDataList"},
            {"t": LOG, "window": "window", "cls": "Window_USKLOG"},
        ],
        "drawn": [], "src": [], "windows": [], "log": [],
    });
    collector.record(snapshot.to_string().as_bytes()).unwrap();
    let absorbed = session.absorb_settled(&collector, &mut log);
    assert_eq!(
        absorbed.skipped, 1,
        "the English line is not queued: {absorbed:?}"
    );
    assert_eq!(session.queue.skipped().get("not_source_language"), Some(&1));

    // `rpgmrt autofix-explain` replays the monitor's feed so far: three
    // lines to ask, none answered yet.
    let before = explain::explain(&game, &cfg, "latest").unwrap();
    assert_eq!(before.queued, 3, "{before:?}");
    assert_eq!(before.mapping.get("resolved_codes"), Some(&1), "{before:?}");
    assert_eq!(before.mapping.get("runtime_only"), Some(&2), "{before:?}");
    assert_eq!(before.outcome.get("would_ask"), Some(&3), "{before:?}");
    assert_eq!(before.windows.get("Window_USKLOG"), Some(&1), "{before:?}");

    let mut ctl = Ctl::default();
    ctl.live_copy = Some(copy.clone());
    ctl.scan = Some(session.scan.clone());
    let mut lines = Vec::new();
    let mut run = |session: &mut Session| {
        assert!(session.queue.ready(Instant::now() + BATCH_WAIT));
        let batch = session.queue.take_batch();
        let result = run_batch(
            &game,
            &cfg,
            ("Japanese", "English"),
            &batch,
            &ctl,
            None,
            &mut |line| lines.push(line.to_owned()),
        )
        .unwrap();
        session.queue.finish(&result);
        (batch, result)
    };
    let requests_before = requests();
    let (batch, result) = run(&mut session);
    let texts: Vec<&str> = batch.iter().map(|item| item.text.as_str()).collect();
    for text in [NEW, CACHED, NAMED_SHOWN, LIST, LOG] {
        assert!(texts.contains(&text), "{text} is in the batch: {texts:?}");
    }
    // Every line with no answer reached the model; the cached one did not.
    assert!(requests() > requests_before, "the batch sent a request");
    let asked_now = asked.lock().unwrap().clone();
    assert!(asked_now.iter().any(|text| text == NEW), "{asked_now:?}");
    assert!(
        asked_now
            .iter()
            .any(|text| text.contains("は剣を手に入れた！")),
        "the resolved message line is asked as its source: {asked_now:?}"
    );
    assert!(asked_now.iter().any(|text| text == LIST), "{asked_now:?}");
    assert!(asked_now.iter().any(|text| text == LOG), "{asked_now:?}");
    assert!(
        !asked_now.iter().any(|text| text == CACHED),
        "{asked_now:?}"
    );
    assert!(result.failed.is_empty(), "{result:?}");
    assert_eq!(result.asked, 4, "{result:?}");
    assert!(result.skipped.is_empty(), "{result:?}");

    // Each fixed line has its row in the live table.
    let rows = live_rows(&copy);
    let has = |row: Value| rows.contains(&row);
    assert!(has(
        json!({"v": 1, "exact": [NEW, "Please look for the door key."]})
    ));
    assert!(
        has(json!({"v": 1, "exact": [CACHED, ENGLISH]})),
        "the cache-answered line gets its row: {rows:?}"
    );
    assert!(has(json!({"v": 1, "rich": [NAMED, r"\N[1] got a sword!"]})));
    assert!(has(
        json!({"v": 1, "pattern": [["", 0, "は剣を手に入れた！"], ["", 0, " got a sword!"]]})
    ));
    assert!(has(
        json!({"v": 1, "exact": [LIST, "Made the special soup"]})
    ));
    assert!(has(
        json!({"v": 1, "exact": [LOG, "The slime took 12 damage!"]})
    ));
    assert!(
        has(
            json!({"v": 1, "numeric": [["スライムに", 0, "のダメージ！"],
            ["The slime took ", 0, " damage!"]]})
        ),
        "the template-built log line becomes a numeric row: {rows:?}"
    );
    assert_eq!(result.fixed.len(), batch.len(), "{result:?}");
    // No row is written twice.
    let unique: HashSet<String> = rows.iter().map(Value::to_string).collect();
    assert_eq!(unique.len(), rows.len(), "{rows:?}");

    let first_batch = json!({
        "queue": texts,
        "fixed": result.fixed,
        "failed": result.failed,
        "not_needed": result.not_needed,
        "skipped": result.skipped,
        "asked": result.asked,
        "retried": result.retried,
    });

    // The next batch reuses the session's scan: no extraction, and the batch
    // takes little more than the translation itself.
    let snapshot = json!({
        "v": 3, "ts": 2, "scene": "Scene_Map", "mapId": 1, "rendered_windows": true,
        "visible": [{"t": LATER, "window": "window", "cls": "Window_USKLOG"}],
        "drawn": [], "src": [], "windows": [], "log": [],
    });
    collector.record(snapshot.to_string().as_bytes()).unwrap();
    session.absorb_settled(&collector, &mut log);
    let (batch, result) = run(&mut session);
    assert_eq!(
        batch
            .iter()
            .map(|item| item.text.as_str())
            .collect::<Vec<_>>(),
        [LATER]
    );
    assert_eq!(result.fixed, [LATER]);
    assert_eq!(session.scan.extractions(), 0, "no batch read the game");
    assert!(lines
        .iter()
        .any(|line| line == "Scan reused from this play session"));
    assert!(
        !lines
            .iter()
            .any(|line| line.starts_with("Auto fix: read the game")),
        "{lines:?}"
    );
    let own = result.seconds - result.translate_seconds;
    eprintln!(
        "second batch: {:.3} s, {:.3} s translating, {own:.3} s its own",
        result.seconds, result.translate_seconds
    );
    assert!(own < 2.0, "the batch's own time is {own:.2} s");
    assert_eq!(session.queue.counts().couldnt, 0);
    // Afterwards every line the monitor saw has its row live.
    let after = explain::explain(&game, &cfg, "latest").unwrap();
    assert_eq!(after.queued, 4, "{after:?}");
    assert_eq!(after.outcome.get("row_already_live"), Some(&4), "{after:?}");
    assert_eq!(after.outcome.get("would_ask"), None, "{after:?}");
    let mut printed = Vec::new();
    explain::print(&after, &mut printed).unwrap();
    let printed = String::from_utf8(printed).unwrap();
    eprintln!("{printed}");
    for text in [NEW, NAMED_SHOWN, LIST, LOG, LATER, "スライム", "スープ"] {
        assert!(!printed.contains(text), "no game text in the output");
    }
    assert!(printed.contains("outcome row_already_live 4"), "{printed}");
    // Same feed can be replayed against two builds to compare the queue and
    // delivery. Completion order of parallel requests is independent of the queue.
    if let Some(path) = std::env::var_os("RPGMRT_AUTOFIX_REPLAY_OUT") {
        let mut model_rows = asked.lock().unwrap().clone();
        model_rows.sort();
        let mut live_rows: Vec<_> = live_rows(&copy).iter().map(Value::to_string).collect();
        live_rows.sort();
        fs::write(
            path,
            json!({
                "first_batch": first_batch,
                "second_batch": {
                    "queue": batch.iter().map(|item| &item.text).collect::<Vec<_>>(),
                    "fixed": result.fixed,
                    "failed": result.failed,
                    "not_needed": result.not_needed,
                    "skipped": result.skipped,
                    "asked": result.asked,
                    "retried": result.retried,
                },
                "queue_skips": session.queue.skipped(),
                "model_rows": model_rows,
                "live_rows": live_rows,
            })
            .to_string(),
        )
        .unwrap();
    }
    server.finish();
}
