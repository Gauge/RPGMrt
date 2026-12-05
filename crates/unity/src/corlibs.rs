//! Windows Unity Mono class libraries from pinned slices of the Unity Editor.

use crate::packages::{self, Files};
use crate::{sha256, text, Backend, Game};
use anyhow::{ensure, Context, Result};
use std::io::Read;
use std::path::Path;

pub(crate) const FOLDER: &str = "BepInEx/rpgt-mono";
const DOORSTOP: &str = "doorstop_config.ini";

pub struct Package {
    pub download: packages::Package,
    pub offset: u64,
    pub installer_bytes: u64,
    libraries: &'static [Library],
}

struct Library {
    name: &'static str,
    offset: usize,
    packed: usize,
    bytes: usize,
}

impl Library {
    const fn new(name: &'static str, offset: usize, packed: usize, bytes: usize) -> Self {
        Self {
            name,
            offset,
            packed,
            bytes,
        }
    }

    fn decode(&self, data: &[u8]) -> Result<Vec<u8>> {
        let packed = data
            .get(self.offset..self.offset + self.packed)
            .context("missing packed Mono core library")?;
        // Unity's installer stores these independently with a five-byte
        // LZMA1 header: lc=3, lp=0, pb=2 and an 8 MiB dictionary.
        ensure!(
            packed.starts_with(b"\x5d\0\0\x80\0"),
            "unexpected Mono core library compression"
        );
        let reader =
            lzma_rust2::LzmaReader::new_with_props(&packed[5..], u64::MAX, 0x5d, 8 << 20, None)?;
        let mut image = Vec::with_capacity(self.bytes);
        reader.take(self.bytes as u64 + 1).read_to_end(&mut image)?;
        ensure!(
            image.len() == self.bytes && image.starts_with(b"MZ"),
            "invalid Mono core library"
        );
        Ok(image)
    }
}

const WINDOWS_2022_3_62F2: &[Library] = &[
    Library::new("Microsoft.CSharp.dll", 4, 101_673, 301_568),
    Library::new("Mono.Posix.dll", 757_909, 69_576, 214_528),
    Library::new("Mono.Security.dll", 855_365, 81_432, 241_152),
    Library::new("System.Configuration.dll", 1_341_289, 42_418, 124_928),
    Library::new("System.Core.dll", 1_383_711, 288_645, 1_113_088),
    Library::new("System.Data.dll", 2_889_836, 572_039, 2_125_312),
    Library::new("System.Net.Http.dll", 4_143_962, 43_415, 122_880),
    Library::new("System.Numerics.dll", 4_201_485, 35_302, 119_296),
    Library::new(
        "System.Runtime.Serialization.dll",
        4_598_890,
        233_938,
        934_400,
    ),
    Library::new("System.Security.dll", 4_832_832, 101_611, 320_000),
    Library::new("System.Xml.Linq.dll", 8_046_228, 44_333, 136_704),
    Library::new("System.Xml.dll", 8_090_565, 795_847, 3_160_064),
    Library::new("System.dll", 8_886_416, 795_210, 2_639_872),
    Library::new("mscorlib.dll", 10_082_992, 1_229_234, 4_631_552),
    Library::new("netstandard.dll", 11_337_044, 21_440, 90_112),
];

/// The public BepInEx archive for this Unity release has the Linux profile.
/// Pin one range of Unity's Windows installer containing only the Mono
/// profile. Offsets below skip each NSIS entry's four-byte size header.
pub fn for_game(game: &Game) -> Option<Package> {
    match (game.platform, game.backend, game.bits, game.unity.as_deref()) {
        (crate::Platform::Windows, Backend::Mono, Some(64), Some("2022.3.62f2")) => Some(Package {
            download: packages::Package {
                name: "mono-corlibs-win-2022.3.62f2.bin",
                url: "https://download.unity3d.com/download_unity/7670c08855a9/Windows64EditorInstaller/UnitySetup64-2022.3.62f2.exe",
                bytes: 11_358_484,
                sha256: "0d866ff523dba7acb213bb9b3c8008749b1cf35ff4c66550eebf52f93bdcff14",
            },
            offset: 290_504_853,
            installer_bytes: 3_695_225_480,
            libraries: WINDOWS_2022_3_62F2,
        }),
        _ => None,
    }
}

pub fn read(package: &Package, path: &Path) -> Result<Files> {
    let mut bytes = Vec::new();
    let pin = &package.download;
    std::fs::File::open(path)?
        .take(pin.bytes + 1)
        .read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() as u64 == pin.bytes && sha256(&bytes) == pin.sha256,
        "{} isn't the expected file",
        pin.name
    );
    let files = package
        .libraries
        .iter()
        .map(|library| {
            let image = library
                .decode(&bytes)
                .with_context(|| format!("reading {}", library.name))?;
            Ok((library.name.to_owned(), image))
        })
        .collect::<Result<Files>>()?;
    ensure!(
        crate::assets::image_has_get_pe_kind(&files["mscorlib.dll"]),
        "The downloaded libraries lack the reflection method the loader needs."
    );
    Ok(files)
}

/// Add to the same guarded install (including its record of owned files).
pub fn add(to: &mut Files, corlibs: Files) -> Result<()> {
    let ini = to
        .get_mut(DOORSTOP)
        .context("Doorstop configuration is missing")?;
    *ini = text::set_ini(
        std::str::from_utf8(ini)?,
        &[(
            "UnityMono",
            "dll_search_path_override",
            r"BepInEx\rpgt-mono",
        )],
    )
    .into_bytes();
    to.extend(
        corlibs
            .into_iter()
            .map(|(name, bytes)| (format!("{FOLDER}/{name}"), bytes)),
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write as _;

    #[test]
    fn only_the_pinned_library_slice_is_decoded_and_added_to_doorstop() {
        let dll = b"MZ synthetic Mono library";
        let mut segment = b"other bytes\x5d\0\0\x80\0".to_vec();
        let offset = b"other bytes".len();
        let options = lzma_rust2::LzmaOptions {
            dict_size: 8 << 20,
            ..Default::default()
        };
        let mut compressor =
            lzma_rust2::LzmaWriter::new_no_header(&mut segment, &options, true).unwrap();
        compressor.write_all(dll).unwrap();
        compressor.finish().unwrap();
        let library = Library::new("mscorlib.dll", offset, segment.len() - offset, dll.len());
        assert_eq!(library.decode(&segment).unwrap(), dll);
        assert!(library.decode(&segment[..segment.len() - 1]).is_err());
        let mut short = Library::new(library.name, offset, library.packed, dll.len() - 1);
        assert!(short.decode(&segment).is_err());
        short.offset = 0;
        assert!(short.decode(&segment).is_err());

        let mut install =
            Files::from([(DOORSTOP.to_owned(), b"[General]\nenabled=true\n".to_vec())]);
        add(
            &mut install,
            Files::from([(library.name.into(), dll.to_vec())]),
        )
        .unwrap();
        assert_eq!(install[&format!("{FOLDER}/mscorlib.dll")], dll);
        assert_eq!(
            std::str::from_utf8(&install[DOORSTOP]).unwrap(),
            "[General]\nenabled=true\n[UnityMono]\ndll_search_path_override=BepInEx\\rpgt-mono\n"
        );
    }
}
