use super::*;
use serde_json::json;

fn item(text: &str, seen: bool) -> Item {
    Item {
        text: text.into(),
        runtime_only: false,
        seen,
    }
}

fn runtime(text: &str) -> Item {
    Item {
        text: text.into(),
        runtime_only: true,
        seen: true,
    }
}

#[test]
fn each_line_is_queued_once_per_session_and_the_seen_line_goes_first() {
    let start = Instant::now();
    let mut queue = Queue::default();
    assert!(queue.offer(item("area one", false), start));
    assert!(queue.offer(item("area two", false), start));
    assert!(queue.offer(item("seen", true), start));
    assert!(!queue.offer(item("seen", true), start), "once per session");
    assert!(!queue.offer(item("area one", false), start));
    assert_eq!(queue.counts().queued, 3);
    // Neither 8 lines nor 2 seconds yet.
    assert!(!queue.ready(start + Duration::from_millis(1_900)));
    assert!(queue.ready(start + BATCH_WAIT));
    let batch: Vec<_> = queue.take_batch().into_iter().map(|i| i.text).collect();
    assert_eq!(batch, ["seen", "area one", "area two"]);
    // One background job at a time.
    assert!(queue.offer(item("later", true), start));
    assert!(!queue.ready(start + Duration::from_secs(60)));
    queue.finish(&["seen".into(), "area one".into()], &["area two".into()]);
    assert_eq!(
        queue.counts(),
        Counts {
            queued: 1,
            fixed: 2,
            couldnt: 1
        }
    );
    // A line that failed this session is not asked again.
    assert!(!queue.offer(item("area two", true), start));
}

#[test]
fn a_batch_is_ready_at_eight_lines_and_the_rest_follows_without_a_wait() {
    let now = Instant::now();
    let mut queue = Queue::default();
    for n in 0..BATCH_LINES + 3 {
        queue.offer(item(&format!("line {n}"), false), now);
    }
    assert!(queue.ready(now), "eight lines do not wait for two seconds");
    assert_eq!(queue.take_batch().len(), BATCH_LINES);
    queue.finish(&[], &[]);
    assert!(queue.ready(Instant::now()));
    assert_eq!(queue.take_batch().len(), 3);
}

#[test]
fn a_running_translate_takes_extracted_lines_and_runtime_lines_wait() {
    let now = Instant::now();
    let mut queue = Queue::default();
    queue.offer(item("extracted", true), now);
    queue.offer(runtime("drawn by a plugin"), now);
    queue.offer(item("area", false), now);
    assert_eq!(queue.hand_to_translate(), ["extracted", "area"]);
    assert_eq!(
        queue.counts().queued,
        3,
        "handed lines still count as queued"
    );
    let batch = queue.take_batch();
    assert_eq!(batch, [runtime("drawn by a plugin")]);
    queue.finish(&["drawn by a plugin".into()], &[]);
    queue.translate_ended(now);
    assert!(queue.ready(now), "returned lines go without a wait");
    let back: Vec<_> = queue.take_batch().into_iter().map(|i| i.text).collect();
    assert_eq!(back, ["extracted", "area"]);
}

#[test]
fn a_batch_that_could_not_start_goes_back_to_the_front() {
    let now = Instant::now();
    let mut queue = Queue::default();
    queue.offer(item("first", true), now);
    queue.take_batch();
    queue.offer(item("second", false), now);
    queue.requeue();
    let order: Vec<_> = queue.take_batch().into_iter().map(|i| i.text).collect();
    assert_eq!(order, ["first", "second"]);
    queue.abandon();
    assert_eq!(queue.counts().couldnt, 2);
}

fn cache(name: &str) -> TranslationCache {
    let path = std::env::temp_dir().join(format!(
        "rpgmrt-autofix-{name}-{}-{:?}.json",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_file(&path);
    TranslationCache::at(path, "Japanese", "English").unwrap()
}

#[test]
fn a_batch_counts_lines_that_failed_before_apart_from_new_ones() {
    let mut cache = cache("split");
    cache.put("翻訳済み", "Already translated");
    cache.put_with_meta(
        "途中",
        "Half 途中",
        json!({"partial": true}).as_object().unwrap().clone(),
    );
    let mut failures = std::collections::BTreeMap::new();
    failures.insert(
        crate::rpgmaker::text_key("失敗した"),
        pipeline::editor_outcomes::Outcome {
            status: pipeline::editor_outcomes::Status::Failed,
            reason: "Codes were not preserved.".into(),
            time: 0,
        },
    );
    let texts: Vec<String> = ["新しい", "翻訳済み", "途中", "失敗した"]
        .map(String::from)
        .into();
    assert_eq!(
        split(&cache, &failures, &texts),
        Split {
            answered: vec!["翻訳済み".into()],
            fresh: vec!["新しい".into()],
            retry: vec!["途中".into(), "失敗した".into()],
        }
    );
}

/// Runtime-only answers reach the live table as backstop rows: an exact
/// row, plus a number pattern for counters and a slot pattern for lines
/// that keep a name or variable code (`docs/text-fit.md#runtime-backstop`).
#[test]
fn runtime_only_answers_become_live_backstop_rows() {
    use crate::engine::mvmz::textfit::live_rows;
    assert_eq!(
        live_rows("ランタンを拾った", "Picked up the lantern").collect::<Vec<_>>(),
        [json!({"v": 1, "exact": ["ランタンを拾った", "Picked up the lantern"]})]
    );
    assert_eq!(
        live_rows("見つけた鍵 3 / 10", "Keys found 3 / 10").collect::<Vec<_>>(),
        [
            json!({"v": 1, "exact": ["見つけた鍵 3 / 10", "Keys found 3 / 10"]}),
            json!({"v": 1, "numeric": [["見つけた鍵 ", 0, " / ", 1, ""],
                ["Keys found ", 0, " / ", 1, ""]]}),
        ]
    );
    assert_eq!(
        live_rows(r"\N[1]は眠った", r"\N[1] fell asleep").collect::<Vec<_>>(),
        [
            json!({"v": 1, "rich": [r"\N[1]は眠った", r"\N[1] fell asleep"]}),
            json!({"v": 1, "pattern": [["", 0, "は眠った"], ["", 0, " fell asleep"]]}),
        ]
    );
}

/// Settings → Playing games: "Measure coverage" is now Active Translation
/// Monitoring under the same `measure_coverage` key, so an old config keeps
/// its choice. Auto fix's default sits beside it; each game remembers its own.
#[test]
fn the_settings_keep_the_old_key_and_each_game_remembers_auto_fix() {
    let old: Map<String, Value> =
        serde_json::from_value(json!({"config_version": 4, "measure_coverage": false})).unwrap();
    assert!(!config::get_bool(&old, "measure_coverage", true));
    assert!(config::get_bool(
        &config::defaults(),
        "measure_coverage",
        false
    ));
    assert!(config::get_bool(&config::defaults(), DEFAULT_KEY, false));
    assert_eq!(
        crate::gui::settings_monitoring_label(),
        "Active Translation Monitoring"
    );

    let mut cfg = config::defaults();
    // On for a game with any translation; off for one with none.
    assert!(enabled_for(&cfg, "game-a", true, false));
    assert!(!enabled_for(&cfg, "game-a", false, false));
    // Off by default on hardware that cannot run the game and the model.
    assert!(!enabled_for(&cfg, "game-a", true, true));
    cfg.insert(DEFAULT_KEY.into(), false.into());
    assert!(!enabled_for(&cfg, "game-a", true, false));
    cfg.insert(GAMES_KEY.into(), json!({"game-a": true, "game-b": false}));
    assert!(
        enabled_for(&cfg, "game-a", false, true),
        "the game's own choice wins"
    );
    cfg.insert(DEFAULT_KEY.into(), true.into());
    assert!(!enabled_for(&cfg, "game-b", true, false));
}

#[test]
fn the_low_hardware_tier_starts_auto_fix_off() {
    let managed = config::Translator::Managed("index-translate-2b").setting();
    let cfg = Map::from_iter([(config::TRANSLATOR_KEY.into(), managed)]);
    let cpu = crate::runtime::Hardware::preview("cpu");
    assert!(hardware_reason(&cfg, Some(&cpu)).is_some());
    let laptop = crate::runtime::Hardware::preview("laptop");
    assert_eq!(hardware_reason(&cfg, Some(&laptop)), None);
    // An endpoint translator does not share this PC's GPU with Self Host.
    assert_eq!(hardware_reason(&config::defaults(), Some(&cpu)), None);
}

/// The pre-warm follows the Auto fix default's hardware rule and only
/// applies to Self Host; neither case below may start a server.
#[test]
fn the_prewarm_only_starts_self_host_on_capable_hardware() {
    let session = crate::runtime::ManagedSession::default();
    let cpu = crate::runtime::Hardware::preview("cpu");
    let managed = config::Translator::Managed("index-translate-2b").setting();
    let cfg = Map::from_iter([(config::TRANSLATOR_KEY.into(), managed)]);
    let mut log = |_: &str| {};
    assert_eq!(
        prewarm(&cfg, (&session, &cpu), &mut log, &Ctl::default()).unwrap(),
        None,
        "the low tier cannot run the game and the model together"
    );
    let desktop = crate::runtime::Hardware::preview("desktop");
    assert_eq!(
        prewarm(
            &config::defaults(),
            (&session, &desktop),
            &mut log,
            &Ctl::default()
        )
        .unwrap(),
        None,
        "an endpoint translator has no server to start"
    );
}

mod e2e;
