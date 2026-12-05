//! Desktop integration for GUI paths.

use std::path::{Path, PathBuf};

pub(super) use crate::platform::reveal_path;

#[allow(
    clippy::disallowed_methods,
    reason = "The Activity export worker resolves and creates the destination"
)]
pub(super) fn activity_export_path(originals: &[PathBuf]) -> anyhow::Result<PathBuf> {
    let home =
        dirs::home_dir().ok_or_else(|| anyhow::anyhow!("could not locate your home folder"))?;
    let docs = dirs::document_dir().unwrap_or_else(|| home.join("Documents"));
    let mut game_dirs = Vec::new();
    for path in originals {
        match path.canonicalize() {
            Ok(path) => game_dirs.push(path),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => (),
            Err(error) => return Err(error.into()),
        }
    }
    let safe = |path: &Path| {
        anyhow::ensure!(
            !game_dirs.iter().any(|original| path.starts_with(original)),
            "the Documents folder is inside a game folder"
        );
        Ok(())
    };
    let dir = match docs.canonicalize() {
        Ok(path) => path,
        Err(error)
            if error.kind() == std::io::ErrorKind::NotFound && docs == home.join("Documents") =>
        {
            let path = home.canonicalize()?.join("Documents");
            safe(&path)?;
            match std::fs::create_dir(&path) {
                Ok(()) => (),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => (),
                Err(error) => return Err(error.into()),
            }
            path.canonicalize()?
        }
        Err(error) => return Err(error.into()),
    };
    safe(&dir)?;
    let time = chrono::Local::now().format("%Y%m%d-%H%M%S-%3f");
    Ok(dir.join(format!("RPGT-activity-{time}.jsonl")))
}
