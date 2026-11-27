use super::*;
use crate::activity::{
    ActivityKind, AiEvent, AppEvent, Disposition, GameRef, GameplayEvent, Location, Problem,
    Severity, Translation, TranslationResult,
};

const BODY: Rect = Rect {
    min: pos2(0.0, 48.0),
    max: pos2(1280.0, 770.0),
};

fn frame(
    ctx: &egui::Context,
    drawer: &mut Drawer,
    log: &ActivityLog,
    events: Vec<egui::Event>,
) -> egui::FullOutput {
    ctx.run(
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 800.0))),
            events,
            ..Default::default()
        },
        |ctx| {
            drawer.poll(log, ctx);
            egui::TopBottomPanel::top("bar").show(ctx, |ui| drawer.top_button(ui));
            drawer.draw_overlay(ctx, BODY, &[], None);
        },
    )
}

fn text_shapes(output: &egui::FullOutput) -> impl Iterator<Item = &egui::epaint::TextShape> {
    output.shapes.iter().filter_map(|shape| match &shape.shape {
        egui::Shape::Text(text) => Some(text),
        _ => None,
    })
}

fn text(output: &egui::FullOutput) -> String {
    text_shapes(output)
        .map(|shape| shape.galley.text())
        .collect::<Vec<_>>()
        .join("\n")
}

fn center(output: &egui::FullOutput, label: &str) -> egui::Pos2 {
    let shape = text_shapes(output)
        .find(|shape| shape.galley.text().contains(label))
        .unwrap_or_else(|| panic!("missing {label:?} in {}", text(output)));
    shape.pos + shape.galley.size() / 2.0
}

fn button(pos: egui::Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    }
}

fn click(
    ctx: &egui::Context,
    drawer: &mut Drawer,
    log: &ActivityLog,
    pos: egui::Pos2,
) -> egui::FullOutput {
    frame(
        ctx,
        drawer,
        log,
        vec![egui::Event::PointerMoved(pos), button(pos, true)],
    );
    frame(ctx, drawer, log, vec![button(pos, false)])
}

fn game(name: &str) -> GameRef {
    GameRef {
        path: PathBuf::from(name),
        title: name.into(),
    }
}

fn problem(detail: &str) -> ActivityKind {
    ActivityKind::Problem(Problem {
        severity: Severity::Error,
        detail: detail.into(),
        next: "retry this request".into(),
        line: None,
    })
}

fn location() -> Location {
    Location {
        file: "Map101".into(),
        path: "/event/4".into(),
        script_offset: None,
    }
}

fn translation(source: &str, answer: &str) -> ActivityKind {
    ActivityKind::Translation(Translation {
        source: source.into(),
        translation: Some(answer.into()),
        location: location(),
        result: TranslationResult::Accepted,
    })
}

fn app_event(port: u16) -> ActivityKind {
    ActivityKind::App(AppEvent::ServerStopped { port })
}

#[test]
fn chips_games_and_message_search_combine() {
    let ctx = egui::Context::default();
    let log = ActivityLog::new(100);
    let a = game("Test game A");
    let b = game("Test game B");
    log.push(Some(a.clone()), translation("Étoile", "Star"));
    log.push(Some(a.clone()), problem("Étoile failed"));
    log.push(
        Some(a.clone()),
        ActivityKind::Ai(AiEvent::Request {
            id: 8,
            batch_size: 2,
            bytes: 400,
            timeout_seconds: 20,
            attempt: 1,
            label: None,
            in_flight: None,
        }),
    );
    log.push(
        Some(a),
        ActivityKind::Gameplay(GameplayEvent::Untranslated {
            text: "Une note".into(),
            location: location(),
            disposition: Disposition::NextTranslate,
        }),
    );
    log.push(Some(b), translation("Étoile brillante", "Bright star"));
    log.push(None, app_event(4242));
    let mut drawer = Drawer::default();
    drawer.set_open(true);
    frame(&ctx, &mut drawer, &log, Vec::new());
    let mut output = frame(&ctx, &mut drawer, &log, Vec::new());
    assert_eq!(drawer.counts, [6, 2, 1, 1, 1, 1]);
    for (label, expected, absent) in [
        ("Translations", "Étoile brillante", "retry this request"),
        ("AI requests", "Request #8", "Bright star"),
        ("Gameplay", "queued for next Translate", "Request #8"),
        ("Problems", "Étoile failed", "Bright star"),
        ("App ", "4242", "Une note"),
    ] {
        let at = center(&output, label);
        output = click(&ctx, &mut drawer, &log, at);
        let drawn = text(&output);
        assert!(drawn.contains(expected), "{label}: {drawn}");
        assert!(!drawn.contains(absent), "{label}: {drawn}");
    }
    let chip = center(&output, "Translations");
    output = click(&ctx, &mut drawer, &log, chip);
    let combo = center(&output, "Game: All");
    click(&ctx, &mut drawer, &log, combo);
    output = frame(&ctx, &mut drawer, &log, Vec::new());
    // The popup is painted after the rows, which also contain this title.
    let option = text_shapes(&output)
        .filter(|shape| shape.galley.text() == "Test game A")
        .last()
        .expect("game dropdown option");
    let at = option.pos + option.galley.size() / 2.0;
    output = click(&ctx, &mut drawer, &log, at);
    assert_eq!(drawer.counts, [4, 1, 1, 1, 1, 0]);
    assert!(!text(&output).contains("Bright star"));

    let search = center(&output, "Search the log");
    click(&ctx, &mut drawer, &log, search);
    let output = frame(
        &ctx,
        &mut drawer,
        &log,
        vec![egui::Event::Text("ÉTOILE".into())],
    );
    assert_eq!(drawer.counts, [2, 1, 0, 0, 1, 0]);
    assert!(text(&output).contains("Star"));
    assert!(!text(&output).contains("Étoile failed"));
    let copied = drawer.copy_filtered();
    assert!(copied.contains("Étoile → Star"));
    assert!(!copied.contains("Bright star"));
    assert!(!copied.contains("retry this request"));
}

#[test]
fn unseen_problems_include_evictions_and_clear_only_when_opened() {
    let ctx = egui::Context::default();
    let log = ActivityLog::new(2);
    let expired_game = game("Expired Game");
    log.push(Some(expired_game.clone()), problem("first"));
    log.push(None, app_event(8000));
    log.push(None, problem("second"));
    let mut drawer = Drawer::default();
    let output = frame(&ctx, &mut drawer, &log, Vec::new());
    assert_eq!(drawer.unseen(), 2);
    assert_eq!(drawer.counts, [2, 0, 0, 0, 1, 1]);
    assert_eq!(
        drawer.games.get(&expired_game.path),
        Some(&expired_game.title)
    );
    assert!(text_shapes(&output).any(|shape| shape.galley.text() == "2"));
    assert!(!text(&output).contains("cleared when RPGMrt closes"));
    let at = center(&output, "≋ Activity");
    let output = click(&ctx, &mut drawer, &log, at);
    assert!(drawer.open);
    assert_eq!(drawer.unseen(), 0);
    assert!(!text_shapes(&output).any(|shape| shape.galley.text() == "2"));
    log.push(None, problem("visible"));
    let output = frame(&ctx, &mut drawer, &log, Vec::new());
    assert!(text(&output).contains("visible"));
    assert_eq!(drawer.unseen(), 0);
    let close = center(&output, "×");
    click(&ctx, &mut drawer, &log, close);
    assert!(!drawer.open);
    log.push(None, app_event(8001));
    log.push(None, problem("unseen"));
    frame(&ctx, &mut drawer, &log, Vec::new());
    assert_eq!(drawer.unseen(), 1);
}

#[test]
fn follows_latest_until_scrolled_and_preserves_anchor_when_events_expire() {
    let ctx = egui::Context::default();
    let log = ActivityLog::new(150);
    for port in 7100..7250 {
        log.push(None, app_event(port));
    }
    let mut drawer = Drawer::default();
    drawer.set_open(true);
    frame(&ctx, &mut drawer, &log, Vec::new());
    let mut output = frame(&ctx, &mut drawer, &log, Vec::new());
    assert!(drawer.anchor.is_none());
    assert!(text(&output).contains("7249"));
    log.push(None, app_event(7250));
    output = frame(&ctx, &mut drawer, &log, Vec::new());
    assert!(text(&output).contains("7250"));
    assert!(!text(&output).contains("Jump to latest"));

    frame(
        &ctx,
        &mut drawer,
        &log,
        vec![
            egui::Event::PointerMoved(pos2(640.0, 575.0)),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: vec2(0.0, 300.0),
                modifiers: egui::Modifiers::NONE,
            },
        ],
    );
    for _ in 0..40 {
        output = frame(&ctx, &mut drawer, &log, Vec::new());
    }
    let did_scroll = drawer.anchor.expect("wheel scroll disengages follow");
    assert!(text(&output).contains("Jump to latest"));
    assert!(!text(&output).contains("7250"));
    log.push(
        None,
        translation("Long wrapped event", &"A late answer ".repeat(50)),
    );
    output = frame(&ctx, &mut drawer, &log, Vec::new());
    let anchor = drawer.anchor.unwrap();
    assert_eq!(anchor.id, did_scroll.id);
    assert!((anchor.inside - did_scroll.inside).abs() < 1.0);
    assert!(!text(&output).contains("A late answer"));
    let jump = center(&output, "Jump to latest");
    click(&ctx, &mut drawer, &log, jump);
    let output = frame(&ctx, &mut drawer, &log, Vec::new());
    assert!(drawer.anchor.is_none());
    assert!(text(&output).contains("A late answer"));
}

#[test]
fn overlay_height_is_drag_bounded_and_remembered_on_reopen() {
    let ctx = egui::Context::default();
    let log = ActivityLog::new(1);
    let mut drawer = Drawer::default();
    drawer.set_open(true);
    frame(&ctx, &mut drawer, &log, Vec::new());
    let output = frame(&ctx, &mut drawer, &log, Vec::new());
    assert!(text(&output).contains("This session"));
    assert!((drawer.height - 440.0).abs() < 1.0);
    let drag = |drawer: &mut Drawer, y: f32| {
        let start = pos2(620.0, BODY.bottom() - drawer.height + 2.0);
        frame(
            &ctx,
            drawer,
            &log,
            vec![egui::Event::PointerMoved(start), button(start, true)],
        );
        frame(
            &ctx,
            drawer,
            &log,
            vec![egui::Event::PointerMoved(pos2(start.x, y))],
        );
        frame(&ctx, drawer, &log, vec![button(pos2(start.x, y), false)]);
    };
    drag(&mut drawer, 80.0);
    assert_eq!(drawer.height, MAX_HEIGHT);
    drawer.set_open(false);
    frame(&ctx, &mut drawer, &log, Vec::new());
    drawer.set_open(true);
    frame(&ctx, &mut drawer, &log, Vec::new());
    assert_eq!(drawer.height, MAX_HEIGHT);
    drag(&mut drawer, 755.0);
    assert_eq!(drawer.height, MIN_HEIGHT);
    assert_eq!(bounded_height(640.0, 300.0), 220.0);
}

#[test]
fn translation_rows_highlight_codes_and_wrap_oversized_words() {
    let ctx = egui::Context::default();
    let log = ActivityLog::new(10);
    log.push(
        None,
        translation(
            r"Dialog \N[1], %1",
            &format!("{} %1", "wrappedtoken".repeat(120)),
        ),
    );
    let mut drawer = Drawer::default();
    drawer.set_open(true);
    frame(&ctx, &mut drawer, &log, Vec::new());
    let output = frame(&ctx, &mut drawer, &log, Vec::new());
    let message = text_shapes(&output)
        .find(|shape| shape.galley.text().starts_with("Dialog"))
        .expect("translation message");
    let job = &message.galley.job;
    assert!(message.galley.rows.len() > 4, "the long word should wrap");
    assert!(
        message.pos.x + message.galley.size().x <= BODY.right(),
        "message at {} width {}",
        message.pos.x,
        message.galley.size().x
    );
    assert!(message.galley.text().contains("Map101#/event/4"));
    assert!(message.galley.text().ends_with("✓"));
    assert_eq!(
        job.sections
            .iter()
            .filter(|section| section.format.color == YELLOW)
            .map(|section| &job.text[section.byte_range.clone()])
            .collect::<Vec<_>>(),
        [r"\N[1]", "%1", "%1"]
    );
}

#[test]
fn row_context_menu_copies_the_event() {
    let ctx = egui::Context::default();
    let log = ActivityLog::new(10);
    log.push(
        Some(game("Fictional Game")),
        translation("Une note", "A note"),
    );
    let mut drawer = Drawer::default();
    drawer.set_open(true);
    frame(&ctx, &mut drawer, &log, Vec::new());
    let output = frame(&ctx, &mut drawer, &log, Vec::new());
    let at = center(&output, "Une note");
    let right = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Secondary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    frame(
        &ctx,
        &mut drawer,
        &log,
        vec![egui::Event::PointerMoved(at), right(true)],
    );
    frame(&ctx, &mut drawer, &log, vec![right(false)]);
    let output = frame(&ctx, &mut drawer, &log, Vec::new());
    let copy = center(&output, "Copy row");
    let output = click(&ctx, &mut drawer, &log, copy);
    assert!(output
        .platform_output
        .commands
        .iter()
        .any(|command| matches!(
            command,
            egui::OutputCommand::CopyText(text)
                if text.contains("Fictional Game  Une note → A note · Map101#/event/4 · accepted")
        )));
}

#[test]
fn virtualized_100k_frames_only_lay_out_the_viewport() {
    let ctx = egui::Context::default();
    let log = ActivityLog::new(crate::activity::CAPACITY);
    for i in 0..crate::activity::CAPACITY {
        let event = if i.is_multiple_of(3) {
            translation("Un exemple", &format!("Synthetic translation {i}"))
        } else {
            app_event(8080)
        };
        log.push(None, event);
    }
    let mut drawer = Drawer::default();
    drawer.set_open(true);
    let start = std::time::Instant::now();
    while drawer.entries.len() < crate::activity::CAPACITY {
        drawer.poll(&log, &ctx);
    }
    let load = start.elapsed();
    let mut drawn = 0;
    let mut samples = Vec::new();
    for i in 0..125 {
        let start = std::time::Instant::now();
        log.push(
            None,
            translation("Un autre exemple", &format!("New translation {i}")),
        );
        let output = ctx.run(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 800.0))),
                ..Default::default()
            },
            |ctx| {
                drawer.poll(&log, ctx);
                drawn = drawer.draw_overlay(ctx, BODY, &[], None);
            },
        );
        let _primitives = ctx.tessellate(output.shapes, output.pixels_per_point);
        if i >= 5 {
            samples.push(start.elapsed().as_secs_f64() * 1000.0);
        }
        assert!((12..=15).contains(&drawn), "laid out {drawn} rows");
    }
    samples.sort_by(f64::total_cmp);
    let start = std::time::Instant::now();
    drawer.filter.text = "Synthetic translation 9".into();
    drawer.apply_filters();
    eprintln!(
        "100k Activity rows, 120 headless frames with an append and tessellation: median {:.3} ms, p95 {:.3} ms, max {:.3} ms, {drawn} rows laid out, initial indexing {:.1} ms across 196 polls, search rebuild {:.2} ms",
        samples[60], samples[113], samples[119], load.as_secs_f64() * 1000.0, start.elapsed().as_secs_f64() * 1000.0,
    );
    assert_eq!(drawer.entries.len(), crate::activity::CAPACITY);
    assert!(drawer.counts[0] >= 3000);
}

#[test]
fn saved_session_picker_loads_large_history_in_pages_and_keeps_the_live_view() {
    use std::io::Write;
    use std::time::{Duration, Instant};

    let home = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("target/activity-fixtures")
        .join(format!("drawer-{}", std::process::id()));
    std::fs::create_dir_all(home.join("activity")).unwrap();
    struct Cleanup(PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            std::fs::remove_dir_all(&self.0).unwrap();
        }
    }
    let _cleanup = Cleanup(home.clone());
    let historical_game = game("Earlier test game");
    let copy = home.join("games/Synthetic");
    let mut bulk = serde_json::to_vec(&serde_json::json!({
        "v": 1,
        "event": ActivityEvent {
            time: 1500,
            game: Some(historical_game.clone()),
            working_copy: None,
            kind: app_event(8111),
        }
    }))
    .unwrap();
    bulk.push(b'\n');
    let path = home.join("activity/1000-12.jsonl");
    let mut file = std::io::BufWriter::new(std::fs::File::create(&path).unwrap());
    for _ in 1..crate::activity::CAPACITY {
        file.write_all(&bulk).unwrap();
    }
    let crash = ActivityEvent {
        time: 1600,
        game: Some(historical_game.clone()),
        working_copy: Some(copy.clone()),
        kind: problem("Synthetic boot failure"),
    };
    serde_json::to_writer(&mut file, &serde_json::json!({"v": 1, "event": crash})).unwrap();
    writeln!(file).unwrap();
    file.flush().unwrap();
    drop(file);
    std::fs::write(home.join("activity/2000-12.jsonl"), []).unwrap();
    std::fs::write(
        home.join("activity/index.json"),
        serde_json::json!({
            "v": 1,
            "sessions": {
                "1000-12": {"id": "1000-12", "started_at": 1000, "ended_at": 1600, "clean": false,
                    "games": [historical_game], "counts": {"app": 99999, "problem": 1}},
                "2000-12": {"id": "2000-12", "started_at": 2000, "ended_at": 2001, "clean": true,
                    "games": [game("Newer test game")], "counts": {}},
            }
        })
        .to_string(),
    )
    .unwrap();

    let log = ActivityLog::new(100);
    log.push(None, app_event(9999));
    let ctx = egui::Context::default();
    let mut drawer = Drawer::default();
    drawer.history.set_dir(|| home.clone());
    drawer.set_open(true);
    frame(&ctx, &mut drawer, &log, vec![]);
    let initial = frame(&ctx, &mut drawer, &log, vec![]);
    assert!(text(&initial).contains("This session"));
    assert!(text(&initial).contains("9999"));
    assert!(drawer.history.log().is_none());
    let combo = center(&initial, "This session");
    click(&ctx, &mut drawer, &log, combo);

    let deadline = Instant::now() + Duration::from_secs(15);
    let picker = loop {
        let output = frame(&ctx, &mut drawer, &log, vec![]);
        if text(&output).contains("Earlier test game") {
            break output;
        }
        assert!(
            Instant::now() < deadline,
            "session picker never loaded the index"
        );
        std::thread::sleep(Duration::from_millis(5));
    };
    let labels = text(&picker);
    assert!(labels.find("Newer test game").unwrap() < labels.find("Earlier test game").unwrap());
    assert!(labels.contains("ended unexpectedly"));
    let option = center(&picker, "Earlier test game");
    let selected = click(&ctx, &mut drawer, &log, option);
    assert!(drawer.history.selected());
    assert!(text(&selected).contains("Loading saved Activity"));
    assert!(drawer.entries.is_empty());
    assert!(!text(&selected).contains("9999"));

    let deadline = Instant::now() + Duration::from_secs(15);
    let mut max_page = 0;
    while drawer.entries.len() < crate::activity::CAPACITY {
        let before = drawer.entries.len();
        frame(&ctx, &mut drawer, &log, vec![]);
        max_page = max_page.max(drawer.entries.len() - before);
        assert!(
            Instant::now() < deadline,
            "saved session did not finish loading"
        );
        if drawer.entries.is_empty() {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    assert_eq!(max_page, PAGE_SIZE);

    drawer.filter.category = Some(Category::Problem);
    drawer.filter.game = Some(historical_game.path);
    drawer.filter.text = "BOOT FAILURE".into();
    drawer.apply_filters();
    let output = frame(&ctx, &mut drawer, &log, vec![]);
    assert!(text(&output).contains("Synthetic boot failure"));
    assert_eq!(drawer.copy_filtered(), format!("{crash}\n"));
    let export = home.join("export.jsonl");
    drawer.history.log().unwrap().save_to_file(&export).unwrap();
    let exported = std::fs::read_to_string(export).unwrap();
    assert_eq!(exported.lines().count(), crate::activity::CAPACITY + 1);
    assert!(exported
        .lines()
        .last()
        .unwrap()
        .contains("Synthetic boot failure"));

    drawer.filter = ViewFilter::default();
    drawer.apply_filters();
    let output = frame(&ctx, &mut drawer, &log, vec![]);
    let combo = center(&output, "Earlier test game");
    click(&ctx, &mut drawer, &log, combo);
    let menu = frame(&ctx, &mut drawer, &log, vec![]);
    click(&ctx, &mut drawer, &log, center(&menu, "This session"));
    let output = frame(&ctx, &mut drawer, &log, vec![]);
    assert!(!drawer.history.selected());
    assert!(text(&output).contains("9999"));
    assert_eq!(drawer.entries.len(), 1);
}

#[test]
fn save_and_copy_explain_when_no_activity_session_is_available() {
    let log = ActivityLog::new(10);
    for label in ["Save to file", "Copy ▾"] {
        let ctx = egui::Context::default();
        let mut drawer = Drawer::default();
        drawer.set_open(true);
        let mut draw = |time, events| {
            ctx.run(
                egui::RawInput {
                    time: Some(time),
                    screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 800.0))),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    drawer.poll(&log, ctx);
                    drawer.draw_overlay(ctx, BODY, &[], None);
                },
            )
        };
        draw(0.0, vec![]);
        let initial = draw(0.01, vec![]);
        let target = center(&initial, label);
        draw(0.10, vec![egui::Event::PointerMoved(target)]);
        let hovered = text(&draw(2.0, vec![]));
        assert!(
            hovered.contains("Open an Activity session first."),
            "{label} at {target:?}: {hovered}"
        );
    }
}
