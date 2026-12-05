use super::*;
use crate::detect::Game;
use std::time::{Duration, Instant};

struct Fixture {
    _home: crate::test_home::TestHome,
    game: Game,
    copy: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let home = crate::test_home::TestHome::new();
        let path = home.path();
        std::fs::create_dir(path.join("js")).unwrap();
        std::fs::create_dir(path.join("data")).unwrap();
        std::fs::write(path.join("js/rmmz_core.js"), "// synthetic MZ").unwrap();
        std::fs::write(path.join("data/System.json"), "{}").unwrap();
        let game = Game::detect(&path.to_string_lossy()).unwrap();
        let copy = workdir::prepare_with_mode(
            &game,
            "English",
            "English",
            workdir::CopyMode::Reuse,
            &mut |_| {},
        )
        .unwrap();
        Self {
            _home: home,
            game,
            copy,
        }
    }

    fn launch(&self, app: &mut App) {
        let path = self.game.path.clone();
        let feed = self.copy.join(observe::FEED_FILE);
        let capture = observe::Capture::start(&self.game, &self.copy).unwrap();
        let session = observe::start_session(
            &feed,
            &self.copy.join("test-coverage"),
            "Japanese",
            "English",
            0,
            |_| {},
        )
        .unwrap();
        app.running.push(Running {
            game: "Synthetic".into(),
            path: path.clone(),
            process: FollowedGame {
                copy: self.copy.clone(),
                pid: 0,
                live: None,
                stop: Default::default(),
                thread: std::thread::current(),
            },
        });
        app.start_watch(
            path,
            WatchLaunch {
                auto_fix: true,
                game_key: cache::game_key(&self.game.path).ok(),
                capture,
                session: Ok(session),
                src: "Japanese".into(),
                tgt: "English".into(),
            },
        );
    }

    fn playing(&self, app: &App) -> bool {
        app.auto_fix_for(&self.game.path)
            .is_some_and(Session::playing)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.copy).unwrap();
    }
}

fn settle(app: &mut App) {
    let ctx = egui::Context::default();
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        app.pump(&ctx);
        if app.auto_fix_io.is_none() && app.copy_work.is_empty() {
            return;
        }
        assert!(Instant::now() < deadline, "Auto fix work did not finish");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn a_start_during_a_batch_waits_for_pending_close_or_end() {
    let game = Fixture::new();
    for end in [false, true] {
        let mut app = App::default();
        game.launch(&mut app);
        settle(&mut app);
        assert!(game.playing(&app));
        app.auto_fix.as_mut().unwrap().session.running = true;

        if end {
            app.end_auto_fix();
            app.start_auto_fix();
        } else {
            app.stop_watch();
            app.running.clear();
            game.launch(&mut app);
        }
        assert!(
            app.auto_fix_io.is_none(),
            "the old batch still owns its session"
        );

        app.auto_fix.as_mut().unwrap().session.running = false;
        settle(&mut app);
        assert!(
            game.playing(&app),
            "the relaunched game must have Auto fix after pending close or end"
        );
        app.stop_watch();
        settle(&mut app);
    }
}

#[test]
fn turning_auto_fix_off_cancels_a_restart_queued_behind_a_batch() {
    let game = Fixture::new();
    let mut app = App::default();
    let mut session = Session::resume(
        &game.game,
        &game.copy,
        ("Japanese", "English"),
        false,
        &mut |_| {},
    );
    session.running = true;
    app.auto_fix = Some(AutoFixState { session });
    game.launch(&mut app);
    assert!(
        app.auto_fix_io.is_none(),
        "attaching must wait for the batch"
    );

    let key = cache::game_key(&game.game.path).unwrap();
    app.cfg
        .playing
        .games
        .get_or_insert_default()
        .entry(key)
        .or_default()
        .auto_fix = Some(false);
    app.auto_fix_changed(&game.game.path, false);
    app.auto_fix.as_mut().unwrap().session.running = false;
    settle(&mut app);
    assert!(app.watch.is_some());
    assert!(
        app.auto_fix.is_none(),
        "turning Auto fix off must leave the monitor running without Auto fix"
    );
    app.stop_watch();
    settle(&mut app);
}

#[test]
fn a_replacement_watch_can_close_without_losing_the_old_sessions_close() {
    let first = Fixture::new();
    let second = Fixture::new();
    let mut app = App::default();
    first.launch(&mut app);
    settle(&mut app);
    assert!(first.playing(&app));
    app.auto_fix.as_mut().unwrap().session.running = true;

    app.stop_watch();
    second.launch(&mut app);
    app.stop_watch();
    app.running.clear();
    app.auto_fix.as_mut().unwrap().session.running = false;
    settle(&mut app);

    assert!(app.auto_fix.is_none());
    assert!(!first.copy.join(crate::game_store::EVENTS_FILE).exists());
}

#[test]
fn disabling_the_old_game_leaves_the_replacement_watchs_restart_queued() {
    let first = Fixture::new();
    let second = Fixture::new();
    let mut app = App::default();
    first.launch(&mut app);
    settle(&mut app);
    assert!(first.playing(&app));
    app.auto_fix.as_mut().unwrap().session.running = true;

    app.stop_watch();
    second.launch(&mut app);
    app.auto_fix_changed(&first.game.path, false);
    app.auto_fix.as_mut().unwrap().session.running = false;
    settle(&mut app);

    assert!(second.playing(&app));
    assert!(!first.copy.join(crate::game_store::EVENTS_FILE).exists());
    app.stop_watch();
    settle(&mut app);
}

#[test]
fn closing_the_game_still_ends_watching() {
    let fixture = Fixture::new();
    let mut app = App::default();
    fixture.launch(&mut app);
    settle(&mut app);
    assert!(app.watch.is_some());
    assert_eq!(app.running.len(), 1);
    app.boot_report(
        &fixture.game.path,
        crate::runner::BootReport::default(),
        true,
    );
    assert!(app.watch.is_none());
    assert!(app.running.is_empty());
    settle(&mut app);
}
