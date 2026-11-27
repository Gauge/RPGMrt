//! The pinned Linux release archives contain a single top-level folder and
//! flat files (including shared-library aliases). Accept only that layout.

use anyhow::{bail, ensure, Context, Result};
use flate2::read::GzDecoder;
use std::fs::{self, File};
use std::io::{self, Read};
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::Path;

const HEADER: usize = 512;
const MAX_ENTRIES: usize = 512;
const MAX_EXTRACTED_BYTES: u64 = 4 * 1024 * 1024 * 1024;

pub(super) fn extract(archive: &Path, directory: &Path, wrapper: &str) -> Result<()> {
    let gzip = GzDecoder::new(File::open(archive)?);
    extract_tar(gzip, directory, wrapper)
        .with_context(|| format!("extracting {}", archive.display()))
}

fn extract_tar(mut input: impl Read, directory: &Path, wrapper: &str) -> Result<()> {
    let mut header = [0; HEADER];
    let mut aliases = Vec::new();
    let mut extracted = 0;
    let mut entries = 0;
    loop {
        input.read_exact(&mut header)?;
        if header == [0; HEADER] {
            input.read_exact(&mut header)?;
            ensure!(header == [0; HEADER], "invalid tar end marker");
            // Consume trailing zero padding and require the gzip checksum to
            // have been checked by the decoder before reporting success.
            let mut padding = [0; 4096];
            loop {
                let read = input.read(&mut padding)?;
                if read == 0 {
                    break;
                }
                ensure!(
                    padding[..read].iter().all(|&byte| byte == 0),
                    "unexpected data after tar end marker"
                );
            }
            break;
        }
        entries += 1;
        ensure!(entries <= MAX_ENTRIES, "too many archive entries");
        check_header(&header)?;
        let name = text(&header[..100])?;
        let size = octal(&header[124..136])?;
        let kind = header[156];
        if kind == b'5' && name.strip_suffix('/') == Some(wrapper) && size == 0 {
            continue;
        }

        let name = name
            .strip_prefix(wrapper)
            .and_then(|name| name.strip_prefix('/'))
            .context("archive entry outside the expected wrapper")?;
        ensure!(file_component(name), "unsafe tar filename: {name:?}");
        let path = directory.join(name);
        match kind {
            b'0' | 0 => {
                ensure!(
                    size <= MAX_EXTRACTED_BYTES - extracted,
                    "unpacked runtime exceeds size limit"
                );
                extracted += size;
                let mode = octal(&header[100..108])?;
                let mut output = File::options().write(true).create_new(true).open(&path)?;
                ensure!(
                    io::copy(&mut input.by_ref().take(size), &mut output)? == size,
                    "truncated tar entry"
                );
                output.set_permissions(fs::Permissions::from_mode(0o600 | mode as u32 & 0o100))?;
                output.sync_all()?;
                let padding = (HEADER as u64 - size % HEADER as u64) % HEADER as u64;
                input.read_exact(&mut header[..padding as usize])?;
            }
            b'2' if size == 0 => {
                let target = text(&header[157..257])?;
                ensure!(
                    file_component(target),
                    "unsafe tar symlink target: {target:?}"
                );
                aliases.push((path, target.to_owned()));
            }
            _ => bail!("unsupported tar entry type {kind} for {name}"),
        }
    }

    // A file entry can never write through a symlink, since aliases are made
    // only after all regular files. Verify chains and reject cycles/dangling links.
    for (link, target) in &aliases {
        symlink(target, link)?;
    }
    for (link, _) in &aliases {
        let target = link.canonicalize()?;
        ensure!(
            target.parent() == Some(directory) && target.is_file(),
            "tar alias does not point to an unpacked file"
        );
    }
    Ok(())
}

fn file_component(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('.')
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b".-_".contains(&byte))
}

fn text(field: &[u8]) -> Result<&str> {
    let end = field
        .iter()
        .position(|&byte| byte == 0)
        .unwrap_or(field.len());
    Ok(std::str::from_utf8(&field[..end])?)
}

fn octal(field: &[u8]) -> Result<u64> {
    Ok(u64::from_str_radix(text(field)?.trim(), 8)?)
}

fn check_header(header: &[u8; HEADER]) -> Result<()> {
    ensure!(
        matches!(&header[257..265], b"ustar  \0" | b"ustar\x0000"),
        "unsupported tar header"
    );
    // The pinned flat layout has no ustar prefix or GNU long-name records.
    ensure!(header[345] == 0, "tar path prefixes are unsupported");
    let sum = header
        .iter()
        .enumerate()
        .map(|(index, &byte)| {
            u64::from(if (148..156).contains(&index) {
                b' '
            } else {
                byte
            })
        })
        .sum::<u64>();
    ensure!(
        sum == octal(&header[148..156])?,
        "invalid tar header checksum"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::tests::TestHome;

    fn entry(name: &str, kind: u8, target: &str, data: &[u8]) -> Vec<u8> {
        let mut header = [0u8; HEADER];
        header[..name.len()].copy_from_slice(name.as_bytes());
        header[100..107].copy_from_slice(b"0000755");
        header[124..135].copy_from_slice(format!("{:011o}", data.len()).as_bytes());
        header[148..156].fill(b' ');
        header[156] = kind;
        header[157..157 + target.len()].copy_from_slice(target.as_bytes());
        header[257..265].copy_from_slice(b"ustar  \0");
        let checksum: u32 = header.iter().map(|&b| u32::from(b)).sum();
        header[148..154].copy_from_slice(format!("{checksum:06o}").as_bytes());
        header[154] = 0;
        let mut tar = header.to_vec();
        tar.extend_from_slice(data);
        tar.resize(tar.len().next_multiple_of(HEADER), 0);
        tar
    }

    fn finish(mut entries: Vec<u8>) -> Vec<u8> {
        entries.extend_from_slice(&[0; 2 * HEADER]);
        entries
    }

    #[test]
    fn extracts_flat_runtime_and_validates_library_aliases() {
        let dir = TestHome::new();
        let mut tar = entry("release/", b'5', "", b"");
        tar.extend(entry("release/libggml.so", b'2', "libggml.so.1", b""));
        tar.extend(entry("release/libggml.so.1", b'0', "", b"library"));
        tar.extend(entry("release/llama-server", b'0', "", b"server"));

        extract_tar(finish(tar).as_slice(), dir.path(), "release").unwrap();
        assert_eq!(fs::read(dir.path().join("libggml.so")).unwrap(), b"library");
        assert_ne!(
            fs::metadata(dir.path().join("llama-server"))
                .unwrap()
                .permissions()
                .mode()
                & 0o100,
            0
        );
    }

    #[test]
    fn rejects_absolute_traversal_and_redirecting_symlink_entries() {
        let dir = TestHome::new();
        let outside = dir.path().join("keep");
        fs::write(&outside, b"unchanged").unwrap();
        let stage = dir.path().join("stage");
        fs::create_dir(&stage).unwrap();
        for tar in [
            entry("release/../keep", b'0', "", b"escape"),
            entry("/etc/rpgmrt-escape", b'0', "", b"escape"),
            entry("release/link", b'2', "../keep", b""),
            entry("release/link", b'2', "/etc/passwd", b""),
            entry("release/link", b'1', "../keep", b""),
        ] {
            assert!(extract_tar(finish(tar).as_slice(), &stage, "release").is_err());
        }
        assert_eq!(fs::read(outside).unwrap(), b"unchanged");
        assert_eq!(fs::read_dir(&stage).unwrap().count(), 0);
    }
}
