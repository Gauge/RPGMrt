//! Keep OS commands and Linux process internals in the platform layer.

#[test]
fn operating_system_commands_and_proc_reads_stay_in_platform() {
    let forbidden = regex::Regex::new(
        r#"(?s)Command::new\s*\(\s*"cp"|"(?:xdg-open|explorer\.exe)"|"/proc(?:/|")"#,
    )
    .unwrap();
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut directories = vec![root.clone()];
    while let Some(dir) = directories.pop() {
        for entry in std::fs::read_dir(dir).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            if path == root.join("platform") {
                continue;
            }
            if entry.file_type().unwrap().is_dir() {
                directories.push(path);
            } else if path.extension().is_some_and(|ext| ext == "rs") {
                let text = std::fs::read_to_string(&path).unwrap();
                assert!(
                    !forbidden.is_match(&text),
                    "OS access outside platform: {}",
                    path.display()
                );
            }
        }
    }
}
