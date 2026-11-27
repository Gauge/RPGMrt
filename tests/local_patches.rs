use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

const PLUGINS: &str = r#"// Synthetic editor header
var $plugins = [{"name":"Fixture","status":true,"description":"Fixture plugin","parameters":{"greeting":"こんにちは"}}];
"#;
const FIRST: &str = r#"
if (!window.__translatorTextFitLoaded) throw new Error("text fit must run first");
Object.defineProperty(window.fixture, "label", {value:"pinned", writable:false});
"#;
const SECOND: &str = r#"
window.patchSawPinnedLabel = window.fixture.label === "pinned";
window.simulatePatchFailure = function () { throw new Error("synthetic failure"); };
"#;

struct Fixture {
    root: PathBuf,
    game: PathBuf,
    home: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let root = loop {
            let root = std::env::temp_dir().join(format!(
                "rpgmrt-local-patches-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::create_dir(&root) {
                Ok(()) => break root,
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(error) => panic!("could not create fixture directory: {error}"),
            }
        };
        let game = root.join("Synthetic");
        let home = root.join("home");
        write(&game.join("Game.exe"), "synthetic executable");
        write(&game.join("js/rmmz_core.js"), "// synthetic engine");
        write(&game.join("js/plugins.js"), PLUGINS);
        write(
            &game.join("js/plugins/Fixture.js"),
            "window.fixture = {label: 'initial'};",
        );
        write(&game.join("data/System.json"), "{}");
        write(
            &home.join("cache/japanese_english.json"),
            &json!({rpgmrt::rpgmaker::text_key("こんにちは"): "Hello there"}).to_string(),
        );
        Self { root, game, home }
    }

    fn command(&self, split: &[&str], args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_rpgmrt"))
            .env("RPGMRT_HOME", &self.home)
            .args(split)
            .arg(&self.game)
            .args(args)
            .output()
            .unwrap()
    }

    fn patch(&self, args: &[&str]) -> Output {
        self.command(&["patches"], args)
    }

    fn add(&self, name: &str, script: &str) -> Output {
        let file = self.root.join(name);
        write(&file, script);
        self.patch(&["--add", file.to_str().unwrap()])
    }

    fn inject(&self) -> String {
        success(self.command(&["inject"], &["--lang", "Japanese"]))
    }

    fn export(&self, name: &str) -> Vec<u8> {
        let file = self.root.join(name);
        success(self.command(
            &["pack", "export"],
            &[file.to_str().unwrap(), "--lang", "Japanese"],
        ));
        fs::read(file).unwrap()
    }

    fn copy(&self) -> PathBuf {
        self.home.join("games/Synthetic.english")
    }

    fn store(&self) -> PathBuf {
        let game = self.game.canonicalize().unwrap();
        let key = format!("{:x}", Sha256::digest(game.as_os_str().as_encoded_bytes()));
        self.home.join("patches").join(key)
    }

    fn entries(&self) -> Vec<Value> {
        let raw = fs::read_to_string(self.copy().join("js/plugins.js")).unwrap();
        let body = raw.split_once('=').unwrap().1.trim().trim_end_matches(';');
        serde_json::from_str(body).unwrap()
    }

    fn names(&self) -> Vec<String> {
        self.entries()
            .iter()
            .map(|entry| entry["name"].as_str().unwrap().to_owned())
            .collect()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.root).unwrap();
    }
}

fn write(path: &Path, contents: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, contents).unwrap();
}

fn success(output: Output) -> String {
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn install_patches_last_and_reinject_without_rewriting_the_plugin_files() {
    let f = Fixture::new();
    assert!(success(f.patch(&["--list"])).contains("Local patches: 0 (disabled)"));
    assert!(!f.store().exists());
    success(f.add("ZFirst.js", FIRST));
    success(f.add("ASecond.js", SECOND));
    assert!(success(f.patch(&["--list"])).contains("Local patches: 2 (disabled)"));
    f.inject();
    assert_eq!(
        f.names(),
        ["RPGMrtBootGuard", "Fixture", "TranslatorTextFit"]
    );
    let enabled = success(f.patch(&["--enable"]));
    assert!(enabled.contains("Local patches: 2 (enabled)"));
    assert!(enabled.find("ZFirst.js") < enabled.find("ASecond.js"));
    assert_eq!(
        serde_json::from_slice::<Value>(&fs::read(f.store().join("patches.json")).unwrap())
            .unwrap(),
        json!({"version": 1, "enabled": true, "files": ["ZFirst.js", "ASecond.js"]})
    );
    assert!(f
        .inject()
        .contains("Inject: installed local patches ZFirst.js, ASecond.js"));
    assert_eq!(
        f.names(),
        [
            "RPGMrtBootGuard",
            "Fixture",
            "TranslatorTextFit",
            "RPGMrtLocal_ZFirst",
            "RPGMrtLocal_ASecond"
        ]
    );
    let entries = f.entries();
    assert_eq!(entries[1]["parameters"]["greeting"], "Hello there");
    assert!(entries[3]["description"].is_string());
    assert_eq!(entries[3]["status"], true);
    assert_eq!(entries[3]["parameters"], json!({}));

    let copy = f.copy();
    let first = copy.join("js/plugins/RPGMrtLocal_ZFirst.js");
    let second = copy.join("js/plugins/RPGMrtLocal_ASecond.js");
    assert_eq!(fs::read_to_string(&first).unwrap(), FIRST);
    assert_eq!(fs::read_to_string(&second).unwrap(), SECOND);
    let paths = [copy.join("js/plugins.js"), first.clone(), second.clone()];
    let snapshot = || {
        paths.each_ref().map(|path| {
            (
                fs::read(path).unwrap(),
                fs::metadata(path).unwrap().modified().unwrap(),
            )
        })
    };
    let before = snapshot();
    f.inject();
    assert_eq!(snapshot(), before);

    success(
        Command::new("node")
            .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/local_patches.js"))
            .current_dir(&copy)
            .output()
            .expect("install Node.js to run the local patch runtime fixture"),
    );

    success(f.patch(&["--disable"]));
    f.inject();
    assert_eq!(
        f.names(),
        ["RPGMrtBootGuard", "Fixture", "TranslatorTextFit"]
    );
    assert!(!first.exists());
    assert!(!second.exists());
    assert_eq!(
        fs::read_to_string(f.store().join("ZFirst.js")).unwrap(),
        FIRST
    );
    success(f.patch(&["--remove", "ZFirst.js"]));
    assert!(!f.store().join("ZFirst.js").exists());
    assert!(fs::read_dir(f.store()).unwrap().any(|entry| {
        let path = entry.unwrap().path().join("ZFirst.js");
        fs::read_to_string(path).is_ok_and(|contents| contents == FIRST)
    }));
    assert_eq!(
        fs::read_to_string(f.game.join("js/plugins.js")).unwrap(),
        PLUGINS
    );
    assert!(!f.game.join("js/plugins/RPGMrtLocal_ZFirst.js").exists());
}

#[test]
fn syntax_errors_are_refused_at_add_time() {
    let f = Fixture::new();
    let result = f.add("Broken.js", "var = ;");
    assert!(!result.status.success());
    let error = String::from_utf8_lossy(&result.stderr);
    assert!(
        error.contains("Broken.js: JavaScript syntax error"),
        "{error}"
    );
    assert!(!f.store().exists());
}

#[test]
fn export_is_byte_identical_with_enabled_local_patches() {
    let f = Fixture::new();
    let before = f.export("before.rpgmrt");
    success(f.add("ZFirst.js", FIRST));
    success(f.patch(&["--enable"]));
    f.inject();
    assert!(f.copy().join("js/plugins/RPGMrtLocal_ZFirst.js").is_file());
    assert_eq!(f.export("after.rpgmrt"), before);
}

#[cfg(target_os = "linux")]
#[test]
fn play_starts_with_remaining_patches_when_stored_files_are_missing_or_invalid() {
    use std::os::unix::fs::PermissionsExt;
    use std::time::{Duration, Instant};

    let f = Fixture::new();
    for name in ["Missing.js", "Invalid.js"] {
        success(f.add(name, FIRST));
    }
    success(f.patch(&["--enable"]));
    f.inject();
    success(f.add("Remaining.js", SECOND));
    fs::remove_file(f.store().join("Missing.js")).unwrap();
    write(&f.store().join("Invalid.js"), "var = ;");
    let proton = f.root.join("Proton-Harness");
    let script = proton.join("proton");
    write(
        &script,
        "#!/bin/sh\nprintf '%s\n' \"$PWD\" > launch-record\n",
    );
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    let record = f.copy().join("launch-record");
    let play = || {
        let message = success(f.command(&["launch"], &["--proton", proton.to_str().unwrap()]));
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            if let Ok(recorded) = fs::read_to_string(&record) {
                if !recorded.trim().is_empty() {
                    assert_eq!(Path::new(recorded.trim()), f.copy().canonicalize().unwrap());
                    fs::remove_file(&record).unwrap();
                    return message;
                }
            }
            assert!(
                Instant::now() < deadline,
                "Proton recording did not complete"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    let message = play();
    for expected in [
        "Error: Play: local patches: skipped \"Missing.js\": missing local patch Missing.js",
        "Error: Play: local patches: skipped \"Invalid.js\": Invalid.js: JavaScript syntax error",
        "Play: installed local patches Remaining.js",
    ] {
        assert!(message.contains(expected), "{message}");
    }
    assert!(f.names().iter().any(|name| name == "RPGMrtLocal_Remaining"));
    assert_eq!(
        fs::read_to_string(f.copy().join("js/plugins/RPGMrtLocal_Remaining.js")).unwrap(),
        SECOND
    );
    assert!(!f.copy().join("js/plugins/RPGMrtLocal_Missing.js").exists());
    assert!(!f.copy().join("js/plugins/RPGMrtLocal_Invalid.js").exists());
    success(f.patch(&["--disable"]));
    play();
    assert!(!f
        .copy()
        .join("js/plugins/RPGMrtLocal_Remaining.js")
        .exists());
    assert!(!f
        .names()
        .iter()
        .any(|name| name.starts_with("RPGMrtLocal_")));
}

#[test]
fn a_patch_cannot_replace_a_game_plugin_with_the_reserved_prefix() {
    let f = Fixture::new();
    let path = "js/plugins/RPGMrtLocal_ZFirst.js";
    let original = "window.syntheticAsset = true;";
    write(&f.game.join(path), original);
    success(f.add("ZFirst.js", FIRST));
    success(f.patch(&["--enable"]));
    let message = f.inject();
    assert!(
        message.contains("a file named RPGMrtLocal_ZFirst.js already exists"),
        "{message}"
    );
    assert_eq!(fs::read_to_string(f.copy().join(path)).unwrap(), original);
    assert!(!f.names().iter().any(|name| name == "RPGMrtLocal_ZFirst"));
    success(f.patch(&["--disable"]));
    f.inject();
    assert_eq!(fs::read_to_string(f.copy().join(path)).unwrap(), original);
}

#[test]
fn editing_a_patch_store_cannot_write_inside_the_original_game() {
    let mut f = Fixture::new();
    let relocated = f.home.join("patches");
    fs::rename(&f.game, &relocated).unwrap();
    f.game = relocated;
    let output = f.add("ZFirst.js", FIRST);
    assert!(!output.status.success());
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(
        error.contains("patch store must be outside the original game folder"),
        "{error}"
    );
    assert!(!f.store().exists());
    assert_eq!(
        fs::read_to_string(f.game.join("js/plugins.js")).unwrap(),
        PLUGINS
    );
}

/// `patches.json` without a version reads as version 1, and a
/// newer version is refused without being rewritten.
#[test]
fn the_patch_list_reads_an_unversioned_file_and_refuses_a_newer_one() {
    let f = Fixture::new();
    success(f.add("ZFirst.js", FIRST));
    let manifest = f.store().join("patches.json");
    write(
        &manifest,
        &json!({"enabled": true, "files": ["ZFirst.js"]}).to_string(),
    );
    assert!(success(f.patch(&["--list"])).contains("Local patches: 1 (enabled)"));
    let future = json!({"version": 2, "enabled": true, "files": ["ZFirst.js"]}).to_string();
    write(&manifest, &future);
    for args in [&["--list"][..], &["--disable"][..]] {
        let output = f.patch(args);
        assert!(!output.status.success());
        assert!(String::from_utf8_lossy(&output.stderr).contains("version 2"));
    }
    assert_eq!(fs::read_to_string(&manifest).unwrap(), future);
}
