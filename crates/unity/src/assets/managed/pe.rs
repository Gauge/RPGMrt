//! Bounded PE/CLI metadata location. Nothing maps or executes the assembly.

use std::path::Path;

use super::super::format::source::Region;
use clrmeta::{reader::Reader, Metadata, MetadataRoot, TablesHeader};

use super::IssueKind;

const MAX_DLL: u64 = 48 * 1024 * 1024;
const MAX_METADATA: usize = 16 * 1024 * 1024;

pub(super) fn load(path: &Path) -> Result<(Metadata, usize), IssueKind> {
    let region = Region::from_file(path).map_err(|_| IssueKind::Io)?;
    if region.len() > MAX_DLL {
        return Err(IssueKind::Limit);
    }
    let bytes = region.read_to_vec(MAX_DLL).map_err(|_| IssueKind::Io)?;
    from_image(&bytes)
}

pub(super) fn from_image(bytes: &[u8]) -> Result<(Metadata, usize), IssueKind> {
    let data = metadata_section(bytes).ok_or(IssueKind::InvalidData)?;
    parse(data)
}

pub(super) fn parse(data: &[u8]) -> Result<(Metadata, usize), IssueKind> {
    use IssueKind::{InvalidData, Limit, Unsupported};
    if data.len() > MAX_METADATA || u32_at(data, 12).is_some_and(|len| len > 128) {
        return Err(Limit);
    }
    let version = u32_at(data, 12).ok_or(InvalidData)? as usize;
    if u16_at(data, 18 + version).ok_or(InvalidData)? > 16 {
        return Err(Limit);
    }
    let root = MetadataRoot::parse(data).map_err(|_| InvalidData)?;
    let mut heap_bytes = 0;
    for stream in &root.streams {
        let bytes = slice(data, stream.offset as usize, stream.size as usize).ok_or(InvalidData)?;
        heap_bytes += bytes.len();
        if stream.name == "#Strings" && bytes.split(|&byte| byte == 0).any(|name| name.len() > 4096)
        {
            return Err(Limit);
        }
    }
    if heap_bytes > MAX_METADATA {
        return Err(Limit);
    }
    // clrmeta allocates for declared row counts before reading the rows.
    // Preflight all the ranges and counts first.
    let tables = root.tables_stream().ok_or(InvalidData)?;
    if tables.name != "#~" {
        // #- can use pointer tables, which change field ownership and order.
        return Err(Unsupported);
    }
    let tables = slice(data, tables.offset as usize, tables.size as usize).ok_or(InvalidData)?;
    let mut reader = Reader::new(tables);
    let header = TablesHeader::parse(&mut reader, false).map_err(|_| InvalidData)?;
    let total_rows: u64 = header.row_counts.iter().map(|&n| u64::from(n)).sum();
    if total_rows > 350_000
        || total_rows > (tables.len().saturating_sub(reader.position()) / 2) as u64
    {
        return Err(Limit);
    }
    let metadata = Metadata::parse(data).map_err(|_| InvalidData)?;
    if !metadata.field_ptrs.is_empty() {
        return Err(Unsupported);
    }
    Ok((metadata, 4096 + heap_bytes + total_rows as usize * 64))
}

fn metadata_section(bytes: &[u8]) -> Option<&[u8]> {
    if !bytes.starts_with(b"MZ") {
        return None;
    }
    let pe_offset = u32_at(bytes, 0x3c)? as usize;
    if slice(bytes, pe_offset, 4)? != b"PE\0\0" {
        return None;
    }
    let coff = slice(bytes, pe_offset.checked_add(4)?, 20)?;
    let section_count = usize::from(u16_at(coff, 2)?);
    let optional_len = usize::from(u16_at(coff, 16)?);
    if section_count > 96 {
        return None;
    }
    let optional_offset = pe_offset.checked_add(24)?;
    let optional = slice(bytes, optional_offset, optional_len)?;
    let directory = match u16_at(optional, 0)? {
        0x10b => 96,
        0x20b => 112,
        _ => return None,
    };
    if u32_at(optional, directory - 4)? < 15 {
        return None;
    }
    let sections = slice(
        bytes,
        optional_offset.checked_add(optional_len)?,
        section_count * 40,
    )?;
    let read_rva = |rva: u32, size: u32| {
        for section in sections.as_chunks::<40>().0 {
            let start = u32_at(section, 12)?;
            let raw_len = u32_at(section, 16)?;
            let raw = u32_at(section, 20)?;
            if let Some(delta) = rva.checked_sub(start) {
                if delta.checked_add(size)? <= raw_len {
                    return slice(bytes, raw.checked_add(delta)? as usize, size as usize);
                }
            }
        }
        None
    };
    let cli_rva = u32_at(optional, directory + 14 * 8)?;
    if cli_rva == 0 || u32_at(optional, directory + 14 * 8 + 4)? < 0x48 {
        return None;
    }
    let cli = read_rva(cli_rva, 0x48)?;
    read_rva(u32_at(cli, 8)?, u32_at(cli, 12)?)
}

fn slice(bytes: &[u8], start: usize, size: usize) -> Option<&[u8]> {
    bytes.get(start..start.checked_add(size)?)
}

fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(slice(bytes, at, 2)?.try_into().ok()?))
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(slice(bytes, at, 4)?.try_into().ok()?))
}
