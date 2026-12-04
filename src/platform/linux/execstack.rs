//! Old NW.js bundles can request an executable stack from a dlopen'd libnode.

use std::ffi::OsString;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Compatibility {
    Default,
    Enable,
    Unavailable,
}

fn compatibility(required: bool, glibc: Option<(u32, u32)>) -> Compatibility {
    match (required, glibc) {
        (true, Some(version)) if version >= (2, 42) => Compatibility::Enable,
        (true, Some((2, 41))) => Compatibility::Unavailable,
        _ => Compatibility::Default,
    }
}

#[cfg(target_env = "gnu")]
fn glibc_version() -> Option<(u32, u32)> {
    // glibc returns a static, NUL-terminated version string.
    let version = unsafe { std::ffi::CStr::from_ptr(libc::gnu_get_libc_version()) };
    let (major, minor) = version.to_str().ok()?.split_once('.')?;
    Some((major.parse().ok()?, minor.parse().ok()?))
}

#[cfg(not(target_env = "gnu"))]
fn glibc_version() -> Option<(u32, u32)> {
    None
}

pub(super) fn for_bundle(bin: &Path, root: &Path) -> io::Result<Compatibility> {
    for path in [bin, root]
        .into_iter()
        .flat_map(|dir| ["lib/libnode.so", "libnode.so"].map(|name| dir.join(name)))
    {
        match File::open(path) {
            Ok(file) => return Ok(compatibility(requires_execstack(file)?, glibc_version())),
            Err(error) if error.kind() == io::ErrorKind::NotFound => (),
            Err(error) => return Err(error),
        }
    }
    Ok(Compatibility::Default)
}

const TUNABLE: &str = "glibc.rtld.execstack";

pub(super) fn tunables(current: Option<&std::ffi::OsStr>) -> OsString {
    let mut updated = Vec::new();
    if let Some(current) = current {
        for entry in current.as_encoded_bytes().split(|&byte| byte == b':') {
            if !entry.is_empty() && !entry.starts_with(b"glibc.rtld.execstack=") {
                updated.extend_from_slice(entry);
                updated.push(b':');
            }
        }
    }
    updated.extend_from_slice(TUNABLE.as_bytes());
    updated.extend_from_slice(b"=2");
    use std::os::unix::ffi::OsStringExt as _;
    OsString::from_vec(updated)
}

// ELF32 and ELF64 place p_flags on opposite sides of the program header.
fn requires_execstack(mut elf: impl Read + Seek) -> io::Result<bool> {
    let mut ident = [0; 16];
    elf.read_exact(&mut ident)?;
    if &ident[..4] != b"\x7fELF" || !matches!(ident[5], 1 | 2) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid libnode ELF header",
        ));
    }
    let integer = |bytes: &[u8]| {
        let mut word = [0; 8];
        if ident[5] == 1 {
            word[..bytes.len()].copy_from_slice(bytes);
            u64::from_le_bytes(word)
        } else {
            word[8 - bytes.len()..].copy_from_slice(bytes);
            u64::from_be_bytes(word)
        }
    };
    let (offset, word, size, flags, header_len) = match ident[4] {
        1 => (28, 4, 42, 24, 52),
        2 => (32, 8, 54, 4, 64),
        _ => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "unknown libnode ELF class",
            ))
        }
    };
    let mut header = [0; 64];
    elf.read_exact(&mut header[16..header_len])?;
    let start = integer(&header[offset..offset + word]);
    let stride = integer(&header[size..size + 2]);
    let count = integer(&header[size + 2..size + 4]);
    if count != 0 && (stride < (flags + 4) as u64 || start < header_len as u64 || count == 0xffff) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid libnode program header table",
        ));
    }
    for index in 0..count {
        let offset = start.checked_add(index * stride).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                "libnode program header offset overflow",
            )
        })?;
        elf.seek(SeekFrom::Start(offset))?;
        let mut program = [0; 28];
        elf.read_exact(&mut program[..flags + 4])?;
        if integer(&program[..4]) == 0x6474_e551 {
            return Ok(integer(&program[flags..flags + 4]) & 1 != 0);
        }
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn detects_only_executable_gnu_stack_program_header() {
        let mut elf = [0u8; 176];
        elf[..6].copy_from_slice(b"\x7fELF\x02\x01");
        elf[32] = 64;
        elf[54] = 56;
        elf[56] = 2;
        elf[64] = 1; // PT_LOAD with PF_X
        elf[68] = 5;
        elf[120..124].copy_from_slice(&0x6474_e551u32.to_le_bytes());
        elf[124] = 6;
        assert!(!requires_execstack(Cursor::new(elf)).unwrap());
        elf[124] = 7;
        assert!(requires_execstack(Cursor::new(elf)).unwrap());
        assert!(requires_execstack(Cursor::new(&elf[..124])).is_err());
    }

    #[test]
    fn handles_big_endian_elf32_program_headers() {
        let mut elf = [0u8; 84];
        elf[..6].copy_from_slice(b"\x7fELF\x01\x02");
        elf[31] = 52;
        elf[43] = 32;
        elf[45] = 1;
        elf[52..56].copy_from_slice(&0x6474_e551u32.to_be_bytes());
        elf[79] = 7;
        assert!(requires_execstack(Cursor::new(elf)).unwrap());
        elf[79] = 6;
        assert!(!requires_execstack(Cursor::new(elf)).unwrap());
    }

    #[test]
    fn compatibility_is_limited_to_affected_bundles_and_loaders() {
        assert_eq!(compatibility(true, Some((2, 40))), Compatibility::Default);
        assert_eq!(
            compatibility(true, Some((2, 41))),
            Compatibility::Unavailable
        );
        assert_eq!(compatibility(true, Some((2, 42))), Compatibility::Enable);
        assert_eq!(compatibility(false, Some((2, 44))), Compatibility::Default);
        assert_eq!(compatibility(true, None), Compatibility::Default);
        assert_eq!(
            tunables(Some(
                "glibc.foo=1:glibc.rtld.execstack=0:glibc.bar=3".as_ref()
            )),
            "glibc.foo=1:glibc.bar=3:glibc.rtld.execstack=2"
        );
    }
}
