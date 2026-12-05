use std::fmt;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::Arc;
#[cfg(not(unix))]
use std::sync::Mutex;

use super::{Error, Result};

/// Random-access byte source used by parsers and lazy asset payloads.
pub trait Source: Send + Sync {
    fn len(&self) -> u64;

    fn read_exact_at(&self, offset: u64, output: &mut [u8]) -> io::Result<()>;
}

/// A source-bound, strictly bounded byte range.
///
/// Cloning a region is cheap. Cursors created from separate clones have
/// independent logical positions and may be consumed concurrently.
#[derive(Clone)]
pub struct Region {
    source: Arc<dyn Source>,
    source_offset: u64,
    length: u64,
}

impl Region {
    pub fn new(source: Arc<dyn Source>, source_offset: u64, length: u64) -> Result<Self> {
        let end = source_offset
            .checked_add(length)
            .ok_or_else(|| Error::invalid_data("source region range overflowed"))?;
        if end > source.len() {
            return Err(Error::invalid_data(format!(
                "source region {source_offset}..{end} exceeds source length {}",
                source.len()
            )));
        }
        Ok(Self {
            source,
            source_offset,
            length,
        })
    }

    pub fn from_file(path: impl AsRef<Path>) -> Result<Self> {
        let file = File::open(path)?;
        let length = file.metadata()?.len();
        Self::new(Arc::new(FileSource::new(file, length)), 0, length)
    }

    #[must_use]
    pub const fn len(&self) -> u64 {
        self.length
    }

    pub fn subregion(&self, offset: u64, length: u64) -> Result<Self> {
        let end = offset
            .checked_add(length)
            .ok_or_else(|| Error::invalid_data("subregion range overflowed"))?;
        if end > self.length {
            return Err(Error::invalid_data(format!(
                "subregion {offset}..{end} exceeds region length {}",
                self.length
            )));
        }
        let source_offset = self
            .source_offset
            .checked_add(offset)
            .ok_or_else(|| Error::invalid_data("subregion source offset overflowed"))?;
        Self::new(Arc::clone(&self.source), source_offset, length)
    }

    #[must_use]
    pub fn cursor(&self) -> RegionCursor {
        RegionCursor {
            region: self.clone(),
            position: 0,
        }
    }

    pub fn read_exact_at(&self, offset: u64, output: &mut [u8]) -> Result<()> {
        self.read_exact_at_io(offset, output)?;
        Ok(())
    }

    pub fn read_to_vec(&self, maximum_length: u64) -> Result<Vec<u8>> {
        if self.length > maximum_length {
            return Err(Error::invalid_data(format!(
                "region is {} bytes, exceeding materialization limit {maximum_length}",
                self.length
            )));
        }
        let length = usize::try_from(self.length)
            .map_err(|_| Error::invalid_data("region is too large for this platform"))?;
        let mut bytes = Vec::new();
        bytes.try_reserve_exact(length).map_err(|error| {
            Error::invalid_data(format!("cannot allocate {length} region bytes: {error}"))
        })?;
        bytes.resize(length, 0);
        self.read_exact_at(0, &mut bytes)?;
        Ok(bytes)
    }

    fn read_exact_at_io(&self, offset: u64, output: &mut [u8]) -> io::Result<()> {
        let length = u64::try_from(output.len())
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "buffer length overflowed"))?;
        let end = offset
            .checked_add(length)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "read range overflowed"))?;
        if end > self.length {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                format!("region read {offset}..{end} exceeds length {}", self.length),
            ));
        }
        let source_offset = self.source_offset.checked_add(offset).ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidInput, "source offset overflowed")
        })?;
        self.source.read_exact_at(source_offset, output)
    }
}

impl fmt::Debug for Region {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Region")
            .field("source_offset", &self.source_offset)
            .field("length", &self.length)
            .finish_non_exhaustive()
    }
}

impl PartialEq for Region {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.source, &other.source)
            && self.source_offset == other.source_offset
            && self.length == other.length
    }
}

impl Eq for Region {}

pub struct RegionCursor {
    region: Region,
    position: u64,
}

impl RegionCursor {
    #[must_use]
    pub const fn position(&self) -> u64 {
        self.position
    }
}

impl Read for RegionCursor {
    fn read(&mut self, output: &mut [u8]) -> io::Result<usize> {
        let remaining = self.region.length - self.position;
        let count = usize::try_from(remaining.min(u64::try_from(output.len()).unwrap_or(u64::MAX)))
            .expect("read count is bounded by the output slice");
        if count == 0 {
            return Ok(0);
        }
        self.region
            .read_exact_at_io(self.position, &mut output[..count])?;
        self.position += u64::try_from(count).expect("read count fits in u64");
        Ok(count)
    }
}

impl Seek for RegionCursor {
    fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
        let target = match position {
            SeekFrom::Start(position) => i128::from(position),
            SeekFrom::Current(delta) => i128::from(self.position) + i128::from(delta),
            SeekFrom::End(delta) => i128::from(self.region.length) + i128::from(delta),
        };
        if target < 0 || target > i128::from(self.region.length) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "seek target is outside the bounded region",
            ));
        }
        self.position = u64::try_from(target).expect("validated seek target fits in u64");
        Ok(self.position)
    }
}

/// A file read by absolute offset.
///
/// Parsing a serialized file is thousands of small reads, and pairing a seek
/// with each one costs a second syscall every time and forces the shared file
/// position under a lock. Unix `pread` takes the offset directly and leaves the
/// position alone, so neither is needed there. Platforms without it keep the
/// seek, and keep the lock that the shared position then requires.
struct PositionalFile {
    #[cfg(unix)]
    file: File,
    #[cfg(not(unix))]
    file: Mutex<File>,
}

impl PositionalFile {
    #[cfg(unix)]
    const fn new(file: File) -> Self {
        Self { file }
    }

    #[cfg(not(unix))]
    const fn new(file: File) -> Self {
        Self {
            file: Mutex::new(file),
        }
    }

    #[cfg(unix)]
    fn read_exact_at(&self, offset: u64, output: &mut [u8]) -> io::Result<()> {
        std::os::unix::fs::FileExt::read_exact_at(&self.file, output, offset)
    }

    #[cfg(not(unix))]
    fn read_exact_at(&self, offset: u64, output: &mut [u8]) -> io::Result<()> {
        let mut file = self
            .file
            .lock()
            .map_err(|_| io::Error::other("source file lock was poisoned"))?;
        file.seek(SeekFrom::Start(offset))?;
        file.read_exact(output)
    }
}

struct FileSource {
    file: PositionalFile,
    length: u64,
}

impl FileSource {
    const fn new(file: File, length: u64) -> Self {
        Self {
            file: PositionalFile::new(file),
            length,
        }
    }
}

impl Source for FileSource {
    fn len(&self) -> u64 {
        self.length
    }

    fn read_exact_at(&self, offset: u64, output: &mut [u8]) -> io::Result<()> {
        self.file.read_exact_at(offset, output)
    }
}
