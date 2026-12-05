//! Bounded, read-only Unity save snapshots shared by Windows and Steam Cloud.

use anyhow::{ensure, Context, Result};
use std::fs::{self, File, Metadata};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

pub(super) const FILE_BYTES: u64 = 1024 * 1024 * 1024;
pub(super) const ENTRIES: usize = 10_000;
const DEPTH: usize = 32;
pub(super) const LIMIT: &str =
    "Unity save backup limit reached (1 GiB of files, 8 MiB of registry data, or 10,000 entries).";
pub(super) const DISK_RESERVE: u64 = 16 * 1024 * 1024;

pub(super) fn backup_root(
    app_dir: &Path,
    original: &Path,
    protected: &[PathBuf],
) -> Result<PathBuf> {
    let mut root = app_dir.canonicalize()?;
    let original = original
        .canonicalize()
        .unwrap_or_else(|_| original.to_owned());
    let game = crate::cache::game_key(&original)?;
    ensure!(
        !root.starts_with(original) && protected.iter().all(|path| !root.starts_with(path)),
        "The app folder is inside the game or a save area."
    );
    for component in ["state", "unity-save-backups", &game] {
        root.push(component);
        ensure_dir(&root)?;
    }
    Ok(root)
}

pub(super) fn ensure_dir(path: &Path) -> Result<()> {
    match fs::create_dir(path) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            real_dir(path)?;
        }
        Err(error) => return Err(error.into()),
    }
    Ok(())
}

pub(super) fn lock(root: &Path) -> Result<File> {
    let lock = root.join(".lock");
    crate::platform::verify_write(root, Path::new(".lock"))?;
    crate::config::lock_file(&lock)
}

pub(super) fn publish(
    root: &Path,
    rebuild: bool,
    save: impl FnOnce(&Path) -> Result<()>,
) -> Result<Option<PathBuf>> {
    let first = root.join("first-play");
    if !rebuild {
        match fs::symlink_metadata(&first) {
            Ok(_) => {
                real_dir(&first)?;
                return Ok(None);
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
    }
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_nanos();
    let destination = if rebuild {
        root.join(format!("rebuild-{stamp}"))
    } else {
        first
    };
    let stage = root.join(format!(".staging-{stamp}-{}", std::process::id()));
    fs::create_dir(&stage)?;
    let outcome = save(&stage).and_then(|()| Ok(fs::rename(&stage, &destination)?));
    if let Err(error) = outcome {
        fs::remove_dir_all(&stage).with_context(|| {
            format!(
                "{error:#}. Could not remove the incomplete save backup at {}",
                stage.display()
            )
        })?;
        return Err(error).context("Could not back up the Unity saves.");
    }
    Ok(Some(destination))
}

fn is_player_log(entry: &fs::DirEntry) -> io::Result<bool> {
    let name = entry.file_name();
    let name = name.to_string_lossy();
    Ok(
        (name.eq_ignore_ascii_case("Player.log") || name.eq_ignore_ascii_case("Player-prev.log"))
            && !entry.file_type()?.is_dir(),
    )
}

pub(super) fn measure_dir(
    path: &Path,
    bytes: &mut u64,
    entries: &mut usize,
    depth: usize,
) -> Result<()> {
    ensure!(depth < DEPTH, "{LIMIT}");
    real_dir(path)?;
    for entry in fs::read_dir(path)? {
        *entries = entries.checked_sub(1).context(LIMIT)?;
        let entry = entry?;
        if is_player_log(&entry)? {
            continue;
        }
        let path = entry.path();
        let meta = fs::symlink_metadata(&path)?;
        ensure!(
            !super::is_link(&meta),
            "Cannot back up a linked save entry."
        );
        if meta.is_dir() {
            measure_dir(&path, bytes, entries, depth + 1)?;
        } else {
            ensure!(meta.is_file(), "Cannot back up a non-file save entry.");
            *bytes = bytes.checked_sub(meta.len()).context(LIMIT)?;
        }
    }
    Ok(())
}

pub(super) fn real_dir(path: &Path) -> Result<Metadata> {
    let meta = fs::symlink_metadata(path)?;
    ensure!(
        meta.is_dir() && !super::is_link(&meta),
        "Cannot back up a linked save folder."
    );
    Ok(meta)
}

pub(super) fn copy_dir(
    from: &Path,
    to: &Path,
    bytes: &mut u64,
    entries: &mut usize,
    depth: usize,
) -> Result<()> {
    ensure!(depth < DEPTH, "{LIMIT}");
    let before = real_dir(from)?;
    fs::create_dir(to)?;
    for entry in fs::read_dir(from)? {
        *entries = entries.checked_sub(1).context(LIMIT)?;
        let entry = entry?;
        if is_player_log(&entry)? {
            continue;
        }
        let path = entry.path();
        let dest = to.join(entry.file_name());
        let meta = fs::symlink_metadata(&path)?;
        ensure!(!super::is_link(&meta), "Cannot back up a linked save file.");
        if meta.is_dir() {
            copy_dir(&path, &dest, bytes, entries, depth + 1)?;
        } else {
            ensure!(meta.is_file(), "Cannot back up a non-file save entry.");
            ensure!(meta.len() <= *bytes, "{LIMIT}");
            let source = open_save(&path)?;
            ensure!(
                unchanged(&meta, &source.metadata()?)?,
                "Unity saves changed during backup. Close the game and try again."
            );
            let mut output = File::create(dest)?;
            let count = io::copy(&mut source.take(meta.len() + 1), &mut output)?;
            ensure!(
                count == meta.len() && unchanged(&meta, &fs::symlink_metadata(path)?)?,
                "Unity saves changed during backup. Close the game and try again."
            );
            output.sync_all()?;
            *bytes -= count;
        }
    }
    ensure!(
        unchanged(&before, &real_dir(from)?)?,
        "Unity saves changed during backup. Close the game and try again."
    );
    Ok(())
}

fn unchanged(before: &Metadata, after: &Metadata) -> io::Result<bool> {
    Ok(!super::is_link(after)
        && before.len() == after.len()
        && same_file(before, after)
        && before.modified()? == after.modified()?)
}

fn open_save(path: &Path) -> io::Result<File> {
    let mut options = File::options();
    options.read(true);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT;
        options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
    }
    #[cfg(target_os = "linux")]
    {
        use rustix::fs::OFlags;
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags((OFlags::NOFOLLOW | OFlags::NONBLOCK).bits() as i32);
    }
    options.open(path)
}

fn same_file(before: &Metadata, after: &Metadata) -> bool {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::fs::MetadataExt;
        before.creation_time() == after.creation_time()
    }
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::MetadataExt;
        before.dev() == after.dev() && before.ino() == after.ino()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn player_logs_do_not_count_toward_or_enter_the_save_snapshot() {
        let temp = crate::platform::tests::TestDir::new();
        let profile = temp.0.join("profile");
        let backup = temp.0.join("backup");
        fs::create_dir_all(profile.join("nested")).unwrap();
        fs::write(profile.join("slot.sav"), b"save").unwrap();
        fs::write(
            profile.join("Player.log"),
            b"engine log bigger than the budget",
        )
        .unwrap();
        fs::write(
            profile.join("nested/PLAYER-PREV.LOG"),
            b"previous engine log",
        )
        .unwrap();
        fs::write(profile.join("nested/notes.log"), b"data").unwrap();

        let mut remaining = 8;
        let mut entries = ENTRIES;
        measure_dir(&profile, &mut remaining, &mut entries, 0).unwrap();
        assert_eq!(remaining, 0);
        let mut bytes = 8;
        let mut entries = ENTRIES;
        copy_dir(&profile, &backup, &mut bytes, &mut entries, 0).unwrap();
        assert_eq!(bytes, 0);
        assert_eq!(fs::read(backup.join("slot.sav")).unwrap(), b"save");
        assert_eq!(fs::read(backup.join("nested/notes.log")).unwrap(), b"data");
        assert!(!backup.join("Player.log").exists());
        assert!(!backup.join("nested/PLAYER-PREV.LOG").exists());
        assert!(profile.join("Player.log").is_file());
        assert!(profile.join("nested/PLAYER-PREV.LOG").is_file());
    }
}
