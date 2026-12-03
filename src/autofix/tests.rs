use super::*;
use crate::config::Settings;
use serde_json::json;

fn item(text: &str, seen: bool) -> Item {
    Item {
        text: text.into(),
        source: None,
        runtime_only: false,
        seen,
        shown: None,
    }
}

fn runtime(text: &str) -> Item {
    Item {
        text: text.into(),
        source: None,
        runtime_only: true,
        seen: true,
        shown: None,
    }
}

fn done(fixed: &[&str], failed: &[&str]) -> BatchResult {
    BatchResult {
        fixed: fixed.iter().map(|text| text.to_string()).collect(),
        failed: failed.iter().map(|text| text.to_string()).collect(),
        ..BatchResult::default()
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
    queue.finish(&done(&["seen", "area one"], &["area two"]));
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
    for n in 0..Shape::default().lines + 3 {
        queue.offer(item(&format!("line {n}"), false), now);
    }
    assert!(queue.ready(now), "eight lines do not wait for two seconds");
    assert_eq!(queue.take_batch().len(), Shape::default().lines);
    queue.finish(&done(&[], &[]));
    assert!(queue.ready(Instant::now()));
    assert_eq!(queue.take_batch().len(), 3);
}

/// With a backlog a batch fills every server slot, each request within the
/// model's lines and characters, and goes without the trickle's wait.
#[test]
fn a_backlog_fills_every_slot_and_a_trickle_waits() {
    let now = Instant::now();
    let shape = Shape {
        slots: 4,
        lines: 8,
        chars: 100,
    };
    let mut queue = Queue::default();
    queue.set_shape(shape);
    // A trickle: below one request's worth, it waits for more lines.
    for n in 0..3 {
        queue.offer(item(&format!("area {n}"), false), now);
    }
    assert!(!queue.ready(now + Duration::from_millis(1_900)));
    assert!(queue.ready(now + BATCH_WAIT));
    // A backlog of 50 lines, with seen lines offered last.
    for n in 3..45 {
        queue.offer(item(&format!("area {n}"), false), now);
    }
    for n in 0..5 {
        queue.offer(item(&format!("seen {n}"), true), now);
    }
    assert!(queue.ready(now), "a backlog goes at once");
    let batch: Vec<_> = queue.take_batch().into_iter().map(|i| i.text).collect();
    assert_eq!(batch.len(), 32, "four requests of eight lines");
    let seen: Vec<_> = (0..5).map(|n| format!("seen {n}")).collect();
    assert_eq!(batch[..5], seen[..], "seen lines go first");
    assert_eq!(batch[5], "area 0");
    queue.finish(&done(&[], &[]));
    assert!(queue.ready(now), "the rest follows without a wait");
    assert_eq!(queue.take_batch().len(), 18);
    queue.finish(&done(&[], &[]));

    // Long lines: each request is bounded by the characters it may carry.
    let long = "長".repeat(40);
    for n in 0..20 {
        queue.offer(item(&format!("{long}{n:02}"), false), now);
    }
    assert!(queue.ready(now), "two long lines fill a request");
    assert_eq!(
        queue.take_batch().len(),
        8,
        "two lines in each of four requests"
    );
    queue.finish(&done(&[], &[]));

    // One slot keeps the old batch of one request.
    queue.set_shape(Shape::default());
    assert_eq!(queue.take_batch().len(), 8);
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
    queue.finish(&done(&["drawn by a plugin"], &[]));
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
    let old: Settings =
        serde_json::from_value(json!({"config_version": 4, "measure_coverage": false})).unwrap();
    assert_eq!(old.diagnostics.measure_coverage, Some(false));
    let defaults = config::defaults();
    assert_eq!(defaults.diagnostics.measure_coverage, Some(true));
    assert_eq!(defaults.playing.auto_fix_default, Some(true));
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
    cfg.insert(
        "games".into(),
        json!({"game-a": {"auto_fix": true}, "game-b": {"auto_fix": false}}),
    );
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
    let cfg = Settings::from_iter([(config::TRANSLATOR_KEY.into(), managed)]);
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
    let cfg = Settings::from_iter([(config::TRANSLATOR_KEY.into(), managed)]);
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

mod batch;
mod context_ab;
mod e2e;
mod growing;
mod loadtime_live;
mod parallel;
#[cfg(target_os = "linux")]
mod responsive;
mod sample;
mod seen_list;
mod stop_continue;

/// An answer no live row can show (its lines do not match the source's)
/// leaves the line unfixed.
#[test]
fn an_answer_without_a_live_row_is_not_fixed() {
    let kind = plan::Kind::Extracted("一行だけ".into());
    assert!(publish::rows_for(&kind, "Two\nlines").is_empty());
    assert!(!publish::rows_for(&kind, "Only one line").is_empty());
}
