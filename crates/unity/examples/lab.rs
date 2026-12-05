//! Prepares a lab copy of a game and answers it with marked text. No model.
//!
//! `lab install <copy> <plugin dll> <package folder>` downloads with curl;
//! `lab serve <copy> <seconds>` runs beside the game; `lab remove <copy>`.
//! Prints counts only, never game text.

use anyhow::{bail, ensure, Context as _, Result};
use rpgt_unity::{detect, install, packages, Batch, Bridge, GameCopy, Launch, Translator};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Default)]
struct Marker(AtomicUsize);

impl Translator for Marker {
    fn translate(&self, batch: Batch) {
        let before = self.0.fetch_add(batch.lines.len(), Ordering::SeqCst);
        println!("asked for {} lines", batch.lines.len());
        std::thread::spawn(move || {
            // Slower than the first reply, so that it comes from memory later.
            std::thread::sleep(Duration::from_secs(if before == 0 { 33 } else { 1 }));
            let used = batch.lines.into_iter().map(|mut line| {
                let text = format!("[EN] {}", line.text());
                line.answer(&text)
            });
            println!("answered {} lines", used.filter(|used| *used).count());
        });
    }
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let root = Path::new(args.get(1).context("which copy?")?);
    let inside = |path: &Path| {
        ensure!(path.is_relative(), "outside the copy");
        Ok(())
    };
    let copy = GameCopy::new(root, &inside);
    let game = detect(root)?;
    match args[..] {
        ["install", _, plugin, folder] => {
            println!("{:?} {:?} {:?}", game.backend, game.unity, game.loader);
            let packages = packages::for_game(&game).map_err(anyhow::Error::msg)?;
            let files = packages::collect(&packages, &std::fs::read(plugin)?, |package| {
                let to = Path::new(folder).join(package.name);
                let mut curl = std::process::Command::new("curl");
                curl.args(["-fsSL", "-o"]).arg(&to).arg(package.url);
                ensure!(to.exists() || curl.status()?.success());
                Ok(to)
            })?;
            for _ in 0..2 {
                let changes = install::install(&copy, &files)?;
                let config = install::configure(&copy, "ja", "en")?;
                let known = install::translations(&copy, "en", [])?;
                println!(
                    "wrote {} files, config {config}, known {known}",
                    changes.written.len()
                );
            }
        }
        ["serve", _, seconds] => {
            let bridge = Bridge::start(Arc::new(Marker::default()))?;
            install::start_session(
                &copy,
                &Launch::new(&game, bridge.connection(), serde_json::Value::Null),
            )?;
            let end = Instant::now() + Duration::from_secs(seconds.parse()?);
            while Instant::now() < end {
                std::thread::sleep(Duration::from_millis(200));
            }
            drop(bridge);
            install::end_session(&copy)?;
            println!("stopped");
        }
        ["remove", _] => println!("kept {}", install::uninstall(&copy)?.len()),
        _ => bail!("install, serve or remove"),
    }
    Ok(())
}
