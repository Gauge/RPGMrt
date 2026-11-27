use super::jobs::refresh_after_translate;
use super::library_panel::row;
use super::*;
use crate::library::Status;

fn entry(name: &str, status: Status) -> Entry {
    Entry {
        path: PathBuf::from(format!("/games/{name}")),
        name: name.into(),
        engine: "MZ".into(),
        title: name.to_owned(),
        progress: None,
        source: Some("Japanese".into()),
        target: "English".into(),
        supported: true,
        note: String::new(),
        status,
        copy: None,
        is_copy: false,
        started: false,
        last_started: None,
        package_nw: false,
    }
}

#[test]
fn clear_cache_refuses_an_undetected_game() {
    let game = std::env::temp_dir().join(format!("rpgmrt-clear-source-{}", std::process::id()));
    std::fs::create_dir(&game).unwrap();
    let mut app = App::default();
    let mut row = entry("Undetected fixture", Status::NeedTranslate);
    row.path = game.clone();
    app.entries = vec![row];
    app.selected = Some(0);
    app.source = "auto".to_string();
    app.confirm_clear = true;

    app.clear_cache();

    assert!(!app.busy());
    assert!(!app.confirm_clear);
    assert!(matches!(&app.error, Some((detail, JobKind::ClearCache))
        if detail == flow::SOURCE_NOT_DETECTED));
    std::fs::remove_dir(game).unwrap();
}

fn rows(entries: &[Entry], selected: Option<usize>) -> (egui::Context, Vec<egui::Pos2>) {
    let ctx = egui::Context::default();
    let mut pick = None;
    let out = ctx.run(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1000.0, 800.0),
            )),
            ..Default::default()
        },
        |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                for (i, e) in entries.iter().enumerate() {
                    row(ui, i, e, selected, &mut pick);
                }
            });
        },
    );
    let mut labels: Vec<egui::Pos2> = out
        .shapes
        .iter()
        .filter_map(|c| match &c.shape {
            egui::Shape::Text(t) if entries.iter().any(|e| e.title == t.galley.text()) => {
                Some(t.pos)
            }
            _ => None,
        })
        .collect();
    labels.sort_by(|a, b| a.y.total_cmp(&b.y));
    (ctx, labels)
}

/// Every text egui drew, in one string, for assertions about what a panel says.
fn said(out: &egui::FullOutput) -> String {
    let mut all = String::new();
    for c in &out.shapes {
        if let egui::Shape::Text(t) = &c.shape {
            all.push_str(t.galley.text());
            all.push(' ');
        }
    }
    all
}
/// The vertical line egui painted between the library and the tabs, in x
/// order — the thing the user sees as the divider.
fn divider_xs(out: &egui::FullOutput) -> Vec<i32> {
    let mut xs: Vec<i32> = out
        .shapes
        .iter()
        .filter_map(|s| match &s.shape {
            egui::Shape::LineSegment { points, .. }
                if (points[0].x - points[1].x).abs() < 0.01 && points[0].x > 50.0 =>
            {
                Some(points[0].x as i32)
            }
            _ => None,
        })
        .collect();
    xs.sort();
    xs.dedup();
    xs
}

/// A resizable `SidePanel` takes its width from its content, so a widget that
/// sizes itself from `available_width()` feeds the panel's width back into
/// itself: the panel grew (or shrank) a pixel every repaint, which on screen
/// is the divider sliding right as the mouse moves, because mouse motion is
/// what causes a repaint. Repaint the real panel with the pointer in five
/// places and require the divider to stay put, then drag it and require it to
/// stay where it was dropped.
#[test]
fn the_library_divider_stays_where_the_mouse_left_it() {
    let ctx = egui::Context::default();
    let mut app = App {
        // A long path is the case that used to run away: the field wanted
        // `available_width() - 34` and the button next to it tipped the row over.
        filter: "a long search query".into(),
        entries: vec![
            entry("TranslatedGame — 既訳", Status::Translated),
            entry("Sample Title C — サンプルC", Status::NeedTranslate),
        ],
        ..App::default()
    };

    let repaint = |app: &mut App, events: Vec<egui::Event>| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 900.0),
            )),
            events,
            ..Default::default()
        };
        let entries = app.entries.clone();
        let selected = app.selected;
        let out = ctx.run(input, |c| {
            egui::SidePanel::left("library")
                .default_width(330.0)
                .show(c, |ui| {
                    let _ = app.library_panel(ui, &entries, selected);
                });
            egui::CentralPanel::default().show(c, |ui| app.game_tab(ui));
        });
        divider_xs(&out)
    };
    let moved = |x: f32, y: f32| vec![egui::Event::PointerMoved(egui::pos2(x, y))];

    let first = repaint(&mut app, moved(10.0, 10.0));
    assert_eq!(first.len(), 1, "one divider, found {first:?}");
    let at = first[0];
    assert!(
        (329..=331).contains(&at),
        "the panel did not open at its default width: {at}"
    );
    for (x, y) in [
        (120.0, 200.0),
        (330.0, 400.0),
        (900.0, 400.0),
        (120.0, 205.0),
        (1270.0, 500.0),
    ] {
        let now = repaint(&mut app, moved(x, y));
        assert_eq!(
            now,
            vec![at],
            "moving the mouse to ({x}, {y}) walked the divider from {at} to {now:?}"
        );
    }

    // Dragging is still allowed — it just has to stay where it is let go.
    let press = |x: f32, pressed: bool| {
        vec![egui::Event::PointerButton {
            pos: egui::pos2(x, 400.0),
            pressed,
            button: egui::PointerButton::Primary,
            modifiers: Default::default(),
        }]
    };
    repaint(&mut app, moved(330.0, 400.0));
    repaint(&mut app, press(330.0, true));
    for x in [350.0, 380.0, 410.0] {
        repaint(&mut app, moved(x, 400.0));
    }
    repaint(&mut app, press(410.0, false));
    let dropped = repaint(&mut app, moved(410.0, 400.0));
    assert!(
        dropped[0] > at + 30,
        "the drag did not resize the panel: {dropped:?}"
    );
    for _ in 0..3 {
        let later = repaint(&mut app, moved(410.0, 400.0));
        assert_eq!(
            later, dropped,
            "the panel crept after the drag was released"
        );
    }
}

/// The value a stats tile shows. Each tile paints its number, then its label
/// under the number, so the value is the last text above the label that starts
/// in the same column.
fn tile_value(out: &egui::FullOutput, label: &str) -> String {
    let tiles: Vec<_> = out
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            egui::Shape::Text(text) => Some((
                text.pos,
                text.galley.rect.size(),
                text.galley.text().to_owned(),
            )),
            _ => None,
        })
        .collect();
    let at = tiles
        .iter()
        .position(|(_, _, text)| text == label)
        .unwrap_or_else(|| panic!("{label:?} is missing from {}", said(out)));
    let (here, _, _) = tiles[at].clone();
    tiles[..at]
        .iter()
        .rev()
        .find_map(|(pos, size, value)| {
            (pos.x < here.x + 4.0
                && pos.x + size.x > here.x
                && pos.y + size.y <= here.y + 1.0
                && here.y - (pos.y + size.y) < 40.0)
                .then(|| value.clone())
        })
        .unwrap_or_else(|| panic!("no value above the {label:?} tile"))
}

/// The strip's last two tiles are Auto fixed and Queued. Queued is the
/// live Auto fix queue and nothing at all when no session is running, and the
/// Auto fixed hover splits this session out of the game's lifetime total.
#[test]
fn the_game_tiles_are_auto_fixed_and_queued() {
    let mut app = App {
        entries: vec![entry("Tiles fixture", Status::NeedTranslate)],
        selected: Some(0),
        ..App::default()
    };
    app.read_settings();
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let draw = |app: &mut App| ctx.run(screen(), |ctx| app.draw(ctx));
    let path = app.entries[0].path.clone();

    // Idle: no session, so nothing queued and nothing claimed.
    let out = draw(&mut app);
    assert_eq!(tile_value(&out, "Queued"), "0");
    assert_eq!(tile_value(&out, "Auto fixed"), "0");

    // Playing with Auto fix on: the queue the player is filling is the number.
    app.auto_fix = Some(AutoFixState {
        session: crate::autofix::Session::preview(path.clone(), 12, 9, 1),
    });
    let out = draw(&mut app);
    assert_eq!(tile_value(&out, "Queued"), "12");
    // No Auto fix panel while playing; the tiles carry the numbers.
    let labels = said(&out);
    assert!(
        !labels.contains("12 queued") && !labels.contains("1 couldn't"),
        "the Auto fix panel is still on the page: {labels}"
    );

    // The session ended: its lines are history, not a queue.
    app.auto_fix = None;
    app.auto_fix_last.insert(
        path.clone(),
        crate::autofix::Summary {
            fixed: 9,
            couldnt: vec!["preview failed 0".into(), "preview failed 1".into()],
            left: 0,
        },
    );
    let out = draw(&mut app);
    assert_eq!(tile_value(&out, "Queued"), "0");
    assert_eq!(tile_value(&out, "Auto fixed"), "0");
    // No "Last session" panel after the game closes either.
    let labels = said(&out);
    assert!(
        !labels.contains("Last session") && !labels.contains("preview failed"),
        "the last-session panel is still on the page: {labels}"
    );

    // Hovering Auto fixed says how much of the total this session did. The
    // fixture's folder does not exist, so the total it can read is none.
    let hover = |app: &mut App, at: egui::Pos2, at_time: f64| {
        let _ = ctx.run(
            egui::RawInput {
                time: Some(at_time),
                events: vec![egui::Event::PointerMoved(at)],
                ..screen()
            },
            |ctx| app.draw(ctx),
        );
        ctx.run(
            egui::RawInput {
                time: Some(at_time + 1.0),
                events: Vec::new(),
                ..screen()
            },
            |ctx| app.draw(ctx),
        )
    };
    let labels = said(&hover(&mut app, text_center(&out, "Auto fixed"), 1.0));
    assert!(
        labels.contains("This session: 9 fixed, 2 couldn't · Total: 0"),
        "the Auto fixed tile said nothing about its session: {labels}"
    );
}

/// With no session panel, a session's end is one Activity entry that
/// lists every line Auto fix couldn't translate.
#[test]
fn an_auto_fix_session_ends_with_its_failed_lines_in_activity() {
    crate::activity::with_test_session(|log| {
        let mut app = App {
            entries: vec![entry("Session fixture", Status::NeedTranslate)],
            selected: Some(0),
            ..App::default()
        };
        let path = app.entries[0].path.clone();
        app.auto_fix = Some(AutoFixState {
            session: crate::autofix::Session::preview(path.clone(), 0, 27, 2),
        });
        app.end_auto_fix();
        let rows = log.query(&crate::activity::Filter {
            category: None,
            game: Some(&path),
            text: "Auto fix session ended",
        });
        assert_eq!(rows.len(), 1, "one entry per session");
        let text = rows[0].kind.to_string();
        assert!(
            text.contains("27 fixed · 2 couldn't")
                && text.contains("preview failed 0")
                && text.contains("preview failed 1"),
            "{text}"
        );
        assert_eq!(app.auto_fix_last[&path].couldnt.len(), 2);
    });
}

/// The launching panel is gone, so the Play button says which part of the
/// start it is in — and keeps its width doing it, because the row must not move
/// while a game starts.
#[test]
fn the_play_button_says_how_the_game_is_starting() {
    let mut app = App {
        entries: vec![entry("Start fixture", Status::NeedTranslate)],
        selected: Some(0),
        ..App::default()
    };
    app.read_settings();
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let draw = |app: &mut App| ctx.run(screen(), |ctx| app.draw(ctx));
    let (tx, messages) = channel();
    let path = app.entries[0].path.clone();
    app.launch_jobs.insert(
        path.clone(),
        GameJob {
            kind: JobKind::Launch,
            ctl: Ctl::default(),
            started: std::time::Instant::now(),
            progress: progress::RunProgress::default(),
            diagnostic: None,
            messages,
        },
    );
    // The control that follows the two buttons: if the button grew with its
    // words, this one moved.
    let edge = |out: &egui::FullOutput| text_center(out, "Auto fix");
    // The job's own controller, shared with the job by reference.
    let ctl = app.launch_jobs[&path].ctl.clone();

    // A working copy to refresh, with nothing counted yet.
    ctl.stage(flow::PREPARING_COPY);
    let out = draw(&mut app);
    assert!(said(&out).contains("Copying…"), "{}", said(&out));
    let untouched = edge(&out);

    // Building it, and the pipeline is counting.
    ctl.set_progress(42, 100);
    let out = draw(&mut app);
    assert!(said(&out).contains("Copying… 42%"), "{}", said(&out));
    assert_eq!(edge(&out), untouched, "the action row moved mid-launch");
    // The widest number there is: egui paints the shortened string when the
    // label does not fit, so "100%" on screen means the whole percent fitted.
    ctl.set_progress(100, 100);
    let out = draw(&mut app);
    assert!(
        said(&out).contains("Copying… 100%"),
        "the button cut the percentage: {}",
        said(&out)
    );
    assert_eq!(edge(&out), untouched, "the action row moved mid-launch");
    // The copy is ready and the game itself is coming up.
    ctl.stage(flow::STARTING_GAME);
    let out = draw(&mut app);
    let labels = said(&out);
    assert!(labels.contains("Starting…"), "{labels}");
    assert_eq!(edge(&out), untouched, "the action row moved mid-launch");
    // The panel that used to report the launch stage and elapsed time is gone.
    // (The status bar still names the job, which is not a panel.)
    assert!(
        !labels.contains("Launching ·"),
        "the launching panel is still on the page: {labels}"
    );
    drop(tx);
}

/// The percentage is the whole point of the preparing label, so it must never
/// be the part the button cuts: "Preparing copy… 100%" measured 134.4 px in the
/// app font against the 122 px the button leaves its text, so a reviewer read
/// "Preparing copy… 4…" off the launch screenshot. Measured the way the
/// button measures — the installed theme, the button's own text style, the
/// button's own padding — over every state the label can take, including the
/// three-digit hundred.
#[test]
fn the_play_button_never_cuts_the_percentage() {
    use super::game_page::{launch_label, PLAY_WIDTH};
    let snapshot = |stage: &str, done, total| pipeline::Snapshot {
        stage: stage.into(),
        done,
        total,
        ..Default::default()
    };
    let labels = [
        launch_label(&snapshot(flow::PREPARING_COPY, 0, 0)),
        launch_label(&snapshot(flow::PREPARING_COPY, 1, 3)),
        launch_label(&snapshot("writing data", 999, 1000)),
        launch_label(&snapshot(flow::PREPARING_COPY, 100, 100)),
        launch_label(&snapshot(flow::STARTING_GAME, 100, 100)),
    ];
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let budget = PLAY_WIDTH - 2.0 * ctx.style().spacing.button_padding.x;
    let _ = ctx.run(screen(), |ctx| {
        egui::Area::new(egui::Id::new("labels")).show(ctx, |ui| {
            for label in &labels {
                let text: egui::WidgetText = egui::RichText::new(label.as_str()).strong().into();
                let job = text.into_layout_job(
                    ui.style(),
                    egui::FontSelection::Style(egui::TextStyle::Button),
                    egui::Align::Center,
                );
                let width = ui.fonts(|f| f.layout_job(job)).size().x;
                assert!(
                    width <= budget,
                    "{label:?} needs {width:.1} px and the Play button leaves {budget:.1} px \
                     of text at its fixed {PLAY_WIDTH:.0} px"
                );
            }
        });
    });
}

/// The words themselves, including the phase names the pipeline reports under
/// their own titles on the bar a full inject uses.
#[test]
fn the_play_button_words_each_phase_of_a_launch() {
    use super::game_page::launch_label;
    let snapshot = |stage: &str, done, total| pipeline::Snapshot {
        stage: stage.into(),
        done,
        total,
        ..Default::default()
    };
    assert_eq!(
        launch_label(&snapshot(flow::PREPARING_COPY, 0, 0)),
        "Copying…"
    );
    assert_eq!(
        launch_label(&snapshot(flow::PREPARING_COPY, 31, 100)),
        "Copying… 31%"
    );
    assert_eq!(
        launch_label(&snapshot("writing data", 1, 4)),
        "Copying… 25%",
        "an inject phase is still preparing the copy"
    );
    assert_eq!(
        launch_label(&snapshot(flow::STARTING_GAME, 3, 4)),
        "Starting…"
    );
}

#[test]
fn game_tiles_and_clear_confirmation_stay_with_the_current_state() {
    let ctx = egui::Context::default();
    let a = entry("First", Status::NeedTranslate);
    let b = entry("Second", Status::NeedTranslate);
    let mut app = App {
        source: "Japanese".into(),
        target: "English".into(),
        entries: vec![a.clone(), b],
        selected: Some(1),
        scan: Some(ScanInfo {
            path: a.path.clone(),
            source: Some("Japanese".into()),
            target: "English".into(),
            unique: 98_765,
            pending: 98_765,
            ..ScanInfo::default()
        }),
        ..App::default()
    };
    let draw = |app: &mut App| {
        ctx.run(screen(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.game_tab(ui));
        })
    };
    // A distinctive count: paths drawn on the page may contain short digit runs.
    assert!(!said(&draw(&mut app)).contains("98,765"));
    app.selected = Some(0);
    assert!(said(&draw(&mut app)).contains("98,765"));
    app.confirm_clear = true;
    app.job = Some(JobKind::Scan);
    app.clear_cache();
    assert!(
        app.confirm_clear && app.scan.is_some(),
        "a busy clear changed state"
    );
}

#[test]
fn post_inject_refresh_logs_errors_and_honors_cancellation() {
    let (tx, rx) = channel();
    let cfg = config::defaults();
    let mut game = crate::detect::Game {
        path: std::env::temp_dir().join(format!("rpgmrt-no-fixture-{}", std::process::id())),
        engine: "unknown".into(),
        exe: None,
        title: String::new(),
        js_base: "js".into(),
        data_base: "data".into(),
    };
    let mut messages = Vec::new();
    let ctl = Ctl::silent();
    refresh_after_translate(
        &game,
        &cfg,
        &tx,
        &mut |m| messages.push(m.to_string()),
        &ctl,
    );
    assert!(messages
        .iter()
        .any(|m| m.contains("could not refresh") && m.contains("Unsupported engine")));
    assert!(rx.try_recv().is_err());

    game.engine = "MV".into();
    ctl.cancel_trigger()();
    refresh_after_translate(
        &game,
        &cfg,
        &tx,
        &mut |m| messages.push(m.to_string()),
        &ctl,
    );
    assert!(messages.iter().any(|m| m.contains("scan cancelled")));
    assert!(rx.try_recv().is_err());
}

#[cfg(target_os = "linux")]
#[test]
fn worker_results_refresh_tiles_and_failed_launch_never_starts_a_monitor() {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::time::{Duration, Instant};

    // The worker takes its app directory from the process environment.
    // Set it only in the subprocess so parallel tests never see this home.
    let Ok(root) = std::env::var("RPGMRT_GUI_TEST_ROOT") else {
        let root = std::env::temp_dir().join(format!("rpgmrt-gui-worker-{}", std::process::id()));
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "gui::tests::worker_results_refresh_tiles_and_failed_launch_never_starts_a_monitor",
            ])
            .env("RPGMRT_GUI_TEST_ROOT", &root)
            .env("RPGMRT_HOME", root.join("home"))
            .output()
            .unwrap();
        fs::remove_dir_all(root).unwrap();
        assert!(
            out.status.success(),
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        return;
    };

    let root = PathBuf::from(root);
    let library = root.join("library");
    let game = library.join("Fixture");
    fs::create_dir_all(game.join("data")).unwrap();
    fs::create_dir_all(game.join("js")).unwrap();
    fs::write(game.join("js/rmmz_core.js"), "// MZ").unwrap();
    fs::write(game.join("js/plugins.js"), "var $plugins = [];").unwrap();
    fs::write(game.join("Game.exe"), "MZ stub").unwrap();
    fs::write(
        game.join("data/System.json"),
        r#"{"gameTitle":"テストゲーム"}"#,
    )
    .unwrap();
    config::ensure_dirs().unwrap();
    let mut cache = cache::TranslationCache::new("Japanese", "English").unwrap();
    cache.put("テストゲーム", "Test game");
    cache.flush().unwrap();
    let proton = root.join("Proton-Harness");
    fs::create_dir_all(&proton).unwrap();
    let launcher = proton.join("proton");
    fs::write(&launcher, "#!/missing-interpreter\n").unwrap();
    fs::set_permissions(&launcher, fs::Permissions::from_mode(0o755)).unwrap();

    let mut app = App {
        cfg: Map::from_iter([("library_paths".into(), serde_json::json!([library]))]),
        entries: library::list_dir(&library),
        selected: Some(0),
        source: "Japanese".into(),
        target: "English".into(),
        proton: proton.display().to_string(),
        monitor: true,
        ..App::default()
    };
    let ctx = egui::Context::default();
    let wait = |app: &mut App, done: &dyn Fn(&App) -> bool| {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            app.pump(&ctx);
            if done(app) {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "GUI job timed out: {:?}",
                app.error
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    };

    let source_data = game.join("data/System.json");
    let original = fs::read(&source_data).unwrap();
    let copy = workdir::copy_path_for(&game, &app.target);
    assert!(!copy.exists());
    app.play_selected();
    wait(&mut app, &|app| !app.busy());
    assert!(matches!(&app.error, Some((e, JobKind::Launch)) if e.contains("could not start")));
    assert_eq!(fs::read(copy.join("data/System.json")).unwrap(), original);
    assert_eq!(fs::read(&source_data).unwrap(), original);
    assert!(!copy.join(".rpgmrt-observe-active").exists());

    // An untranslated copy plus usable shared cache entries is still
    // untranslated until this game is recorded for the pair.
    app.entries[0].source = Some("Japanese".into());
    app.entries[0].progress = Some(library::Progress {
        total: 1,
        translated: 1,
        ..Default::default()
    });
    let has_game_button = |app: &mut App, label: &str| {
        ctx.run(screen(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.game_tab(ui));
        })
        .shapes
        .iter()
        .any(|shape| matches!(&shape.shape, egui::Shape::Text(text) if text.galley.text() == label))
    };
    assert!(has_game_button(&mut app, "Translate"));

    app.translate_selected();
    wait(&mut app, &|app| !app.busy());
    assert!(app.error.is_none(), "{:?}", app.error);
    let scan = app
        .scan
        .as_ref()
        .expect("Translate must refresh the selected game's scan");
    assert_eq!(
        (scan.path.as_path(), scan.cached, scan.pending),
        (game.as_path(), 1, 0)
    );
    let translated: Value =
        serde_json::from_slice(&fs::read(copy.join("data/System.json")).unwrap()).unwrap();
    assert_eq!(translated["gameTitle"], "Test game");
    assert!(has_game_button(&mut app, "▶ Play"));

    app.play_selected();
    wait(&mut app, &|app| !app.busy());
    assert!(matches!(&app.error, Some((e, JobKind::Launch)) if e.contains("could not start")));
    assert!(app.watch.is_none() && app.running.is_empty());
    let copy = workdir::copy_path_for(&game, &app.target);
    assert!(!copy.join(".rpgmrt-observe-active").exists());

    // Keep a harness alive for the UI test and let it exit on command.
    fs::write(&launcher, r#"#!/bin/sh
printf '%s\n' '{"v":2,"tick":1,"playtime":67,"src":[{"k":"show_text","t":"Test line"}]}' > rpgmrt-observe.jsonl
for unused in $(seq 50); do
    test ! -f finish-game || exit 0
    sleep 0.2
done
"#).unwrap();
    app.play_selected();
    wait(&mut app, &|app| {
        app.watch.as_ref().is_some_and(|w| {
            w.session
                .collector
                .events
                .load(std::sync::atomic::Ordering::Relaxed)
                > 0
        })
    });
    assert!(app.playing_this());
    // The game is recorded as running before its watch
    // starts, so Auto fix (on for a translated game) starts with the session
    // and keeps the play-events file for it.
    let events = copy.join(crate::engine::mvmz::play_events::EVENTS_FILE);
    assert!(
        app.auto_fix
            .as_ref()
            .is_some_and(|state| state.session.game == game),
        "Auto fix must start when the monitored game launches"
    );
    assert!(events.is_file());
    let out = ctx.run(screen(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| app.game_tab(ui));
    });
    let labels = said(&out);
    assert!(labels.contains("Auto fix"), "{labels}");
    assert!(labels.contains("01:07"), "{labels}");
    // The strip's last two tiles are Auto fixed and Queued. The coverage
    // tile is gone from the page, and the running game's button is Close game
    // rather than a launching panel above the row.
    assert!(
        labels.contains("Auto fixed") && labels.contains("Queued"),
        "{labels}"
    );
    assert!(
        !labels.contains("On-screen coverage") && !labels.contains("Needs attention"),
        "the old tiles are still on the game page: {labels}"
    );
    assert!(has_game_button(&mut app, "■ Close game"), "{labels}");
    assert_eq!(fs::read(&source_data).unwrap(), original);
    let mut cache = cache::TranslationCache::new("Japanese", "English").unwrap();
    cache.put("テストゲーム", "Another test game");
    cache.flush().unwrap();
    // The tile counts every line Auto fix has fixed for this game and pair,
    // read back off disk — so a saved total shows as itself, in thousands.
    cache::note_autofix_fixed("Japanese", "English", &game, 4_372).unwrap();
    app.translator.hardware = Some(crate::runtime::Hardware::preview("cpu").into());
    assert!(app.action_available(game_page::Action::Translate));
    app.translate_selected();
    wait(&mut app, &App::injection_waiting);
    assert!(app.playing_this());
    assert!(fs::read_to_string(copy.join("data/System.json"))
        .unwrap()
        .contains("\"Test game\""));
    let out = ctx.run(screen(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| app.game_tab(ui));
    });
    let labels = said(&out);
    assert!(labels.contains(flow::LIVE_PENDING), "{labels}");
    assert!(labels.contains("4,372"), "{labels}");

    fs::write(copy.join("finish-game"), "").unwrap();
    wait(&mut app, &|app| app.running.is_empty() && !app.busy());
    assert!(app.watch.is_none() && !app.playing_this());
    assert!(app.auto_fix.is_none() && app.auto_fix_last.contains_key(&game));
    assert!(
        !events.exists(),
        "the session's end removes the events file"
    );
    // The Play button is the game's own again once the game has exited.
    assert!(
        has_game_button(&mut app, "▶ Play"),
        "the game exited without the Play button coming back"
    );
    // The session's coverage measurement is still recorded for the coverage
    // report, even though no tile on the page shows it any more.
    assert!(
        crate::observe::coverage_report(&game, "Japanese", "English")
            .unwrap()
            .is_some(),
        "the coverage session left no report"
    );
    assert!(!game.join("rpgmrt-observe.jsonl").exists());
    assert!(!copy.join(".rpgmrt-observe-active").exists());
    assert!(fs::read_to_string(copy.join("data/System.json"))
        .unwrap()
        .contains("\"Another test game\""));
}

#[test]
fn library_rows_are_left_aligned_and_clickable_across_their_width() {
    let entries = vec![
        entry("Alpha", Status::Translated),
        entry("Beta", Status::NeedTranslate),
    ];
    let (_, labels) = rows(&entries, None);
    assert_eq!(labels.len(), 2, "one label per row: {labels:?}");
    assert!(
        (labels[0].x - labels[1].x).abs() < 0.5,
        "rows start at different x: {labels:?}"
    );
    // The rows are text only. The game icon used to set the title 50 px
    // from the row's edge, so an empty icon column is still an indentation.
    assert!(
        labels[0].x < 24.0,
        "rows are indented or centred, not left-aligned: {labels:?}"
    );
    let gap = labels[1].y - labels[0].y;
    assert!(
        (36.0..70.0).contains(&gap),
        "rows overlap or drift apart: {labels:?}"
    );

    // Clicking the second row's name selects that game. egui attributes a click
    // by matching the widget under the pointer when the button went down with
    // the one under it when it came up, so both frames have to lay the rows out.
    let (ctx, labels) = rows(&entries, None);
    let target = labels[1];
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, 800.0));
    let at = |pressed: bool| egui::RawInput {
        screen_rect: Some(screen),
        events: vec![egui::Event::PointerButton {
            pos: target,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        }],
        ..Default::default()
    };
    let mut press_pick = None;
    let _ = ctx.run(at(true), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            for (i, e) in entries.iter().enumerate() {
                row(ui, i, e, None, &mut press_pick);
            }
        });
    });
    assert_eq!(press_pick, None, "pressing must not select before release");
    let mut pick = None;
    let _ = ctx.run(at(false), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            for (i, e) in entries.iter().enumerate() {
                row(ui, i, e, None, &mut pick);
            }
        });
    });
    assert_eq!(
        pick,
        Some(1),
        "the second row's name must pick the second game"
    );
}

/// The library rows are text only. An icon used to be a filled square
/// with the title's first character in it at the row's left edge, and a game's
/// own picture would have been drawn there too. Neither belongs in a row now.
#[test]
fn a_library_row_paints_no_icon() {
    let entries = [entry("Alpha", Status::NeedTranslate)];
    let ctx = egui::Context::default();
    let mut pick = None;
    let out = ctx.run(screen(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            for (i, e) in entries.iter().enumerate() {
                row(ui, i, e, None, &mut pick);
            }
        });
    });
    let title = out
        .shapes
        .iter()
        .find_map(|c| match &c.shape {
            egui::Shape::Text(t) if t.galley.text() == "Alpha" => Some(t.pos),
            _ => None,
        })
        .expect("the row draws its title");
    let painted: Vec<_> = out
        .shapes
        .iter()
        .filter_map(|c| match &c.shape {
            egui::Shape::Rect(r)
                if r.fill != egui::Color32::TRANSPARENT
                    && (r.rect.width() - r.rect.height()).abs() < 2.0
                    && (24.0..=64.0).contains(&r.rect.width())
                    && r.rect.center().y > title.y - 12.0
                    && r.rect.center().y < title.y + 48.0 =>
            {
                Some(r.rect)
            }
            _ => None,
        })
        .collect();
    assert!(
        painted.is_empty(),
        "a row still paints an icon box: {painted:?}"
    );
    assert!(
        !out.shapes
            .iter()
            .any(|c| matches!(c.shape, egui::Shape::Mesh(_))),
        "a row still draws a game picture"
    );
    let initial = out.shapes.iter().any(|c| match &c.shape {
        egui::Shape::Text(t) => t.galley.text() == "A",
        _ => false,
    });
    assert!(!initial, "a row still paints an icon's initial");
}

/// The menu shows what the endpoint serves and what was measured about it; it
/// never shows a name this build invented, and never hides a name somebody chose.
#[test]
fn the_model_menu_shows_the_endpoint_and_marks_what_is_not_on_it() {
    let served = vec!["zeta-70b".to_string(), "alpha-8b".to_string()];
    let verdicts = vec![
        ("alpha-8b".to_string(), Some(false)),
        ("zeta-70b".to_string(), Some(true)),
    ];
    let rows = model_menu("alpha-8b", &served, &verdicts);
    assert_eq!(
        rows.iter().map(|(_, l)| l.as_str()).collect::<Vec<_>>(),
        [
            "alpha-8b · answers directly",
            "zeta-70b · thinks before answering"
        ],
        "sorted, and annotated with the measured verdict rather than a guess"
    );

    // A name the endpoint does not list stays in the menu, marked: the config
    // still names it, and some servers accept names their list omits.
    let rows = model_menu("my-private-model", &served, &[]);
    assert_eq!(rows.len(), 3);
    assert_eq!(rows.last().unwrap().0, "my-private-model");
    assert!(rows
        .last()
        .unwrap()
        .1
        .ends_with("not listed by this endpoint"));

    // Nothing listed yet, and nothing configured, is drawn by the combo's own
    // "nothing listed yet" line — not as a blank menu with no explanation.
    assert!(model_menu("", &[], &[]).is_empty());
}

/// A name nobody probed here carries no verdict, which is not the same thing as a
/// verdict of "does not think" — the conflation this line of work started by fixing.
#[test]
fn a_model_never_probed_carries_no_claim() {
    let served: Vec<String> = ["asked-and-told", "asked-and-unknown", "never-asked"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let verdicts = vec![
        ("asked-and-told".to_string(), Some(false)),
        ("asked-and-unknown".to_string(), None),
    ];
    let rows = model_menu("", &served, &verdicts);
    let label = |want: &str| rows.iter().find(|(v, _)| v == want).unwrap().1.clone();
    assert_eq!(label("asked-and-told"), "asked-and-told · answers directly");
    assert_eq!(label("asked-and-unknown"), "asked-and-unknown");
    assert_eq!(label("never-asked"), "never-asked");
}

/// The Model row is a menu of what the endpoint serves, not a box to guess in:
/// the pick is visible without opening anything, the list is refreshable, and a
/// name the endpoint does not offer is said out loud instead of waiting for a run
/// to fail on it.
#[test]
fn the_model_row_shows_the_endpoint_and_flags_a_name_it_does_not_offer() {
    let ctx = egui::Context::default();
    let screen = || egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1400.0, 900.0),
        )),
        ..Default::default()
    };
    let draw = |app: &mut App| {
        let out = ctx.run(screen(), |c| {
            egui::CentralPanel::default().show(c, |ui| app.translator_tab(ui));
        });
        said(&out)
    };

    let mut app = App::default();
    app.read_settings();
    app.translator.tab = translator::SourceTab::External;
    app.translator.connecting = true;
    app.api_url = "http://gw".into();
    app.model = "fast-plain".into();
    app.models = vec!["fast-plain".into(), "slow-thinker".into()];
    app.models_at = "http://gw".into();
    app.cfg.insert("api_url".into(), "http://gw".into());
    let text = draw(&mut app);
    assert!(
        text.contains("fast-plain"),
        "the configured model must be on screen without opening the menu: {text}"
    );
    assert!(
        text.contains("List models"),
        "the row lost its refresh button: {text}"
    );
    assert!(
        !text.contains("is not among"),
        "a model the endpoint does offer must not be flagged: {text}"
    );

    app.model = "qwen-quality".into();
    let text = draw(&mut app);
    assert!(
        text.contains("is not among"),
        "a name this endpoint does not serve has to be said while it can still be changed: {text}"
    );
}

/// The two ways an unlisted name can go wrong are different failures, so they do
/// not get the same sentence: one is a fallback the tool performs, the other is a
/// name sent verbatim and taken as it comes.
#[test]
fn an_unlisted_default_and_an_unlisted_choice_do_not_read_the_same() {
    let at = "http://gw";
    let chosen = unlisted_model_note("qwen-quality", at);
    assert!(chosen.contains("qwen-quality is not among what http://gw serves"));
    assert!(
        chosen.contains("exactly as written"),
        "a chosen name is sent as typed: {chosen}"
    );
    assert!(
        !chosen.contains("name one it does serve"),
        "nothing swaps a person's model out: {chosen}"
    );

    let dflt = unlisted_model_note(config::DEFAULT_MODEL, at);
    assert!(
        dflt.contains("name one it does serve"),
        "the default falls back: {dflt}"
    );
    assert!(dflt.contains("say so in the log"), "and says so: {dflt}");
}

fn screen() -> egui::RawInput {
    egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1280.0, 800.0),
        )),
        ..Default::default()
    }
}

/// The game page's button states: two buttons, the
/// filled one is the next step, Translate becomes Stop while translating and
/// Play becomes Close game while the game runs.
#[test]
fn play_and_translate_buttons_follow_the_states_table() {
    use super::game_page::{buttons, Action, Buttons, Filled};
    let untranslated = crate::library::Progress {
        total: 100,
        ..Default::default()
    };
    let partial = crate::library::Progress {
        total: 100,
        translated: 93,
        ..Default::default()
    };
    let complete = crate::library::Progress {
        total: 100,
        translated: 100,
        ..Default::default()
    };
    let state = |play, translate, filled| Buttons {
        play,
        translate,
        filled,
    };
    // Not translated: Play plays the game as it is; Translate is the next step.
    for progress in [None, Some(&untranslated)] {
        assert_eq!(
            buttons(progress, true, false, false, false),
            state(Action::Play, Action::Translate, Filled::Translate)
        );
    }
    // A partial count without this game's own record is not "translated".
    assert_eq!(
        buttons(Some(&partial), false, false, false, false),
        state(Action::Play, Action::Translate, Filled::Translate)
    );
    // Partly or fully translated: Play is filled, Translate continues.
    for progress in [&partial, &complete] {
        assert_eq!(
            buttons(Some(progress), true, false, false, false),
            state(Action::Play, Action::Translate, Filled::Play)
        );
    }
    // Translating: Translate becomes Stop; Play stays available and filled.
    assert_eq!(
        buttons(Some(&untranslated), false, false, true, false),
        state(Action::Play, Action::Stop, Filled::Play)
    );
    // Playing: Play becomes Close game, with Translate or Stop beside it.
    assert_eq!(
        buttons(Some(&complete), true, false, false, true),
        state(Action::CloseGame, Action::Translate, Filled::Play)
    );
    assert_eq!(
        buttons(Some(&partial), true, false, true, true),
        state(Action::CloseGame, Action::Stop, Filled::Play)
    );
    // Already in the target language: only Play makes sense.
    assert_eq!(
        buttons(None, false, true, false, false),
        state(Action::Play, Action::Translate, Filled::Play)
    );
}

/// The cached title replaces the original as soon as it exists, at any
/// progress, and the original comes back when there is none (a failed title,
/// or a cleared pair).
#[test]
fn a_cached_title_replaces_the_original_at_any_progress() {
    let mut game = entry("Sample", Status::Translated);
    game.title = "새벽".into();
    game.started = true;
    game.progress = Some(library::Progress {
        total: 8,
        translated: 0,
        title: Some("Early Morning".into()),
        ..Default::default()
    });
    assert_eq!(library_panel::shown_title(&game), "Early Morning");
    game.progress.as_mut().unwrap().translated = 8;
    assert_eq!(library_panel::shown_title(&game), "Early Morning");
    game.progress.as_mut().unwrap().title = None;
    assert_eq!(library_panel::shown_title(&game), "새벽");
    game.progress = None;
    assert_eq!(library_panel::shown_title(&game), "새벽");
    game.title.clear();
    assert_eq!(
        library_panel::shown_title(&game),
        "Sample",
        "folder name last"
    );
}

#[test]
fn a_started_game_shows_its_line_counts() {
    let progress = library::Progress {
        total: 5000,
        translated: 3100,
        ..Default::default()
    };
    assert_eq!(
        library_panel::progress_line(&progress),
        "62% · 3,100 of 5,000 lines"
    );
}

#[test]
fn a_light_system_theme_keeps_the_dark_design() {
    let ctx = egui::Context::default();
    theme::install(&ctx);
    // Windows with the default light theme reports it on every frame.
    let input = || egui::RawInput {
        system_theme: Some(egui::Theme::Light),
        ..screen()
    };
    let _ = ctx.run(input(), |_| {});
    let _ = ctx.run(input(), |_| {});
    let visuals = ctx.style().visuals.clone();
    assert!(visuals.dark_mode);
    assert_eq!(visuals.text_color(), theme::INK);
    assert_eq!(visuals.window_fill, theme::POPUP_FILL);
}

#[test]
fn bundled_fonts_rasterize_every_tested_script() {
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let _ = ctx.run(screen(), |ctx| {
        ctx.fonts(|fonts| {
            for font in [
                egui::FontId::proportional(18.0),
                egui::FontId::monospace(18.0),
            ] {
                let replacement =
                    fonts.layout_no_wrap("�".into(), font.clone(), egui::Color32::WHITE);
                let replacement_uv = replacement.rows[0].glyphs[0].uv_rect.min;
                for text in [
                    "Tiếng Việt ă đ ễ ộ Ứ",
                    "Добрый день",
                    "简体中文，欢迎",
                    "繁體中文，歡迎",
                    "日本語の文字 カタカナ",
                    "안녕하세요 한글",
                    "สวัสดี ภาษาไทย",
                    "≋→▾⋯✓✕＋⟳⌕",
                ] {
                    let galley =
                        fonts.layout_no_wrap(text.into(), font.clone(), egui::Color32::WHITE);
                    for glyph in galley
                        .rows
                        .iter()
                        .flat_map(|row| &row.glyphs)
                        .filter(|g| !g.chr.is_whitespace())
                    {
                        assert!(fonts.has_glyph(&font, glyph.chr), "missing {}", glyph.chr);
                        assert!(!glyph.uv_rect.is_nothing(), "blank glyph {}", glyph.chr);
                        assert_ne!(
                            glyph.uv_rect.min, replacement_uv,
                            "replacement used for {}",
                            glyph.chr
                        );
                    }
                }
            }
        });
    });
}

#[test]
fn first_run_is_only_for_an_absent_config_file() {
    let dir = std::env::temp_dir().join(format!("rpgmrt-first-run-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let config = dir.join("config.json");
    assert!(matches!(
        first_run::initial_step(&config).unwrap(),
        Some(first_run::Step::Language)
    ));
    std::fs::write(&config, "{corrupt").unwrap();
    assert!(first_run::initial_step(&config).unwrap().is_none());
    std::fs::write(&config, "{}").unwrap();
    assert!(first_run::initial_step(&config).unwrap().is_none());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn autosave_writes_only_the_changed_setting() {
    if std::env::var_os("RPGMRT_GUI_AUTOSAVE_SUBPROCESS").is_none() {
        let root = std::env::temp_dir().join(format!("rpgmrt-gui-autosave-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "gui::tests::autosave_writes_only_the_changed_setting",
            ])
            .env("RPGMRT_GUI_AUTOSAVE_SUBPROCESS", "1")
            .env("RPGMRT_HOME", &root)
            .output()
            .unwrap();
        std::fs::remove_dir_all(root).unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stdout)
        );
        return;
    }
    config::save_config(&Map::from_iter([
        ("future_key".into(), 17.into()),
        ("library_path".into(), "/games/legacy".into()),
    ]))
    .unwrap();
    let mut app = App {
        cfg: config::try_load_config().unwrap(),
        ..Default::default()
    };
    app.read_settings();
    app.entries = vec![entry("Save fixture", Status::NeedTranslate)];
    app.selected = Some(0);
    // Active Translation Monitoring (formerly Measure coverage) lives in
    // Settings → Playing games and still writes `measure_coverage`.
    app.tab = Tab::Settings;
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let render =
        |app: &mut App, events| ctx.run(egui::RawInput { events, ..screen() }, |ctx| app.draw(ctx));
    let out = render(&mut app, vec![]);
    // The toggle is the first "Enabled" to the right of its caption.
    let caption = text_center(&out, "Active Translation Monitoring");
    let at = out
        .shapes
        .iter()
        .filter_map(|entry| match &entry.shape {
            egui::Shape::Text(text) if text.galley.text() == "Enabled" => {
                Some(text.pos + text.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .filter(|at| at.x > caption.x && (at.y - caption.y).abs() < 30.0)
        .min_by(|a, b| a.x.total_cmp(&b.x))
        .expect("the monitoring toggle");
    activate_at(at, |events| {
        render(&mut app, events);
    });
    assert!(!app.monitor);
    let disk = config::read_object(&config::config_path())
        .unwrap()
        .unwrap();
    assert_eq!(disk, serde_json::json!({
        "future_key": 17, "library_path": "/games/legacy", "measure_coverage": false, "config_version": 4
    }).as_object().unwrap().clone());
    assert_eq!(
        library::library_paths(&app.cfg),
        vec![PathBuf::from("/games/legacy")]
    );
    assert!(app.set_setting(
        "library_paths",
        serde_json::json!(["/games/one", "/games/two"])
    ));
    let disk = config::read_object(&config::config_path())
        .unwrap()
        .unwrap();
    assert!(!disk.contains_key("library_path"));
    assert_eq!(
        disk["library_paths"],
        serde_json::json!(["/games/one", "/games/two"])
    );
    assert_eq!(disk["future_key"], 17);
}

#[test]
fn the_game_page_and_status_bar_show_hosted_privacy_and_estimated_tokens() {
    let mut game = entry("Privacy fixture", Status::NeedTranslate);
    game.progress = Some(library::Progress {
        total: 4,
        tokens: crate::connections::TokenEstimate {
            input: 820,
            output: 41,
        },
        ..Default::default()
    });
    let mut app = App {
        target: game.target.clone(),
        entries: vec![game],
        selected: Some(0),
        ..Default::default()
    };
    app.cfg
        .insert("api_url".into(), "https://api.example.com".into());
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let text = said(&ctx.run(screen(), |ctx| app.draw(ctx)));
    assert_eq!(
        text.matches("Text leaves this machine · internet").count(),
        2,
        "{text}"
    );
    assert!(
        text.contains("Estimated tokens · 820 input · 41 output"),
        "{text}"
    );
    app.cfg.insert(
        config::TRANSLATOR_KEY.into(),
        config::Translator::Managed("gemma-4-12b").setting(),
    );
    let text = said(&ctx.run(screen(), |ctx| app.draw(ctx)));
    assert!(!text.contains("Text leaves this machine"), "{text}");
}

#[test]
fn workbench_fits_the_minimum_viewport_in_every_primary_state() {
    use super::first_run::Step;
    let mut entry = entry("試作タイトル", Status::NeedTranslate);
    entry.progress = Some(library::Progress {
        total: 42,
        ..Default::default()
    });
    let mut app = App {
        entries: vec![entry],
        selected: Some(0),
        ..Default::default()
    };
    app.read_settings();
    let assert_visible = |app: &mut App, labels: &[&str]| {
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let _ = ctx.run(screen(), |ctx| app.draw(ctx));
        let out = ctx.run(screen(), |ctx| app.draw(ctx));
        for label in labels {
            let (clip, rect) = out
                .shapes
                .iter()
                .find_map(|shape| {
                    if let egui::Shape::Text(text) = &shape.shape {
                        if text.galley.text().contains(label) {
                            return Some((shape.clip_rect, text.visual_bounding_rect()));
                        }
                    }
                    None
                })
                .unwrap_or_else(|| panic!("{label:?} missing from {}", said(&out)));
            let viewport = screen().screen_rect.unwrap();
            assert!(
                viewport.contains_rect(rect),
                "{label} outside viewport: {rect:?}"
            );
            assert!(
                clip.expand(1.0).contains_rect(rect),
                "{label} clipped: {rect:?} by {clip:?}"
            );
        }
    };

    assert_visible(
        &mut app,
        &[
            "▶ Play",
            "Translate",
            "Auto fix",
            "Auto fixed",
            "Queued",
            "Original",
        ],
    );
    // Playing with Auto fix, and after the session: the tiles and the
    // details still fit, with no Auto fix panel between them.
    let game = app.entries[0].path.clone();
    app.auto_fix = Some(AutoFixState {
        session: crate::autofix::Session::preview(game.clone(), 12, 9, 1),
    });
    assert_visible(&mut app, &["Auto fixed", "Queued", "Original"]);
    app.auto_fix = None;
    app.auto_fix_last.insert(
        game.clone(),
        crate::autofix::Summary {
            fixed: 36,
            couldnt: vec!["preview failed 0".into()],
            left: 0,
        },
    );
    assert_visible(&mut app, &["Auto fixed", "Queued", "Original"]);
    app.auto_fix_last.clear();
    app.source = "en".into();
    assert_visible(&mut app, &["Play", "This game is already in English."]);
    app.source = "auto".into();
    app.job = Some(JobKind::Translate);
    app.phase = JobKind::Translate;
    app.cancel = Some(Ctl::silent().cancel_trigger());
    assert_visible(
        &mut app,
        &[
            "Stop",
            "Translating.",
            "— min left · — lines/min",
            "Auto fixed",
            "Queued",
            "Original",
        ],
    );
    app.job = None;
    app.entries[0].progress.as_mut().unwrap().translated = 42;
    app.error = Some(("Example error".into(), JobKind::Translate));
    assert_visible(&mut app, &["Play", "Details", "Retry", "Original"]);
    app.tab = Tab::Settings;
    assert_visible(
        &mut app,
        &[
            "Changes save automatically",
            "Game folders",
            "Active Translation Monitoring",
            "Auto fix by default",
            "Text fitting",
            "Fix text",
            "Smallest font size",
            "ADVANCED",
        ],
    );
    app.tab = Tab::Translator;
    assert_visible(
        &mut app,
        &["IN USE", "This model does everything", "Local", "External"],
    );
    app.source = "Japanese".into();
    app.translator.hardware = Some(crate::runtime::Hardware::preview("desktop").into());
    assert_visible(
        &mut app,
        &[
            "Language pair",
            "Japanese",
            "English",
            "RATING",
            "QUALITY",
            "best for this pair",
            "Gemma 4 12B",
        ],
    );

    app.translator.tab = translator::SourceTab::External;
    app.translator.connecting = true;
    assert_visible(&mut app, &["API key", "List models", "Test and save"]);
    for (step, label) in [
        (Step::Language, "Choose your target language"),
        (Step::Translator, "Choose your translator"),
        (Step::Folders, "Add game folders"),
    ] {
        app.first_run = Some(step);
        assert_visible(&mut app, &[label, "Skip for now"]);
    }
    app.first_run = None;
    app.apply_system_check(system_items(&[], false));
    assert_visible(
        &mut app,
        &[
            "Some software RPGMrt uses is missing",
            "How to install Gamescope",
            "Don't show again",
            "Check again",
            "Close",
        ],
    );
    app.system.guide = Some("proton".into());
    assert_visible(&mut app, &["Install guide", "Open full guide", "Proton"]);
    app.system.guide = None;
    app.system.popup = None;
    app.tab = Tab::Settings;
    if cfg!(target_os = "linux") {
        assert_visible(&mut app, &["Translate still works", "Text fitting"]);
    }
}

fn text_center(out: &egui::FullOutput, label: &str) -> egui::Pos2 {
    out.shapes
        .iter()
        .find_map(|entry| match &entry.shape {
            egui::Shape::Text(text) if text.galley.text() == label => {
                Some(text.pos + text.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("{label:?} is missing from {}", said(out)))
}

fn activate_at(at: egui::Pos2, mut frame: impl FnMut(Vec<egui::Event>)) {
    frame(vec![egui::Event::PointerMoved(at)]);
    for pressed in [true, false] {
        frame(vec![egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        }]);
    }
}

#[test]
fn the_working_copy_menu_stays_inside_the_right_edge() {
    let mut app = App {
        entries: vec![entry("Menu fixture", Status::NeedTranslate)],
        selected: Some(0),
        ..Default::default()
    };
    app.read_settings();
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let draw =
        |app: &mut App, events| ctx.run(egui::RawInput { events, ..screen() }, |ctx| app.draw(ctx));
    let at = text_center(&draw(&mut app, vec![]), "⋯");
    activate_at(at, |events| {
        draw(&mut app, events);
    });
    let out = draw(&mut app, vec![]);
    for label in [
        "Open working copy",
        "Rebuild working copy…",
        "View coverage report",
    ] {
        assert!(screen()
            .screen_rect
            .unwrap()
            .contains(text_center(&out, label)));
    }
}

#[test]
fn expanded_settings_controls_fit_the_minimum_viewport() {
    let mut app = App {
        tab: Tab::Settings,
        ..Default::default()
    };
    app.read_settings();
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let draw =
        |app: &mut App, events| ctx.run(egui::RawInput { events, ..screen() }, |ctx| app.draw(ctx));
    let at = text_center(&draw(&mut app, vec![]), "ADVANCED");
    activate_at(at, |events| {
        draw(&mut app, events);
    });
    let mut out = draw(&mut app, vec![]);
    for _ in 0..12 {
        out = draw(&mut app, vec![]);
    }
    for label in ["Request logging", "Gamescope", "Resolution", "Frame rate"] {
        let at = text_center(&out, label);
        let visible = out.shapes.iter().any(|shape| {
            matches!(&shape.shape,
            egui::Shape::Text(text) if text.galley.text() == label && shape.clip_rect.contains(at))
        });
        assert!(visible, "{label} clipped at {at:?}");
    }
    for removed in [
        "Batch size",
        "Reasoning",
        "Parallel requests",
        "Temperature",
        "Timeout (seconds)",
    ] {
        assert!(
            !out.shapes.iter().any(|shape| {
                matches!(&shape.shape, egui::Shape::Text(text) if text.galley.text() == removed)
            }),
            "{removed} should be absent"
        );
    }
}

#[test]
fn settings_open_gpu_menus_and_explain_the_disabled_game_picker() {
    let mut app = App {
        tab: Tab::Settings,
        ..Default::default()
    };
    app.read_settings();
    let hardware = crate::runtime::Hardware::preview("desktop");
    let gpu_label = hardware.gpus[0].choice_label();
    app.set_detected_hardware(hardware.into());

    let draw = |app: &mut App, ctx: &egui::Context, time, events| {
        ctx.run(
            egui::RawInput {
                time: Some(time),
                events,
                ..screen()
            },
            |ctx| app.draw(ctx),
        )
    };
    let translation = egui::Context::default();
    theme::install(&translation);
    let out = draw(&mut app, &translation, 0.0, vec![]);
    let combo = text_center(&out, "Automatic (recommended)");
    activate_at(combo, |events| {
        draw(&mut app, &translation, 0.1, events);
    });
    let labels = said(&draw(&mut app, &translation, 0.2, vec![]));
    assert!(
        labels.contains(&gpu_label) && labels.contains("CPU only"),
        "{labels}"
    );

    let game = egui::Context::default();
    theme::install(&game);
    let out = draw(&mut app, &game, 0.0, vec![]);
    let combo = text_center(&out, "Automatic");
    if cfg!(target_os = "linux") {
        activate_at(combo, |events| {
            draw(&mut app, &game, 0.1, events);
        });
        let labels = said(&draw(&mut app, &game, 0.2, vec![]));
        assert!(labels.contains(&gpu_label), "{labels}");
        app.set_detected_hardware(crate::runtime::Hardware::preview("cpu").into());
    }
    let disabled = egui::Context::default();
    theme::install(&disabled);
    let out = draw(&mut app, &disabled, 0.0, vec![]);
    let combo = text_center(&out, "Automatic");
    draw(
        &mut app,
        &disabled,
        0.1,
        vec![egui::Event::PointerMoved(combo)],
    );
    let labels = said(&draw(&mut app, &disabled, 2.0, vec![]));
    let reason = if cfg!(target_os = "windows") {
        "Choose a GPU for the game in Windows Graphics settings"
    } else {
        "No GPU could be identified"
    };
    assert!(labels.contains(reason), "{labels}");
}

#[test]
fn floating_surfaces_are_opaque_on_their_first_painted_frame() {
    fn has_opaque_popup(shape: &egui::Shape) -> bool {
        match shape {
            egui::Shape::Rect(rect) => {
                rect.fill == theme::POPUP_FILL && rect.fill.a() == 255 && rect.stroke.width > 0.0
            }
            egui::Shape::Vec(shapes) => shapes.iter().any(has_opaque_popup),
            _ => false,
        }
    }

    for surface in ["menu", "tooltip", "modal"] {
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let mut checked = false;
        for frame in 0..5 {
            let output = ctx.run(
                egui::RawInput {
                    time: Some(f64::from(frame) / 1000.0),
                    ..screen()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| match surface {
                        "menu" => popup_menu(ui, egui::Button::new("Menu"), true, 284.0, |ui| {
                            ui.label("Floating content");
                        }),
                        "tooltip" => egui::show_tooltip_at(
                            ctx,
                            ui.layer_id(),
                            egui::Id::new(surface),
                            egui::pos2(200.0, 200.0),
                            |ui| {
                                ui.label("Floating content");
                            },
                        ),
                        _ => {
                            egui::Modal::new(egui::Id::new(surface))
                                .show(ctx, |ui| ui.label("Floating content"));
                        }
                    });
                },
            );
            if said(&output).contains("Floating content") {
                assert!(
                    output
                        .shapes
                        .iter()
                        .any(|shape| has_opaque_popup(&shape.shape)),
                    "{surface} painted content without an opaque fill and border"
                );
                checked = true;
                break;
            }
        }
        assert!(checked, "{surface} did not paint");
    }
}

#[test]
fn translation_estimate_waits_for_progress_and_expires_during_a_stall() {
    use std::time::{Duration, Instant};
    let mut progress = progress::RunProgress::default();
    let start = Instant::now();
    let mut snapshot = pipeline::Snapshot {
        stage: "scanning".into(),
        total: 40,
        pending: 1200,
        ..Default::default()
    };
    progress.observe(start, &snapshot);
    assert_eq!(progress.estimate(start, &snapshot), None);
    snapshot.stage = "batch 1/40".into();
    progress.observe(start, &snapshot);
    for (seconds, batches) in [(5, 1), (10, 2), (15, 3), (30, 4)] {
        let now = start + Duration::from_secs(seconds);
        snapshot.done = batches;
        snapshot.translated = 30 * batches;
        snapshot.processed = 30 * batches;
        progress.observe(now, &snapshot);
        if seconds < 20 {
            assert_eq!(progress.estimate(now, &snapshot), None);
        }
    }
    assert_eq!(
        progress.estimate(start + Duration::from_secs(30), &snapshot),
        Some(progress::Estimate {
            minutes_left: 5,
            lines_per_minute: 240
        })
    );
    assert_eq!(
        progress.estimate(start + Duration::from_secs(120), &snapshot),
        None
    );
    snapshot.stage = "writing data".into();
    progress.observe(start + Duration::from_secs(121), &snapshot);
    assert_eq!(
        progress.estimate(start + Duration::from_secs(121), &snapshot),
        None
    );
}

#[test]
fn the_lookahead_progress_line_keeps_the_estimate_and_shows_as_written() {
    let snapshot = pipeline::Snapshot {
        stage: format!("{} 340 / 1,200", pipeline::LOOKAHEAD_STAGE),
        total: 40,
        done: 30,
        ..Default::default()
    };
    assert!(progress::is_batch(&snapshot));
    assert!(progress::is_lookahead(&snapshot));
    let batch = pipeline::Snapshot {
        stage: "batch 3/40".into(),
        ..snapshot.clone()
    };
    assert!(progress::is_batch(&batch) && !progress::is_lookahead(&batch));
}

#[test]
fn status_dot_uses_warning_ready_and_error_colours() {
    let mut app = App::default();
    assert_eq!(app.status_color(), theme::WARN);
    app.cfg
        .insert("api_url".into(), "http://127.0.0.1:8080".into());
    assert_eq!(app.status_color(), theme::ACCENT);
    app.job = Some(JobKind::Translate);
    assert_eq!(app.status_color(), theme::WARN);
    app.error = Some(("test failure".into(), JobKind::Translate));
    assert_eq!(app.status_color(), theme::ERROR);
}

#[test]
fn game_counts_are_grouped_and_library_heading_starts_at_the_left_edge() {
    assert_eq!(format_count(9), "9");
    assert_eq!(format_count(1_000), "1,000");
    assert_eq!(format_count(76_543_210), "76,543,210");
    let mut row = entry("Count fixture", Status::NeedTranslate);
    row.progress = Some(library::Progress {
        total: 2_190,
        translated: 443,
        ..Default::default()
    });
    let mut app = App {
        entries: vec![row],
        selected: Some(0),
        ..Default::default()
    };
    app.read_settings();
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let output = ctx.run(screen(), |ctx| app.draw(ctx));
    let text = said(&output);
    assert!(
        text.contains("2,190 lines") && text.contains("1,747"),
        "{text}"
    );
    let heading = output
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            egui::Shape::Text(label) if label.galley.text() == "Library" && label.pos.y > 50.0 => {
                Some(label)
            }
            _ => None,
        })
        .next()
        .expect("panel heading");
    let plus = text_center(&output, "＋");
    assert!(heading.pos.x < 30.0, "heading starts at {:?}", heading.pos);
    assert!((heading.pos.y + heading.galley.rect.center().y - plus.y).abs() < 2.0);
    assert_eq!(heading.galley.job.sections[0].format.font_id.size, 14.0);
}

#[test]
fn game_actions_stay_enabled_during_library_refresh() {
    use super::game_page::Action;
    let mut app = App {
        entries: vec![entry("Checking fixture", Status::NeedTranslate)],
        selected: Some(0),
        ..App::default()
    };
    app.cfg
        .insert(config::TRANSLATOR_KEY.into(), "endpoint".into());
    app.cfg
        .insert("library_paths".into(), Value::Array(Vec::new()));

    app.refresh_library();

    assert!(app.library_progress.is_some());
    for action in [Action::Translate, Action::TranslateAgain, Action::Play] {
        assert!(app.action_available(action), "{action:?} was disabled");
    }
    let ctx = egui::Context::default();
    theme::install(&ctx);
    assert!(said(&ctx.run(screen(), |ctx| app.draw(ctx))).contains("Checking games…"));
}

#[test]
fn launch_and_translation_can_share_a_game_and_stop_only_cancels_translation() {
    use super::game_page::Action;
    let first = entry("First fixture", Status::NeedTranslate);
    let second = entry("Second fixture", Status::NeedTranslate);
    let mut app = App {
        entries: vec![first.clone(), second.clone()],
        selected: Some(0),
        ..App::default()
    };
    app.cfg
        .insert(config::TRANSLATOR_KEY.into(), "endpoint".into());
    let (finish, finished) = channel();
    app.spawn_game(first.path.clone(), JobKind::Translate, move |_, _, _| {
        finished.recv().map_err(|error| error.to_string())?;
        Ok("first fixture done".into())
    });
    assert!(!app.action_available(Action::Translate));
    assert!(app.action_available(Action::Play));
    assert!(app.action_available(Action::Stop));

    let (finish_launch, launched) = channel();
    app.spawn_game(first.path.clone(), JobKind::Launch, move |_, _, _| {
        launched.recv().map_err(|error| error.to_string())?;
        Ok("first fixture launched".into())
    });
    assert!(app.launch_jobs.contains_key(&first.path));
    assert!(app.game_jobs.contains_key(&first.path));
    assert!(!app.action_available(Action::Play));
    app.stop();
    assert!(app.game_jobs[&first.path].ctl.cancelled());
    assert!(!app.launch_jobs[&first.path].ctl.cancelled());

    app.spawn_game(first.path, JobKind::Rebuild, |_, _, _| {
        panic!("rebuild must wait for the same game's translation and launch");
    });
    assert_eq!(app.game_jobs.len(), 1);

    app.select_game(1);
    assert_eq!(app.selected, Some(1));
    assert!(app.action_available(Action::Translate));
    assert!(app.action_available(Action::Play));
    assert!(!app.action_available(Action::Stop));

    app.spawn_game(
        second.path,
        JobKind::Launch,
        |_, _, _| Ok("launched".into()),
    );
    assert_eq!(app.launch_jobs.len(), 2);
    finish.send(()).unwrap();
    finish_launch.send(()).unwrap();
}

#[test]
fn disabled_controls_go_through_the_reason_helpers() {
    fn audit(dir: &Path, helper: &Path) {
        for item in std::fs::read_dir(dir).unwrap() {
            let path = item.unwrap().path();
            if path.is_dir() {
                audit(&path, helper);
            } else if path.extension().is_some_and(|ext| ext == "rs") {
                let raw = std::fs::read_to_string(&path).unwrap();
                let compact: String = raw.chars().filter(|ch| !ch.is_whitespace()).collect();
                for name in [
                    "add_enabled",
                    "add_enabled_ui",
                    "set_enabled",
                    "disable",
                    "interactive",
                ] {
                    // Build the forbidden call spelling so this audit also scans itself.
                    let allowed = usize::from(
                        path == helper && matches!(name, "add_enabled" | "add_enabled_ui"),
                    );
                    assert_eq!(
                        compact.matches(&format!("{name}(")).count(),
                        allowed,
                        "use the disabled reason helper in {}",
                        path.display()
                    );
                }
            }
        }
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/gui");
    audit(&root, &root.join("widgets.rs"));
}

#[test]
fn control_tooltips_explain_mouse_hover_and_touch_hold() {
    const REASON: &str = "Nothing to undo.";
    const ACTION: &str = "Runs the translated working copy.";
    let draw = |ctx: &egui::Context, time, events| {
        ctx.run(
            egui::RawInput {
                time: Some(time),
                events,
                ..screen()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let response = available(ui, Some(REASON), egui::Button::new("Undo fixture"));
                    assert!(!response.enabled());
                    assert!(!response.clicked());
                    let play = ui.button("Play fixture");
                    assert!(play.enabled());
                    super::widgets::explain_control(play, ACTION);
                });
            },
        )
    };
    let mouse = egui::Context::default();
    let point = text_center(&draw(&mouse, 0.0, vec![]), "Undo fixture");
    draw(&mouse, 0.1, vec![egui::Event::PointerMoved(point)]);
    assert!(said(&draw(&mouse, 2.0, vec![])).contains(REASON));

    for (label, explanation) in [("Undo fixture", REASON), ("Play fixture", ACTION)] {
        let touch = egui::Context::default();
        let point = text_center(&draw(&touch, 0.0, vec![]), label);
        let press = vec![
            egui::Event::PointerMoved(point),
            egui::Event::PointerButton {
                pos: point,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
            egui::Event::Touch {
                device_id: egui::TouchDeviceId(1),
                id: egui::TouchId(1),
                phase: egui::TouchPhase::Start,
                pos: point,
                force: None,
            },
        ];
        assert!(!said(&draw(&touch, 0.1, press)).contains(explanation));
        draw(&touch, 1.0, vec![]);
        assert!(said(&draw(&touch, 2.0, vec![])).contains(explanation));
    }
}

mod live_translation {
    use crate::detect::Game;
    use crate::engine::mvmz::textfit::LIVE_TABLE;
    use crate::flow::{
        enable_live_translation, prepare_for_play, translate_drafts_with_session, PendingInjection,
    };
    use crate::pipeline::Ctl;
    use serde_json::{json, Value};
    use std::{fs, process::Command};

    #[test]
    fn accepted_answers_are_live_before_injection_and_data_waits_for_exit() {
        const SUBPROCESS: &str = "RPGMRT_W34_FLOW_FIXTURE";
        let Some(root) = std::env::var_os(SUBPROCESS) else {
            let root = crate::platform::tests::TestDir::new();
            let output = Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "gui::tests::live_translation::accepted_answers_are_live_before_injection_and_data_waits_for_exit", "--nocapture"])
                .env(SUBPROCESS, &root.0)
                .env("RPGMRT_HOME", root.0.join("home"))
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
            return;
        };
        use crate::gui::test_server::{Reply, Script, CHAT, MODEL};
        const ORIGINAL: &str = "地下室の扉を開けてください。";
        const ANSWER: &str = "Please open the cellar door.";
        const NEXT: &str = "階段に気をつけて。";
        const NEXT_ANSWER: &str = "Watch your step on the stairs.";
        let folder = std::path::PathBuf::from(root).join("Synthetic cellar");
        fs::create_dir_all(folder.join("data")).unwrap();
        fs::create_dir_all(folder.join("js")).unwrap();
        fs::write(folder.join("js/rmmz_core.js"), "// MZ").unwrap();
        fs::write(folder.join("js/plugins.js"), "var $plugins = [];").unwrap();
        let map = "data/Map001.json";
        let original_bytes = json!({"events":[null, {"pages":[{"list":[
            {"code": 401, "parameters": [ORIGINAL]},
            {"code": 401, "parameters": [NEXT]}
        ]}]}]})
        .to_string();
        fs::write(folder.join(map), &original_bytes).unwrap();

        let mut script = Script::default();
        script.chat(Reply::chat(r#"["uno","dos","tres","cuatro"]"#));
        script.chat(Reply::chat(r#"{"a":"ok"}"#));
        script.chat(Reply::chat("OK"));
        script.expect("POST", CHAT, |req| Reply::chat(req.user()));
        script.chat(Reply::chat(&json!([ANSWER]).to_string()));
        let expected_copy = crate::workdir::copy_path_for(&folder, "English");
        let expected_data = original_bytes.clone();
        script.expect("POST", CHAT, move |_| {
            let live = fs::read_to_string(expected_copy.join(LIVE_TABLE)).unwrap();
            assert!(live.contains(ANSWER));
            assert_eq!(live.lines().count(), 1);
            assert_eq!(
                fs::read_to_string(expected_copy.join(map)).unwrap(),
                expected_data
            );
            Reply::chat(&json!([NEXT_ANSWER]).to_string())
        });
        let server = script.start();
        let mut cfg = json!({
            "api_url": server.url(),
            "model": MODEL,
            "batch_strings": 1,
            "connections":[{"id":"fixture", "name":"Fixture", "address":server.url(), "model":MODEL}],
            "active_connection":"fixture",
            "source_language":"Japanese",
            "target_language":"English"
        }).as_object().unwrap().clone();
        let game = Game::detect(folder.to_str().unwrap()).unwrap();
        let mut log = |line: &str| println!("{line}");
        let mut ctl = Ctl::silent();
        let copy =
            prepare_for_play(&game, &cfg, Some("Japanese"), false, false, &ctl, &mut log).unwrap();
        assert!(fs::read_to_string(copy.join("js/plugins.js"))
            .unwrap()
            .contains("TranslatorTextFit"));
        enable_live_translation(&game, &cfg, &mut ctl, &mut log).unwrap();
        let stats =
            translate_drafts_with_session(&game, &mut cfg, None, false, &mut log, &ctl, None)
                .unwrap();
        assert_eq!(stats.translated, 2);
        let pending = PendingInjection::for_translation(&game, cfg, &stats).unwrap();
        let report = pending.when_closed(&game, true, &mut log, &ctl).unwrap();
        assert!(report.is_none(), "the game has yet to exit");
        assert_eq!(fs::read_to_string(copy.join(map)).unwrap(), original_bytes);
        let lines = fs::read_to_string(copy.join(LIVE_TABLE)).unwrap();
        assert_eq!(
            lines
                .lines()
                .map(|line| serde_json::from_str::<Value>(line).unwrap())
                .collect::<Vec<_>>(),
            vec![
                json!({"v": 1, "exact": [ORIGINAL, ANSWER]}),
                json!({"v": 1, "exact": [NEXT, NEXT_ANSWER]})
            ]
        );

        let copy_map = copy.join(map);
        let preserved = copy_map.with_extension("saved");
        fs::rename(&copy_map, &preserved).unwrap();
        fs::create_dir(&copy_map).unwrap();
        assert!(pending.when_closed(&game, false, &mut log, &ctl).is_err());
        assert_eq!(fs::read_to_string(copy.join(LIVE_TABLE)).unwrap(), lines);
        fs::remove_dir(&copy_map).unwrap();
        fs::rename(preserved, &copy_map).unwrap();
        assert!(pending
            .when_closed(&game, false, &mut log, &ctl)
            .unwrap()
            .is_some());
        let baked = fs::read_to_string(copy_map).unwrap();
        assert!(baked.contains(ANSWER) && baked.contains(NEXT_ANSWER));
        assert!(!copy.join(LIVE_TABLE).exists());
        assert_eq!(
            fs::read_to_string(folder.join(map)).unwrap(),
            original_bytes
        );
        server.finish();
    }

    /// The game's events reorder dispatch and nothing else: the same game
    /// sends a byte-identical set of request bodies with and without them.
    #[test]
    fn game_events_move_batches_forward_without_changing_any_request() {
        const SUBPROCESS: &str = "RPGMRT_W98_EVENTS_FIXTURE";
        const LINES: [(&str, &str); 6] = [
            ("村の入り口に着いた。", "We reached the village gate."),
            ("井戸の水は冷たい。", "The well water is cold."),
            ("古い塔が見える。", "An old tower is in view."),
            ("塔の扉は重い。", "The tower door is heavy."),
            ("森は静かだ。", "The forest is quiet."),
            ("塔の上に鐘がある。", "There is a bell atop the tower."),
        ];
        let Some(mode) = std::env::var_os(SUBPROCESS) else {
            let order = |mode: &str| {
                let root = crate::platform::tests::TestDir::new();
                let output = Command::new(std::env::current_exe().unwrap())
                    .args(["--exact", "gui::tests::live_translation::game_events_move_batches_forward_without_changing_any_request", "--nocapture"])
                    .env(SUBPROCESS, mode)
                    .env("RPGMRT_W98_ROOT", &root.0)
                    .env("RPGMRT_HOME", root.0.join("home"))
                    .env("NO_PROXY", "127.0.0.1")
                    .env("no_proxy", "127.0.0.1")
                    .output()
                    .unwrap();
                let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
                assert!(
                    output.status.success(),
                    "{stdout}\n{}",
                    String::from_utf8_lossy(&output.stderr)
                );
                let bodies: Vec<(String, Vec<u8>)> =
                    serde_json::from_slice(&fs::read(root.0.join("bodies.json")).unwrap()).unwrap();
                (bodies, stdout)
            };
            let (played, log) = order("events");
            let (today, quiet) = order("none");
            let firsts = |run: &[(String, Vec<u8>)]| -> Vec<String> {
                run.iter().map(|(first, _)| first.clone()).collect()
            };
            let ja = |indices: &[usize]| -> Vec<String> {
                indices.iter().map(|i| LINES[*i].0.to_owned()).collect()
            };
            // Play order: map 1, its transfer to map 2, then 3, 4 and 5 by ID.
            assert_eq!(firsts(&today), ja(&[0, 1, 2, 3, 4, 5]));
            // After the first batch the player enters map 3 (two lines), whose
            // transfer leads to map 5; a map 4 line is on screen. Map 2 last.
            assert_eq!(firsts(&played), ja(&[0, 2, 3, 5, 4, 1]));
            assert!(
                log.contains("  Playing: entered map 3, 1 untranslated line on screen; 4 batches moved forward"),
                "{log}"
            );
            assert!(!quiet.contains("Playing:"), "{quiet}");
            let bodies = |run: Vec<(String, Vec<u8>)>| {
                let mut bodies: Vec<_> = run.into_iter().map(|(_, raw)| raw).collect();
                bodies.sort();
                bodies
            };
            assert_eq!(bodies(played), bodies(today));
            return;
        };
        use crate::gui::test_server::{Reply, Script, CHAT, MODEL};
        let root = std::path::PathBuf::from(std::env::var_os("RPGMRT_W98_ROOT").unwrap());
        let folder = root.join("Synthetic tower");
        fs::create_dir_all(folder.join("data")).unwrap();
        fs::create_dir_all(folder.join("js")).unwrap();
        fs::write(folder.join("js/rmmz_core.js"), "// MZ").unwrap();
        fs::write(folder.join("js/plugins.js"), "var $plugins = [];").unwrap();
        let transfer = |id: u64| json!({"code": 201, "parameters": [0, id, 1, 1, 2, 0]});
        let say = |lines: &[usize], mut commands: Vec<Value>| {
            for line in lines {
                commands.push(json!({"code": 401, "parameters": [LINES[*line].0]}));
            }
            json!({"events": [null, {"pages": [{"list": commands}]}]}).to_string()
        };
        let data = folder.join("data");
        fs::write(
            data.join("System.json"),
            json!({"startMapId": 1}).to_string(),
        )
        .unwrap();
        fs::write(data.join("Map001.json"), say(&[0], vec![transfer(2)])).unwrap();
        fs::write(data.join("Map002.json"), say(&[1], vec![])).unwrap();
        fs::write(data.join("Map003.json"), say(&[2, 3], vec![transfer(5)])).unwrap();
        fs::write(data.join("Map004.json"), say(&[4], vec![])).unwrap();
        fs::write(data.join("Map005.json"), say(&[5], vec![])).unwrap();

        let events = crate::workdir::copy_path_for(&folder, "English")
            .join(crate::engine::mvmz::play_events::EVENTS_FILE);
        let mut script = Script::default();
        script.chat(Reply::chat(r#"["uno","dos","tres","cuatro"]"#));
        script.chat(Reply::chat(r#"{"a":"ok"}"#));
        script.chat(Reply::chat("OK"));
        script.expect("POST", CHAT, |req| Reply::chat(req.user()));
        let answer = |req: &crate::gui::test_server::Request| {
            let payload = req.user().lines().last().unwrap();
            let inputs: Vec<Value> = serde_json::from_str(payload).unwrap();
            let answers: Vec<_> = inputs
                .iter()
                .map(|input| {
                    let input = input.as_str().or_else(|| input["t"].as_str()).unwrap();
                    LINES.iter().find(|(ja, _)| *ja == input).unwrap().1
                })
                .collect();
            Reply::chat(&json!(answers).to_string())
        };
        let played = mode == "events";
        let first_events = events.clone();
        script.expect("POST", CHAT, move |req| {
            if played {
                // The player walks into map 3 and a map 4 line is drawn. The
                // junk rows, an unknown map and an unknown line are ignored,
                // and the half-written last row waits for its newline.
                let rows = [
                    "not json".to_owned(),
                    json!({"v": 1, "map": 77}).to_string(),
                    json!({"v": 1, "line": "知らない行"}).to_string(),
                    json!({"v": 1, "map": 3}).to_string(),
                    json!({"v": 1, "line": LINES[4].0}).to_string(),
                    r#"{"v":1,"map":"#.to_owned(),
                ];
                fs::write(&first_events, rows.join("\n")).unwrap();
            }
            answer(req)
        });
        for _ in 1..LINES.len() {
            script.expect("POST", CHAT, answer);
        }
        let server = script.start();
        let mut cfg = json!({
            "api_url": server.url(),
            "model": MODEL,
            "batch_strings": 1,
            "parallel_requests": 1,
            "connections":[{"id":"fixture", "name":"Fixture", "address":server.url(), "model":MODEL}],
            "active_connection":"fixture",
            "source_language":"Japanese",
            "target_language":"English"
        }).as_object().unwrap().clone();
        let game = Game::detect(folder.to_str().unwrap()).unwrap();
        let mut log = |line: &str| println!("{line}");
        let mut ctl = Ctl::silent();
        prepare_for_play(&game, &cfg, Some("Japanese"), false, false, &ctl, &mut log).unwrap();
        enable_live_translation(&game, &cfg, &mut ctl, &mut log).unwrap();
        assert_eq!(fs::read(&events).unwrap(), b"", "the session starts empty");
        let stats =
            translate_drafts_with_session(&game, &mut cfg, None, false, &mut log, &ctl, None)
                .unwrap();
        assert_eq!(stats.translated, LINES.len());
        crate::flow::end_live_translation(&ctl);
        assert!(!events.exists(), "the plugin stops reporting");
        let bodies: Vec<_> = server
            .finish()
            .into_iter()
            .filter(|request| request.path == CHAT)
            .skip(4)
            .map(|request| {
                let payload = request.user().lines().last().unwrap().to_owned();
                let inputs: Vec<Value> = serde_json::from_str(&payload).unwrap();
                let first = inputs[0]
                    .as_str()
                    .or_else(|| inputs[0]["t"].as_str())
                    .unwrap();
                (first.to_owned(), request.raw)
            })
            .collect();
        fs::write(
            root.join("bodies.json"),
            serde_json::to_vec(&bodies).unwrap(),
        )
        .unwrap();
    }
}

/// Translated holds started games (latest first) and complete ones;
/// a game partly covered by other games' shared lines stays under Not
/// translated. Rows show the translated title and a started game's counts.
#[test]
fn translated_lists_started_games_latest_first() {
    let at = |seconds| Some(std::time::UNIX_EPOCH + std::time::Duration::from_secs(seconds));
    let progress = |translated, title: Option<&str>| {
        Some(library::Progress {
            total: 10,
            translated,
            title: title.map(str::to_owned),
            ..Default::default()
        })
    };
    let mut older = entry("Older", Status::Translated);
    (older.started, older.last_started, older.progress) = (true, at(100), progress(5, None));
    let mut newer = entry("Newer", Status::Translated);
    (newer.started, newer.last_started, newer.progress) =
        (true, at(200), progress(0, Some("Newer Title")));
    let mut whole = entry("Whole", Status::NeedTranslate);
    whole.progress = progress(10, None);
    let mut shared = entry("Shared", Status::NeedTranslate);
    shared.progress = progress(3, None);
    let mut app = App {
        entries: vec![older, newer, whole, shared],
        ..Default::default()
    };
    app.read_settings();
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let _ = ctx.run(screen(), |ctx| app.draw(ctx));
    let out = ctx.run(screen(), |ctx| app.draw(ctx));
    let text = said(&out);
    for label in [
        "Translated 3",
        "Not translated 1",
        "50% · 5 of 10 lines",
        "✓ 100%",
    ] {
        assert!(text.contains(label), "{label:?} missing from {text}");
    }
    assert!(
        !text.contains("In progress") && !text.contains("IN PROGRESS"),
        "{text}"
    );
    let y = |label| text_center(&out, label).y;
    assert!(
        y("Newer Title") < y("Older"),
        "latest started first: {text}"
    );
    assert!(y("Older") < y("Whole"), "never-started complete game last");
    assert!(
        y("Whole") < y("Shared"),
        "shared partial coverage stays below"
    );
    assert!(y("NOT TRANSLATED  1") < y("Shared"));
}

fn system_items(protons: &[&str], gamescope: bool) -> Vec<crate::requirements::Item> {
    use crate::requirements::{evaluate, Display, Facts, Probe};
    evaluate(&Facts {
        protons: Some(protons.iter().map(|name| (*name).to_owned()).collect()),
        gamescope: Some(gamescope),
        bubblewrap: Some(Probe::Found((0, 11))),
        display: Some(Display::X11),
        vc_runtime: None,
        gpu_backends: None,
        free_space: Ok(100 << 30),
    })
}

#[test]
fn no_proton_disables_play_and_diagnostics_for_windows_builds_only() {
    use super::game_page::Action;
    let mut app = App {
        entries: vec![
            entry("Windows build", Status::NeedTranslate),
            entry("Native build", Status::NeedTranslate),
        ],
        selected: Some(0),
        ..App::default()
    };
    app.read_settings();
    app.system.items = system_items(&[], true);
    let system = &app.system.proton_needed;
    system
        .borrow_mut()
        .insert(PathBuf::from("/games/Windows build"), true);
    system
        .borrow_mut()
        .insert(PathBuf::from("/games/Native build"), false);
    for action in [Action::Play, Action::Diagnose] {
        assert!(!app.action_available(action), "{action:?} stayed enabled");
    }
    assert_eq!(
        app.proton_reason(&PathBuf::from("/games/Windows build")),
        Some(crate::requirements::NO_PROTON)
    );
    assert!(app.action_available(Action::Translate));
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let text = said(&ctx.run(screen(), |ctx| app.draw(ctx)));
    assert!(text.contains("Translate still works"), "{text}");
    assert!(text.contains("How to install Proton"), "{text}");
    assert!(!text.contains("--proton"), "{text}");

    app.selected = Some(1);
    assert!(app.action_available(Action::Play), "a native build plays");
    app.selected = Some(0);
    app.system.items = system_items(&["Proton 10.0"], true);
    assert!(app.action_available(Action::Play));
}

#[test]
fn missing_gamescope_disables_the_toggle_and_launch_falls_back_once() {
    let mut app = App {
        tab: Tab::Settings,
        gamescope: true,
        ..App::default()
    };
    app.read_settings();
    app.gamescope = true;
    // Before a check has run nothing is assumed missing.
    assert_eq!(app.gamescope_installed(), cfg!(target_os = "linux"));
    app.system.items = system_items(&["Proton 10.0"], false);
    assert!(!app.gamescope_installed());
    assert!(!app.gamescope_for_launch(), "launches without gamescope");
    assert_eq!(app.system.gamescope_notice, Some(true));
    app.system.gamescope_notice = Some(false);
    assert!(!app.gamescope_for_launch());
    assert_eq!(
        app.system.gamescope_notice,
        Some(false),
        "the notice shows once per session"
    );
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let text = said(&ctx.run(screen(), |ctx| app.draw(ctx)));
    if cfg!(target_os = "linux") {
        assert!(text.contains(crate::requirements::NO_GAMESCOPE), "{text}");
    }

    app.system.items = system_items(&["Proton 10.0"], true);
    assert_eq!(app.gamescope_for_launch(), cfg!(target_os = "linux"));
}

#[test]
fn the_system_popup_opens_for_a_new_missing_set_and_lists_what_it_affects() {
    let mut app = App::default();
    app.read_settings();
    app.apply_system_check(system_items(&[], false));
    let popup = app
        .system
        .popup
        .clone()
        .expect("missing Proton opens the popup");
    assert_eq!(popup.len(), 2, "Proton and the optional gamescope");
    let ctx = egui::Context::default();
    theme::install(&ctx);
    // A modal appears from the second frame.
    let _ = ctx.run(screen(), |ctx| app.draw(ctx));
    let text = said(&ctx.run(screen(), |ctx| app.draw(ctx)));
    for label in [
        "Some software RPGMrt uses is missing",
        "Proton isn't installed",
        "How to install Proton",
        "Don't show again",
        "Check again",
    ] {
        assert!(text.contains(label), "{label:?} missing from {text}");
    }

    // A set the user already dismissed stays closed.
    app.cfg.insert(
        crate::requirements::SEEN_KEY.into(),
        serde_json::json!(["proton"]),
    );
    app.apply_system_check(system_items(&[], false));
    assert!(app.system.popup.is_none());
    // A new problem is a new set; the first-run wizard still comes first.
    app.cfg.remove(crate::requirements::SEEN_KEY);
    app.apply_system_check(system_items(&[], true));
    assert!(app.system.popup.is_some());
    app.first_run = Some(super::first_run::Step::Language);
    let text = said(&ctx.run(screen(), |ctx| app.draw(ctx)));
    assert!(!text.contains("Some software RPGMrt uses is missing"));
}

#[test]
fn dismissing_the_system_popup_remembers_the_set_and_dont_show_again() {
    if std::env::var_os("RPGMRT_GUI_SYSTEM_SUBPROCESS").is_none() {
        let root = std::env::temp_dir().join(format!("rpgmrt-gui-system-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "gui::tests::dismissing_the_system_popup_remembers_the_set_and_dont_show_again",
            ])
            .env("RPGMRT_GUI_SYSTEM_SUBPROCESS", "1")
            .env("RPGMRT_HOME", &root)
            .output()
            .unwrap();
        std::fs::remove_dir_all(root).unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stdout)
        );
        return;
    }
    let mut app = App::default();
    app.read_settings();
    app.apply_system_check(system_items(&[], false));
    assert!(app.system.popup.is_some());
    app.dismiss_system_popup();
    let disk = config::read_object(&config::config_path())
        .unwrap()
        .unwrap();
    assert_eq!(
        disk[crate::requirements::SEEN_KEY],
        serde_json::json!(["proton"])
    );
    app.apply_system_check(system_items(&[], false));
    assert!(app.system.popup.is_none(), "the same set never repeats");

    // Fixed, then broken again: shown again.
    app.apply_system_check(system_items(&["Proton 10.0"], false));
    app.apply_system_check(system_items(&[], false));
    assert!(app.system.popup.is_some());
    app.system.suppress = true;
    app.dismiss_system_popup();
    let disk = config::read_object(&config::config_path())
        .unwrap()
        .unwrap();
    assert_eq!(disk[crate::requirements::POPUP_KEY], false);
    app.apply_system_check(system_items(&[], true));
    assert!(app.system.popup.is_none(), "Don't show again");
}

#[test]
fn choosing_a_model_while_translating_switches_the_running_job() {
    if std::env::var_os("RPGMRT_GUI_SWITCH_SUBPROCESS").is_none() {
        let root = std::env::temp_dir().join(format!("rpgmrt-gui-switch-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "gui::tests::choosing_a_model_while_translating_switches_the_running_job",
            ])
            .env("RPGMRT_GUI_SWITCH_SUBPROCESS", "1")
            .env("RPGMRT_HOME", &root)
            .output()
            .unwrap();
        std::fs::remove_dir_all(root).unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stdout)
        );
        return;
    }
    let first = entry("First fixture", Status::NeedTranslate);
    let mut app = App {
        entries: vec![first.clone()],
        selected: Some(0),
        ..App::default()
    };
    app.cfg.insert(
        config::TRANSLATOR_KEY.into(),
        config::Translator::Managed("index-translate-2b").setting(),
    );
    // One model: the strip says so, and there is no Improve model row.
    app.tab = Tab::Translator;
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let text = said(&ctx.run(screen(), |ctx| app.draw(ctx)));
    assert!(text.contains("This model does everything"), "{text}");
    assert!(!text.contains("IMPROVE MODEL"), "{text}");

    let (finish, finished) = channel();
    app.spawn_game(first.path.clone(), JobKind::Translate, move |_, _, _| {
        finished.recv().map_err(|error| error.to_string())?;
        Ok("translated".into())
    });
    // Translate blocks other work, but never a model switch.
    assert!(app.busy_reason().is_some());
    assert_eq!(app.switch_reason(), None);
    let nine = crate::runtime::catalogue_model("index-translate-9b").unwrap();
    assert!(app.select_managed(nine));
    assert_eq!(
        config::translator(&app.cfg).unwrap(),
        config::Translator::Managed("index-translate-9b")
    );
    // The running job takes the switch after its batch; the game page and
    // its bar say so meanwhile.
    let ctl = app.game_jobs[&first.path].ctl.clone();
    assert_eq!(ctl.snapshot().stage, "Switching to Index-Translate 9B…");
    app.tab = Tab::Library;
    let text = said(&ctx.run(screen(), |ctx| app.draw(ctx)));
    assert!(text.contains("Switching to Index-Translate 9B…"), "{text}");
    // Other jobs still block a switch.
    app.job = Some(JobKind::Download);
    assert!(app.switch_reason().is_some());
    app.job = None;
    finish.send(()).unwrap();
}
