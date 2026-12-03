//! The RGSS3A archive a packed VX Ace game ships its `Data/` and `Graphics/`
//! in. Its content is only ever unpacked into the user's own working copy.

use anyhow::{ensure, Context, Result};
use std::fs::{self, File};
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::{Component, Path, PathBuf};

const MAX_ENTRY: u64 = 1 << 30;
const MAX_ENTRIES: usize = 200_000;
/// A `Data/` record larger than this is refused rather than read whole.
pub(crate) const MAX_RECORD: u64 = 64 << 20;
/// Unpacking stops past this many bytes in all.
const MAX_TOTAL: u64 = 16 << 30;
/// Bodies are decrypted through a buffer of this size (a multiple of 4).
const CHUNK: usize = 64 * 1024;

pub(crate) struct Entry {
    /// The stored name, with `\` separators as the archive keeps them.
    pub name: String,
    offset: u64,
    size: u64,
    key: u32,
}

pub(crate) struct Archive {
    path: PathBuf,
    pub entries: Vec<Entry>,
}

fn word(reader: &mut impl Read) -> Result<u32> {
    let mut bytes = [0; 4];
    reader.read_exact(&mut bytes)?;
    Ok(u32::from_le_bytes(bytes))
}

/// Archive bodies are XORed with a key that advances every four bytes.
/// Returns the key for the bytes that follow, so a body can be decrypted in
/// pieces whose lengths (all but the last) are multiples of four.
fn decrypt(bytes: &mut [u8], mut key: u32) -> u32 {
    for chunk in bytes.chunks_mut(4) {
        for (byte, mask) in chunk.iter_mut().zip(key.to_le_bytes()) {
            *byte ^= mask;
        }
        key = key.wrapping_mul(7).wrapping_add(3);
    }
    key
}

impl Archive {
    pub(crate) fn open(path: &Path) -> Result<Archive> {
        let file = File::open(path).with_context(|| format!("opening {}", path.display()))?;
        let length = file.metadata()?.len();
        let entries = index(&mut BufReader::new(file), length)
            .with_context(|| format!("reading {}", path.display()))?;
        Ok(Archive {
            path: path.to_owned(),
            entries,
        })
    }

    /// Decrypt one entry into `out` through a fixed buffer.
    fn stream(
        file: &mut File,
        entry: &Entry,
        out: &mut impl std::io::Write,
        chunk: usize,
    ) -> Result<()> {
        debug_assert!(chunk.is_multiple_of(4));
        file.seek(SeekFrom::Start(entry.offset))?;
        let mut buffer = vec![0; chunk];
        let mut key = entry.key;
        let mut left = entry.size;
        while left > 0 {
            let take = chunk.min(usize::try_from(left).unwrap_or(chunk));
            file.read_exact(&mut buffer[..take])?;
            key = decrypt(&mut buffer[..take], key);
            out.write_all(&buffer[..take])?;
            left -= take as u64;
        }
        Ok(())
    }

    /// The `Data/` file named `name` (any case), if the archive holds it.
    pub(crate) fn data_file(&self, name: &str) -> Result<Option<Vec<u8>>> {
        let Some(entry) = self.entries.iter().find(|entry| {
            data_name(&entry.name).is_some_and(|stored| stored.eq_ignore_ascii_case(name))
        }) else {
            return Ok(None);
        };
        ensure!(
            entry.size <= MAX_RECORD,
            "oversize VX Ace record {name} in the archive"
        );
        let mut file = File::open(&self.path)?;
        let mut bytes = Vec::with_capacity(entry.size as usize);
        Self::stream(&mut file, entry, &mut bytes, CHUNK)?;
        Ok(Some(bytes))
    }

    /// The names of the files under `Data/`.
    pub(crate) fn data_names(&self) -> impl Iterator<Item = &str> {
        self.entries
            .iter()
            .filter_map(|entry| data_name(&entry.name))
    }

    /// Write every entry under `dest`, keeping the stored folder layout. A
    /// stored name that would leave `dest` is refused, and an existing file
    /// is never overwritten: loose files beside the archive stay as they are.
    /// `check` vets each relative path before it is written.
    pub(crate) fn extract_all(
        &self,
        dest: &Path,
        check: &mut dyn FnMut(&Path) -> Result<()>,
    ) -> Result<usize> {
        self.extract_with(dest, check, CHUNK)
    }

    fn extract_with(
        &self,
        dest: &Path,
        check: &mut dyn FnMut(&Path) -> Result<()>,
        chunk: usize,
    ) -> Result<usize> {
        let total: u64 = self.entries.iter().map(|entry| entry.size).sum();
        ensure!(
            total <= MAX_TOTAL,
            "{} holds more than {} GiB",
            self.path.display(),
            MAX_TOTAL >> 30
        );
        let mut file = File::open(&self.path)?;
        let mut written = 0;
        for entry in &self.entries {
            let relative = safe_relative(&entry.name)
                .with_context(|| format!("unsafe archive entry name in {}", self.path.display()))?;
            let target = dest.join(&relative);
            if target.symlink_metadata().is_ok() {
                continue;
            }
            check(&relative)?;
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }
            let mut out = std::io::BufWriter::new(File::create(&target)?);
            Self::stream(&mut file, entry, &mut out, chunk)?;
            std::io::Write::flush(&mut out)?;
            written += 1;
        }
        Ok(written)
    }
}

fn data_name(stored: &str) -> Option<&str> {
    let (folder, name) = stored.split_once(['\\', '/'])?;
    (folder.eq_ignore_ascii_case("data") && !name.contains(['\\', '/'])).then_some(name)
}

fn safe_relative(stored: &str) -> Option<PathBuf> {
    let parts: Vec<&str> = stored.split(['\\', '/']).collect();
    let unsafe_part = |part: &&str| {
        part.is_empty() || matches!(*part, "." | "..") || part.contains(':') || part.contains('\0')
    };
    if parts.iter().any(unsafe_part) {
        return None;
    }
    let path: PathBuf = parts.iter().collect();
    path.components()
        .all(|component| matches!(component, Component::Normal(_)))
        .then_some(path)
}

fn index(reader: &mut (impl Read + Seek), length: u64) -> Result<Vec<Entry>> {
    let mut signature = [0; 8];
    reader.read_exact(&mut signature)?;
    ensure!(&signature == b"RGSSAD\0\x03", "not an RGSS3A archive");
    let key = word(reader)?.wrapping_mul(9).wrapping_add(3);
    let mask = key.to_le_bytes();
    let mut entries = Vec::new();
    loop {
        let offset = u64::from(word(reader)? ^ key);
        if offset == 0 {
            break;
        }
        let size = u64::from(word(reader)? ^ key);
        let file_key = word(reader)? ^ key;
        let name_len = (word(reader)? ^ key) as usize;
        ensure!(
            (1..=4096).contains(&name_len)
                && size <= MAX_ENTRY
                && offset.checked_add(size).is_some_and(|end| end <= length)
                && entries.len() < MAX_ENTRIES,
            "invalid RGSS3A entry"
        );
        let mut name = vec![0; name_len];
        reader.read_exact(&mut name)?;
        for (index, byte) in name.iter_mut().enumerate() {
            *byte ^= mask[index % 4];
        }
        entries.push(Entry {
            name: String::from_utf8(name).context("RGSS3A entry name is not UTF-8")?,
            offset,
            size,
            key: file_key,
        });
    }
    let directory_end = reader.stream_position()?;
    ensure!(
        entries.iter().all(|entry| entry.offset >= directory_end),
        "RGSS3A data overlaps its directory"
    );
    Ok(entries)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// An archive in the RGSS3A layout, for tests.
    pub(crate) fn build(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut bytes = b"RGSSAD\0\x03".to_vec();
        let seed = 17u32;
        bytes.extend(seed.to_le_bytes());
        let mask = seed.wrapping_mul(9).wrapping_add(3);
        let mut offset = 16 + files.iter().map(|(name, _)| 16 + name.len()).sum::<usize>();
        let mut bodies = Vec::new();
        for (index, (name, content)) in files.iter().enumerate() {
            let key = 0xa5a5_a5a5u32.wrapping_add(index as u32);
            for value in [offset as u32, content.len() as u32, key, name.len() as u32] {
                bytes.extend((value ^ mask).to_le_bytes());
            }
            for (index, byte) in name.bytes().enumerate() {
                bytes.push(byte ^ mask.to_le_bytes()[index % 4]);
            }
            // Byte by byte, independent of the reader's word loop.
            let mut mask = key;
            for (index, byte) in content.iter().enumerate() {
                if index > 0 && index % 4 == 0 {
                    mask = mask.wrapping_mul(7).wrapping_add(3);
                }
                bodies.push(byte ^ mask.to_le_bytes()[index % 4]);
            }
            offset += content.len();
        }
        bytes.extend(mask.to_le_bytes());
        bytes.extend(bodies);
        bytes
    }

    #[test]
    fn reads_and_extracts_every_entry() {
        let dir = std::env::temp_dir().join(format!("rpgmrt-rgss3a-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("out/Data")).unwrap();
        let path = dir.join("Game.rgss3a");
        fs::write(
            &path,
            build(&[
                ("Data\\System.rvdata2", b"\x04\x080"),
                ("Graphics\\Pictures\\a.png", b"not really a png"),
                ("Data\\Map001.rvdata2", b"\x04\x08T"),
            ]),
        )
        .unwrap();
        let archive = Archive::open(&path).unwrap();
        assert_eq!(
            archive.data_names().collect::<Vec<_>>(),
            ["System.rvdata2", "Map001.rvdata2"]
        );
        assert_eq!(
            archive.data_file("map001.RVDATA2").unwrap().unwrap(),
            b"\x04\x08T"
        );
        assert!(archive.data_file("Map002.rvdata2").unwrap().is_none());
        // A loose file already in the destination wins.
        fs::write(dir.join("out/Data/Map001.rvdata2"), b"loose").unwrap();
        assert_eq!(
            archive
                .extract_all(&dir.join("out"), &mut |_| Ok(()))
                .unwrap(),
            2
        );
        assert_eq!(
            fs::read(dir.join("out/Graphics/Pictures/a.png")).unwrap(),
            b"not really a png"
        );
        assert_eq!(
            fs::read(dir.join("out/Data/Map001.rvdata2")).unwrap(),
            b"loose"
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn unaligned_bodies_decrypt_whole_and_in_pieces() {
        let dir = std::env::temp_dir().join(format!("rpgmrt-rgss3a-odd-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let bodies: Vec<Vec<u8>> = [1usize, 2, 3, 5, 21]
            .iter()
            .map(|&n| {
                (0..n as u8)
                    .map(|b| b.wrapping_mul(37).wrapping_add(11))
                    .collect()
            })
            .collect();
        let names: Vec<String> = (0..bodies.len())
            .map(|i| format!("Data\\Odd{i}.rvdata2"))
            .collect();
        let files: Vec<(&str, &[u8])> = names
            .iter()
            .zip(&bodies)
            .map(|(name, body)| (name.as_str(), body.as_slice()))
            .collect();
        let path = dir.join("Game.rgss3a");
        fs::write(&path, build(&files)).unwrap();
        let archive = Archive::open(&path).unwrap();
        for (index, body) in bodies.iter().enumerate() {
            let name = format!("Odd{index}.rvdata2");
            assert_eq!(&archive.data_file(&name).unwrap().unwrap(), body, "{name}");
        }
        // An 8-byte buffer carries the key across pieces.
        archive
            .extract_with(&dir.join("out"), &mut |_| Ok(()), 8)
            .unwrap();
        for (index, body) in bodies.iter().enumerate() {
            let path = dir.join(format!("out/Data/Odd{index}.rvdata2"));
            assert_eq!(&fs::read(path).unwrap(), body);
        }
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn refuses_other_formats() {
        let good = build(&[("Data\\System.rvdata2", b"x")]);
        for (offset, byte) in [(0, b'X'), (7, 1)] {
            let mut bad = good.clone();
            bad[offset] = byte;
            assert!(index(&mut std::io::Cursor::new(&bad), bad.len() as u64).is_err());
        }
        assert!(index(&mut std::io::Cursor::new(b"RGSS"), 4).is_err());
    }

    #[test]
    fn refuses_names_that_leave_the_copy() {
        for name in ["..\\x", "Data\\..\\..\\x", "C:\\x", "\\abs", ""] {
            assert!(safe_relative(name).is_none(), "{name}");
        }
        assert!(safe_relative("Data\\Map001.rvdata2").is_some());
        let mut bad = build(&[("Data\\System.rvdata2", b"x")]);
        bad.truncate(bad.len() - 1);
        assert!(index(&mut std::io::Cursor::new(&bad), bad.len() as u64).is_err());
    }
}
