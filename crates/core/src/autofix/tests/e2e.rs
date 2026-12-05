//! Auto fix end to end: a synthetic MZ game and its working copy, the
//! play-events file the TranslatorTextFit plugin writes, monitor snapshots
//! with a plugin-drawn literal, and two fake models on loopback servers.
//! Runs as a child with an isolated app home.

use super::super::*;
use crate::test_server::{Reply, Request, Script, Server};
use serde_json::{json, Value};
use std::fs;
use std::process::Command;
use std::sync::{Arc, Mutex};

const SEEN: &str = "扉の鍵を探してください。";
const SAME_MAP: &str = "村の宿屋で休みましょう。";
const FAILED: &str = "古い地図を広げた。";
const COMMON: &str = "鐘の音が遠くで響いた。";
const OTHER_MAP: &str = "砂漠の風は冷たい。";
const RUNTIME: &str = "ランタンの火が消えかけている";

fn answer(text: &str, improve: bool) -> String {
    match text {
        SEEN => "Please look for the door key.".into(),
        SAME_MAP => "Let's rest at the village inn.".into(),
        // The small model echoes this one; only the large one answers.
        FAILED if improve => "You unfolded the old map.".into(),
        COMMON => "A bell rang in the distance.".into(),
        OTHER_MAP => "The desert wind is cold.".into(),
        RUNTIME => "The lantern is about to go out".into(),
        other => other.into(),
    }
}

/// Answers the request shapes the pipeline sends: preflight, JSON batches,
/// numbered-line recovery and single strings.
fn responder(improve: bool, asked: Arc<Mutex<Vec<String>>>) -> impl FnMut(&Request) -> Reply {
    move |request| {
        let user = request.user();
        if user.starts_with("Reply with exactly: OK") {
            return Reply::chat("OK");
        }
        let note = |text: &str| asked.lock().unwrap().push(text.to_owned());
        if let Some(line) = user
            .lines()
            .find_map(|line| line.strip_prefix("STRING TO TRANSLATE: "))
        {
            note(line.trim());
            return Reply::chat(&answer(line.trim(), improve));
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
                    answer(text, improve).into()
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
                Some(format!("{number}\t{}", Value::from(answer(&text, improve))))
            })
            .collect();
        if !numbered.is_empty() {
            return Reply::chat(&numbered.join("\n"));
        }
        panic!("unexpected request shape: {user}")
    }
}

fn server(improve: bool, asked: Arc<Mutex<Vec<String>>>) -> Server {
    let mut script = Script::default();
    script.chat(Reply::chat(r#"["uno","dos","tres","cuatro"]"#));
    script.chat(Reply::chat(r#"{"a":"ok"}"#));
    script.respond(responder(improve, asked));
    script.start()
}

/// A saved model that is never selected: no probe replies to use up.
fn idle_server(asked: Arc<Mutex<Vec<String>>>) -> Server {
    let mut script = Script::default();
    script.respond(responder(false, asked));
    script.start()
}

/// The real TranslatorTextFit plugin in Node (tests/text_fit_runtime.js),
/// in the working copy: it enters `map` and stops on a message of `lines`.
/// Returns once its event writer has reported them; [`Played::finish`]
/// waits for its live-table reader to redraw the page.
struct Played(
    std::process::Child,
    std::io::BufReader<std::process::ChildStdout>,
);

fn play(copy: &std::path::Path, map: usize, lines: &[&str]) -> Played {
    use std::io::BufRead;
    let fixture = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
        .join("tests/text_fit_runtime.js");
    let mut child = Command::new("node")
        .arg(fixture)
        .env(
            "RPGMRT_AUTOFIX_PLAY",
            json!({"copy": copy, "map": map, "lines": lines, "mz": true, "seconds": 30})
                .to_string(),
        )
        .stdout(std::process::Stdio::piped())
        .spawn()
        .expect("install Node.js to run the text-fit runtime fixtures");
    let mut out = std::io::BufReader::new(child.stdout.take().unwrap());
    let mut shown = String::new();
    out.read_line(&mut shown).unwrap();
    let shown: Value = serde_json::from_str(&shown).unwrap();
    assert_eq!(
        shown["shown"],
        lines.concat(),
        "the page is drawn in the source"
    );
    Played(child, out)
}

impl Played {
    /// The page before and after the live answer, and whether the message
    /// still waits for the player.
    fn finish(mut self) -> Value {
        use std::io::Read;
        let mut rest = String::new();
        self.1.read_to_string(&mut rest).unwrap();
        assert!(self.0.wait().unwrap().success());
        serde_json::from_str(rest.trim()).unwrap()
    }
}

fn say(list: &[Value]) -> Value {
    json!(list
        .iter()
        .map(|text| json!({"code": 401, "parameters": [text]}))
        .collect::<Vec<_>>())
}

#[test]
fn auto_fix_translates_what_is_seen_and_its_area_while_playing() {
    let home = crate::runtime::tests::TestHome::new();
    let output = Command::new(std::env::current_exe().unwrap())
        .args([
            "--ignored",
            "--exact",
            "autofix::tests::e2e::auto_fix_child",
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

#[test]
#[ignore = "runs as a child with an isolated app home"]
fn auto_fix_child() {
    let small_asked = Arc::new(Mutex::new(Vec::new()));
    let large_asked = Arc::new(Mutex::new(Vec::new()));
    let small = idle_server(small_asked.clone());
    let large = server(true, large_asked.clone());
    let home = config::app_dir();
    let cfg = json!({
        "config_version": 4,
        "connections": [
            {"id": "small", "name": "Small", "address": small.url(), "model": "small-mt"},
            {"id": "large", "name": "Large", "address": large.url(), "model": "large-mt"},
        ],
        // The large model is selected. The leftover Improve model from 1.0.0
        // names the small one and must be ignored.
        "active_connection": "large",
        "improve_model": {"connection": "small"},
        "source_language": "Japanese",
        "target_language": "English",
    });
    fs::write(home.join("config.json"), cfg.to_string()).unwrap();
    let cfg = config::try_load_config().unwrap();

    // A synthetic game: map 1 says three lines and calls common event 1.
    let root = home.join("originals/Sample");
    fs::create_dir_all(root.join("data")).unwrap();
    fs::create_dir_all(root.join("js/plugins")).unwrap();
    fs::write(root.join("js/rmmz_core.js"), "// synthetic MZ core").unwrap();
    fs::write(root.join("js/plugins/TestDraw.js"), "// draws a literal").unwrap();
    let mut list = say(&[SEEN.into(), SAME_MAP.into(), FAILED.into()]);
    list.as_array_mut()
        .unwrap()
        .push(json!({"code": 117, "parameters": [1]}));
    let map = json!({"events": [null, {"pages": [{"list": list}]}]});
    fs::write(root.join("data/Map001.json"), map.to_string()).unwrap();
    let other = json!({"events": [null, {"pages": [{"list": say(&[OTHER_MAP.into()])}]}]});
    fs::write(root.join("data/Map002.json"), other.to_string()).unwrap();
    let commons = json!([null, {"id": 1, "list": say(&[COMMON.into()])}]);
    fs::write(root.join("data/CommonEvents.json"), commons.to_string()).unwrap();
    let game = Game::detect(root.to_str().unwrap()).unwrap();

    // FAILED was tried before: the last run recorded a failure for it.
    let mut failure = pipeline::editor_outcomes::Run::default();
    failure.record_failure(FAILED, "Codes were not preserved.");
    failure.publish(&game.path, "Japanese", "English").unwrap();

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
        Collector::with_languages(home.join("observe/Sample"), "Japanese", "English").unwrap();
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
    assert!(events.is_file(), "the events file exists for the session");

    // Untranslated copy: the player enters map 1 and stops on SEEN. The
    // plugin's own writer reports both.
    let played = play(&copy, 1, &[SEEN]);
    let absorbed = session.absorb_settled(&collector, &mut log);
    assert_eq!(absorbed.map, Some(1));
    assert_eq!(absorbed.seen, 1);
    let started = Instant::now();
    let mut ctl = Ctl::default();
    ctl.live_copy = Some(copy.clone());
    let run = |session: &mut Session, log: &mut dyn FnMut(&str)| {
        assert!(session.queue.ready(Instant::now() + BATCH_WAIT));
        let batch = session.queue.take_batch();
        let mut ctl = ctl.clone();
        ctl.scan = Some(session.scan.clone());
        let result = run_batch(
            &game,
            &cfg,
            ("Japanese", "English"),
            &batch,
            &ctl,
            None,
            log,
        )
        .unwrap();
        session.queue.finish(&result);
        let batch: Vec<String> = batch.into_iter().map(|item| item.text).collect();
        (batch, result)
    };
    let (batch, result) = run(&mut session, &mut log);
    // The seen line first, then the rest of map 1 and the common event it
    // calls. Map 2 is not part of the area.
    assert_eq!(batch, [SEEN, SAME_MAP, FAILED, COMMON]);
    assert_eq!(result.fixed.len(), 4, "{result:?}");
    assert_eq!(result.retried, 1);
    // Every line, the failed one included, went to the selected model only.
    assert!(large_asked
        .lock()
        .unwrap()
        .iter()
        .any(|text| text == FAILED));
    assert!(
        small_asked.lock().unwrap().is_empty(),
        "the leftover Improve model was asked: {:?}",
        small_asked.lock().unwrap()
    );
    let live = fs::read_to_string(crate::game_store::copy_path(
        copy.as_ref(),
        crate::game_store::LIVE_TABLE,
    ))
    .unwrap();
    for (source, target) in [
        (SEEN, "Please look for the door key."),
        (COMMON, "A bell rang in the distance."),
        (FAILED, "You unfolded the old map."),
    ] {
        let row = json!({"v": 1, "exact": [source, target]}).to_string();
        assert!(live.contains(&row), "{row} in\n{live}");
    }
    assert!(!live.contains(OTHER_MAP));
    // The page the player stopped on switches within the live-table poll,
    // and the message still waits for the player.
    assert_eq!(
        played.finish(),
        json!({"before": SEEN, "after": "Please look for the door key.", "pause": true})
    );
    eprintln!(
        "extracted line: sighting to live row {:.2} s",
        started.elapsed().as_secs_f64()
    );

    // A plugin draws a literal that matches no extracted line.
    let snapshot = json!({
        "v": 3, "ts": 1, "scene": "Scene_Map", "mapId": 1, "rendered_windows": true,
        "visible": [{"t": RUNTIME, "window": "map", "route": "bitmap", "plugin": "TestDraw.js"}],
        "drawn": [{"t": RUNTIME, "x": 10, "y": 10, "s": 20, "w": "Sprite"}],
        "src": [], "windows": [], "log": [],
    });
    collector.record(snapshot.to_string().as_bytes()).unwrap();
    let started = Instant::now();
    let absorbed = session.absorb_settled(&collector, &mut log);
    assert_eq!(absorbed.runtime_only, 1, "{absorbed:?}");
    let (batch, result) = run(&mut session, &mut log);
    assert_eq!(batch, [RUNTIME]);
    assert_eq!(result.fixed, [RUNTIME]);
    let rows = crate::game_store::copy_path(copy.as_ref(), crate::game_store::LIVE_TABLE);
    let live = fs::read_to_string(&rows).unwrap();
    let row = json!({"v": 1, "exact": [RUNTIME, "The lantern is about to go out"]});
    assert!(live.contains(&row.to_string()), "{live}");
    eprintln!(
        "runtime-only line: sighting to live row {:.2} s",
        started.elapsed().as_secs_f64()
    );

    // The draw switches within one poll of the live table.
    let fixture = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
        .join("tests/text_fit_runtime.js");
    let output = Command::new("node")
        .arg(fixture)
        .env(
            "RPGMRT_AUTOFIX_DRAW",
            json!({"rows": rows, "text": RUNTIME}).to_string(),
        )
        .output()
        .expect("install Node.js to run the text-fit runtime fixtures");
    assert!(output.status.success(), "{output:?}");
    let draws: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        draws,
        json!({"before": RUNTIME, "after": "The lantern is about to go out"})
    );

    // The runtime-only line is on the local issue log, with its plugin.
    let log_path = home
        .join("diagnostics/play")
        .join(crate::cache::game_key(&game.path).unwrap())
        .join("issues.jsonl");
    let issues: Vec<Value> = fs::read_to_string(&log_path)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0]["v"], 1);
    let issue: crate::diagnostics::Issue = serde_json::from_value(issues[0].clone()).unwrap();
    assert_eq!(issue.kind, "runtime-only");
    assert_eq!(issue.source.plugin_file.as_deref(), Some("TestDraw.js"));
    assert_eq!(issue.mechanism["plugin"]["plugin"], "custom plugin");
    assert_eq!(issue.text.shown.as_deref(), Some(RUNTIME));
    assert_eq!(issue.fix_route.component, "draw hook");

    // Each line once per session: showing them again queues nothing.
    {
        use std::io::Write;
        let mut file = fs::OpenOptions::new().append(true).open(&events).unwrap();
        writeln!(file, "{}", json!({"v": 1, "map": 1})).unwrap();
        writeln!(file, "{}", json!({"v": 1, "line": SEEN})).unwrap();
    }
    collector.record(snapshot.to_string().as_bytes()).unwrap();
    let again = session.absorb_settled(&collector, &mut log);
    assert_eq!(again.map, Some(1), "the rows were read");
    assert_eq!((again.seen, again.area), (0, 0));
    assert_eq!(session.queue.counts().queued, 0);
    assert_eq!(session.queue.counts().fixed, 5);

    // An answer arrived for a draw the plugin could not repaint: it is on
    // the local issue log as not-redrawn.
    {
        use std::io::Write;
        let mut file = fs::OpenOptions::new().append(true).open(&events).unwrap();
        writeln!(
            file,
            "{}",
            json!({"v": 1, "stale": RUNTIME, "draw": "bitmap"})
        )
        .unwrap();
    }
    let stale = session.absorb_settled(&collector, &mut log);
    assert_eq!((stale.not_redrawn, stale.seen), (1, 0));
    let issues: Vec<Value> = fs::read_to_string(&log_path)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(issues.len(), 2);
    assert_eq!(issues[1]["kind"], "not-redrawn");
    assert_eq!(issues[1]["seen"]["draw"], "bitmap");
    assert_eq!(issues[1]["text"]["shown"], RUNTIME);

    // Partly translated copy: the answers so far are built into its data;
    // map 2 still is not. The player stops on its line.
    let report =
        crate::flow::inject_game(&game, &cfg, "Japanese", "English", false, &mut log, &ctl)
            .unwrap();
    assert_eq!(report.workdir, copy);
    let map1 = fs::read_to_string(copy.join("data/Map001.json")).unwrap();
    assert!(map1.contains("Please look for the door key.") && !map1.contains(SEEN));
    assert!(fs::read_to_string(copy.join("data/Map002.json"))
        .unwrap()
        .contains(OTHER_MAP));
    let played = play(&copy, 2, &[OTHER_MAP]);
    let absorbed = session.absorb_settled(&collector, &mut log);
    assert_eq!((absorbed.map, absorbed.seen), (Some(2), 1), "{absorbed:?}");
    let (batch, result) = run(&mut session, &mut log);
    assert_eq!(batch, [OTHER_MAP]);
    assert_eq!(result.fixed, [OTHER_MAP]);
    assert_eq!(
        played.finish(),
        json!({"before": OTHER_MAP, "after": "The desert wind is cold.", "pause": true})
    );

    // The session's end removes the events file; the cache holds the answers
    // for the next inject.
    let summary = session.end(false, &mut |_| {});
    assert_eq!(summary.fixed, 6);
    assert!(!events.exists());
    small.finish();
    large.finish();
}

/// The delay from sighting to live row with a real model. Run
/// by hand against a local OpenAI-compatible server, in a scratch home:
///
/// With `RPGMRT_AUTOFIX_MANAGED=<catalogue id>` the home must hold that model
/// under `models/` and the pinned runtime under `runtime/`; the run then uses
/// one Self Host session for every batch, as the game page does. Otherwise
/// `RPGMRT_AUTOFIX_ENDPOINT` and `RPGMRT_AUTOFIX_MODEL` name a server.
///
/// ```sh
/// RPGMRT_HOME=<scratch home> RPGMRT_AUTOFIX_MANAGED=index-translate-2b \
///   cargo test --lib autofix::tests::e2e::measure_delay -- --ignored --nocapture
/// ```
#[test]
#[ignore = "needs a real model; run by hand"]
fn measure_delay() {
    let home = config::app_dir();
    assert!(
        !home.ends_with("dev-home"),
        "set RPGMRT_HOME to a scratch home"
    );
    let managed = std::env::var("RPGMRT_AUTOFIX_MANAGED").ok();
    let cfg = match &managed {
        Some(id) => json!({
            "config_version": 4,
            "translator": {"managed": id},
            "source_language": "Japanese",
            "target_language": "English",
        }),
        None => {
            let endpoint =
                std::env::var("RPGMRT_AUTOFIX_ENDPOINT").expect("RPGMRT_AUTOFIX_ENDPOINT");
            let model = std::env::var("RPGMRT_AUTOFIX_MODEL").expect("RPGMRT_AUTOFIX_MODEL");
            json!({
                "config_version": 4,
                "connections": [{"id": "local", "name": "Local", "address": endpoint, "model": model}],
                "active_connection": "local",
                "source_language": "Japanese",
                "target_language": "English",
            })
        }
    };
    let managed_session = crate::runtime::ManagedSession::default();
    let hardware = crate::runtime::Hardware::detect();
    let session_for_batches = managed.as_ref().map(|_| (&managed_session, &hardware));
    // The game page pre-warms Self Host when the game launches; the first
    // sighting comes after the title screen (RPGMRT_AUTOFIX_FIRST_SIGHTING_S,
    // default 10 s).
    let launched = Instant::now();
    let first_sighting = Duration::from_secs(
        std::env::var("RPGMRT_AUTOFIX_FIRST_SIGHTING_S")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(10),
    );
    fs::write(home.join("config.json"), cfg.to_string()).unwrap();
    let cfg = config::try_load_config().unwrap();
    let warm = std::thread::scope(|scope| {
        let warming = managed.as_ref().map(|_| {
            scope.spawn(|| {
                let started = Instant::now();
                prewarm(
                    &cfg,
                    (&managed_session, &hardware),
                    &mut |_| {},
                    &Ctl::default(),
                )
                .unwrap()
                .map(|model| (model, started.elapsed()))
            })
        });
        std::thread::sleep(first_sighting.saturating_sub(launched.elapsed()));
        warming.map(|warming| warming.join().unwrap())
    });
    if let Some(Some((model, took))) = &warm {
        println!(
            "MEASURE pre-warm: {model} ready {:.2} s after launch; first sighting at {:.0} s \
             (the first fix waits {:.2} s more for the model)",
            took.as_secs_f64(),
            first_sighting.as_secs_f64(),
            took.saturating_sub(first_sighting).as_secs_f64()
        );
    }
    let root = home.join("originals/Measure");
    fs::create_dir_all(root.join("data")).unwrap();
    fs::create_dir_all(root.join("js/plugins")).unwrap();
    fs::write(root.join("js/rmmz_core.js"), "// synthetic MZ core").unwrap();
    let map1 = say(&[
        SEEN.into(),
        SAME_MAP.into(),
        "井戸の水は冷たかった。".into(),
        "明日は早く出発しよう。".into(),
    ]);
    let map2 = say(&[OTHER_MAP.into(), "遠くに町の灯りが見える。".into()]);
    for (file, list) in [("Map001.json", map1), ("Map002.json", map2)] {
        let map = json!({"events": [null, {"pages": [{"list": list}]}]});
        fs::write(root.join("data").join(file), map.to_string()).unwrap();
    }
    let game = Game::detect(root.to_str().unwrap()).unwrap();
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
        Collector::with_languages(home.join("observe/Measure"), "Japanese", "English").unwrap();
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
    let live = crate::game_store::copy_path(copy.as_ref(), crate::game_store::LIVE_TABLE);
    let mut ctl = Ctl::default();
    ctl.live_copy = Some(copy.clone());
    // Sighting → batch wait → translation → live row, on the real clock.
    let measure = |session: &mut Session, text: &str, label: &str| {
        let started = Instant::now();
        session.absorb_settled(&collector, &mut |_| {});
        while !session.queue.ready(Instant::now()) {
            std::thread::sleep(Duration::from_millis(20));
        }
        let batch = session.queue.take_batch();
        let mut ctl = ctl.clone();
        ctl.scan = Some(session.scan.clone());
        let result = run_batch(
            &game,
            &cfg,
            ("Japanese", "English"),
            &batch,
            &ctl,
            session_for_batches,
            &mut |line| {
                if line.contains("GPU") || line.contains("CUDA") || line.contains("offload") {
                    println!("  {line}");
                }
            },
        )
        .unwrap();
        session.queue.finish(&result);
        let rows = fs::read_to_string(&live).unwrap_or_default();
        let found = rows
            .lines()
            .any(|row| row.contains(&Value::from(text).to_string()));
        println!(
            "MEASURE {label}: {:.2} s from sighting to live row ({} lines in the batch, \
             {:.2} s translating, {} fixed, live row {})",
            started.elapsed().as_secs_f64(),
            batch.len(),
            result.seconds,
            result.fixed.len(),
            if found { "present" } else { "MISSING" }
        );
    };
    fs::write(
        &events,
        format!(
            "{}\n{}\n",
            json!({"v": 1, "map": 1}),
            json!({"v": 1, "line": SEEN})
        ),
    )
    .unwrap();
    measure(
        &mut session,
        SEEN,
        "extracted line, first batch of the session",
    );
    let snapshot = json!({
        "v": 3, "ts": 1, "scene": "Scene_Map", "mapId": 1, "rendered_windows": true,
        "visible": [{"t": RUNTIME, "window": "map", "route": "bitmap", "plugin": "TestDraw.js"}],
        "drawn": [{"t": RUNTIME, "x": 10, "y": 10, "s": 20, "w": "Sprite"}],
        "src": [], "windows": [], "log": [],
    });
    collector.record(snapshot.to_string().as_bytes()).unwrap();
    measure(&mut session, RUNTIME, "runtime-only line");
    {
        use std::io::Write;
        let mut file = fs::OpenOptions::new().append(true).open(&events).unwrap();
        writeln!(file, "{}", json!({"v": 1, "map": 2})).unwrap();
        writeln!(file, "{}", json!({"v": 1, "line": OTHER_MAP})).unwrap();
    }
    measure(&mut session, OTHER_MAP, "extracted line, next map (warm)");
    session.end(false, &mut |_| {});
    if managed.is_some() {
        managed_session.stop().unwrap();
    }
}
