//! Growing lines and number families: a window that types its text out, or
//! redraws a growing string inside a fixed frame, queues only its last
//! step; lines that differ only in their numbers queue once.

use super::super::growth::{grown, number_family, tidy};
use super::super::seen::{FileStore, SeenEntry, SeenList, SeenRecord, SeenStore};
use super::super::*;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "rpgt-growing-{name}-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn session(dir: &Path) -> Session {
    Session::over(
        dir.join("game"),
        &dir.join("copy"),
        SeenList::open(FileStore::at(dir.join("seen.json"))).unwrap(),
    )
}

fn drawn(text: &str, whence: &str) -> FixSighting {
    FixSighting {
        text: text.into(),
        drawn: None,
        runtime_only: true,
        plugin: None,
        scene: Some("Scene_Map".into()),
        map: Some(1),
        whence: whence.into(),
        speaker: None,
    }
}

/// Feed one sighting per monitor read, `gap` apart, then wait out the
/// settle time. Returns the queued texts.
fn play(session: &mut Session, steps: &[FixSighting], gap: Duration) -> Vec<String> {
    let start = Instant::now();
    let mut at = start;
    for step in steps {
        session.take_sightings(
            None,
            vec![step.clone()],
            at,
            &mut Absorbed::default(),
            &mut |_| {},
        );
        at += gap;
    }
    session.take_sightings(
        None,
        Vec::new(),
        at + SETTLE,
        &mut Absorbed::default(),
        &mut |_| {},
    );
    session
        .queue
        .pending
        .iter()
        .map(|item| item.text.clone())
        .collect()
}

fn steps(full: &str, frame: (&str, &str), whence: &str) -> Vec<FixSighting> {
    let chars: Vec<char> = full.chars().collect();
    (1..=chars.len())
        .map(|n| {
            let typed: String = chars[..n].iter().collect();
            drawn(&format!("{}{typed}{}", frame.0, frame.1), whence)
        })
        .collect()
}

#[test]
fn growth_is_one_run_inserted_at_one_point() {
    assert!(grown("【あ】", "【あい】"));
    assert!(grown("【】", "【あいう】"));
    assert!(grown("あい", "あいう"));
    assert!(grown("い】", "あい】"));
    assert!(!grown("あい", "あい"));
    assert!(!grown("あいう", "あい"));
    assert!(!grown("【あ】", "「あい」"));
    assert!(!grown("あ い", "あxいy"));
    assert!(!grown(" ", "あ "));
}

#[test]
fn a_string_growing_inside_a_fixed_frame_queues_once_after_it_settles() {
    let dir = scratch("frame");
    let mut session = session(&dir);
    let line = steps(
        "扉の鍵を探してください",
        ("【村長】「", "」▼"),
        "Window_Log",
    );
    let queued = play(&mut session, &line, Duration::from_millis(250));
    assert_eq!(queued, ["【村長】「扉の鍵を探してください」▼"]);
    session.seen.flush();
    let saved: Vec<_> = session
        .seen
        .entries()
        .iter()
        .map(|e| e.text.clone())
        .collect();
    assert_eq!(saved, queued, "only the last step is in the seen list");
}

#[test]
fn a_typewriter_at_the_end_queues_its_last_step() {
    let dir = scratch("prefix");
    let mut session = session(&dir);
    let line = steps("井戸の水は冷たかった。", ("", ""), "Sprite at 10,10 · 20px");
    assert_eq!(
        play(&mut session, &line, Duration::from_millis(250)),
        ["井戸の水は冷たかった。"]
    );
}

#[test]
fn growth_in_another_window_is_another_line() {
    let dir = scratch("targets");
    let mut session = session(&dir);
    let queued = play(
        &mut session,
        &[drawn("攻撃", "Window_A"), drawn("攻撃力", "Window_B")],
        Duration::from_millis(100),
    );
    assert_eq!(queued, ["攻撃", "攻撃力"]);
}

#[test]
fn a_pause_in_the_text_takes_the_early_step_back() {
    let dir = scratch("pause");
    let mut session = session(&dir);
    let early = drawn("【村長】「扉の」", "Window_Log");
    let full = drawn("【村長】「扉の鍵を探して」", "Window_Log");
    // The early step settles and is queued during a one-second pause.
    assert_eq!(
        play(&mut session, &[early], Duration::from_millis(250)),
        ["【村長】「扉の」"]
    );
    let later = Instant::now() + Duration::from_secs(1);
    session.take_sightings(
        None,
        vec![full],
        later,
        &mut Absorbed::default(),
        &mut |_| {},
    );
    session.take_sightings(
        None,
        Vec::new(),
        later + SETTLE,
        &mut Absorbed::default(),
        &mut |_| {},
    );
    let queued: Vec<_> = session
        .queue
        .pending
        .iter()
        .map(|i| i.text.clone())
        .collect();
    assert_eq!(queued, ["【村長】「扉の鍵を探して」"]);
    session.seen.flush();
    assert_eq!(session.seen.len(), 1);
}

#[test]
fn a_number_family_queues_once() {
    let dir = scratch("numbers");
    let mut session = session(&dir);
    let counters: Vec<_> = (1..=40)
        .map(|n| drawn(&format!("残り{n}回"), "Window_Counter"))
        .chain([drawn("所持金：1200G", "Window_Gold")])
        .collect();
    // Far apart, so none of them is a step of another.
    let queued = play(&mut session, &counters, Duration::from_secs(10));
    assert_eq!(queued, ["残り1回", "所持金：1200G"]);
    assert_eq!(session.queue.skipped().get(NUMBER_VARIANT), Some(&39));
    assert_eq!(number_family("残り12回"), number_family("残り3回"));
    assert_eq!(number_family("12"), None, "no text of its own");
    assert_eq!(
        number_family("1と2と3"),
        None,
        "more numbers than a row holds"
    );
}

/// A store holding a fixed record, which records what is saved.
struct Fixed(
    SeenRecord,
    std::sync::Arc<std::sync::Mutex<Option<SeenRecord>>>,
);

impl SeenStore for Fixed {
    fn load(&self) -> Result<SeenRecord> {
        Ok(self.0.clone())
    }
    fn save(&mut self, record: &SeenRecord) -> Result<()> {
        *self.1.lock().unwrap() = Some(record.clone());
        Ok(())
    }
}

fn entry(text: &str, runtime_only: bool) -> SeenEntry {
    SeenEntry {
        text: text.into(),
        source: None,
        runtime_only,
        seen: true,
        shown: None,
        tries: 0,
    }
}

#[test]
fn opening_the_seen_list_tidies_steps_and_number_variants() {
    let mut entries: Vec<SeenEntry> = steps("扉の鍵を探して", ("【", "】"), "w")
        .iter()
        .map(|step| entry(&step.text, true))
        .collect();
    entries.extend((1..=5).map(|n| entry(&format!("残り{n}回"), true)));
    // A line from the game's data stays, even inside a longer one.
    entries.push(entry("扉", false));
    entries.push(entry("別の行", true));
    let before = entries.len();
    let saved = std::sync::Arc::default();
    let mut list = SeenList::carried(
        Box::new(Fixed(
            SeenRecord {
                entries,
                stretch: None,
            },
            std::sync::Arc::clone(&saved),
        )),
        &mut seen::MemoryStore,
    )
    .unwrap();
    let texts: Vec<_> = list.entries().iter().map(|e| e.text.as_str()).collect();
    assert_eq!(texts, ["【扉の鍵を探して】", "残り1回", "扉", "別の行"]);
    let tidied = list.take_tidied().unwrap();
    assert_eq!(
        (tidied.before, tidied.after, tidied.steps, tidied.numbers),
        (before, 4, 6, 4)
    );
    assert_eq!(saved.lock().unwrap().as_ref().unwrap().entries.len(), 4);
    assert!(list.take_tidied().is_none(), "reported once");

    // Tidying a tidy list changes nothing.
    let mut again = list.entries().to_vec();
    assert!(tidy(&mut again).is_none());
}

#[test]
fn seen_lines_leave_when_answered_and_count_a_try_when_a_batch_fails() {
    let dir = scratch("lifecycle");
    let mut session = session(&dir);
    let lines = [drawn("灯台の明かり", "w1"), drawn("森の小道", "w2")];
    play(&mut session, &lines, Duration::from_secs(1));
    session.seen.flush();
    assert_eq!(session.seen.len(), 2);

    // The whole job fails: both lines count a try and stay, marked failed.
    session.queue.set_shape(Shape {
        slots: 1,
        lines: 1,
        chars: 100,
    });
    session.queue.take_batch();
    session.running = true;
    assert!(session.abandon_batch().unwrap().is_empty());
    assert_eq!(session.seen.entries()[0].tries, 1);

    // Answered and on screen: the line leaves.
    session.queue.take_batch();
    session.running = true;
    let result = BatchResult {
        fixed: vec!["森の小道".into()],
        ..BatchResult::default()
    };
    session.finish_batch(&result).unwrap();
    session.seen.flush();
    let left: Vec<_> = session
        .seen
        .entries()
        .iter()
        .map(|e| e.text.as_str())
        .collect();
    assert_eq!(left, ["灯台の明かり"]);
}

/// The screen monitor itself (Node fixture): a window redrawing a growing
/// bracketed string reports every step, and Auto fix queues only the last.
#[test]
fn the_monitor_reports_each_step_and_auto_fix_queues_the_last() {
    let home = crate::runtime::tests::TestHome::new();
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--ignored",
            "--exact",
            "autofix::tests::growing::monitor_child",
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

#[test]
#[ignore = "runs as a child with an isolated app home"]
fn monitor_child() {
    const TEXT: &str = "扉の鍵を探してください";
    let home = crate::config::app_dir();
    let root = home.join("originals/Sample");
    std::fs::create_dir_all(root.join("data")).unwrap();
    std::fs::create_dir_all(root.join("js/plugins")).unwrap();
    std::fs::write(root.join("js/rmmz_core.js"), "// synthetic MZ core").unwrap();
    let say =
        serde_json::json!([{"code": 401, "parameters": ["井戸の水は冷たかった。"]}, {"code": 0}]);
    let map = serde_json::json!({"events": [null, {"pages": [{"list": say}]}]});
    std::fs::write(root.join("data/Map001.json"), map.to_string()).unwrap();
    let game = crate::detect::Game::detect(root.to_str().unwrap()).unwrap();

    let feed_dir = home.join("feed");
    std::fs::create_dir_all(&feed_dir).unwrap();
    std::fs::write(
        feed_dir.join("typewriter_monitor.js"),
        include_bytes!("../../../../../tests/typewriter_monitor.js"),
    )
    .unwrap();
    std::fs::write(
        feed_dir.join("RPGMrtObserve.js"),
        crate::engine::mvmz::PLUGIN_JS,
    )
    .unwrap();
    let output = std::process::Command::new("node")
        .args(["typewriter_monitor.js", "RPGMrtObserve.js"])
        .arg(serde_json::json!({"frame": ["【村長】「", "」▼"], "text": TEXT}).to_string())
        .env("RPGMRT_OBSERVE", "fixture")
        .current_dir(&feed_dir)
        .output()
        .expect("install Node.js to run the screen monitor fixtures");
    assert!(output.status.success(), "{output:?}");

    let mut cfg = crate::config::Settings::default();
    cfg.insert("source_language".into(), "Japanese".into());
    cfg.insert("target_language".into(), "English".into());
    let (replay, _) = crate::observe::replay_fixes(
        &game,
        &cfg,
        ("Japanese", "English"),
        &feed_dir.join("rpgmrt-observe.jsonl"),
    )
    .unwrap();
    let steps = TEXT.chars().count();
    assert_eq!(replay.fixes.len(), steps, "the monitor reports every step");
    assert!(replay.fixes.iter().all(|fix| fix.runtime_only));

    // One step per monitor poll.
    let dir = scratch("monitor");
    let mut session = session(&dir);
    let queued = play(&mut session, &replay.fixes, Duration::from_millis(250));
    assert_eq!(queued, [format!("【村長】「{TEXT}」▼")]);
}

/// Counts only: what opening the seen list would take out of a copy of a
/// translation file. Run by hand on a copy, never on a player's file:
///
/// ```sh
/// RPGMRT_SEEN_COPY=<copy.json> cargo test --lib \
///   autofix::tests::growing::tidy_counts -- --ignored --nocapture
/// ```
#[test]
#[ignore = "reads a translation file copy named by RPGMRT_SEEN_COPY"]
fn tidy_counts() {
    let path = std::env::var("RPGMRT_SEEN_COPY").expect("RPGMRT_SEEN_COPY");
    let json = crate::engine::mvmz::translation_file::read(Path::new(&path)).unwrap();
    let mut entries: Vec<SeenEntry> = json["seen"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|entry| entry.get("text").is_some())
        .map(|entry| serde_json::from_value(entry.clone()).unwrap())
        .collect();
    let by_kind = |entries: &[SeenEntry]| {
        let mut counts = std::collections::BTreeMap::new();
        for entry in entries {
            *counts.entry(entry.mapping()).or_insert(0) += 1;
        }
        counts
    };
    println!("before {} {:?}", entries.len(), by_kind(&entries));
    let started = Instant::now();
    let tidied = tidy(&mut entries);
    println!("after {} {:?}", entries.len(), by_kind(&entries));
    println!(
        "tidied {tidied:?} in {:.0} ms",
        started.elapsed().as_secs_f64() * 1000.0
    );
    let families = entries
        .iter()
        .filter(|entry| entry.runtime_only)
        .filter_map(|entry| number_family(&entry.text))
        .count();
    let chained = entries
        .iter()
        .filter(|a| entries.iter().any(|b| grown(&a.text, &b.text)))
        .count();
    println!(
        "left: {families} runtime-only lines with numbers, {chained} lines inside a longer line"
    );
}
