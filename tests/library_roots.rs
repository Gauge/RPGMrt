use std::fs;
use std::path::Path;
use std::process::Command;

fn game(root: &Path, name: &str) {
    let path = root.join(name);
    fs::create_dir_all(path.join("data")).unwrap();
    fs::create_dir_all(path.join("js")).unwrap();
    fs::write(path.join("data/System.json"), "{}").unwrap();
    fs::write(path.join("js/rmmz_core.js"), "// synthetic MZ layout").unwrap();
}

#[test]
fn library_reads_multiple_roots_and_path_option_replaces_them() {
    let root = std::env::temp_dir().join(format!("rpgmrt-library-roots-{}", std::process::id()));
    let home = root.join("home");
    let library_a = root.join("games-a");
    let library_b = root.join("games-b");
    fs::create_dir_all(&home).unwrap();
    game(&library_a, "Library Fixture A");
    game(&library_b, "Library Fixture B");
    let cfg = serde_json::json!({
        "library_paths": [library_a, library_a, library_b],
        "library_path": "/legacy-must-not-be-used",
    });
    fs::write(home.join("config.json"), cfg.to_string()).unwrap();

    let library = |option: Option<&Path>| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_rpgmrt"));
        cmd.env("RPGMRT_HOME", &home).arg("library");
        if let Some(path) = option {
            cmd.arg("--path").arg(path);
        }
        let out = cmd.output().unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap()
    };
    let all = library(None);
    assert_eq!(all.matches("Library Fixture A").count(), 1, "{all}");
    assert_eq!(all.matches("Library Fixture B").count(), 1, "{all}");
    let selected = library(Some(&library_b));
    assert!(!selected.contains("Library Fixture A"), "{selected}");
    assert!(selected.contains("Library Fixture B"), "{selected}");

    fs::remove_dir_all(root).unwrap();
}
