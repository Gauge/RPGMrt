use std::fs;
use std::process::Command;

#[test]
fn models_test_help_names_how_to_test_the_active_connection() {
    let out = Command::new(env!("CARGO_BIN_EXE_rpgmrt"))
        .args(["models", "test", "--help"])
        .output()
        .unwrap();
    let help = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{help}");
    assert!(
        help.contains("`connection` for the active connection"),
        "{help}"
    );
    assert!(help.contains("<ID|connection>"), "{help}");
}

#[test]
fn models_cli_lists_and_selects_catalogue_models_and_checks_downloads() {
    let root = std::env::temp_dir().join(format!("rpgmrt-models-cli-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let result = std::panic::catch_unwind(|| {
        let run = |args: &[&str]| {
            let out = Command::new(env!("CARGO_BIN_EXE_rpgmrt"))
                .args(args)
                .env("RPGMRT_HOME", &root)
                .output()
                .unwrap();
            let report = format!(
                "{}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
            (out.status.success(), report)
        };
        let id = "hunyuan-hy-mt2-1-8b";
        let model = rpgmrt::runtime::catalogue_model(id).unwrap();
        let (ok, list) = run(&["models"]);
        assert!(ok, "{list}");
        assert!(
            list.contains(id) && list.contains("not downloaded"),
            "{list}"
        );
        let (ok, pair) = run(&["models", "--pair", "ja:en"]);
        assert!(
            ok && pair.contains("Language pair japanese → english"),
            "{pair}"
        );
        assert!(
            pair.contains("best for this pair")
                && pair.contains("Synthetic chrF2")
                && pair
                    .lines()
                    .any(|line| line.starts_with("  ~") && line.ends_with("/min")),
            "{pair}"
        );
        assert!(
            pair.lines()
                .filter(|line| line.contains("/min"))
                .all(|line| {
                    line.trim()
                        .strip_prefix('~')
                        .and_then(|value| value.strip_suffix("/min"))
                        .is_some_and(|value| value.parse::<u64>().is_ok())
                }),
            "{pair}"
        );
        let (ok, calibrated) = run(&["models", "--pair", "es:en"]);
        assert!(
            ok && calibrated.contains("Good · Synthetic chrF2")
                && calibrated.contains("26/34 reference complete"),
            "{calibrated}"
        );
        let (ok, same) = run(&["models", "--pair", "ja:Japanese"]);
        assert!(
            !ok && same.contains("different source and target"),
            "{same}"
        );
        let (ok, absent_test) = run(&["models", "test", id, "--pair", "ja:en"]);
        assert!(!ok && absent_test.contains("Download"), "{absent_test}");
        let (ok, unknown) = run(&["models", "download", "synthetic-unknown"]);
        assert!(!ok && unknown.contains("unavailable"), "{unknown}");
        let (ok, absent) = run(&["models", "use", id]);
        assert!(!ok && absent.contains("Download"), "{absent}");

        fs::create_dir(root.join("models")).unwrap();
        let file = root.join("models").join(&model.download.file_name);
        fs::write(&file, b"synthetic corrupt model").unwrap();
        let (ok, corrupt) = run(&["models", "download", id]);
        assert!(
            !ok && corrupt.contains("deleted unverified file"),
            "{corrupt}"
        );
        assert!(!file.exists());

        // Selection does not load the model. Startup verifies the whole pin.
        fs::File::create(file)
            .unwrap()
            .set_len(model.download.bytes)
            .unwrap();
        let (ok, selected) = run(&["models", "use", id]);
        assert!(ok && selected.contains("In use"), "{selected}");
        let cfg: serde_json::Value =
            serde_json::from_slice(&fs::read(root.join("config.json")).unwrap()).unwrap();
        assert_eq!(cfg["translator"]["managed"], id);
        let (ok, list) = run(&["models"]);
        assert!(ok && list.contains("downloaded · in use"), "{list}");
    });
    fs::remove_dir_all(root).unwrap();
    if let Err(error) = result {
        std::panic::resume_unwind(error);
    }
}

#[test]
fn models_cli_uses_a_tilde_only_for_estimated_pc_speeds() {
    let root = std::env::temp_dir().join(format!("rpgmrt-model-speeds-cli-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let result = std::panic::catch_unwind(|| {
        let hardware = rpgmrt::runtime::Hardware::detect();
        let model = rpgmrt::runtime::catalogue_model("index-translate-2b").unwrap();
        fs::write(root.join("config.json"), r#"{"cpu_only":true}"#).unwrap();
        let history = serde_json::json!({
            "version": 1,
            "measurements": [{
                "identity": {
                    "model": model.id, "sha256": model.download.sha256,
                    "backend": "CPU", "processor": hardware.cpu_model.as_deref().unwrap_or("CPU"),
                },
                "lines_per_minute": 321.0,
            }],
        });
        fs::write(root.join("model-speeds.json"), history.to_string()).unwrap();
        let out = Command::new(env!("CARGO_BIN_EXE_rpgmrt"))
            .args(["models", "--pair", "ja:en"])
            .env("RPGMRT_HOME", &root)
            .output()
            .unwrap();
        assert!(out.status.success(), "{:?}", out.stderr);
        let report = String::from_utf8(out.stdout).unwrap();
        let (measured, estimated): (Vec<_>, Vec<_>) = report
            .lines()
            .map(str::trim)
            .filter(|line| line.contains("/min"))
            .partition(|line| !line.starts_with('~'));
        assert_eq!(measured, ["321/min"], "{report}");
        assert!(!estimated.is_empty(), "{report}");
    });
    fs::remove_dir_all(root).unwrap();
    if let Err(error) = result {
        std::panic::resume_unwind(error);
    }
}

#[test]
fn models_improve_explains_that_one_model_does_everything() {
    let root = std::env::temp_dir().join(format!("rpgmrt-models-improve-{}", std::process::id()));
    fs::create_dir_all(&root).unwrap();
    fs::write(
        root.join("config.json"),
        serde_json::json!({
            "config_version": 4,
            "connections": [
                {"id": "a1", "name": "Living-room PC", "address": "http://192.168.1.50:8080", "model": "large-translate"},
                {"id": "b2", "name": "Laptop", "address": "http://192.168.1.60:8080", "model": "small"}
            ],
            "active_connection": "b2",
            "improve_model": {"connection": "a1"},
        })
        .to_string(),
    )
    .unwrap();
    let run = |args: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_rpgmrt"))
            .args(args)
            .env("RPGMRT_HOME", &root)
            .output()
            .unwrap();
        let report = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        (out.status.success(), report)
    };
    let saved = || -> serde_json::Value {
        serde_json::from_slice(&fs::read(root.join("config.json")).unwrap()).unwrap()
    };
    let result = std::panic::catch_unwind(|| {
        let before = saved();
        let (ok, list) = run(&["models"]);
        assert!(
            ok && list.contains("The selected model does everything"),
            "{list}"
        );
        assert!(!list.contains("Improve model:"), "{list}");
        let (ok, out) = run(&["models", "improve", "Living-room PC"]);
        assert!(
            !ok && out.contains("There is no separate Improve model any more")
                && out.contains("rpgmrt models use"),
            "{out}"
        );
        // Nothing is written: the leftover key stays as it was, ignored.
        assert_eq!(saved(), before);
        let (_, help) = run(&["models", "--help"]);
        assert!(!help.contains("improve"), "{help}");
    });
    fs::remove_dir_all(&root).unwrap();
    if let Err(panic) = result {
        std::panic::resume_unwind(panic);
    }
}
