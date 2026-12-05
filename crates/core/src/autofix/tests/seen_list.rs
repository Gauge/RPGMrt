//! The seen list: saved as lines are queued, kept through Stop and a restart,
//! and each failed line gets exactly one more try.

use super::super::seen::{FileStore, SeenList, SeenStore, Stretch};
use super::super::*;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "rpgt-seen-{name}-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn list(path: &Path) -> SeenList {
    SeenList::open(FileStore::at(path.to_owned())).unwrap()
}

fn line(text: &str, seen: bool) -> Item {
    Item {
        text: text.into(),
        source: None,
        runtime_only: false,
        seen,
        shown: None,
    }
}

fn session(dir: &Path) -> Session {
    Session::over(
        dir.join("game"),
        &dir.join("copy"),
        list(&dir.join("seen.json")),
    )
}

/// Queue lines the way a play session's absorb does, and save them.
fn queue(session: &mut Session, items: &[Item]) {
    let now = Instant::now() - BATCH_WAIT;
    for item in items {
        session.queue.offer(item.clone(), now);
    }
    session.record_added(&mut |line| panic!("{line}"));
}

fn result(fixed: &[&str], failed: &[&str], not_needed: &[&str]) -> BatchResult {
    let texts = |lines: &[&str]| lines.iter().map(|text| text.to_string()).collect();
    BatchResult {
        fixed: texts(fixed),
        failed: texts(failed),
        not_needed: texts(not_needed),
        ..BatchResult::default()
    }
}

#[test]
fn the_seen_list_survives_a_crash() {
    let dir = scratch("crash");
    let mut first = session(&dir);
    let drawn = Item {
        text: "drawn".into(),
        source: Some("extracted".into()),
        runtime_only: false,
        seen: true,
        shown: None,
    };
    let plugin = Item {
        text: "plugin".into(),
        source: None,
        runtime_only: true,
        seen: true,
        shown: None,
    };
    queue(&mut first, &[line("area", false), drawn, plugin]);
    // The process dies here: no end, no Stop, nothing else written.
    std::mem::forget(first);

    let path = dir.join("seen.json");
    let file: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(file["v"], 1);
    let mappings: Vec<_> = file["lines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|line| {
            (
                line["text"].as_str().unwrap().to_owned(),
                line["mapping"].as_str().unwrap().to_owned(),
                line["seen"].as_bool().unwrap(),
                line["tries"].as_u64().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        mappings,
        [
            ("area".to_owned(), "extracted".to_owned(), false, 0),
            ("drawn".to_owned(), "pattern".to_owned(), true, 0),
            ("plugin".to_owned(), "runtime-only".to_owned(), true, 0),
        ]
    );

    // The next start reads them back and puts them first.
    let mut next = session(&dir);
    assert_eq!(next.seen.len(), 3);
    assert_eq!(next.queue.counts().queued, 3);
    assert!(next.ready(Instant::now()), "lines from before need no wait");
    let batch: Vec<_> = next
        .queue
        .take_batch()
        .into_iter()
        .map(|item| item.text)
        .collect();
    assert_eq!(batch.len(), 3);
    assert!(batch[..2].contains(&"drawn".to_owned()) && batch[..2].contains(&"plugin".to_owned()));
    let restored = next
        .seen
        .entries()
        .iter()
        .find(|entry| entry.text == "drawn")
        .unwrap();
    assert_eq!(restored.source.as_deref(), Some("extracted"));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn entries_leave_only_when_on_screen_or_not_needed() {
    let dir = scratch("leave");
    let mut session = session(&dir);
    queue(
        &mut session,
        &[
            line("fixed", true),
            line("not needed", true),
            line("failed", true),
            line("unsent", true),
        ],
    );
    session.queue.take_batch();
    session.running = true;
    let dropped = session
        .finish_batch(&result(&["fixed"], &["failed"], &["not needed"]))
        .unwrap();
    assert!(dropped.is_empty());
    let left: Vec<_> = list(&dir.join("seen.json"))
        .entries()
        .iter()
        .map(|entry| (entry.text.clone(), entry.tries))
        .collect();
    assert_eq!(left, [("failed".to_owned(), 1), ("unsent".to_owned(), 0)]);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn stop_lets_the_batch_in_flight_finish_and_asks_for_nothing_more() {
    let dir = scratch("stop");
    let mut session = session(&dir);
    let lines: Vec<_> = (0..12).map(|n| line(&format!("line {n}"), true)).collect();
    queue(&mut session, &lines);
    let batch = session.queue.take_batch();
    assert_eq!(batch.len(), Shape::default().lines);
    session.running = true;

    session.stop(&mut |line| panic!("{line}"));
    assert!(session.stopped && session.has_lines());
    let stopped = session.progress(Instant::now());
    assert!(stopped.stopped);
    assert_eq!((stopped.done, stopped.total), (0, 12));

    // The batch out comes back after Stop and is recorded like any other.
    let fixed: Vec<_> = batch.iter().map(|item| item.text.as_str()).collect();
    session.finish_batch(&result(&fixed, &[], &[])).unwrap();
    assert!(!session.running);
    assert_eq!(list(&dir.join("seen.json")).len(), 4);
    let after = session.progress(Instant::now());
    assert_eq!((after.done, after.total, after.left), (8, 12, 4));
    assert!(after.stopped, "the card stays stopped");

    // Stopped: no new requests, though the monitor keeps adding lines.
    assert!(!session.ready(Instant::now() + Duration::from_secs(60)));
    queue(&mut session, &[line("seen while stopped", true)]);
    assert_eq!(session.queue.counts().queued, 5);
    assert_eq!(list(&dir.join("seen.json")).len(), 5);
    assert_eq!(
        session.progress(Instant::now()).total,
        12,
        "the stopped card does not move"
    );
    assert!(!session.ready(Instant::now() + Duration::from_secs(60)));

    session.resume_work();
    assert!(session.ready(Instant::now()));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn continue_after_a_restart_picks_up_where_it_stopped() {
    let dir = scratch("continue");
    let mut first = session(&dir);
    let lines: Vec<_> = (0..10).map(|n| line(&format!("line {n}"), true)).collect();
    queue(&mut first, &lines);
    let batch = first.queue.take_batch();
    first.running = true;
    let fixed: Vec<_> = batch
        .iter()
        .take(6)
        .map(|item| item.text.as_str())
        .collect();
    first.finish_batch(&result(&fixed, &[], &[])).unwrap();
    first.stop(&mut |line| panic!("{line}"));
    let summary = first.end(false, &mut |line| panic!("{line}"));
    assert_eq!(summary.left, 4);
    assert!(!summary.finished);

    // RPGT restarts: the page reads the count and the paused stretch.
    let path = dir.join("seen.json");
    let stretch = FileStore::at(path.clone()).load().unwrap().stretch;
    assert_eq!(stretch, Some(Stretch { done: 8, total: 10 }));

    // Continue: the session starts from the list and carries the count on.
    let mut next = session(&dir);
    let progress = next.progress(Instant::now());
    assert_eq!((progress.done, progress.total, progress.left), (8, 12, 4));
    assert!(progress.finishing && !progress.stopped);
    assert!(next.ready(Instant::now()));
    let batch = next.queue.take_batch();
    assert_eq!(batch.len(), 4);
    next.running = true;
    let fixed: Vec<_> = batch.iter().map(|item| item.text.as_str()).collect();
    next.finish_batch(&result(&fixed, &[], &[])).unwrap();
    assert!(!next.has_lines());
    let summary = next.end(false, &mut |line| panic!("{line}"));
    assert!(summary.finished, "finished with the game closed");
    assert_eq!(summary.left, 0);
    assert!(!path.exists(), "an empty list leaves no file");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_failed_line_gets_one_more_try_then_leaves() {
    let dir = scratch("retry");
    let mut first = session(&dir);
    queue(&mut first, &[line("hard", true), line("easy", true)]);
    first.queue.take_batch();
    first.running = true;
    assert!(first
        .finish_batch(&result(&["easy"], &["hard"], &[]))
        .unwrap()
        .is_empty());
    // Not asked again in the same session.
    assert!(!first.queue.offer(line("hard", true), Instant::now()));
    assert_eq!(first.queue.counts().queued, 0);
    first.end(false, &mut |_| {});

    // The next session asks it once more; a second failure drops it.
    let mut next = session(&dir);
    assert_eq!(next.queue.counts().queued, 1);
    next.queue.take_batch();
    next.running = true;
    let dropped = next.finish_batch(&result(&[], &["hard"], &[])).unwrap();
    assert_eq!(dropped, ["hard"]);
    assert_eq!(next.seen.len(), 0);
    let summary = next.end(false, &mut |_| {});
    assert_eq!(summary.dropped, ["hard"]);
    assert_eq!(summary.couldnt, ["hard"]);

    // A model switch is the other second chance, in the same session.
    let mut third = session(&dir);
    queue(&mut third, &[line("again", true)]);
    third.queue.take_batch();
    third.running = true;
    third.finish_batch(&result(&[], &["again"], &[])).unwrap();
    assert_eq!(third.queue.counts().queued, 0);
    assert_eq!(third.retry_failed(), 1);
    assert_eq!(third.queue.counts().queued, 1);
    assert_eq!(third.queue.counts().couldnt, 0, "it is not counted twice");
    assert_eq!(third.retry_failed(), 0, "already waiting");
    third.queue.take_batch();
    third.running = true;
    assert_eq!(
        third.finish_batch(&result(&[], &["again"], &[])).unwrap(),
        ["again"]
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn forget_empties_the_list_and_the_queue() {
    let dir = scratch("forget");
    let mut session = session(&dir);
    queue(&mut session, &[line("one", true), line("two", false)]);
    session.stop(&mut |_| {});
    session.forget().unwrap();
    assert_eq!(session.queue.counts().queued, 0);
    assert!(!session.has_lines());
    assert!(!dir.join("seen.json").exists());
    // Seen again later, it is queued again.
    queue(&mut session, &[line("one", true)]);
    assert_eq!(session.queue.counts().queued, 1);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn the_card_says_where_the_lines_come_from_and_how_long_is_left() {
    let mut session = Session::preview(PathBuf::from("/games/x"), 28, 12, 0);
    session.preview_state(
        false,
        false,
        (0, 0, 0),
        Duration::from_secs(48),
        &[Area::Map(3), Area::Scene("Scene_Item".into())],
    );
    let progress = session.progress(Instant::now());
    assert_eq!((progress.done, progress.total), (12, 40));
    let section = progress.sections.current.as_ref().unwrap();
    assert_eq!(section.time_left.map(|time| time.as_secs()), Some(112));
    let screen = progress.sections.get(pipeline::Section::OnScreen).unwrap();
    assert_eq!((screen.done, screen.total, screen.queued), (12, 40, 28));
    assert!(!progress.finishing);
}

#[test]
fn queued_and_failed_lines_land_in_their_section_or_screen() {
    use crate::pipeline::{Section, SectionRank};
    struct EmptyAssets;
    impl crate::engine::AssetIndex for EmptyAssets {
        fn is_asset(&self, _value: &str) -> bool {
            false
        }
    }
    static EMPTY: EmptyAssets = EmptyAssets;
    let game_dir = crate::platform::tests::TestDir::new();
    let mut ex = crate::extract::Extraction::new(&EMPTY);
    ex.sections
        .insert("MenuLabel".into(), SectionRank::base(Section::Menus));
    ex.sections
        .insert("HeroLine".into(), SectionRank::base(Section::Story));
    ex.sections
        .insert("VillainLine".into(), SectionRank::base(Section::Story));
    ex.sections
        .insert("OtherLine".into(), SectionRank::base(Section::Other));
    let mut session = Session::preview(game_dir.0.clone(), 0, 0, 0);
    session.scan.seed_for_test(ex);

    let now = Instant::now();
    session.queue.offer(area_item("MenuLabel".into()), now);
    session.queue.offer(area_item("HeroLine".into()), now);
    session.queue.offer(line("RuntimeHud", true), now);
    session.queue.couldnt.push("VillainLine".into());
    session.queue.couldnt.push("RuntimeFail".into());

    let progress = session.progress(now);
    let menus = progress.sections.get(Section::Menus).unwrap();
    let story = progress.sections.get(Section::Story).unwrap();
    let other = progress.sections.get(Section::Other).unwrap();
    let screen = progress.sections.get(Section::OnScreen).unwrap();
    assert_eq!((menus.queued, menus.failed), (1, 0));
    assert_eq!((story.queued, story.failed), (1, 1));
    assert_eq!((other.queued, other.failed), (0, 0));
    assert_eq!((screen.queued, screen.failed), (1, 1));
}

/// A store that takes a while to write, like a large translation file.
struct Slow {
    inner: FileStore,
    delay: std::time::Duration,
}

impl SeenStore for Slow {
    fn load(&self) -> Result<seen::SeenRecord> {
        self.inner.load()
    }

    fn save(&mut self, record: &seen::SeenRecord) -> Result<()> {
        std::thread::sleep(self.delay);
        self.inner.save(record)
    }
}

#[test]
fn saves_run_off_the_caller_and_the_last_one_lands() {
    let dir = scratch("background");
    let path = dir.join("seen.json");
    let slow = Slow {
        inner: FileStore::at(path.clone()),
        delay: std::time::Duration::from_millis(300),
    };
    let mut list = SeenList::open(seen::Background::new(Box::new(slow))).unwrap();
    let start = Instant::now();
    for n in 0..5 {
        list.add(&[line(&format!("line {n}"), true)]).unwrap();
    }
    assert!(
        start.elapsed() < std::time::Duration::from_millis(250),
        "the caller waited for the writes: {:?}",
        start.elapsed()
    );
    drop(list);
    // Queued saves collapse; the one on disk is the last.
    let on_disk = FileStore::at(path).load().unwrap();
    assert_eq!(on_disk.entries.len(), 5);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_failed_last_background_save_is_reported_in_activity() {
    struct Failing;

    impl SeenStore for Failing {
        fn load(&self) -> Result<seen::SeenRecord> {
            Ok(seen::SeenRecord::default())
        }

        fn save(&mut self, _: &seen::SeenRecord) -> Result<()> {
            anyhow::bail!("fixture could not write the queue")
        }
    }

    crate::activity::with_test_session(|activity| {
        let mut store = seen::Background::new(Box::new(Failing));
        store.save(&seen::SeenRecord::default()).unwrap();
        drop(store);

        assert!(activity
            .query(&crate::activity::Filter::default())
            .iter()
            .any(|event| {
                event
                    .to_string()
                    .contains("could not save the seen list: fixture could not write the queue")
            }));
    });
}
