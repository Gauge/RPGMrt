//! A folder in, a Unity game or a plain reason out. Only reads.

use std::fmt;
use std::fs::{self, File, Metadata, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Game {
    pub root: PathBuf,
    /// File name of the program to start, beside its `<name>_Data` folder.
    pub program: String,
    /// Name of the data folder.
    pub data: String,
    pub platform: Platform,
    /// 64 or 32, from the program's header.
    pub bits: Option<u8>,
    pub backend: Backend,
    /// For example `2022.3.62f2`.
    pub unity: Option<String>,
    /// A mod loader that is already in the folder. It may be RPGT's own, in a copy.
    pub loader: Option<Loader>,
}

impl Game {
    /// False only when readable Mono metadata shows the preloader API is absent.
    pub fn has_mono_loader_api(&self) -> bool {
        self.backend != Backend::Mono
            || crate::assets::has_get_pe_kind(
                &self.root.join(&self.data).join("Managed/mscorlib.dll"),
            )
            .unwrap_or(true)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    Windows,
    Linux,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Backend {
    Mono,
    /// The metadata version decides whether the loader can read the game.
    /// `None`: the metadata is missing, encrypted or in an unknown form.
    Il2Cpp {
        metadata: Option<u32>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Loader {
    BepInEx,
    MelonLoader,
    /// A DLL beside the game that loads in place of a system one.
    Other,
}

#[derive(Debug)]
pub enum Refusal {
    NotUnity,
    /// The game is one folder further down.
    InFolder(PathBuf),
    Several,
    NoProgram,
    Incomplete,
    AntiCheat(&'static str),
    Unreadable(io::Error),
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotUnity => write!(f, "This folder doesn't hold a Unity game."),
            Self::InFolder(path) => {
                write!(f, "The game is in {}. Choose that folder.", path.display())
            }
            Self::Several => write!(f, "This folder holds more than one Unity game."),
            Self::NoProgram => write!(f, "The game's program file is missing."),
            Self::Incomplete => write!(f, "The game's code files are missing."),
            Self::AntiCheat(name) => {
                write!(
                    f,
                    "The game uses {name}. RPGT doesn't change games with anti-cheat."
                )
            }
            Self::Unreadable(error) => write!(f, "The game folder can't be read: {error}"),
        }
    }
}

impl std::error::Error for Refusal {}

impl From<io::Error> for Refusal {
    fn from(error: io::Error) -> Self {
        Self::Unreadable(error)
    }
}

pub fn detect(root: &Path) -> Result<Game, Refusal> {
    let names = names(root)?;
    let data: Vec<_> = data_folders(root, &names).collect();
    if data.is_empty() {
        let mut inner = names.iter().map(|name| root.join(name)).filter(|path| {
            path.is_dir()
                && self::names(path).is_ok_and(|names| data_folders(path, &names).next().is_some())
        });
        return Err(match (inner.next(), inner.next()) {
            (None, _) => Refusal::NotUnity,
            (Some(path), None) => Refusal::InFolder(path),
            _ => Refusal::Several,
        });
    }

    let mut games = data.iter().filter_map(|data| {
        let stem = &data[..data.len() - "_Data".len()];
        let find = |ending: &str| {
            names
                .iter()
                .find(|name| name.eq_ignore_ascii_case(&format!("{stem}{ending}")))
        };
        find(".exe")
            .map(|program| (data, program, Platform::Windows))
            .or_else(|| {
                find(".x86_64")
                    .or_else(|| find(".x86"))
                    .map(|program| (data, program, Platform::Linux))
            })
    });
    let (data, program, platform) = games.next().ok_or(Refusal::NoProgram)?;
    if games.next().is_some() {
        return Err(Refusal::Several);
    }
    if let Some(name) = anti_cheat(root, 4)? {
        return Err(Refusal::AntiCheat(name));
    }

    let folder = root.join(data);
    let library = match platform {
        Platform::Windows => "GameAssembly.dll",
        Platform::Linux => "GameAssembly.so",
    };
    let backend = if has(&names, library) {
        Backend::Il2Cpp {
            metadata: metadata(&folder)?,
        }
    } else if folder.join("Managed").is_dir() {
        Backend::Mono
    } else {
        return Err(Refusal::Incomplete);
    };
    Ok(Game {
        root: root.to_path_buf(),
        bits: bits(&root.join(program))?,
        program: program.clone(),
        data: data.clone(),
        platform,
        backend,
        unity: unity_version(&folder),
        loader: loader(&names),
    })
}

fn names(folder: &Path) -> io::Result<Vec<String>> {
    let mut names = Vec::new();
    for entry in fs::read_dir(folder)? {
        // A name that isn't Unicode can't be one of the names looked for here.
        names.extend(entry?.file_name().into_string());
    }
    names.sort();
    Ok(names)
}

fn has(names: &[String], wanted: &str) -> bool {
    names.iter().any(|name| name.eq_ignore_ascii_case(wanted))
}

fn data_folders<'a>(root: &'a Path, names: &'a [String]) -> impl Iterator<Item = String> + 'a {
    names
        .iter()
        .filter(|name| name.len() > 5 && name.to_ascii_lowercase().ends_with("_data"))
        .filter(|name| {
            ["globalgamemanagers", "data.unity3d", "mainData"]
                .iter()
                .any(|file| root.join(name).join(file).is_file())
        })
        .cloned()
}

pub(crate) fn loader_in(root: &Path) -> io::Result<Option<Loader>> {
    Ok(loader(&names(root)?))
}

fn loader(names: &[String]) -> Option<Loader> {
    if has(names, "MelonLoader") {
        Some(Loader::MelonLoader)
    } else if has(names, "BepInEx") {
        Some(Loader::BepInEx)
    } else {
        [
            "winhttp.dll",
            "version.dll",
            "winmm.dll",
            "doorstop_config.ini",
            "libdoorstop.so",
        ]
        .iter()
        .any(|name| has(names, name))
        .then_some(Loader::Other)
    }
}

fn anti_cheat(folder: &Path, depth: u32) -> io::Result<Option<&'static str>> {
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        if let Some(found) = anti_cheat_name(&name) {
            return Ok(Some(found));
        }
        if depth > 0 && entry.file_type()?.is_dir() {
            if let Some(found) = anti_cheat(&entry.path(), depth - 1)? {
                return Ok(Some(found));
            }
        }
    }
    Ok(None)
}

fn anti_cheat_name(name: &str) -> Option<&'static str> {
    const STARTS: [(&str, &str); 11] = [
        ("easyanticheat", "Easy Anti-Cheat"),
        ("start_protected_game", "Easy Anti-Cheat"),
        ("battleye", "BattlEye"),
        ("beclient", "BattlEye"),
        ("beservice", "BattlEye"),
        ("equ8", "EQU8"),
        ("gameguard", "GameGuard"),
        ("xigncode", "XIGNCODE3"),
        ("anticheatexpert", "Anti-Cheat Expert"),
        ("actk.", "Anti-Cheat Toolkit"),
        ("anticheattoolkit", "Anti-Cheat Toolkit"),
    ];
    STARTS
        .iter()
        .find(|(start, _)| name.starts_with(start))
        .map(|(_, found)| *found)
}

const METADATA_LIMIT: u64 = 1024 * 1024 * 1024;
const METADATA_CHUNK: usize = 64 * 1024;
const METADATA_PATH: &str = "il2cpp_data/Metadata/global-metadata.dat";

fn ordinary_file(meta: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt as _;
        use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
        if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return false;
        }
    }
    meta.is_file()
}

fn open_metadata(path: &Path) -> io::Result<File> {
    let require_file = |meta: &Metadata| {
        if ordinary_file(meta) {
            Ok(())
        } else {
            Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("{} must be an ordinary file", path.display()),
            ))
        }
    };
    require_file(&fs::symlink_metadata(path)?)?;
    let mut options = OpenOptions::new();
    options.read(true);
    // Check the opened object too. Do not follow a replacement link or wait
    // for a writer if the path was replaced with a FIFO after the first check.
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt as _;
        use windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT;
        options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
    }
    let file = options.open(path)?;
    require_file(&file.metadata()?)?;
    Ok(file)
}

fn metadata(data: &Path) -> Result<Option<u32>, Refusal> {
    let path = data.join(METADATA_PATH);
    let mut file = match open_metadata(&path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    let too_large = || {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("{} exceeds the 1 GiB Unity metadata limit", path.display()),
        )
    };
    if file.metadata()?.len() > METADATA_LIMIT {
        return Err(too_large().into());
    }
    let mut header = [0; 8];
    match file.read_exact(&mut header) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(error) => return Err(error.into()),
    }
    // IL2CPP games have no DLL to find; the toolkit's namespace is in the metadata.
    const MARKER: &[u8] = b"CodeStage.AntiCheat";
    let finder = memchr::memmem::Finder::new(MARKER);
    let mut bytes = vec![0; METADATA_CHUNK + MARKER.len() - 1];
    bytes[..header.len()].copy_from_slice(&header);
    let mut carry = header.len();
    let mut remaining = METADATA_LIMIT - header.len() as u64;
    loop {
        // Read one extra byte at most, so growth after the size check also refuses.
        let room = METADATA_CHUNK.min((remaining + 1) as usize);
        let read = match file.read(&mut bytes[carry..carry + room]) {
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            result => result?,
        };
        if read == 0 {
            break;
        }
        remaining = remaining.checked_sub(read as u64).ok_or_else(too_large)?;
        let end = carry + read;
        if finder.find(&bytes[..end]).is_some() {
            return Err(Refusal::AntiCheat("Anti-Cheat Toolkit"));
        }
        carry = end.min(MARKER.len() - 1);
        bytes.copy_within(end - carry..end, 0);
    }
    Ok(header
        .starts_with(&0xFAB1_1BAF_u32.to_le_bytes())
        .then(|| u32::from_le_bytes(header[4..].try_into().unwrap())))
}

/// Both file kinds keep the version as plain text near the start.
fn unity_version(data: &Path) -> Option<String> {
    ["globalgamemanagers", "data.unity3d", "mainData"]
        .iter()
        .find_map(|name| {
            let mut start = Vec::new();
            File::open(data.join(name))
                .ok()?
                .take(4096)
                .read_to_end(&mut start)
                .ok()?;
            start
                .split(|byte| !byte.is_ascii_alphanumeric() && *byte != b'.')
                .filter_map(|word| std::str::from_utf8(word).ok())
                .find(|word| is_unity_version(word))
                .map(str::to_owned)
        })
}

/// `2022.3.62f2`, `5.6.3p1` or `2022.3.62f3c1`.
fn is_unity_version(word: &str) -> bool {
    let mut parts = word.splitn(3, '.');
    let mut number = || parts.next().is_some_and(|part| part.parse::<u16>().is_ok());
    if !number() || !number() {
        return false;
    }
    let Some(last) = parts.next() else {
        return false;
    };
    let build = last.trim_start_matches(|c: char| c.is_ascii_digit());
    build.len() < last.len()
        && build.starts_with(['a', 'b', 'f', 'p'])
        && build[1..].starts_with(|c: char| c.is_ascii_digit())
        && !build.contains('.')
}

fn bits(program: &Path) -> io::Result<Option<u8>> {
    let mut file = File::open(program)?;
    let mut start = Vec::new();
    file.by_ref().take(64).read_to_end(&mut start)?;
    if start.starts_with(b"\x7fELF") {
        return Ok(match start.get(4) {
            Some(1) => Some(32),
            Some(2) => Some(64),
            _ => None,
        });
    }
    let Some(offset) = start.get(60..64).filter(|_| start.starts_with(b"MZ")) else {
        return Ok(None);
    };
    let offset = u32::from_le_bytes([offset[0], offset[1], offset[2], offset[3]]);
    file.seek(SeekFrom::Start(offset.into()))?;
    let mut header = Vec::new();
    file.take(6).read_to_end(&mut header)?;
    Ok(match header.as_slice() {
        b"PE\0\0\x64\x86" => Some(64),
        b"PE\0\0\x4c\x01" => Some(32),
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(root: &Path, files: &[(&str, &[u8])]) {
        for (name, bytes) in files {
            let path = root.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes).unwrap();
        }
    }

    fn pe(machine: [u8; 2]) -> Vec<u8> {
        let mut bytes = vec![0; 64];
        bytes[..2].copy_from_slice(b"MZ");
        bytes[60] = 64;
        bytes.extend_from_slice(b"PE\0\0");
        bytes.extend_from_slice(&machine);
        bytes
    }

    fn mono(root: &Path) {
        put(
            root,
            &[
                ("Game.exe", &pe([0x64, 0x86])),
                ("UnityCrashHandler64.exe", b"MZ"),
                (
                    "Game_Data/globalgamemanagers",
                    b"\0\0\x16\0\x002022.3.7f1\0rest",
                ),
                ("Game_Data/Managed/Assembly-CSharp.dll", b""),
            ],
        );
    }

    #[test]
    fn reads_a_mono_game() {
        let dir = tempfile::tempdir().unwrap();
        mono(dir.path());
        let game = detect(dir.path()).unwrap();
        assert_eq!(game.program, "Game.exe");
        assert_eq!(game.data, "Game_Data");
        assert_eq!(game.platform, Platform::Windows);
        assert_eq!(game.bits, Some(64));
        assert_eq!(game.backend, Backend::Mono);
        assert_eq!(game.unity.as_deref(), Some("2022.3.7f1"));
        assert_eq!(game.loader, None);
    }

    #[test]
    fn reads_an_il2cpp_game_and_its_metadata_version() {
        let dir = tempfile::tempdir().unwrap();
        let metadata = "Game_Data/il2cpp_data/Metadata/global-metadata.dat";
        put(
            dir.path(),
            &[
                ("game.exe", &pe([0x4c, 0x01])),
                ("GameAssembly.dll", b""),
                (
                    "Game_Data/data.unity3d",
                    b"UnityFS\0\0\0\0\x085.x.x\x006000.2.7f2\0",
                ),
                (metadata, b"\xaf\x1b\xb1\xfa\x1f\0\0\0"),
            ],
        );
        let game = detect(dir.path()).unwrap();
        assert_eq!(
            game.program, "game.exe",
            "letter case may differ from the data folder"
        );
        assert_eq!(game.backend, Backend::Il2Cpp { metadata: Some(31) });
        assert_eq!(game.unity.as_deref(), Some("6000.2.7f2"));
        assert_eq!(game.bits, Some(32));

        put(dir.path(), &[(metadata, b"scrambled")]);
        assert_eq!(
            detect(dir.path()).unwrap().backend,
            Backend::Il2Cpp { metadata: None }
        );
        put(
            dir.path(),
            &[(
                metadata,
                b"\xaf\x1b\xb1\xfa\x1f\0\0\0CodeStage.AntiCheat.Detectors\0",
            )],
        );
        assert!(matches!(detect(dir.path()), Err(Refusal::AntiCheat(_))));
    }

    #[test]
    fn metadata_checks_for_anti_cheat_across_chunks() {
        let dir = tempfile::tempdir().unwrap();
        let mut bytes = b"\xaf\x1b\xb1\xfa\x1f\0\0\0".to_vec();
        bytes.resize(8 + METADATA_CHUNK - 4, 0);
        bytes.extend_from_slice(b"CodeStage.AntiCheat.Detectors\0");
        put(dir.path(), &[(METADATA_PATH, &bytes)]);
        assert!(matches!(metadata(dir.path()), Err(Refusal::AntiCheat(_))));
    }

    #[cfg(unix)]
    #[test]
    fn metadata_refuses_an_oversize_sparse_file() {
        let dir = tempfile::tempdir().unwrap();
        put(dir.path(), &[(METADATA_PATH, b"")]);
        let file = OpenOptions::new()
            .write(true)
            .open(dir.path().join(METADATA_PATH))
            .unwrap();
        file.set_len(METADATA_LIMIT + 1).unwrap();
        assert!(matches!(
            metadata(dir.path()),
            Err(Refusal::Unreadable(error)) if error.to_string().contains("metadata limit")
        ));
    }

    #[cfg(unix)]
    #[test]
    fn metadata_refuses_a_link_to_an_ordinary_file() {
        let dir = tempfile::tempdir().unwrap();
        put(
            dir.path(),
            &[(METADATA_PATH, b"\xaf\x1b\xb1\xfa\x1f\0\0\0")],
        );
        let path = dir.path().join(METADATA_PATH);
        let target = dir.path().join("elsewhere.dat");
        fs::rename(&path, &target).unwrap();
        std::os::unix::fs::symlink(target, path).unwrap();
        assert!(matches!(
            metadata(dir.path()),
            Err(Refusal::Unreadable(error)) if error.kind() == io::ErrorKind::InvalidData
        ));
    }

    #[test]
    fn reads_a_native_linux_build() {
        let dir = tempfile::tempdir().unwrap();
        put(
            dir.path(),
            &[
                ("Game.x86_64", b"\x7fELF\x02"),
                ("Game_Data/globalgamemanagers", b""),
                ("Game_Data/Managed/a.dll", b""),
            ],
        );
        let game = detect(dir.path()).unwrap();
        assert_eq!((game.platform, game.bits), (Platform::Linux, Some(64)));
        assert_eq!(game.unity, None);
    }

    #[test]
    fn gives_a_reason_for_everything_else() {
        let dir = tempfile::tempdir().unwrap();
        assert!(matches!(detect(dir.path()), Err(Refusal::NotUnity)));
        assert!(matches!(
            detect(&dir.path().join("no")),
            Err(Refusal::Unreadable(_))
        ));
        put(dir.path(), &[("Other_Data/readme.txt", b"")]);
        assert!(matches!(detect(dir.path()), Err(Refusal::NotUnity)));

        mono(&dir.path().join("inner"));
        match detect(dir.path()) {
            Err(Refusal::InFolder(path)) => assert_eq!(path, dir.path().join("inner")),
            other => panic!("{other:?}"),
        }

        let inner = dir.path().join("inner");
        put(&inner, &[("Two.exe", b"MZ"), ("Two_Data/mainData", b"")]);
        assert!(matches!(detect(&inner), Err(Refusal::Several)));
        fs::remove_file(inner.join("Two.exe")).unwrap();
        fs::remove_file(inner.join("Game.exe")).unwrap();
        assert!(matches!(detect(&inner), Err(Refusal::NoProgram)));
    }

    #[test]
    fn refuses_anti_cheat_but_not_names_that_only_look_like_it() {
        for name in [
            "EasyAntiCheat/x",
            "Game_Data/Plugins/x86_64/BEClient_x64.dll",
            "Game_Data/Managed/ACTk.Runtime.dll",
        ] {
            let dir = tempfile::tempdir().unwrap();
            mono(dir.path());
            put(
                dir.path(),
                &[("Game_Data/faceitem1", b""), ("Game_Data/beacon.dat", b"")],
            );
            detect(dir.path()).unwrap();
            put(dir.path(), &[(name, b"")]);
            assert!(
                matches!(detect(dir.path()), Err(Refusal::AntiCheat(_))),
                "{name}"
            );
        }
    }

    #[test]
    fn reports_a_loader() {
        for (name, loader) in [
            ("BepInEx/core/x.dll", Loader::BepInEx),
            ("MelonLoader/x", Loader::MelonLoader),
            ("Version.dll", Loader::Other),
        ] {
            let dir = tempfile::tempdir().unwrap();
            mono(dir.path());
            put(dir.path(), &[(name, b"")]);
            assert_eq!(detect(dir.path()).unwrap().loader, Some(loader));
        }
    }

    #[test]
    fn knows_unity_versions() {
        for good in ["2022.3.62f2", "5.6.3p1", "2022.3.62f3c1", "6000.0.1b12"] {
            assert!(is_unity_version(good), "{good}");
        }
        for bad in [
            "5.x.x",
            "1.2.3",
            "2022.3",
            "2022.3.f1",
            "2022.3.1f",
            "a.b.c",
            "",
        ] {
            assert!(!is_unity_version(bad), "{bad}");
        }
    }
}
