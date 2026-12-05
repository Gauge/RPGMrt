//! Every write into a game copy goes through here.

use anyhow::{bail, ensure, Context as _, Result};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

/// The app's own check that this path in the copy may be written or removed.
/// It is asked before every change, with the path relative to the copy.
pub trait Guard {
    fn check(&self, relative: &Path) -> Result<()>;
}

impl<F: Fn(&Path) -> Result<()>> Guard for F {
    fn check(&self, relative: &Path) -> Result<()> {
        self(relative)
    }
}

/// A game copy that RPGT may write to. Paths use `/` and are relative to it.
pub struct GameCopy<'a> {
    root: &'a Path,
    guard: &'a dyn Guard,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Plain,
    /// On the disk before the call returns.
    Synced,
    /// Readable by this user only.
    Private,
}

impl<'a> GameCopy<'a> {
    pub fn new(root: &'a Path, guard: &'a dyn Guard) -> Self {
        Self { root, guard }
    }

    pub(crate) fn root(&self) -> &Path {
        self.root
    }

    /// The full path, if no part of it leaves the copy or goes through a link.
    pub(crate) fn path(&self, relative: &str) -> Result<PathBuf> {
        ensure!(
            is_safe(relative),
            "not a path inside the game copy: {relative}"
        );
        let mut path = self.root.to_path_buf();
        let parts = relative.split('/');
        let last = parts.clone().count() - 1;
        for (index, part) in parts.enumerate() {
            path.push(part);
            match fs::symlink_metadata(&path) {
                Ok(meta) if meta.file_type().is_symlink() => {
                    bail!("refusing to go through a link: {}", path.display())
                }
                Ok(meta) if index < last && !meta.is_dir() => {
                    bail!("{} is not a folder", path.display())
                }
                Ok(_) => {}
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(error).context(path.display().to_string()),
            }
        }
        Ok(path)
    }

    pub(crate) fn read(&self, relative: &str) -> Result<Option<Vec<u8>>> {
        let path = self.path(relative)?;
        match fs::symlink_metadata(&path) {
            Ok(meta) => ensure!(meta.is_file(), "expected a file at {}", path.display()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error).context(path.display().to_string()),
        }
        match fs::read(&path) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error).context(path.display().to_string()),
        }
    }

    /// Writes only when the content differs. Returns whether it wrote.
    ///
    /// The old file is replaced, never changed in place: in a thin copy it can
    /// be a hard link to the original game's file.
    pub(crate) fn write(&self, relative: &str, bytes: &[u8], kind: Kind) -> Result<bool> {
        if self.read(relative)?.as_deref() == Some(bytes) {
            return Ok(false);
        }
        let path = self.allowed(relative)?;
        let folder = path.parent().context("no folder")?;
        fs::create_dir_all(folder).with_context(|| folder.display().to_string())?;
        let mut name = path.file_name().context("no file name")?.to_owned();
        name.push(format!(".rpgt-{}", std::process::id()));
        let new = path.with_file_name(name);
        let result = write_new(&new, bytes, kind).and_then(|()| fs::rename(&new, &path));
        if result.is_err() {
            let _ = fs::remove_file(&new);
        }
        result.with_context(|| format!("writing {}", path.display()))?;
        Ok(true)
    }

    /// Removes a file or folder. Returns whether there was one.
    pub(crate) fn remove(&self, relative: &str) -> Result<bool> {
        self.remove_path(relative, true)
    }

    /// Removes a generated file, leaving any directory at its path intact.
    pub(crate) fn remove_file(&self, relative: &str) -> Result<bool> {
        self.remove_path(relative, false)
    }

    /// Moves a file to an unused backup path in the same copy.
    pub(crate) fn move_file(&self, from: &str, to: &str) -> Result<()> {
        let source = self.allowed(from)?;
        let backup = self.allowed(to)?;
        ensure!(
            fs::symlink_metadata(&source)?.is_file(),
            "expected a file at {}",
            source.display()
        );
        ensure!(!backup.try_exists()?, "{} already exists", backup.display());
        fs::create_dir_all(backup.parent().context("no backup folder")?)?;
        fs::rename(&source, &backup).with_context(|| format!("backing up {}", source.display()))
    }

    fn remove_path(&self, relative: &str, allow_directory: bool) -> Result<bool> {
        let path = self.path(relative)?;
        let meta = match fs::symlink_metadata(&path) {
            Ok(meta) => meta,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
            Err(error) => return Err(error).context(path.display().to_string()),
        };
        let path = self.allowed(relative)?;
        if allow_directory && meta.is_dir() {
            fs::remove_dir_all(&path)
        } else {
            fs::remove_file(&path)
        }
        .with_context(|| format!("removing {}", path.display()))?;
        Ok(true)
    }

    /// Removes the folders above a removed file, as far as they are empty.
    pub(crate) fn prune(&self, relative: &str) -> Result<()> {
        let mut relative = relative;
        while let Some((folder, _)) = relative.rsplit_once('/') {
            let path = self.path(folder)?;
            if !fs::read_dir(&path).is_ok_and(|mut entries| entries.next().is_none()) {
                break;
            }
            self.allowed(folder)?;
            fs::remove_dir(&path).with_context(|| path.display().to_string())?;
            relative = folder;
        }
        Ok(())
    }

    /// Removes a folder tree as far as it holds no files.
    pub(crate) fn remove_empty(&self, folder: &str) -> Result<()> {
        let path = self.path(folder)?;
        if !path.is_dir() {
            return Ok(());
        }
        for entry in fs::read_dir(&path).with_context(|| path.display().to_string())? {
            let entry = entry?;
            if let (true, Ok(name)) = (entry.file_type()?.is_dir(), entry.file_name().into_string())
            {
                self.remove_empty(&format!("{folder}/{name}"))?;
            }
        }
        if fs::read_dir(&path)?.next().is_none() {
            self.allowed(folder)?;
            fs::remove_dir(&path).with_context(|| path.display().to_string())?;
        }
        Ok(())
    }

    fn allowed(&self, relative: &str) -> Result<PathBuf> {
        let path = self.path(relative)?;
        self.guard.check(Path::new(relative))?;
        Ok(path)
    }
}

fn write_new(path: &Path, bytes: &[u8], kind: Kind) -> io::Result<()> {
    let _ = fs::remove_file(path);
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    if kind == Kind::Private {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let mut file: File = options.open(path)?;
    file.write_all(bytes)?;
    if kind == Kind::Synced {
        file.sync_all()?;
    }
    Ok(())
}

/// A relative path that means the same on Linux and Windows and cannot escape.
pub(crate) fn is_safe(path: &str) -> bool {
    path.split('/').all(|part| {
        !part.is_empty()
            && !part.ends_with(['.', ' '])
            && !part
                .chars()
                .any(|c| c.is_control() || r#"\:*?"<>|"#.contains(c))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANY: fn(&Path) -> Result<()> = |_| Ok(());

    #[test]
    fn only_paths_inside_the_copy_are_safe() {
        for good in ["a", "a/b.txt", ".doorstop_version", "a/b c/d"] {
            assert!(is_safe(good), "{good}");
        }
        for bad in [
            "", "/a", "../a", "a/../b", "a/./b", "a//b", "a/", r"a\b", "C:/a", "c:a", "a\0b", "a.",
        ] {
            assert!(!is_safe(bad), "{bad}");
        }
    }

    #[test]
    fn writes_once_and_asks_the_guard_first() {
        let dir = tempfile::tempdir().unwrap();
        let no = |_: &Path| -> Result<()> { bail!("no") };
        let denied = GameCopy::new(dir.path(), &no);
        assert!(denied.write("a/b", b"1", Kind::Plain).is_err());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);

        let copy = GameCopy::new(dir.path(), &ANY);
        assert!(copy.write("a/b", b"1", Kind::Synced).unwrap());
        assert!(!copy.write("a/b", b"1", Kind::Plain).unwrap());
        assert!(denied.remove("a/b").is_err());
        assert!(copy.remove("a/b").unwrap());
        assert!(!copy.remove("a/b").unwrap());
        copy.prune("a/b").unwrap();
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[test]
    fn a_hard_linked_original_keeps_its_content() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("copy")).unwrap();
        fs::write(dir.path().join("original"), b"old").unwrap();
        fs::hard_link(dir.path().join("original"), dir.path().join("copy/file")).unwrap();
        let root = dir.path().join("copy");
        GameCopy::new(&root, &ANY)
            .write("file", b"new", Kind::Plain)
            .unwrap();
        assert_eq!(fs::read(dir.path().join("original")).unwrap(), b"old");
        assert_eq!(fs::read(root.join("file")).unwrap(), b"new");
    }

    #[cfg(unix)]
    #[test]
    fn never_goes_through_a_link() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("original")).unwrap();
        fs::create_dir(dir.path().join("copy")).unwrap();
        std::os::unix::fs::symlink(dir.path().join("original"), dir.path().join("copy/link"))
            .unwrap();
        let root = dir.path().join("copy");
        let copy = GameCopy::new(&root, &ANY);
        assert!(copy.write("link/file", b"x", Kind::Plain).is_err());
        assert!(copy.remove("link").is_err());
        assert_eq!(
            fs::read_dir(dir.path().join("original")).unwrap().count(),
            0
        );
    }
}
