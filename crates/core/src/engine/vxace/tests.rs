use super::marshal::Doc;
use super::*;
use crate::config::Settings;
use std::collections::BTreeMap;
use std::fs;

/// Writes Marshal data the way RGSS3 saves it: symbols defined once and
/// linked after, text with its UTF-8 encoding flag.
#[derive(Default)]
struct Out {
    bytes: Vec<u8>,
    symbols: Vec<String>,
}

enum V {
    Nil,
    Int(i32),
    Text(&'static str),
    Owned(String),
    List(Vec<V>),
    IntHash(Vec<(i32, V)>),
    Obj(&'static str, Vec<(&'static str, V)>),
}

impl Out {
    fn int(&mut self, n: i32) {
        // Ruby's w_long, small values only in these fixtures.
        match n {
            0 => self.bytes.push(0),
            1..=122 => self.bytes.push((n + 5) as u8),
            -123..=-1 => self.bytes.push((n - 5) as i8 as u8),
            _ => {
                let mut count = 4;
                let raw = n.to_le_bytes();
                let fill = if n < 0 { 0xff } else { 0 };
                while count > 1 && raw[count - 1] == fill {
                    count -= 1;
                }
                self.bytes.push(if n < 0 {
                    (-(count as i8)) as u8
                } else {
                    count as u8
                });
                self.bytes.extend(&raw[..count]);
            }
        }
    }

    fn sym(&mut self, name: &str) {
        if let Some(index) = self.symbols.iter().position(|known| known == name) {
            self.bytes.push(b';');
            self.int(index as i32);
        } else {
            self.symbols.push(name.to_owned());
            self.bytes.push(b':');
            self.int(name.len() as i32);
            self.bytes.extend(name.as_bytes());
        }
    }

    fn text(&mut self, text: &str) {
        self.bytes.extend(*b"I\"");
        self.int(text.len() as i32);
        self.bytes.extend(text.as_bytes());
        self.int(1);
        self.sym("E");
        self.bytes.push(b'T');
    }

    fn value(&mut self, value: &V) {
        match value {
            V::Nil => self.bytes.push(b'0'),
            V::Int(n) => {
                self.bytes.push(b'i');
                self.int(*n);
            }
            V::Text(text) => self.text(text),
            V::Owned(text) => self.text(text),
            V::List(items) => {
                self.bytes.push(b'[');
                self.int(items.len() as i32);
                for item in items {
                    self.value(item);
                }
            }
            V::IntHash(pairs) => {
                self.bytes.push(b'{');
                self.int(pairs.len() as i32);
                for (key, value) in pairs {
                    self.bytes.push(b'i');
                    self.int(*key);
                    self.value(value);
                }
            }
            V::Obj(class, fields) => {
                self.bytes.push(b'o');
                self.sym(class);
                self.int(fields.len() as i32);
                for (name, value) in fields {
                    self.sym(&format!("@{name}"));
                    self.value(value);
                }
            }
        }
    }
}

fn marshal(value: V) -> Vec<u8> {
    let mut out = Out {
        bytes: vec![4, 8],
        ..Default::default()
    };
    out.value(&value);
    out.bytes
}

fn command(code: i32, parameters: Vec<V>) -> V {
    V::Obj(
        "RPG::EventCommand",
        vec![
            ("code", V::Int(code)),
            ("indent", V::Int(0)),
            ("parameters", V::List(parameters)),
        ],
    )
}

const LONG_LINE: &str = "長い台詞";
const LONG_ANSWER: &str =
    "This is a deliberately long line of dialogue that cannot fit on one row.";

fn map() -> Vec<u8> {
    let list = vec![
        command(
            101,
            vec![V::Text("Actor1"), V::Int(0), V::Int(0), V::Int(2)],
        ),
        command(401, vec![V::Text("こんにちは")]),
        command(401, vec![V::Text(LONG_LINE)]),
        command(101, vec![V::Text(""), V::Int(0), V::Int(0), V::Int(2)]),
        command(401, vec![V::Text(LONG_LINE)]),
        command(
            102,
            vec![V::List(vec![V::Text("はい"), V::Text("いいえ")]), V::Int(2)],
        ),
        command(402, vec![V::Int(0), V::Text("はい")]),
        command(105, vec![V::Int(2), V::Nil]),
        command(405, vec![V::Text("昔々のお話")]),
        command(320, vec![V::Int(1), V::Text("新しい名前")]),
        command(355, vec![V::Text("p 'スクリプト'")]),
        command(108, vec![V::Text("メモ")]),
        command(0, vec![]),
    ];
    let page = V::Obj("RPG::Event::Page", vec![("list", V::List(list))]);
    let event = V::Obj(
        "RPG::Event",
        vec![
            ("id", V::Int(3)),
            ("name", V::Text("EV003")),
            ("pages", V::List(vec![page])),
        ],
    );
    marshal(V::Obj(
        "RPG::Map",
        vec![
            ("display_name", V::Text("始まりの村")),
            ("parallax_name", V::Text("")),
            ("note", V::Text("メモ欄")),
            ("events", V::IntHash(vec![(3, event)])),
        ],
    ))
}

fn items() -> Vec<u8> {
    marshal(V::List(vec![
        V::Nil,
        V::Obj(
            "RPG::Item",
            vec![
                ("id", V::Int(1)),
                ("name", V::Text("ポーション")),
                ("description", V::Owned("体力を回復する薬".into())),
                ("note", V::Text("<メモ>")),
            ],
        ),
    ]))
}

fn system() -> Vec<u8> {
    let terms = V::Obj(
        "RPG::System::Terms",
        vec![
            ("basic", V::List(vec![V::Text("レベル"), V::Text("")])),
            ("params", V::List(vec![V::Text("最大HP")])),
            ("etypes", V::List(vec![V::Text("武器")])),
            ("commands", V::List(vec![V::Text("戦う")])),
        ],
    );
    marshal(V::Obj(
        "RPG::System",
        vec![
            ("game_title", V::Text("テストゲーム")),
            ("currency_unit", V::Text("円")),
            ("elements", V::List(vec![V::Nil, V::Text("炎")])),
            ("switches", V::List(vec![V::Nil, V::Text("スイッチ名")])),
            ("terms", terms),
        ],
    ))
}

fn scripts(code: &str) -> Vec<u8> {
    use std::io::Write;
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(code.as_bytes()).unwrap();
    let compressed = encoder.finish().unwrap();
    // Script code is binary; build it by hand as a plain string.
    let mut bytes = vec![4, 8, b'[', 6, b'[', 8, b'i', 0x0a];
    bytes.extend([b'I', b'"', 4 + 5]);
    bytes.extend(b"Font");
    bytes.extend([6, b':', 6, b'E', b'T']);
    bytes.push(b'"');
    let mut length = Out::default();
    length.int(compressed.len() as i32);
    bytes.extend(length.bytes);
    bytes.extend(compressed);
    bytes
}

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn scratch(tag: &str) -> Scratch {
    let dir = std::env::temp_dir().join(format!("rpgt-vxace-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    Scratch(dir)
}

fn files() -> Vec<(&'static str, Vec<u8>)> {
    vec![
        ("Data\\Map001.rvdata2", map()),
        ("Data\\Items.rvdata2", items()),
        ("Data\\System.rvdata2", system()),
        ("Data\\Scripts.rvdata2", scripts("Font.default_size = 22\n")),
        ("Graphics\\System\\Window.png", b"window".to_vec()),
    ]
}

fn loose_game(root: &Path) -> Game {
    for (name, bytes) in files() {
        let path = root.join(name.replace('\\', "/"));
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }
    fs::write(
        root.join("Game.ini"),
        "[Game]\r\nLibrary=System\\RGSS301.dll\r\nTitle=Test\r\n",
    )
    .unwrap();
    game(root.to_path_buf())
}

#[test]
fn play_order_follows_ace_map_transfers_and_reads_display_names() {
    use crate::engine::mvmz::play_order::{map_place, PlayOrder};

    let root = scratch("play-order");
    let game = loose_game(&root.0);
    let data = root.0.join(&game.data_base);
    fs::write(
        data.join("System.rvdata2"),
        marshal(V::Obj("RPG::System", vec![("start_map_id", V::Int(3))])),
    )
    .unwrap();
    let map = V::Obj(
        "RPG::Map",
        vec![
            ("display_name", V::Text("Lantern Square")),
            (
                "events",
                V::IntHash(vec![(
                    1,
                    V::Obj(
                        "RPG::Event",
                        vec![(
                            "pages",
                            V::List(vec![V::Obj(
                                "RPG::Event::Page",
                                vec![(
                                    "list",
                                    V::List(vec![command(201, vec![V::Int(0), V::Int(1)])]),
                                )],
                            )]),
                        )],
                    ),
                )]),
            ),
        ],
    );
    fs::write(data.join("Map003.rvdata2"), marshal(map)).unwrap();
    let order = PlayOrder::load(&game).unwrap();
    assert!(order.rank("Map003.rvdata2") < order.rank("Map001.rvdata2"));
    assert!(order.rank("Map001.rvdata2") < order.rank("Map002.rvdata2"));
    assert_eq!(map_place(&game, 3).as_deref(), Some("Lantern Square"));
}

fn packed_game(root: &Path) -> Game {
    let files = files();
    let refs: Vec<(&str, &[u8])> = files.iter().map(|(n, b)| (*n, b.as_slice())).collect();
    fs::write(root.join("Game.rgss3a"), archive::tests::build(&refs)).unwrap();
    fs::write(
        root.join("Game.ini"),
        "[Game]\r\nLibrary=System\\RGSS301.dll\r\nTitle=Test\r\n",
    )
    .unwrap();
    game(root.to_path_buf())
}

fn extract(game: &Game) -> Vec<(String, Vec<Seg>, String)> {
    let assets = NoAssets;
    let cfg = ENGINE.scan_cfg(game, &Settings::default()).unwrap();
    crate::extract::extract(game, cfg.as_ref(), &assets)
        .unwrap()
        .locations
}

#[test]
fn fixtures_round_trip_byte_for_byte() {
    for (name, bytes) in files() {
        if name.ends_with(".rvdata2") {
            assert_eq!(
                Doc::parse(&bytes).unwrap().to_bytes().unwrap(),
                bytes,
                "{name}"
            );
        }
    }
}

#[test]
fn detects_loose_and_packed_games() {
    let dir = scratch("detect");
    let loose = dir.0.join("Loose");
    let packed = dir.0.join("Packed");
    let ini = dir.0.join("IniOnly");
    for folder in [&loose, &packed, &ini] {
        fs::create_dir_all(folder).unwrap();
    }
    loose_game(&loose);
    packed_game(&packed);
    fs::write(
        ini.join("Game.ini"),
        "[Game]\nLibrary=System\\RGSS300.dll\n",
    )
    .unwrap();
    for folder in [&loose, &packed, &ini] {
        let game = Game::detect(folder.to_str().unwrap()).unwrap();
        assert_eq!(game.engine, EngineKind::VxAce);
        assert_eq!(game.data_base, "Data");
    }
    assert_eq!(Game::detect(loose.to_str().unwrap()).unwrap().title, "Test");
    assert!(!EngineKind::VxAce.caps().load_time);
}

#[test]
fn detects_a_vx_ace_release_with_a_sibling_folder() {
    let dir = scratch("wrapped");
    let release = &dir.0;
    let inner = release.join("Game");
    let tools = release.join("Tools");
    let selected = release.to_str().unwrap();
    fs::create_dir_all(&inner).unwrap();
    fs::create_dir_all(&tools).unwrap();
    fs::write(release.join("Readme.txt"), "synthetic release").unwrap();
    fs::write(tools.join("Utility.exe"), "").unwrap();
    packed_game(&inner);
    fs::write(
        inner.join("Game.exe"),
        include_bytes!("../../../../../tests/fixtures/windows_program.bin"),
    )
    .unwrap();

    let game = Game::detect(selected).unwrap();
    assert_eq!(game.engine, EngineKind::VxAce);
    assert_eq!(game.path, inner.canonicalize().unwrap());

    let second = release.join("Bonus Game");
    fs::create_dir(&second).unwrap();
    loose_game(&second);
    fs::write(
        second.join("Game.exe"),
        include_bytes!("../../../../../tests/fixtures/windows_program.bin"),
    )
    .unwrap();
    let Err(error) = Game::detect(selected) else {
        panic!("a wrapper containing two games was accepted");
    };
    assert!(error.to_string().contains("multiple RPG Maker games"));

    let second_wrapper = release.join("Outer");
    fs::create_dir(&second_wrapper).unwrap();
    fs::rename(&second, second_wrapper.join("Nested")).unwrap();
    let Err(error) = Game::detect(selected) else {
        panic!("a wrapper containing a second nested game was accepted");
    };
    assert!(error.to_string().contains("multiple RPG Maker games"));

    fs::remove_dir_all(second_wrapper).unwrap();
    fs::remove_dir_all(&inner).unwrap();
    fs::create_dir(&inner).unwrap();
    fs::write(
        tools.join("Game.ini"),
        "[Game]\nLibrary=System\\RGSS300.dll\n",
    )
    .unwrap();
    assert_eq!(Game::detect(selected).unwrap().engine, EngineKind::Unknown);
}

#[test]
fn extracts_every_category_from_loose_and_packed_data() {
    let dir = scratch("extract");
    let loose = dir.0.join("Loose");
    let packed = dir.0.join("Packed");
    fs::create_dir_all(&loose).unwrap();
    fs::create_dir_all(&packed).unwrap();
    let from_loose = extract(&loose_game(&loose));
    let from_archive = extract(&packed_game(&packed));
    assert_eq!(from_loose, from_archive);
    let texts: Vec<&str> = from_loose
        .iter()
        .map(|(_, _, text)| text.as_str())
        .collect();
    for wanted in [
        "始まりの村",
        "こんにちは",
        LONG_LINE,
        "はい",
        "いいえ",
        "昔々のお話",
        "新しい名前",
        "ポーション",
        "体力を回復する薬",
        "テストゲーム",
        "レベル",
        "最大HP",
        "武器",
        "戦う",
    ] {
        assert!(texts.contains(&wanted), "{wanted} missing from {texts:?}");
    }
    for refused in [
        "EV003",
        "スクリプト",
        "p 'スクリプト'",
        "メモ",
        "メモ欄",
        "<メモ>",
        "スイッチ名",
    ] {
        assert!(!texts.contains(&refused), "{refused} offered");
    }
    // Paths address the MV-shaped JSON view too.
    let view = json_at(&loose.join("Data/Map001.rvdata2")).unwrap();
    for (file, path, text) in &from_loose {
        if file == "Map001.rvdata2" {
            let mut value = &view;
            for seg in path {
                value = match seg {
                    Seg::Idx(i) => &value[*i],
                    Seg::Key(k) => &value[k.as_str()],
                    _ => unreachable!(),
                };
            }
            assert_eq!(value.as_str(), Some(text.as_str()), "{path:?}");
        }
    }
    let game = Game::detect(loose.to_str().unwrap()).unwrap();
    let (categories, scripts) = report(&game);
    assert_eq!(scripts, 1);
    let count = |label: &str| {
        categories
            .iter()
            .find(|(l, _)| l.starts_with(label))
            .map_or(0, |(_, n)| *n)
    };
    assert_eq!(count("messages"), 3);
    assert_eq!(count("choices"), 2);
    assert_eq!(count("scroll"), 1);
    assert_eq!(count("name changes"), 1);
    assert_eq!(count("database"), 2);
    assert_eq!(count("map display"), 1);
    assert!(count("system") >= 5);
}

#[test]
fn inject_writes_translations_that_read_back() {
    let dir = scratch("inject");
    let root = dir.0.join("Game");
    let copy = dir.0.join("Copy");
    fs::create_dir_all(&root).unwrap();
    fs::create_dir_all(&copy).unwrap();
    let game = packed_game(&root);
    let locations = extract(&game);
    let mut cache = TranslationCache::at(dir.0.join("cache.json"), "Japanese", "English").unwrap();
    cache.put("こんにちは", "Hello.");
    cache.put(LONG_LINE, LONG_ANSWER);
    cache.put("はい", "Yes");
    cache.put("ポーション", "Potion");
    cache.put("体力を回復する薬", "A medicine that restores health.");
    cache.put("始まりの村", "Starting Village");
    let mut by_file: BTreeMap<&str, Vec<(&Vec<Seg>, String)>> = BTreeMap::new();
    for (file, path, text) in &locations {
        by_file.entry(file).or_default().push((path, text.clone()));
    }
    let names = Default::default();
    let scopes = Default::default();
    let mut lines = Vec::new();
    for (file, locations) in &by_file {
        let edits = FileEdits {
            locations,
            scripts: &[],
            name_boxes: &[],
            names: &names,
            escape_scopes: &scopes,
        };
        ENGINE
            .apply_file(&game, &copy, file, edits, &cache, &mut |l| {
                lines.push(l.to_owned())
            })
            .unwrap();
    }
    // Untouched data round-trips; System had no answers but is written so a
    // packed game's copy still has every file once the archive is gone.
    let read = |name: &str| Doc::parse(&fs::read(copy.join("Data").join(name)).unwrap()).unwrap();
    let map = read("Map001.rvdata2");
    let text = |path: &[Seg]| map.str(map.at(path).unwrap()).unwrap().to_owned();
    let line = |i: usize| {
        vec![
            Seg::Key("events".into()),
            Seg::Idx(3),
            Seg::Key("pages".into()),
            Seg::Idx(0),
            Seg::Key("list".into()),
            Seg::Idx(i),
            Seg::Key("parameters".into()),
            Seg::Idx(0),
        ]
    };
    assert_eq!(text(&line(1)), "Hello.");
    // Wrapped to the window, narrower with a face graphic.
    let with_face = text(&line(2));
    let without_face = text(&line(4));
    assert_eq!(with_face.replace('\n', " "), LONG_ANSWER);
    assert_eq!(without_face.replace('\n', " "), LONG_ANSWER);
    assert!(with_face.matches('\n').count() >= without_face.matches('\n').count());
    assert!(with_face.contains('\n'));
    let mut choice = line(5);
    choice.push(Seg::Idx(0));
    assert_eq!(text(&choice), "Yes");
    assert_eq!(text(&[Seg::Key("display_name".into())]), "Starting Village");
    // The branch label in 402 is left alone.
    let mut branch = line(6);
    branch.pop();
    branch.push(Seg::Idx(1));
    assert_eq!(text(&branch), "はい");
    let items = read("Items.rvdata2");
    let name = items.at(&[Seg::Idx(1), Seg::Key("name".into())]).unwrap();
    assert_eq!(items.str(name), Some("Potion"));
    assert_eq!(
        fs::read(copy.join("Data/System.rvdata2")).unwrap(),
        system(),
        "an unchanged file is written byte for byte"
    );
    assert!(
        lines.iter().any(|l| l.contains("text fit wrapped")),
        "{lines:?}"
    );
    // Re-extracting the copy finds the translated text at the same places.
    let copied = game_from_copy(&copy);
    let again = extract(&copied);
    let hello = again
        .iter()
        .find(|(_, path, _)| *path == line(1))
        .map(|(_, _, text)| text.as_str());
    assert_eq!(hello, Some("Hello."));
    // The original archive is untouched.
    assert!(root.join("Game.rgss3a").is_file());
    assert!(!root.join("Data").exists());
}

fn game_from_copy(copy: &Path) -> Game {
    let mut game = game(copy.to_path_buf());
    game.engine = EngineKind::VxAce;
    game
}

#[test]
fn vx_ace_inject_preserves_unedited_marshal_bytes() {
    let dir = scratch("unedited-marshal");
    let root = dir.0.join("Game");
    let copy = dir.0.join("Copy");
    let game = loose_game(&root);
    fs::create_dir_all(copy.join("Data")).unwrap();
    let existing = copy.join(format!("Data/.Items.rvdata2.rpgmrt-{}", std::process::id()));
    fs::write(&existing, b"an unrelated file").unwrap();
    // Ruby's long form for the integer 1 also decodes as 1.
    let original = b"\x04\x08[\x06i\x01\x01";
    fs::write(root.join("Data/Items.rvdata2"), original).unwrap();
    let cache = TranslationCache::at(dir.0.join("cache.json"), "Japanese", "English").unwrap();
    let edits = FileEdits {
        locations: &[],
        scripts: &[],
        name_boxes: &[],
        names: &Default::default(),
        escape_scopes: &Default::default(),
    };
    assert_eq!(
        ENGINE
            .apply_file(&game, &copy, "Items.rvdata2", edits, &cache, &mut |_| {})
            .unwrap(),
        (0, 0, 0)
    );
    assert_eq!(fs::read(existing).unwrap(), b"an unrelated file");
    assert_eq!(fs::read(copy.join("Data/Items.rvdata2")).unwrap(), original);
}

#[test]
fn a_packed_copy_is_unpacked_and_loses_its_archive() {
    let dir = scratch("unpack");
    let copy = dir.0.join("Copy");
    fs::create_dir_all(&copy).unwrap();
    packed_game(&copy);
    let mut lines = Vec::new();
    unpack_copy(&copy, &mut |l| lines.push(l.to_owned())).unwrap();
    assert!(!copy.join("Game.rgss3a").exists());
    assert_eq!(fs::read(copy.join("Data/Map001.rvdata2")).unwrap(), map());
    assert_eq!(
        fs::read(copy.join("Graphics/System/Window.png")).unwrap(),
        b"window"
    );
    // Running again on an unpacked copy does nothing.
    unpack_copy(&copy, &mut |_| {}).unwrap();
}

#[test]
fn font_settings_come_from_the_scripts() {
    let dir = scratch("font");
    let game = loose_game(&dir.0);
    let sources = scripts_of(&game);
    assert_eq!(
        fit::font_settings(sources.iter().map(String::as_str)).size,
        Some(22.0)
    );
}

fn scripts_of(game: &Game) -> Vec<String> {
    super::scripts(&game.path).unwrap()
}

#[test]
fn saves_sit_in_the_game_root() {
    assert!(ENGINE.is_save_path(Path::new("Save01.rvdata2")));
    assert!(ENGINE.is_save_path(Path::new("save12.RVDATA2")));
    assert!(!ENGINE.is_save_path(Path::new("Data/Save01.rvdata2")));
    assert!(!ENGINE.is_save_path(Path::new("System.rvdata2")));
}

/// Real games: every data file reads and writes back unchanged. Run with
/// `RPGMRT_VXACE_GAMES=<folder>:<folder> cargo test -- --ignored real_games`.
#[test]
#[ignore]
fn real_games_round_trip() {
    let folders = std::env::var("RPGMRT_VXACE_GAMES").unwrap_or_default();
    let mut failures = 0;
    for folder in folders.split(':').filter(|f| !f.is_empty()) {
        let game = Game::detect(folder).unwrap();
        assert_eq!(game.engine, EngineKind::VxAce, "{folder}");
        let (mut files, mut same) = (0, 0);
        for name in data_names(&game.path) {
            let bytes = read_data(&game.path, &name).unwrap();
            files += 1;
            match Doc::parse(&bytes) {
                Ok(doc) if doc.to_bytes().is_ok_and(|out| out == bytes) => same += 1,
                Ok(_) => eprintln!("  {name}: differs after writing"),
                Err(error) => eprintln!("  {name}: {error:#}"),
            }
        }
        let cfg = ENGINE.scan_cfg(&game, &Settings::default()).unwrap();
        let ex = crate::extract::extract(&game, cfg.as_ref(), &NoAssets).unwrap();
        eprintln!(
            "game {}: {same}/{files} files round-trip; {} locations, {} unique",
            game.path.file_name().unwrap().to_string_lossy().len(),
            ex.total(),
            ex.unique.len()
        );
        failures += files - same;
    }
    assert_eq!(failures, 0);
}

#[test]
fn a_corrupt_archive_is_reported_as_such() {
    let dir = scratch("corrupt");
    let mut bytes = b"RGSSAD\0\x03".to_vec();
    bytes.extend([0x11, 0, 0, 0, 0xde, 0xad]);
    fs::write(dir.0.join("Game.rgss3a"), bytes).unwrap();
    let game = Game::detect(dir.0.to_str().unwrap()).unwrap();
    assert_eq!(game.engine, EngineKind::VxAce);
    let error = format!("{:#}", ENGINE.check_scan(&game).unwrap_err());
    assert!(error.contains("reading this VX Ace game's data"), "{error}");
    assert!(!error.contains("no Data/System.rvdata2"), "{error}");
    // Nothing at all is the missing-data message.
    let empty = scratch("empty");
    fs::write(
        empty.0.join("Game.ini"),
        "[Game]\r\nLibrary=System\\RGSS301.dll\r\n",
    )
    .unwrap();
    let game = Game::detect(empty.0.to_str().unwrap()).unwrap();
    let error = format!("{:#}", ENGINE.check_scan(&game).unwrap_err());
    assert!(error.contains("no Data/System.rvdata2"), "{error}");
}

#[test]
fn a_shift_jis_game_ini_still_names_the_runtime() {
    let dir = scratch("sjis");
    // "Title=" followed by Shift-JIS bytes, which are not UTF-8.
    let mut ini = b"[Game]\r\nLibrary=System\\RGSS301.dll\r\nTitle=".to_vec();
    ini.extend([0x83, 0x65, 0x83, 0x58, 0x83, 0x67]);
    ini.extend(b"\r\n");
    fs::write(dir.0.join("Game.ini"), ini).unwrap();
    assert!(is_game_folder(&dir.0));
    fs::create_dir_all(dir.0.join("Data")).unwrap();
    fs::write(dir.0.join("Data/System.rvdata2"), system()).unwrap();
    let game = Game::detect(dir.0.to_str().unwrap()).unwrap();
    assert_eq!(game.title, "テストゲーム");
}
