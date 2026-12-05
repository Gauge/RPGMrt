use std::path::Path;
use std::process::Command;

fn git(args: &[&str]) -> Option<String> {
    let output = Command::new("git").args(args).output().ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

fn main() {
    println!("cargo:rerun-if-changed=Cargo.toml");
    println!("cargo:rerun-if-changed=../../Cargo.toml");
    // In a linked worktree HEAD is local and branch refs belong to the common
    // git directory. Ask Git for the paths so either checkout layout works.
    if git(&["rev-parse", "--git-dir"]).is_some() {
        let branch = git(&["symbolic-ref", "-q", "HEAD"]);
        for name in ["HEAD", "packed-refs"].into_iter().chain(branch.as_deref()) {
            if let Some(path) = git(&["rev-parse", "--git-path", name]) {
                if Path::new(&path).exists() {
                    println!("cargo:rerun-if-changed={path}");
                } else if let Some(dir) = Path::new(&path).parent() {
                    // A packed branch gains a loose ref on its next commit.
                    println!("cargo:rerun-if-changed={}", dir.display());
                }
            }
        }
    }
    let version = env!("CARGO_PKG_VERSION");
    // A source export (git archive) has no repository; the packager passes
    // the commit it exported so the build is still identifiable.
    println!("cargo:rerun-if-env-changed=RPGMRT_BUILD_COMMIT");
    let exported = std::env::var("RPGMRT_BUILD_COMMIT")
        .ok()
        .filter(|hash| !hash.is_empty() && hash.bytes().all(|b| b.is_ascii_hexdigit()));
    if let Some(hash) = exported
        .as_ref()
        .filter(|hash| hash.len() == 40)
        .cloned()
        .or_else(|| git(&["rev-parse", "HEAD"]))
    {
        println!("cargo:rustc-env=RPGT_FULL_COMMIT={hash}");
    }
    if let Some(hash) = exported.or_else(|| git(&["rev-parse", "--short", "HEAD"])) {
        println!("cargo:rustc-env=RPGT_VERSION={version}+{hash}");
    } else {
        println!("cargo:rustc-env=RPGT_VERSION={version}");
    }
}
