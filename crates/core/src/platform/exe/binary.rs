//! Read just the headers and dependency names of a possible game program.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Format {
    Linux,
    Windows,
}

#[derive(Debug)]
pub(crate) struct Binary {
    pub format: Format,
    pub libraries: Vec<String>,
}

fn read(file: &mut File, offset: u64, bytes: &mut [u8]) -> Option<()> {
    file.seek(SeekFrom::Start(offset)).ok()?;
    file.read_exact(bytes).ok()
}

fn number(bytes: &[u8], offset: usize, width: usize) -> u64 {
    let mut word = [0; 8];
    word[..width].copy_from_slice(&bytes[offset..offset + width]);
    u64::from_le_bytes(word)
}

fn name(file: &mut File, offset: u64, limit: u64) -> Option<String> {
    let mut bytes = Vec::new();
    file.seek(SeekFrom::Start(offset)).ok()?;
    file.take(limit.min(260)).read_to_end(&mut bytes).ok()?;
    let end = bytes.iter().position(|&byte| byte == 0)?;
    std::str::from_utf8(&bytes[..end]).ok().map(str::to_owned)
}

impl Binary {
    pub(super) fn read(path: &Path) -> Option<Self> {
        let mut file = File::open(path).ok()?;
        let mut header = [0; 64];
        read(&mut file, 0, &mut header)?;
        if header.starts_with(b"MZ") {
            pe(&mut file, &header)
        } else if header.starts_with(b"\x7fELF") {
            elf(&mut file, &header)
        } else {
            None
        }
    }
}

fn pe(file: &mut File, header: &[u8]) -> Option<Binary> {
    let offset = number(header, 60, 4);
    let mut coff = [0; 24];
    read(file, offset, &mut coff)?;
    let machine = number(&coff, 4, 2);
    let flags = number(&coff, 22, 2);
    if !coff.starts_with(b"PE\0\0")
        || !(matches!(machine, 0x014c | 0x8664)
            || machine == 0xaa64 && cfg!(target_arch = "aarch64"))
        || flags & 0x2002 != 2
    {
        return None;
    }
    let length = number(&coff, 20, 2) as usize;
    let mut optional = [0; 120];
    read(file, offset + 24, optional.get_mut(..length.min(120))?)?;
    let import = match (machine, number(&optional, 0, 2), length) {
        (0x014c, 0x10b, 96..) => 104,
        (0x8664 | 0xaa64, 0x20b, 112..) => 120,
        _ => return None,
    };
    if !matches!(number(&optional, 68, 2), 2 | 3) {
        return None;
    }
    let mut binary = Binary {
        format: Format::Windows,
        libraries: Vec::new(),
    };
    let mut imports = [0; 8];
    if length < import + 8 || read(file, offset + 24 + import as u64, &mut imports).is_none() {
        return Some(binary);
    }
    let count = number(&coff, 6, 2).min(96);
    let mut sections = Vec::new();
    for index in 0..count {
        let mut section = [0; 40];
        read(file, offset + 24 + length as u64 + 40 * index, &mut section)?;
        sections.push((
            number(&section, 12, 4),
            number(&section, 16, 4),
            number(&section, 20, 4),
        ));
    }
    let locate = |rva: u64| {
        sections
            .iter()
            .find_map(|&(virtual_start, length, offset)| {
                let relative = rva.checked_sub(virtual_start)?;
                (relative < length).then(|| (offset + relative, length - relative))
            })
    };
    if let Some((start, bytes)) = locate(number(&imports, 0, 4)) {
        for index in 0..(number(&imports, 4, 4).min(bytes) / 20).min(256) {
            let mut entry = [0; 20];
            read(file, start + index * 20, &mut entry)?;
            let rva = number(&entry, 12, 4);
            if rva == 0 {
                break;
            }
            if let Some(library) =
                locate(rva).and_then(|(offset, available)| name(file, offset, available))
            {
                binary.libraries.push(library);
            }
        }
    }
    Some(binary)
}

fn elf(file: &mut File, header: &[u8]) -> Option<Binary> {
    // The supported Linux desktop hosts are little-endian.
    let class = header[4];
    let machine = number(header, 18, 2);
    let compatible = (cfg!(target_arch = "x86_64") && matches!((class, machine), (1, 3) | (2, 62)))
        || (cfg!(target_arch = "aarch64") && matches!((class, machine), (2, 183)));
    let object_type = number(header, 16, 2);
    if header[5..7] != [1, 1] || !compatible || !matches!(object_type, 2 | 3) {
        return None;
    }
    let (word, table, size, offset, link) = if class == 1 {
        (4, 32, 46, 16, 24)
    } else {
        (8, 40, 58, 24, 40)
    };
    if number(header, 24, word) == 0 {
        return None;
    }
    // A dynamic executable has an interpreter. Shared libraries can also
    // have an entry address, so that field alone does not identify a PIE.
    if object_type == 3 {
        let (offset, size) = if class == 1 { (28, 42) } else { (32, 54) };
        let start = number(header, offset, word);
        let stride = number(header, size, 2);
        let count = number(header, size + 2, 2);
        if stride < 4
            || count > 256
            || !(0..count).any(|index| {
                let mut field = [0; 4];
                start.checked_add(index * stride).is_some_and(|offset| {
                    read(file, offset, &mut field).is_some() && u32::from_le_bytes(field) == 3
                    // PT_INTERP
                })
            })
        {
            return None;
        }
    }
    let mut binary = Binary {
        format: Format::Linux,
        libraries: Vec::new(),
    };
    let count = number(header, size + 2, 2);
    let start = number(header, table, word);
    let stride = number(header, size, 2);
    if stride < (link + 4) as u64 || count > 4096 {
        return Some(binary);
    }
    let section_at = |index: u64| start.checked_add(index * stride);
    let mut section = [0; 64];
    for index in 0..count {
        read(file, section_at(index)?, &mut section[..(link + 4)])?;
        if number(&section, 4, 4) != 6 {
            // SHT_DYNAMIC
            continue;
        }
        let dynamic = number(&section, offset, word);
        let entries = number(&section, offset + word, word) / (2 * word) as u64;
        let strings = number(&section, link, 4);
        if strings >= count {
            break;
        }
        read(file, section_at(strings)?, &mut section[..(link + 4)])?;
        if number(&section, 4, 4) != 3 {
            // SHT_STRTAB
            break;
        }
        let base = number(&section, offset, word);
        let length = number(&section, offset + word, word);
        for index in 0..entries.min(256) {
            let mut entry = [0; 16];
            read(
                file,
                dynamic.checked_add(index * (2 * word) as u64)?,
                &mut entry[..2 * word],
            )?;
            match number(&entry, 0, word) {
                0 => break, // DT_NULL
                1 => {
                    // DT_NEEDED
                    let relative = number(&entry, word, word);
                    if let Some(library) = length
                        .checked_sub(relative)
                        .and_then(|remaining| name(file, base.checked_add(relative)?, remaining))
                    {
                        binary.libraries.push(library);
                    }
                }
                _ => {}
            }
        }
        break;
    }
    Some(binary)
}
