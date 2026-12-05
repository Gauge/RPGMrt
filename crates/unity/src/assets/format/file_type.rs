#[must_use]
pub fn is_serialized_file(header: &[u8], file_size: u64) -> bool {
    if file_size < 20 || header.len() < 20 {
        return false;
    }
    let version = read_u32_be(header, 8).unwrap_or(0);
    let Some(fields) = serialized_header_fields(header, file_size, version) else {
        return false;
    };
    let SerializedHeaderFields {
        metadata_size,
        declared_file_size,
        data_offset,
        header_size,
    } = fields;
    if declared_file_size != file_size
        || metadata_size > file_size
        || data_offset < header_size
        || data_offset > file_size
    {
        return false;
    }
    if version >= 9 {
        let Some(metadata_end) = header_size.checked_add(metadata_size) else {
            return false;
        };
        if metadata_end > data_offset {
            return false;
        }
    } else {
        let metadata_start = file_size - metadata_size;
        if metadata_start < header_size || data_offset > metadata_start {
            return false;
        }
    }
    true
}

#[derive(Debug, Clone, Copy)]
struct SerializedHeaderFields {
    metadata_size: u64,
    declared_file_size: u64,
    data_offset: u64,
    header_size: u64,
}

fn serialized_header_fields(
    header: &[u8],
    file_size: u64,
    version: u32,
) -> Option<SerializedHeaderFields> {
    if version >= 22 {
        return extended_serialized_header_fields(header, file_size);
    }
    if version >= 9 && header[16] > 1 {
        return None;
    }
    Some(SerializedHeaderFields {
        metadata_size: u64::from(read_u32_be(header, 0).unwrap_or(u32::MAX)),
        declared_file_size: u64::from(read_u32_be(header, 4).unwrap_or(0)),
        data_offset: u64::from(read_u32_be(header, 12).unwrap_or(u32::MAX)),
        header_size: if version >= 9 { 20 } else { 16 },
    })
}

fn extended_serialized_header_fields(
    header: &[u8],
    file_size: u64,
) -> Option<SerializedHeaderFields> {
    if file_size < 48 || header.len() < 40 || header[16] > 1 {
        return None;
    }
    Some(SerializedHeaderFields {
        metadata_size: u64::from(read_u32_be(header, 20).unwrap_or(u32::MAX)),
        declared_file_size: u64::try_from(read_i64_be(header, 24)?).ok()?,
        data_offset: u64::try_from(read_i64_be(header, 32)?).ok()?,
        header_size: 48,
    })
}

fn read_u32_be(bytes: &[u8], offset: usize) -> Option<u32> {
    Some(u32::from_be_bytes(
        bytes.get(offset..offset + 4)?.try_into().ok()?,
    ))
}

fn read_i64_be(bytes: &[u8], offset: usize) -> Option<i64> {
    Some(i64::from_be_bytes(
        bytes.get(offset..offset + 8)?.try_into().ok()?,
    ))
}
