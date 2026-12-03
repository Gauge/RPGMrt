//! How long the window's Auto fix work takes per frame while a game plays,
//! by hand. A copy of a real game is read and translated in the chosen mode,
//! a monitor thread feeds the collector the way a running game does (the
//! game's own lines plus a steady stream of padding rows, so the saved feed
//! grows by megabytes), and a fake model on a loopback server answers every
//! batch. The test thread does what the window does each frame with Auto fix
//! on: absorb the signals, take finished batches, start the next one on a
//! worker. Prints counts and timings only, no game text.
//!
//! ```sh
//! RPGMRT_HOME=<scratch home> RPGMRT_RESPONSIVE_GAME=<game folder> \
//!   RPGMRT_RESPONSIVE_MODE=draw_time RPGMRT_RESPONSIVE_SECONDS=120 \
//!   cargo test --release --lib autofix::tests::responsive -- --ignored --nocapture
//! ```

use super::super::*;
use crate::gui::test_server::{Reply, Request, Script};
use serde_json::{json, Value};
use std::fs;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc;

fn env_or(key: &str, default: &str) -> String {
    std::env::var(key).unwrap_or_else(|_| default.to_owned())
}

/// CPU seconds this thread has used.
fn thread_cpu() -> f64 {
    let mut now = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: `now` is a valid timespec for the call to fill.
    unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut now) };
    now.tv_sec as f64 + now.tv_nsec as f64 / 1e9
}

/// An English answer for every line, in each request shape.
fn responder(calls: Arc<AtomicUsize>) -> impl FnMut(&Request) -> Reply + Send + 'static {
    move |request| {
        let user = request.user();
        if user.starts_with("Reply with exactly: OK") {
            return Reply::chat("OK");
        }
        calls.fetch_add(1, Ordering::SeqCst);
        // English words around the line's codes and placeholders, which the
        // checks need back unchanged.
        let answer = |text: &str| {
            let kept: String = text
                .chars()
                .filter(|c| !matches!(*c as u32, 0x3000..=0x9FFF | 0xFF00..=0xFFEF))
                .collect();
            format!("Here is the answer {kept} done.")
        };
        if let Some(line) = user
            .lines()
            .find_map(|line| line.strip_prefix("STRING TO TRANSLATE: "))
        {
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
                Some(format!("{number}\t{}", Value::from(answer(&text))))
            })
            .collect();
        if !numbered.is_empty() {
            return Reply::chat(&numbered.join("\n"));
        }
        Reply::chat(r#"{"a":"ok"}"#)
    }
}

fn percentiles(mut times: Vec<f64>) -> (f64, f64, f64) {
    if times.is_empty() {
        return (0.0, 0.0, 0.0);
    }
    times.sort_by(f64::total_cmp);
    let at = |q: f64| times[((times.len() - 1) as f64 * q).round() as usize];
    (at(0.5), at(0.99), at(1.0))
}

#[test]
#[ignore = "needs a real game; run by hand"]
fn responsive() {
    let home = config::app_dir();
    assert!(
        !home.ends_with("dev-home"),
        "set RPGMRT_HOME to a scratch home"
    );
    let original = PathBuf::from(std::env::var("RPGMRT_RESPONSIVE_GAME").unwrap());
    let mode = env_or("RPGMRT_RESPONSIVE_MODE", "draw_time");
    let seconds: u64 = env_or("RPGMRT_RESPONSIVE_SECONDS", "120").parse().unwrap();
    // A private copy: the translation file goes beside its executable.
    let root = home.join("originals").join("Responsive");
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.parent().unwrap()).unwrap();
    crate::platform::copy_tree(&original, &root).unwrap();
    for entry in fs::read_dir(&root).unwrap().flatten() {
        if entry.file_name().to_string_lossy().starts_with("rpgmrt-") {
            fs::remove_file(entry.path()).unwrap();
        }
    }

    let calls = Arc::new(AtomicUsize::new(0));
    let mut script = Script::default();
    script.respond(responder(calls.clone()));
    let server = script.start();
    let cfg = json!({
        "config_version": 4,
        "connections": [{"id": "mt", "name": "MT", "address": server.url(), "model": "mt"}],
        "active_connection": "mt",
        "source_language": "Japanese",
        "target_language": "English",
        "measure_coverage": true,
        "translation_mode": mode,
    });
    fs::write(home.join("config.json"), cfg.to_string()).unwrap();
    let cfg = config::try_load_config().unwrap();
    let game = Game::detect(root.to_str().unwrap()).unwrap();
    let quiet = |_: &str| {};
    let ctl = Ctl::default();
    let copy = crate::flow::prepare_for_play(
        &game,
        &cfg,
        Some("Japanese"),
        false,
        false,
        &ctl,
        &mut quiet.clone(),
    )
    .unwrap();
    let load_time = crate::engine::mvmz::translation_file::load_time(&game, &cfg);
    let mut collector = crate::observe::Collector::with_languages(
        home.join("observe/Responsive"),
        "Japanese",
        "English",
    )
    .unwrap();
    collector
        .track_activity(&game, &cfg, "Japanese", "English")
        .unwrap();
    collector.coverage_started();
    let collector = Arc::new(collector);
    let mut session = Session::start(
        &game,
        &copy,
        ("Japanese", "English"),
        load_time,
        &collector,
        &mut quiet.clone(),
    )
    .unwrap();
    let lines: Vec<String> = session
        .scan
        .current()
        .map(|scan| scan.ex.unique.clone())
        .unwrap_or_default();
    println!(
        "SETUP mode {mode} (load-time {load_time}) · {} extracted lines",
        lines.len()
    );

    // The monitor: about 30 snapshots a second, each with one of the game's
    // lines and padding rows, as a busy screen sends.
    let stop = Arc::new(AtomicBool::new(false));
    let monitor = {
        let (collector, stop) = (collector.clone(), stop.clone());
        let lines = lines.clone();
        // The text-fit plugin's report of each message line it draws.
        let events = crate::game_store::copy_path(
            copy.as_ref(),
            crate::engine::mvmz::play_events::EVENTS_FILE,
        );
        std::thread::spawn(move || {
            use std::io::Write;
            let mut tick = 0u64;
            while !stop.load(Ordering::Relaxed) {
                tick += 1;
                let line = lines
                    .get((tick as usize / 3) % lines.len().max(1))
                    .cloned()
                    .unwrap_or_default();
                let mut visible =
                    vec![json!({"t": line, "window": "window", "cls": "Window_Message"})];
                for k in 0..30 {
                    visible.push(json!({
                        "t": format!("{} {k}", "x".repeat(60)),
                        "window": "window",
                        "cls": "Window_Padding",
                    }));
                }
                let snapshot = json!({
                    "v": 3, "ts": tick, "scene": "Scene_Map", "mapId": 1,
                    "rendered_windows": true, "visible": visible,
                    "drawn": [], "src": [], "windows": [], "log": [],
                });
                let _ = collector.record(snapshot.to_string().as_bytes());
                if tick.is_multiple_of(3) {
                    if let Ok(mut file) = fs::OpenOptions::new().append(true).open(&events) {
                        let _ = writeln!(file, "{}", json!({"v": 1, "line": line}));
                    }
                }
                std::thread::sleep(Duration::from_millis(33));
            }
        })
    };

    // The window: one frame every 120 ms.
    let (done_tx, done) = mpsc::channel::<(Result<BatchResult>, f64, f64)>();
    let mut frames = Vec::new();
    let mut batches = 0;
    let mut fixed = 0;
    let mut worker_cpu = Vec::new();
    let mut worker_wall = Vec::new();
    let started = Instant::now();
    while started.elapsed() < Duration::from_secs(seconds) || session.running {
        std::thread::sleep(Duration::from_millis(120));
        let frame = Instant::now();
        if started.elapsed() < Duration::from_secs(seconds) {
            session.absorb_settled(&collector, &mut |_| {});
        }
        if let Ok((result, cpu, wall)) = done.try_recv() {
            session.running = false;
            worker_cpu.push(cpu);
            worker_wall.push(wall);
            match result {
                Ok(result) => {
                    fixed += result.fixed.len();
                    let _ = session.finish_batch(&result);
                }
                Err(error) => {
                    println!("BATCH failed: {error:#}");
                    session.queue.abandon();
                }
            }
        }
        if started.elapsed() < Duration::from_secs(seconds) && session.ready(Instant::now()) {
            let batch = session.queue.take_batch();
            session.running = true;
            batches += 1;
            let (game_path, cfg, copy) = (game.path.clone(), cfg.clone(), copy.clone());
            let scan = session.scan.clone();
            let tx = done_tx.clone();
            std::thread::spawn(move || {
                let cpu = thread_cpu();
                let wall = Instant::now();
                let game = Game::detect(game_path.to_str().unwrap()).unwrap();
                let mut ctl = Ctl::default();
                ctl.live_copy = Some(copy);
                ctl.scan = Some(scan);
                let result = run_batch(
                    &game,
                    &cfg,
                    ("Japanese", "English"),
                    &batch,
                    &ctl,
                    None,
                    &mut |_| {},
                );
                let _ = tx.send((result, thread_cpu() - cpu, wall.elapsed().as_secs_f64()));
            });
        }
        frames.push(frame.elapsed().as_secs_f64() * 1000.0);
    }
    stop.store(true, Ordering::Relaxed);
    monitor.join().unwrap();
    let (p50, p99, max) = percentiles(frames.clone());
    let feed_bytes: u64 =
        fs::read_dir(crate::observe::coverage_dir(&game.path, "Japanese", "English").unwrap())
            .unwrap()
            .flatten()
            .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "jsonl"))
            .filter_map(|entry| entry.metadata().ok())
            .map(|meta| meta.len())
            .sum();
    let (cpu50, _, cpu_max) = percentiles(worker_cpu.clone());
    let (wall50, _, wall_max) = percentiles(worker_wall.clone());
    println!(
        "RESULT mode {mode} · {:.0} s · {} frames · frame ms p50 {p50:.2} p99 {p99:.2} max {max:.1} \
         · frames over 250 ms: {}",
        started.elapsed().as_secs_f64(),
        frames.len(),
        frames.iter().filter(|ms| **ms >= 250.0).count()
    );
    println!(
        "RESULT {batches} batches · {fixed} lines fixed · {} model calls · full extractions this session: {} \
         · monitor feed {:.1} MB",
        calls.load(Ordering::SeqCst),
        session.scan.extractions(),
        feed_bytes as f64 / 1e6
    );
    println!(
        "RESULT batch worker CPU s p50 {cpu50:.2} max {cpu_max:.2} total {:.1} · wall s p50 {wall50:.2} max {wall_max:.2}",
        worker_cpu.iter().sum::<f64>()
    );
    drop(session);
    let _ = fs::remove_dir_all(&root);
}
