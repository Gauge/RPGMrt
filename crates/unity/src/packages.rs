//! The mod loader and the text plugin, at pinned versions.

use crate::copy::is_safe;
use crate::{sha256, Backend, Game, Platform};
use anyhow::{bail, ensure, Context as _, Result};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{Cursor, Read as _};
use std::path::PathBuf;

/// Where the plugin goes, and the only translator XUnity may load.
pub(crate) const TRANSLATORS: &str = "BepInEx/plugins/XUnity.AutoTranslator/Translators/";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Package {
    pub name: &'static str,
    pub url: &'static str,
    pub bytes: u64,
    pub sha256: &'static str,
}

pub const BEPINEX_MONO_X64: Package = Package {
    name: "BepInEx_win_x64_5.4.23.6.zip",
    url: "https://github.com/BepInEx/BepInEx/releases/download/v5.4.23.6/BepInEx_win_x64_5.4.23.6.zip",
    bytes: 642_076,
    sha256: "6c57a714a892efb4e9e1fef63d608a3391f30ec984031c465404e4ee381a0755",
};
pub const BEPINEX_MONO_X86: Package = Package {
    name: "BepInEx_win_x86_5.4.23.6.zip",
    url: "https://github.com/BepInEx/BepInEx/releases/download/v5.4.23.6/BepInEx_win_x86_5.4.23.6.zip",
    bytes: 641_457,
    sha256: "a4024dafaca5d3784097e34b3c2921415030c0b461e52f30053ed8914be9622d",
};
pub const BEPINEX_IL2CPP_X64: Package = Package {
    name: "BepInEx-Unity.IL2CPP-win-x64-6.0.0-be.793.zip",
    url: "https://builds.bepinex.dev/projects/bepinex_be/793/BepInEx-Unity.IL2CPP-win-x64-6.0.0-be.793%2Bdbc82f0.zip",
    bytes: 34_339_235,
    sha256: "5b63d7d0e92a2448ccd13b738ff95ff1cc1026c6d718555d4df8e6c824953ac4",
};
pub const XUNITY_MONO: Package = Package {
    name: "XUnity.AutoTranslator-BepInEx-5.6.3.1.zip",
    url: "https://github.com/bbepis/XUnity.AutoTranslator/releases/download/v5.6.3.1/XUnity.AutoTranslator-BepInEx-5.6.3.1.zip",
    bytes: 759_511,
    sha256: "6c3ff03aafe9708f25c2115c0c04c255b6a9d88e716896ae7bacb590a8777609",
};
pub const XUNITY_IL2CPP: Package = Package {
    name: "XUnity.AutoTranslator-BepInEx-IL2CPP-5.6.3.1.zip",
    url: "https://github.com/bbepis/XUnity.AutoTranslator/releases/download/v5.6.3.1/XUnity.AutoTranslator-BepInEx-IL2CPP-5.6.3.1.zip",
    bytes: 762_471,
    sha256: "f1d4d3151a061edfcda815e4472fe1f1de8756bdc23708c9b5ebb9bfe736fb1f",
};

/// The newest IL2CPP metadata the pinned loader has been seen to read.
const NEWEST_METADATA: u32 = 39;

/// The packages a game needs, or a plain reason why RPGT can't translate it.
pub fn for_game(game: &Game) -> Result<[Package; 2], &'static str> {
    if game.platform == Platform::Linux {
        return Err("RPGT can't translate native Linux builds of Unity games yet.");
    }
    match (game.backend, game.bits) {
        (_, None) => Err("RPGT doesn't recognise the game's program file."),
        (Backend::Mono, Some(32)) => Ok([BEPINEX_MONO_X86, XUNITY_MONO]),
        (Backend::Mono, _) => Ok([BEPINEX_MONO_X64, XUNITY_MONO]),
        (Backend::Il2Cpp { .. }, Some(32)) => Err("RPGT can't translate 32-bit IL2CPP games."),
        (Backend::Il2Cpp { metadata: None }, _) => {
            Err("The game's code is protected, so RPGT can't translate it.")
        }
        (
            Backend::Il2Cpp {
                metadata: Some(version),
            },
            _,
        ) if version > NEWEST_METADATA => Err("The game's Unity version is too new for RPGT."),
        (Backend::Il2Cpp { .. }, _) => Ok([BEPINEX_IL2CPP_X64, XUNITY_IL2CPP]),
    }
}

/// Files to install, by path in the game copy.
pub type Files = BTreeMap<String, Vec<u8>>;

/// Everything for one game: both packages and RPGT's own plugin DLL.
/// `download` is the app's downloader. It returns the package's file.
pub fn collect(
    packages: &[Package],
    plugin: &[u8],
    mut download: impl FnMut(&Package) -> Result<PathBuf>,
) -> Result<Files> {
    let mut files = Files::new();
    for package in packages {
        let bytes = fs::read(download(package)?)?;
        ensure!(
            sha256(&bytes) == package.sha256,
            "{} isn't the expected file",
            package.name
        );
        let unpacked = unpack(&bytes).with_context(|| format!("unpacking {}", package.name))?;
        files.extend(unpacked.into_iter().filter(|(path, _)| wanted(path)));
    }
    files.insert(format!("{TRANSLATORS}RPGTTranslate.dll"), plugin.to_vec());
    Ok(files)
}

/// Adds a font for characters that the game's own fonts lack, with its licence.
pub fn add_font(files: &mut Files, font: &[u8], licence: &[u8]) {
    let name = format!("{TRANSLATORS}RPGTTranslate.ttf");
    files.insert(format!("{name}.licence.txt"), licence.to_vec());
    files.insert(name, font.to_vec());
}

/// Leaves out online translators, which the player could switch to in the game,
/// and text files that could clash with the game's own.
fn wanted(path: &str) -> bool {
    !path.starts_with(TRANSLATORS) && path != "changelog.txt" && !path.contains("/README")
}

/// Reads the files and nothing else: no stored modes, no links.
fn unpack(bytes: &[u8]) -> Result<Files> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes))?;
    let mut files = Files::new();
    let mut seen = BTreeSet::new();
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index)?;
        let name = entry.name().to_owned();
        let path = name.strip_suffix('/').unwrap_or(&name);
        ensure!(is_safe(path), "unsafe path in the archive: {name}");
        if entry.is_symlink() {
            bail!("link in the archive: {name}");
        }
        if entry.is_dir() {
            continue;
        }
        ensure!(seen.insert(path.to_lowercase()), "two files named {name}");
        let mut content = Vec::new();
        entry.read_to_end(&mut content)?;
        files.insert(path.to_owned(), content);
    }
    Ok(files)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::Write as _;
    use zip::write::SimpleFileOptions;

    pub(crate) fn zip(files: &[(&str, &str)]) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, content) in files {
            // The real BepInEx 6.0.0-pre.2 archive stores mode 000.
            let options = SimpleFileOptions::default().unix_permissions(0);
            zip.start_file(*name, options).unwrap();
            zip.write_all(content.as_bytes()).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    fn package(bytes: &[u8]) -> Package {
        Package {
            name: "p.zip",
            url: "https://example.com/p.zip",
            bytes: bytes.len() as u64,
            sha256: Box::leak(sha256(bytes).into_boxed_str()),
        }
    }

    fn game(backend: Backend) -> Game {
        Game {
            root: PathBuf::new(),
            program: "Game.exe".into(),
            data: "Game_Data".into(),
            platform: Platform::Windows,
            bits: Some(64),
            backend,
            unity: None,
            loader: None,
        }
    }

    #[test]
    fn picks_the_packages_a_game_needs() {
        let il2cpp = |metadata| game(Backend::Il2Cpp { metadata });
        assert_eq!(for_game(&game(Backend::Mono)).unwrap()[0], BEPINEX_MONO_X64);
        let small = Game {
            bits: Some(32),
            ..game(Backend::Mono)
        };
        assert_eq!(for_game(&small).unwrap()[0], BEPINEX_MONO_X86);
        assert_eq!(for_game(&il2cpp(Some(31))).unwrap()[1], XUNITY_IL2CPP);
        assert!(for_game(&il2cpp(None)).is_err());
        assert!(for_game(&il2cpp(Some(107))).is_err());
        let linux = Game {
            platform: Platform::Linux,
            ..game(Backend::Mono)
        };
        assert!(for_game(&linux).is_err());
    }

    #[test]
    fn only_accepts_the_right_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("p.zip");
        let bytes = zip(&[
            ("winhttp.dll", "loader"),
            ("changelog.txt", "x"),
            (
                "BepInEx/plugins/XUnity.AutoTranslator/Translators/Online.dll",
                "x",
            ),
        ]);
        let package = package(&bytes);
        fs::write(&path, b"wrong").unwrap();
        assert!(collect(&[package], b"dll", |_| Ok(path.clone())).is_err());
        fs::write(&path, &bytes).unwrap();
        let files = collect(&[package], b"dll", |_| Ok(path.clone())).unwrap();
        assert_eq!(
            files.keys().collect::<Vec<_>>(),
            [&format!("{TRANSLATORS}RPGTTranslate.dll"), "winhttp.dll"]
        );
    }

    #[test]
    fn refuses_archives_that_could_write_elsewhere() {
        for name in ["../a", "/a", "a/../../b", r"..\a", "C:/a"] {
            assert!(unpack(&zip(&[(name, "x")])).is_err(), "{name}");
        }
        assert!(unpack(&zip(&[("a", "x"), ("A", "y")])).is_err());
        let mut links = zip::ZipWriter::new(Cursor::new(Vec::new()));
        links
            .add_symlink("a", "/etc", SimpleFileOptions::default())
            .unwrap();
        assert!(unpack(&links.finish().unwrap().into_inner()).is_err());
    }
}
