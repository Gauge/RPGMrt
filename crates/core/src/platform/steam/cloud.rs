use super::super::unity_backups::{
    backup_root, copy_dir, ensure_dir, lock, measure_dir, publish, real_dir, DISK_RESERVE, ENTRIES,
    FILE_BYTES, LIMIT,
};
use anyhow::{ensure, Context, Result};
use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub(super) fn backup(
    app_dir: &Path,
    original: &Path,
    id: u64,
    installations: Vec<PathBuf>,
) -> Result<Option<PathBuf>> {
    let installations = existing_installations(installations)?;
    let id = id.to_string();
    let sources = sources(&installations, &id)?;
    if sources.is_empty() {
        return Ok(None);
    }
    let game = backup_root(app_dir, original, &installations)?;
    let _lock = lock(&game)?;
    let cloud = game.join("SteamCloud");
    ensure_dir(&cloud)?;
    let app = cloud.join(&id);
    ensure_dir(&app)?;
    publish(&app, false, |stage| {
        snapshot(stage, &installations, &sources)
    })
}

fn existing_installations(paths: Vec<PathBuf>) -> Result<Vec<PathBuf>> {
    let mut found = BTreeSet::new();
    for path in paths.into_iter().filter(|path| path.is_absolute()) {
        match path.canonicalize() {
            Ok(root) => {
                real_dir(&root)?;
                found.insert(root);
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error).context("Could not read a Steam installation."),
        }
    }
    Ok(found.into_iter().collect())
}

struct Source {
    installation: usize,
    account: PathBuf,
    remote: PathBuf,
}

fn sources(installations: &[PathBuf], id: &str) -> Result<Vec<Source>> {
    let mut result = Vec::new();
    for (installation, root) in installations.iter().enumerate() {
        let userdata = root.join("userdata");
        if !present_dir(&userdata)? {
            continue;
        }
        for entry in fs::read_dir(&userdata)? {
            let entry = entry?;
            let account = entry.file_name();
            if !account
                .to_str()
                .is_some_and(|name| !name.is_empty() && name.bytes().all(|b| b.is_ascii_digit()))
            {
                continue;
            }
            let folder = entry.path();
            if present_dir(&folder)? {
                let app = folder.join(id);
                if present_dir(&app)? {
                    let remote = app.join("remote");
                    if present_dir(&remote)? && fs::read_dir(&remote)?.next().transpose()?.is_some()
                    {
                        ensure!(result.len() < ENTRIES, "{LIMIT}");
                        result.push(Source {
                            installation,
                            account: PathBuf::from(account),
                            remote,
                        });
                    }
                }
            }
        }
    }
    Ok(result)
}

fn present_dir(path: &Path) -> Result<bool> {
    match real_dir(path) {
        Ok(_) => Ok(true),
        Err(error)
            if error
                .downcast_ref::<io::Error>()
                .is_some_and(|e| e.kind() == io::ErrorKind::NotFound) =>
        {
            Ok(false)
        }
        Err(error) => Err(error),
    }
}

fn snapshot(stage: &Path, installations: &[PathBuf], sources: &[Source]) -> Result<()> {
    let mut remaining = FILE_BYTES;
    let mut entries = ENTRIES - sources.len();
    for source in sources {
        measure_dir(&source.remote, &mut remaining, &mut entries, 0)?;
    }
    let mut bytes = FILE_BYTES - remaining;
    ensure!(
        super::super::free_space(stage)? >= bytes + DISK_RESERVE,
        "There is not enough disk space for the Unity save backup."
    );
    let mut entries = ENTRIES - sources.len();
    for source in sources {
        let install = stage.join(format!("steam-{}", source.installation + 1));
        let root = &installations[source.installation];
        if !install.try_exists()? {
            fs::create_dir(&install)?;
            fs::write(install.join("installation.txt"), root.display().to_string())?;
        }
        let account = install.join(&source.account);
        fs::create_dir(&account)?;
        copy_dir(
            &source.remote,
            &account.join("remote"),
            &mut bytes,
            &mut entries,
            0,
        )?;
    }
    ensure!(
        bytes == 0,
        "Unity saves changed during backup. Close the game and try again."
    );
    Ok(())
}
