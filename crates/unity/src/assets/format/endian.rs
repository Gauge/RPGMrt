use std::io::{self, Read, Seek, SeekFrom};

use super::{Error, Result};

/// Byte order used by a Unity data stream.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Endian {
    Little,
    #[default]
    Big,
}

/// A checked, endian-aware reader over a seekable stream.
pub struct EndianReader<R> {
    inner: R,
    endian: Endian,
}

impl<R> EndianReader<R> {
    #[must_use]
    pub const fn new(inner: R, endian: Endian) -> Self {
        Self { inner, endian }
    }

    pub const fn set_endian(&mut self, endian: Endian) {
        self.endian = endian;
    }
}

impl<R: Read + Seek> EndianReader<R> {
    pub fn position(&mut self) -> Result<u64> {
        Ok(self.inner.stream_position()?)
    }

    pub fn set_position(&mut self, position: u64) -> Result<()> {
        self.inner.seek(SeekFrom::Start(position))?;
        Ok(())
    }

    pub fn len(&mut self) -> Result<u64> {
        let position = self.inner.stream_position()?;
        let length = self.inner.seek(SeekFrom::End(0))?;
        self.inner.seek(SeekFrom::Start(position))?;
        Ok(length)
    }

    pub fn remaining(&mut self) -> Result<u64> {
        let position = self.position()?;
        let length = self.len()?;
        length
            .checked_sub(position)
            .ok_or_else(|| Error::invalid_data("reader position is past the end of the stream"))
    }

    fn read_array<const N: usize>(&mut self) -> Result<[u8; N]> {
        let mut bytes = [0_u8; N];
        self.inner.read_exact(&mut bytes)?;
        Ok(bytes)
    }

    pub fn read_u8(&mut self) -> Result<u8> {
        Ok(self.read_array::<1>()?[0])
    }

    pub fn read_i8(&mut self) -> Result<i8> {
        Ok(i8::from_ne_bytes(self.read_array::<1>()?))
    }

    pub fn read_bool(&mut self) -> Result<bool> {
        Ok(self.read_u8()? != 0)
    }

    pub fn read_u16(&mut self) -> Result<u16> {
        let bytes = self.read_array::<2>()?;
        Ok(match self.endian {
            Endian::Little => u16::from_le_bytes(bytes),
            Endian::Big => u16::from_be_bytes(bytes),
        })
    }

    pub fn read_i16(&mut self) -> Result<i16> {
        let bytes = self.read_array::<2>()?;
        Ok(match self.endian {
            Endian::Little => i16::from_le_bytes(bytes),
            Endian::Big => i16::from_be_bytes(bytes),
        })
    }

    pub fn read_u32(&mut self) -> Result<u32> {
        let bytes = self.read_array::<4>()?;
        Ok(match self.endian {
            Endian::Little => u32::from_le_bytes(bytes),
            Endian::Big => u32::from_be_bytes(bytes),
        })
    }

    pub fn read_i32(&mut self) -> Result<i32> {
        let bytes = self.read_array::<4>()?;
        Ok(match self.endian {
            Endian::Little => i32::from_le_bytes(bytes),
            Endian::Big => i32::from_be_bytes(bytes),
        })
    }

    pub fn read_u64(&mut self) -> Result<u64> {
        let bytes = self.read_array::<8>()?;
        Ok(match self.endian {
            Endian::Little => u64::from_le_bytes(bytes),
            Endian::Big => u64::from_be_bytes(bytes),
        })
    }

    pub fn read_i64(&mut self) -> Result<i64> {
        let bytes = self.read_array::<8>()?;
        Ok(match self.endian {
            Endian::Little => i64::from_le_bytes(bytes),
            Endian::Big => i64::from_be_bytes(bytes),
        })
    }

    pub fn read_f32(&mut self) -> Result<f32> {
        Ok(f32::from_bits(self.read_u32()?))
    }

    pub fn read_f64(&mut self) -> Result<f64> {
        Ok(f64::from_bits(self.read_u64()?))
    }

    pub fn read_bytes(&mut self, length: usize) -> Result<Vec<u8>> {
        let length_u64 = u64::try_from(length)
            .map_err(|_| Error::invalid_data("requested byte length does not fit in u64"))?;
        let remaining = self.remaining()?;
        if length_u64 > remaining {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                format!("requested {length} bytes but only {remaining} remain"),
            )
            .into());
        }

        let mut bytes = Vec::new();
        bytes.try_reserve_exact(length).map_err(|error| {
            Error::invalid_data(format!("cannot allocate {length} input bytes: {error}"))
        })?;
        bytes.resize(length, 0);
        self.inner.read_exact(&mut bytes)?;
        Ok(bytes)
    }

    /// Reads a nul-terminated UTF-8 string and rejects EOF or a length-limit
    /// hit before the terminator.
    pub fn read_c_string_required(&mut self, max_length: usize, field: &str) -> Result<String> {
        let (bytes, terminated) = self.read_c_string_bytes(max_length)?;
        if terminated {
            return utf8_with_replacement(bytes, field);
        }
        Err(Error::invalid_data(format!(
            "{field} is not nul-terminated within {max_length} bytes"
        )))
    }

    fn read_c_string_bytes(&mut self, max_length: usize) -> Result<(Vec<u8>, bool)> {
        let available = usize::try_from(
            self.remaining()?
                .min(u64::try_from(max_length).unwrap_or(u64::MAX)),
        )
        .map_err(|_| Error::invalid_data("available string length does not fit this platform"))?;
        let mut bytes = Vec::new();
        bytes
            .try_reserve_exact(available.min(256))
            .map_err(|error| Error::invalid_data(format!("cannot allocate C string: {error}")))?;
        while bytes.len() < available {
            let byte = self.read_u8()?;
            if byte == 0 {
                return Ok((bytes, true));
            }
            if bytes.len() == bytes.capacity() {
                let additional = bytes
                    .capacity()
                    .max(256)
                    .min(available.saturating_sub(bytes.len()));
                bytes.try_reserve_exact(additional).map_err(|error| {
                    Error::invalid_data(format!("cannot grow C string: {error}"))
                })?;
            }
            bytes.push(byte);
        }
        Ok((bytes, false))
    }

    pub fn read_utf8(&mut self, length: usize) -> Result<String> {
        utf8_with_replacement(self.read_bytes(length)?, "UTF-8 string")
    }
}

fn utf8_with_replacement(bytes: Vec<u8>, field: &str) -> Result<String> {
    let error = match String::from_utf8(bytes) {
        Ok(value) => return Ok(value),
        Err(error) => error,
    };
    let bytes = error.into_bytes();
    let mut remaining = bytes.as_slice();
    let mut output_length = 0_usize;
    loop {
        match std::str::from_utf8(remaining) {
            Ok(value) => {
                output_length = output_length
                    .checked_add(value.len())
                    .ok_or_else(|| Error::invalid_data(format!("{field} length overflowed")))?;
                break;
            }
            Err(error) => {
                output_length = output_length
                    .checked_add(error.valid_up_to())
                    .and_then(|length| length.checked_add('\u{fffd}'.len_utf8()))
                    .ok_or_else(|| Error::invalid_data(format!("{field} length overflowed")))?;
                let Some(invalid_length) = error.error_len() else {
                    break;
                };
                remaining = &remaining[error.valid_up_to() + invalid_length..];
            }
        }
    }

    let mut output = String::new();
    output.try_reserve_exact(output_length).map_err(|error| {
        Error::invalid_data(format!("cannot allocate {field} replacement text: {error}"))
    })?;
    remaining = bytes.as_slice();
    loop {
        match std::str::from_utf8(remaining) {
            Ok(value) => {
                output.push_str(value);
                break;
            }
            Err(error) => {
                let valid =
                    std::str::from_utf8(&remaining[..error.valid_up_to()]).map_err(|_| {
                        Error::invalid_data(format!("{field} UTF-8 prefix validation disagrees"))
                    })?;
                output.push_str(valid);
                output.push('\u{fffd}');
                let Some(invalid_length) = error.error_len() else {
                    break;
                };
                remaining = &remaining[error.valid_up_to() + invalid_length..];
            }
        }
    }
    if output.len() != output_length {
        return Err(Error::invalid_data(format!(
            "{field} replacement length changed from {output_length} to {} bytes",
            output.len()
        )));
    }
    Ok(output)
}

pub(crate) fn checked_length(value: i32, field: &str) -> Result<usize> {
    usize::try_from(value)
        .map_err(|_| Error::invalid_data(format!("{field} length cannot be negative: {value}")))
}
