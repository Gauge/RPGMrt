//! The real plugin against the real bridge, outside a game.
//! `unity/RPGTTranslate/README.md` says how to run it.

use rpgt_unity::{detect, install, packages, Batch, Bridge, GameCopy, Launch, Translator};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Not ready at first, and then leaves out every line but the first.
#[derive(Default)]
struct Failing {
    checks: AtomicUsize,
    reached: AtomicBool,
}

impl Translator for Failing {
    fn ready(&self) -> bool {
        self.checks.fetch_add(1, Ordering::SeqCst) > 0
    }

    fn translate(&self, batch: Batch) {
        for mut line in batch.lines {
            if line.text() == "first" {
                assert!(line.answer("before the restart"));
                self.reached.store(true, Ordering::SeqCst);
            }
        }
    }
}

struct Working;

impl Translator for Working {
    fn translate(&self, batch: Batch) {
        std::thread::spawn(move || {
            for mut line in batch.lines {
                let text = format!("EN {}", line.text());
                assert!(line.answer(&text));
            }
        });
    }
}

#[test]
#[ignore = "needs the .NET SDK and the plugin's tests"]
fn the_plugin_gets_every_line_through_a_pause_and_a_restart() {
    let tests = std::env::var_os("RPGT_UNITY_PLUGIN_TESTS").expect("RPGT_UNITY_PLUGIN_TESTS");
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join("Game_Data/Managed")).unwrap();
    std::fs::write(root.join("Game_Data/mainData"), "").unwrap();
    std::fs::write(root.join("Game.exe"), "").unwrap();
    let game = detect(root).unwrap();
    let any = |_: &Path| Ok(());
    let copy = GameCopy::new(root, &any);
    let no_download = |_: &packages::Package| panic!("nothing to download");
    let files = packages::collect(&[], b"dll", no_download).unwrap();
    install::install(&copy, &files).unwrap();

    let failing = Arc::<Failing>::default();
    let bridge = Bridge::start(failing.clone()).unwrap();
    let launch = Launch::new(&game, bridge.connection(), serde_json::Value::Null);
    install::start_session(&copy, &launch).unwrap();
    let folder = root.join(&launch.session_file.0);
    let lines = ["first", "漢字😀 \"quoted\"\\", "<b>two</b>\r\nlines ZMCZ"];
    let mut plugin = Command::new("dotnet");
    plugin.arg(tests).arg(folder.parent().unwrap()).args(lines);
    for name in launch.remove_env {
        plugin.env_remove(name);
    }
    let plugin = plugin.stdout(Stdio::piped()).spawn().unwrap();

    let clock = Instant::now();
    while !failing.reached.load(Ordering::SeqCst) {
        assert!(
            clock.elapsed() < Duration::from_secs(30),
            "the plugin never asked"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    std::thread::sleep(Duration::from_millis(300));
    drop(bridge);
    let bridge = Bridge::start(Arc::new(Working)).unwrap();
    install::start_session(
        &copy,
        &Launch::new(&game, bridge.connection(), serde_json::Value::Null),
    )
    .unwrap();

    let output = plugin.wait_with_output().unwrap();
    assert!(output.status.success());
    let answers: Vec<String> = String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        // XUnity logs to the same place.
        .filter(|line| line.starts_with('"'))
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(answers[0], "before the restart");
    assert_eq!(
        answers[1..],
        lines[1..]
            .iter()
            .map(|line| format!("EN {line}"))
            .collect::<Vec<_>>()
    );

    install::end_session(&copy).unwrap();
    assert!(!folder.exists());
    assert!(install::uninstall(&copy).unwrap().is_empty());
}
