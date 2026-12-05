use anyhow::{ensure, Context, Result};
use std::fs::{self, File};
use std::io::Read;
use std::path::Path;

/// Each name is one registry component and one LocalLow directory name.
pub(crate) fn names(info: &str) -> Option<(&str, &str)> {
    let mut lines = info.lines().map(str::trim);
    let valid = |name: &&str| {
        !name.is_empty()
            && !matches!(*name, "." | "..")
            && !name
                .chars()
                .any(|c| c.is_control() || matches!(c, '\\' | '[' | ']'))
    };
    Some((lines.next().filter(valid)?, lines.next().filter(valid)?))
}

/// Unity records the company and product that locate its two save stores.
pub(crate) fn info(game: &Path, data: &Path) -> Result<Option<String>> {
    const MAX_BYTES: u64 = 4096;
    let path = game.join(data).join("app.info");
    let meta = match fs::symlink_metadata(&path) {
        Ok(meta) => meta,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error).context("Reading the Unity save identity."),
    };
    ensure!(
        meta.is_file() && !crate::platform::is_link(&meta) && meta.len() <= MAX_BYTES,
        "The Unity save identity is unreadable."
    );
    let mut text = String::new();
    File::open(path)?
        .take(MAX_BYTES + 1)
        .read_to_string(&mut text)?;
    ensure!(
        text.len() as u64 <= MAX_BYTES,
        "The Unity save identity is unreadable."
    );
    Ok(Some(text))
}
