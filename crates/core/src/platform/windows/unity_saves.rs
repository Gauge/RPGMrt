//! Windows Unity uses the real profile. Snapshot it without opening any
//! original save or registry key for writing.

use crate::platform::unity_backups::{
    backup_root, copy_dir, lock, measure_dir, publish, real_dir, DISK_RESERVE, ENTRIES, FILE_BYTES,
    LIMIT,
};
use anyhow::{ensure, Context, Result};
use std::fs::{self, File};
use std::io::{self, Write};
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{
    ERROR_FILE_NOT_FOUND, ERROR_MORE_DATA, ERROR_NO_MORE_ITEMS, ERROR_SUCCESS, FILETIME,
};
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegEnumKeyExW, RegEnumValueW, RegOpenKeyExW, RegQueryInfoKeyW, HKEY,
    HKEY_CURRENT_USER, KEY_READ, REG_BINARY, REG_DWORD, REG_LINK, REG_OPTION_OPEN_LINK,
};
use windows_sys::Win32::UI::Shell::{
    FOLDERID_LocalAppDataLow, SHGetKnownFolderPath, KF_FLAG_DONT_VERIFY,
};

const REG_BYTES: usize = 8 * 1024 * 1024;
const DEPTH: usize = 32;
const WARNING: &str = ".backup-warning";

pub(crate) fn backup_unity_saves(
    original: &Path,
    install: &Path,
    data: &Path,
    rebuild: bool,
    log: &mut dyn FnMut(&str),
) {
    if let Err(error) = try_backup(original, install, data, rebuild, log) {
        warn_once(original, &error, log);
    }
}

fn try_backup(
    original: &Path,
    install: &Path,
    data: &Path,
    rebuild: bool,
    log: &mut dyn FnMut(&str),
) -> Result<()> {
    let low = local_low()?;
    let profile_saves = low.canonicalize().unwrap_or_else(|_| low.clone());
    let root = backup_root(&crate::config::app_dir(), original, &[profile_saves])?;
    let _lock = lock(&root)?;
    backup_at(
        &root,
        original,
        rebuild,
        |stage| {
            let info = crate::engine::unity::save_identity::info(install, data)?
                .context("Cannot identify the Unity saves because app.info is missing.")?;
            let (company, product) = crate::engine::unity::save_identity::names(&info)
                .context("The Unity save identity is invalid.")?;
            let key = format!(r"Software\{company}\{product}");
            snapshot(stage, &low, company, product, &key)
        },
        log,
    );
    Ok(())
}

fn backup_at(
    root: &Path,
    original: &Path,
    rebuild: bool,
    save: impl FnOnce(&Path) -> Result<()>,
    log: &mut dyn FnMut(&str),
) {
    match publish(root, rebuild, save) {
        Ok(Some(destination)) => {
            // A later failure should be visible after a successful backup.
            let _ = fs::remove_file(root.join(WARNING));
            log(&format!(
                "Backed up Windows Unity saves to {}",
                destination.display()
            ));
        }
        Ok(None) => {}
        Err(error) => {
            let recorded = (|| -> Result<bool> {
                let path = root.join(WARNING);
                if crate::config::read_regular(&path)?.is_some() {
                    return Ok(true);
                }
                crate::platform::verify_write(root, Path::new(WARNING))?;
                crate::config::atomic_write(&path, b"warned")?;
                Ok(false)
            })();
            match recorded {
                Ok(false) => warn(&error, log),
                Ok(true) => {}
                Err(_) => warn_once(original, &error, log),
            }
        }
    }
}

fn warn_once(original: &Path, error: &anyhow::Error, log: &mut dyn FnMut(&str)) {
    use std::collections::HashSet;
    use std::sync::{LazyLock, Mutex};
    static WARNED: LazyLock<Mutex<HashSet<PathBuf>>> = LazyLock::new(|| Mutex::new(HashSet::new()));
    if WARNED
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .insert(original.to_owned())
    {
        warn(error, log);
    }
}

fn warn(error: &anyhow::Error, log: &mut dyn FnMut(&str)) {
    log(&format!(
        "Windows Unity saves were not backed up ({}).",
        error.root_cause().to_string().trim_end_matches('.')
    ));
}

fn local_low() -> Result<PathBuf> {
    let mut wide = null_mut();
    // The shell allocates the returned NUL-terminated path with CoTaskMemAlloc.
    let status = unsafe {
        SHGetKnownFolderPath(
            &FOLDERID_LocalAppDataLow,
            KF_FLAG_DONT_VERIFY as u32,
            null_mut(),
            &mut wide,
        )
    };
    if status < 0 || wide.is_null() {
        if !wide.is_null() {
            unsafe { CoTaskMemFree(wide.cast()) };
        }
        anyhow::bail!("Could not find the Windows LocalLow save folder.");
    }
    let path = unsafe {
        let len = (0..)
            .position(|i| *wide.add(i) == 0)
            .expect("a terminated shell path");
        let path = PathBuf::from(std::ffi::OsString::from_wide(std::slice::from_raw_parts(
            wide, len,
        )));
        CoTaskMemFree(wide.cast());
        path
    };
    Ok(path)
}

fn snapshot(stage: &Path, low: &Path, company: &str, product: &str, key: &str) -> Result<()> {
    snapshot_with_space(
        stage,
        low,
        company,
        product,
        key,
        crate::platform::free_space,
    )
}

fn snapshot_with_space(
    stage: &Path,
    low: &Path,
    company: &str,
    product: &str,
    key: &str,
    free_space: impl FnOnce(&Path) -> Result<u64>,
) -> Result<()> {
    let source = if let Some(company_dir) = named(low, company)? {
        if let Some(product_dir) = named(&company_dir, product)? {
            let to = stage
                .join("LocalLow")
                .join(
                    company_dir
                        .file_name()
                        .context("Missing save company folder name.")?,
                )
                .join(
                    product_dir
                        .file_name()
                        .context("Missing save product folder name.")?,
                );
            Some((product_dir, to))
        } else {
            None
        }
    } else {
        None
    };
    let mut remaining = FILE_BYTES;
    if let Some((from, _)) = &source {
        let mut entries = ENTRIES;
        measure_dir(from, &mut remaining, &mut entries, 0)?;
    }
    let data = if let Some(opened) = Key::open_path(key)? {
        let mut text = String::from("\u{feff}Windows Registry Editor Version 5.00\r\n");
        let mut remaining = ENTRIES;
        write_key(
            &opened,
            &format!(r"HKEY_CURRENT_USER\{key}"),
            &mut text,
            &mut remaining,
            0,
        )?;
        Some(
            text.encode_utf16()
                .flat_map(u16::to_le_bytes)
                .collect::<Vec<_>>(),
        )
    } else {
        None
    };
    let mut file_bytes = FILE_BYTES - remaining;
    let reg_bytes = data.as_ref().map_or(0, |bytes| bytes.len() as u64);
    if file_bytes != 0 || reg_bytes != 0 {
        ensure!(
            free_space(stage)? >= file_bytes + reg_bytes + DISK_RESERVE,
            "There is not enough disk space for the Unity save backup."
        );
    }
    if let Some((from, to)) = source {
        fs::create_dir_all(to.parent().expect("the backup has a parent"))?;
        let mut entries = ENTRIES;
        copy_dir(&from, &to, &mut file_bytes, &mut entries, 0)?;
    }
    if let Some(bytes) = data {
        let mut file = File::create(stage.join("PlayerPrefs.reg"))?;
        file.write_all(&bytes)?;
        file.sync_all()?;
    }
    Ok(())
}

fn named(parent: &Path, name: &str) -> Result<Option<PathBuf>> {
    match real_dir(parent) {
        Ok(_) => {}
        Err(error)
            if error
                .downcast_ref::<io::Error>()
                .is_some_and(|e| e.kind() == io::ErrorKind::NotFound) =>
        {
            return Ok(None)
        }
        Err(error) => return Err(error),
    }
    let wanted: String = name
        .trim_end_matches(['.', ' '])
        .chars()
        .map(|c| if r#"<>:"/\|?*"#.contains(c) { '_' } else { c })
        .flat_map(char::to_lowercase)
        .collect();
    ensure!(!wanted.is_empty(), "The Unity save folder name is invalid.");
    let mut found = None;
    for entry in fs::read_dir(parent)? {
        let entry = entry?;
        if entry.file_name().to_string_lossy().to_lowercase() == wanted {
            ensure!(
                found.is_none(),
                "Several Windows save folders match this Unity game."
            );
            real_dir(&entry.path())?;
            found = Some(entry.path());
        }
    }
    Ok(found)
}

struct Key(HKEY);

impl Key {
    fn open_path(path: &str) -> Result<Option<Self>> {
        let mut current = None::<Self>;
        for name in path.split('\\') {
            let parent = current.as_ref().map_or(HKEY_CURRENT_USER, |key| key.0);
            let Some(key) = Self::open(parent, name)? else {
                return Ok(None);
            };
            current = Some(key);
        }
        Ok(current)
    }

    fn open(parent: HKEY, name: &str) -> Result<Option<Self>> {
        let wide: Vec<_> = name.encode_utf16().chain([0]).collect();
        let mut key = null_mut();
        // The handle is read-only and the final component is not followed as a registry link.
        let code = unsafe {
            RegOpenKeyExW(
                parent,
                wide.as_ptr(),
                REG_OPTION_OPEN_LINK,
                KEY_READ,
                &mut key,
            )
        };
        if code == ERROR_FILE_NOT_FOUND {
            return Ok(None);
        }
        status(code)?;
        Ok(Some(Self(key)))
    }

    fn modified(&self) -> Result<(u32, u32)> {
        let mut time = FILETIME::default();
        status(unsafe {
            RegQueryInfoKeyW(
                self.0,
                null_mut(),
                null_mut(),
                null(),
                null_mut(),
                null_mut(),
                null_mut(),
                null_mut(),
                null_mut(),
                null_mut(),
                null_mut(),
                &mut time,
            )
        })?;
        Ok((time.dwHighDateTime, time.dwLowDateTime))
    }
}

impl Drop for Key {
    fn drop(&mut self) {
        unsafe { RegCloseKey(self.0) };
    }
}

fn status(code: u32) -> Result<()> {
    if code == ERROR_MORE_DATA {
        anyhow::bail!("{LIMIT}");
    }
    if code != ERROR_SUCCESS {
        return Err(io::Error::from_raw_os_error(code as i32))
            .context("Reading the Unity registry key.");
    }
    Ok(())
}

fn write_key(
    key: &Key,
    path: &str,
    out: &mut String,
    remaining: &mut usize,
    depth: usize,
) -> Result<()> {
    use std::fmt::Write as _;
    ensure!(depth < DEPTH, "{LIMIT}");
    let before = key.modified()?;
    ensure!(2 * (out.len() + path.len() + 6) <= REG_BYTES, "{LIMIT}");
    write!(out, "\r\n[{path}]\r\n")?;
    let mut name = vec![0u16; 16_384];
    for index in 0.. {
        let mut name_len = name.len() as u32;
        let (mut kind, mut size) = (0, 0);
        let code = unsafe {
            RegEnumValueW(
                key.0,
                index,
                name.as_mut_ptr(),
                &mut name_len,
                null_mut(),
                &mut kind,
                null_mut(),
                &mut size,
            )
        };
        if code == ERROR_NO_MORE_ITEMS {
            break;
        }
        status(code)?;
        *remaining = remaining.checked_sub(1).context(LIMIT)?;
        let title = String::from_utf16(&name[..name_len as usize])?;
        ensure!(
            kind != REG_LINK && !title.chars().any(char::is_control),
            "Cannot back up this Unity registry value."
        );
        ensure!(
            2 * (out.len() + title.len() * 2 + 32 + size as usize * 4) <= REG_BYTES,
            "{LIMIT}"
        );
        let mut data = vec![0; size as usize];
        let mut next_len = name.len() as u32;
        status(unsafe {
            RegEnumValueW(
                key.0,
                index,
                name.as_mut_ptr(),
                &mut next_len,
                null_mut(),
                &mut kind,
                data.as_mut_ptr(),
                &mut size,
            )
        })?;
        ensure!(
            kind != REG_LINK
                && Some(title.as_str())
                    == String::from_utf16(&name[..next_len as usize])
                        .ok()
                        .as_deref(),
            "Unity registry settings changed during backup. Close the game and try again."
        );
        data.truncate(size as usize);
        if title.is_empty() {
            out.push_str("@=");
        } else {
            write!(
                out,
                "\"{}\"=",
                title.replace('\\', "\\\\").replace('"', "\\\"")
            )?;
        }
        if let (REG_DWORD, Ok(raw)) = (kind, <[u8; 4]>::try_from(data.as_slice())) {
            write!(out, "dword:{:08x}", u32::from_le_bytes(raw))?;
        } else {
            if kind == REG_BINARY {
                out.push_str("hex:");
            } else {
                write!(out, "hex({kind:x}):")?;
            }
            for (i, byte) in data.iter().enumerate() {
                if i != 0 {
                    if i % 24 == 0 {
                        out.push_str(",\\\r\n  ");
                    } else {
                        out.push(',');
                    }
                }
                write!(out, "{byte:02x}")?;
            }
        }
        out.push_str("\r\n");
    }
    for index in 0.. {
        let mut len = name.len() as u32;
        let code = unsafe {
            RegEnumKeyExW(
                key.0,
                index,
                name.as_mut_ptr(),
                &mut len,
                null(),
                null_mut(),
                null_mut(),
                null_mut(),
            )
        };
        if code == ERROR_NO_MORE_ITEMS {
            break;
        }
        status(code)?;
        *remaining = remaining.checked_sub(1).context(LIMIT)?;
        let child = String::from_utf16(&name[..len as usize])?;
        ensure!(
            !child.contains([']', '[', '\\']) && !child.chars().any(char::is_control),
            "Cannot back up this Unity registry subkey."
        );
        let child_key =
            Key::open(key.0, &child)?.context("A Unity registry key disappeared during backup.")?;
        write_key(
            &child_key,
            &format!(r"{path}\{child}"),
            out,
            remaining,
            depth + 1,
        )?;
    }
    ensure!(
        before == key.modified()?,
        "Unity registry settings changed during backup. Close the game and try again."
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::tests::TestDir;
    use windows_sys::Win32::System::Registry::{
        RegCreateKeyExW, RegDeleteTreeW, RegSetValueExW, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE,
        REG_SZ,
    };

    #[test]
    fn unity_backups_keep_first_play_and_snapshot_again_on_rebuild() {
        let temp = TestDir::new();
        let low = temp.0.join("LocalLow");
        let root = temp.0.join("backups");
        fs::create_dir(&root).unwrap();
        let company = format!(
            "RPGT-test-{}",
            temp.0.file_name().unwrap().to_string_lossy()
        );
        let save = low.join(&company).join("Product");
        fs::create_dir_all(&save).unwrap();
        let slot = save.join("slot.sav");
        fs::write(&slot, b"first").unwrap();
        let company_key = format!(r"Software\{company}");
        let registry = format!(r"{company_key}\Product");
        struct Cleanup(Vec<u16>);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, self.0.as_ptr()) };
            }
        }
        let _cleanup = Cleanup(company_key.encode_utf16().chain([0]).collect());
        let registry_wide: Vec<_> = registry.encode_utf16().chain([0]).collect();
        let mut opened = null_mut();
        status(unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                registry_wide.as_ptr(),
                0,
                null(),
                REG_OPTION_NON_VOLATILE,
                KEY_SET_VALUE,
                null(),
                &mut opened,
                null_mut(),
            )
        })
        .unwrap();
        let key = Key(opened);
        let name: Vec<_> = "Slot".encode_utf16().chain([0]).collect();
        let set = |value: &[u8]| {
            status(unsafe {
                RegSetValueExW(
                    key.0,
                    name.as_ptr(),
                    0,
                    REG_SZ,
                    value.as_ptr(),
                    value.len() as u32,
                )
            })
            .unwrap();
        };
        set(b"X\0\0\0");
        let store = |stage: &Path| snapshot(stage, &low, &company, "Product", &registry);
        let first = publish(&root, false, store).unwrap().unwrap();
        fs::write(&slot, b"second").unwrap();
        set(b"Y\0\0\0");
        assert!(publish(&root, false, |_| panic!(
            "first Play must be backed up only once"
        ))
        .unwrap()
        .is_none());
        let rebuilt = publish(&root, true, store).unwrap().unwrap();
        let backed_slot = Path::new("LocalLow")
            .join(&company)
            .join("Product/slot.sav");
        assert_eq!(fs::read(first.join(&backed_slot)).unwrap(), b"first");
        assert_eq!(fs::read(rebuilt.join(backed_slot)).unwrap(), b"second");
        assert_eq!(fs::read(&slot).unwrap(), b"second");
        let reg = |dir: &Path| {
            let bytes = fs::read(dir.join("PlayerPrefs.reg")).unwrap();
            String::from_utf16(
                &bytes
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|pair| u16::from_le_bytes(*pair))
                    .collect::<Vec<_>>(),
            )
            .unwrap()
        };
        assert!(reg(&first).contains(r#""Slot"=hex(1):58,00,00,00"#));
        assert!(reg(&rebuilt).contains(r#""Slot"=hex(1):59,00,00,00"#));
    }

    #[test]
    fn unity_backup_limit_keeps_the_previous_backup() {
        let temp = TestDir::new();
        let low = temp.0.join("LocalLow");
        let save = low.join("Company/Product");
        fs::create_dir_all(&save).unwrap();
        let root = temp.0.join("backups");
        fs::create_dir(&root).unwrap();
        let registry = r"Software\RPGT-test-absent\Product";
        let store = |stage: &Path| snapshot(stage, &low, "Company", "Product", registry);
        let first = publish(&root, false, store).unwrap().unwrap();
        File::create(save.join("large.sav"))
            .unwrap()
            .set_len(FILE_BYTES + 1)
            .unwrap();
        let error = publish(&root, true, store).unwrap_err();
        assert!(format!("{error:#}").contains("save backup limit reached"));
        assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
        assert!(first.is_dir() && save.join("large.sav").is_file());
    }

    #[test]
    fn unity_backup_failure_warns_once_across_play_and_rebuild() {
        let temp = TestDir::new();
        let original = temp.0.join("game");
        let missing_info = |_: &Path| -> Result<()> { anyhow::bail!("app.info is missing") };
        let mut messages = Vec::new();
        let mut log = |message: &str| messages.push(message.to_owned());
        backup_at(&temp.0, &original, false, missing_info, &mut log);
        backup_at(&temp.0, &original, true, missing_info, &mut log);
        assert_eq!(
            messages,
            ["Windows Unity saves were not backed up (app.info is missing)."]
        );
        assert!(!temp.0.join("first-play").exists());
    }

    #[test]
    fn unity_backup_checks_disk_space_before_copying_large_saves() {
        let temp = TestDir::new();
        let low = temp.0.join("LocalLow");
        let save = low.join("Company/Product");
        fs::create_dir_all(&save).unwrap();
        let stage = temp.0.join("stage");
        fs::create_dir(&stage).unwrap();
        const SIZE: u64 = 320 * 1024 * 1024;
        File::create(save.join("large.sav"))
            .unwrap()
            .set_len(SIZE)
            .unwrap();
        let key = r"Software\RPGT-test-absent\Product";
        let err =
            snapshot_with_space(&stage, &low, "Company", "Product", key, |_| Ok(SIZE)).unwrap_err();
        assert!(err.to_string().contains("not enough disk space"));
        assert_eq!(fs::read_dir(&stage).unwrap().count(), 0);
        let started = std::time::Instant::now();
        snapshot(&stage, &low, "Company", "Product", key).unwrap();
        assert_eq!(
            fs::metadata(stage.join("LocalLow/Company/Product/large.sav"))
                .unwrap()
                .len(),
            SIZE
        );
        eprintln!(
            "320 MiB synthetic Unity save backed up in {:.2}s",
            started.elapsed().as_secs_f64()
        );
    }
}
