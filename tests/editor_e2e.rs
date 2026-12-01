use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    time::{Duration, Instant},
};

use serde_json::{json, Value};

const FIRST: &str = r"\N[1]に扉を開けてもらってください。";
const TARGET: &str = r"Ask \N[1] to open the door, please.";
const LOCAL: &str = r"Please ask \N[1] to unlock the door.";

struct Fixture {
    root: PathBuf,
    home: PathBuf,
    game: PathBuf,
}

impl Fixture {
    fn new(name: &str, list: Vec<Value>) -> Self {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("editor-test-{name}-{}", std::process::id()));
        let home = root.join("home");
        let game = root.join("Synthetic");
        fs::create_dir_all(&home).unwrap();
        fs::create_dir_all(game.join("data")).unwrap();
        fs::create_dir_all(game.join("js")).unwrap();
        fs::write(game.join("js/rmmz_core.js"), "// synthetic fixture").unwrap();
        fs::write(
            home.join("config.json"),
            json!({
                "config_version": 2,
                "source_language": "Japanese",
                "target_language": "English",
            })
            .to_string(),
        )
        .unwrap();
        fs::write(
            game.join("data/Map001.json"),
            json!({
                "events": [null, {"pages": [{"list": list}]}]
            })
            .to_string(),
        )
        .unwrap();
        Self { root, home, game }
    }

    fn edit(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_rpgmrt"))
            .arg("edit")
            .arg(&self.game)
            .args(args)
            .env("RPGMRT_HOME", &self.home)
            .output()
            .unwrap()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.root).unwrap();
    }
}

fn line(text: &str) -> Value {
    json!({"code":401,"parameters":[text]})
}

fn json_lines(output: Output) -> Vec<Value> {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

#[test]
fn editor_cli_several_places_review_codes_and_unicode_search() {
    let _serial = SERIAL
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let fixture = Fixture::new(
        "override",
        vec![
            line(FIRST),
            line(FIRST),
            line("Bitte aus der Straße herausgehen."),
            json!({"code":355,"parameters":["$gameMessage.add('ここに入ろう。')"]}),
            line("お帰りなさい。"),
        ],
    );
    let rows = json_lines(fixture.edit(&["--list"]));
    assert_eq!(rows.len(), 5, "{rows:?}");
    assert!(rows[3]["location"].as_str().unwrap().contains('@'));
    let hash = rows[0]["source_hash"].as_str().unwrap();
    let loc = rows[0]["location"].as_str().unwrap();
    let location_hash = rows[0]["location_hash"].as_str().unwrap();

    let invalid = fixture.edit(&["--set", hash, "The required chip was removed."]);
    assert!(!invalid.status.success());
    assert!(String::from_utf8_lossy(&invalid.stderr).contains("Codes must match"));
    assert!(!fixture.home.join("cache/japanese_english.json").exists());

    assert!(fixture.edit(&["--set", hash, TARGET]).status.success());
    let rows = json_lines(fixture.edit(&["--list", "--search", "OPEN THE DOOR"]));
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["status"], "translated");
    assert_eq!(rows[1]["translation"], TARGET);
    assert_eq!(
        json_lines(fixture.edit(&["--list", "--search", "STRASSE"])).len(),
        1
    );
    assert!(!fixture
        .edit(&["--set", hash, LOCAL, "--only-here"])
        .status
        .success());

    let write = fixture.edit(&["--set", loc, LOCAL, "--only-here", "--reviewed"]);
    assert!(
        write.status.success(),
        "{}",
        String::from_utf8_lossy(&write.stderr)
    );
    let found = json_lines(fixture.edit(&["--list", "--filter", "reviewed"]));
    assert_eq!(found.len(), 1);
    assert_eq!(found[0]["location_hash"], location_hash);
    assert_eq!(found[0]["translation"], LOCAL);
    let remaining = json_lines(fixture.edit(&["--list", "--filter", "unreviewed"]));
    assert_eq!(remaining.len(), 4);
    assert_eq!(remaining[0]["translation"], TARGET);
    assert!(json_lines(fixture.edit(&["--list", "--filter", "failed"])).is_empty());
}

#[test]
fn editor_opens_and_filters_sixty_thousand_extracted_lines() {
    let fixture = Fixture::new(
        "scale",
        (0..60_000)
            .map(|index| line(&format!("扉を開けてください。 Action {index:05}")))
            .collect(),
    );
    let _serial = SERIAL
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let cpu_before = children_cpu();
    let now = Instant::now();
    let rows = json_lines(fixture.edit(&["--list", "--search", "ACTION 59999"]));
    let elapsed = now.elapsed();
    let cpu = children_cpu().map(|after| after - cpu_before.unwrap_or_default());
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["original"], "扉を開けてください。 Action 59999");
    println!("Extract, index, and filter 60,000 lines through CLI: {elapsed:?} wall, {cpu:?} CPU");
    // The bound is on the command's own CPU time where the platform reports
    // it, so a busy shared machine cannot fail the test; the work measured is
    // the same as before (a debug build, about 9 s on an idle desktop). CPU
    // time still grows on a loaded machine (shared cores and caches: 34–38 s
    // was seen on a busy laptop), so the bound catches a real slowdown, not
    // contention.
    let measured = cpu.unwrap_or(elapsed);
    assert!(measured < Duration::from_secs(60), "{measured:?}");
}

/// Tests in this file must not overlap the timed CLI run, because the CPU
/// figure covers every child process reaped while it runs.
static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// User plus system CPU time of reaped child processes, where available.
fn children_cpu() -> Option<Duration> {
    #[cfg(target_os = "linux")]
    {
        // SAFETY: getrusage only writes the zeroed struct passed to it.
        let mut usage: libc::rusage = unsafe { std::mem::zeroed() };
        if unsafe { libc::getrusage(libc::RUSAGE_CHILDREN, &mut usage) } != 0 {
            return None;
        }
        let time = |t: libc::timeval| {
            Duration::from_secs(t.tv_sec as u64) + Duration::from_micros(t.tv_usec as u64)
        };
        Some(time(usage.ru_utime) + time(usage.ru_stime))
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}

#[test]
fn editor_refuses_a_newer_outcomes_record_without_replacing_it() {
    let _serial = SERIAL
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    use sha2::{Digest, Sha256};
    let fixture = Fixture::new("future", vec![line(FIRST)]);
    let game = fixture.game.canonicalize().unwrap();
    let key = format!("{:x}", Sha256::digest(game.as_os_str().as_encoded_bytes()));
    let state = fixture.home.join("state");
    fs::create_dir_all(&state).unwrap();
    let path = state.join(format!("editor-outcomes-{key}-japanese_english.json"));
    let original = br#"{"version":99,"entries":{}}"#;
    fs::write(&path, original).unwrap();
    let run = fixture.edit(&["--list"]);
    assert!(!run.status.success());
    assert!(String::from_utf8_lossy(&run.stderr).contains("version 99"));
    assert_eq!(fs::read(path).unwrap(), original);
}
