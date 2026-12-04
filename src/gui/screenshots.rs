//! Opt-in native viewport capture for reviewing the workbench in debug builds.
//! The sample library is read only. Preview states only change in-memory UI state.

use super::first_run::Step;
use super::*;
use crate::activity::{self, ActivityKind, Category};
use unicode_script::{Script, UnicodeScript};

const SCENES: &[&str] = &[
    "library",
    "untranslated",
    "translating",
    "translating-switch",
    "translated",
    "split-menu",
    "more-menu",
    "coverage",
    "coverage-report",
    "rebuild",
    "clear",
    "error",
    "error-details",
    "settings",
    "settings-advanced",
    "settings-translation-device",
    "settings-game-device",
    "translator",
    "translator-pair-french",
    "translator-pair-ja-en",
    "translator-pair-ja-fr",
    "translator-pair-warning",
    "translator-licence",
    "translator-local",
    "translator-external",
    "translator-thinking",
    "translator-add-connection",
    "translator-network-scan",
    "connection-privacy",
    "translator-downloading",
    "untranslated-left",
    "first-run-language",
    "first-run-translator",
    "first-run-folders",
    "activity",
    "activity-translations",
    "activity-ai",
    "activity-gameplay",
    "activity-problems",
    "activity-app",
    "activity-search",
    "activity-badge",
    "unsupported",
    "korean",
    "japanese",
    "chinese",
    "cyrillic",
    "tooltip",
    "translator-ready",
    "editor-browse",
    "editor-failed",
    "editor-edit",
    "editor-places",
    "editor-improve",
    "disabled-gpu",
    "disabled-copy",
    "library-list",
    "library-unsupported",
    "autofix-fresh",
    "autofix-translating",
    "autofix-playing",
    "autofix-done",
    "autofix-working",
    "autofix-stopped",
    "autofix-finishing",
    "autofix-later",
    "autofix-together",
    "autofix-finished",
    "launch-preparing",
    "launch-starting",
    "autofix-settings",
    "system-popup",
    "system-guide",
    "system-settings",
    "system-no-proton",
    "system-no-gamescope",
    "mode-menu",
    "mode-menu-draw-time",
    "mode-menu-copy",
    "mode-load-time",
    "mode-draw-time",
    "mode-copy",
    "mode-read-only",
    "mode-switching",
    "mode-switch-confirm",
    "mode-settings",
];

pub(super) struct Capture {
    output: PathBuf,
    scenes: Vec<&'static str>,
    index: usize,
    frame: u8,
    entries: Option<Vec<Entry>>,
    activity_seeded: bool,
    original_translator: Option<crate::config::Settings>,
    /// Senders that keep a staged job's channel open while its scene is on
    /// screen; dropping one would end the job the screenshot is meant to show.
    preview_jobs: Vec<Sender<Msg>>,
}

/// Returns whether the capture needs the normal library refresh.
pub(super) fn setup(app: &mut App) -> bool {
    let Some(output) = std::env::var_os("RPGMRT_DEV_GUI_SHOTS") else {
        return true;
    };
    let scene = std::env::var("RPGMRT_DEV_GUI_SCENE").ok();
    let scenes: Vec<_> = SCENES
        .iter()
        .copied()
        .filter(|name| {
            scene.as_deref().is_none_or(|scene| {
                scene == *name
                    || (scene == "gpu-settings" && is_gpu_settings_scene(name))
                    || (scene == "editor-suite" && name.starts_with("editor-"))
                    || (scene == "activity-suite" && name.starts_with("activity"))
                    || (scene == "disabled-suite" && name.starts_with("disabled-"))
                    || (scene == "system-suite" && name.starts_with("system-"))
                    || (scene == "autofix-suite" && name.starts_with("autofix-"))
                    || (scene == "mode-suite" && name.starts_with("mode-"))
                    || (scene == "translator-suite" && is_translator_scene(name))
                    || (scene == "connections-suite"
                        && matches!(
                            *name,
                            "translator-local"
                                | "translator-external"
                                | "translator-add-connection"
                                | "translator-network-scan"
                                | "connection-privacy"
                        ))
            })
        })
        .collect();
    if scenes.is_empty() {
        eprintln!("Unknown RPGMRT_DEV_GUI_SCENE.");
        return true;
    }
    let output = PathBuf::from(output);
    if let Err(error) = std::fs::create_dir_all(&output) {
        eprintln!("Could not create {}: {error}", output.display());
        return true;
    }
    let load_library = scenes.iter().any(|name| {
        !is_translator_scene(name)
            && !name.starts_with("library-")
            && !is_gpu_settings_scene(name)
            && !name.starts_with("activity")
            && !name.starts_with("editor-")
            && !name.starts_with("disabled-")
            && !name.starts_with("system-")
            && *name != "connection-privacy"
    });
    let paths = if !load_library {
        serde_json::json!([])
    } else if let Some(root) = std::env::var_os("RPGMRT_DEV_GUI_LIBRARY") {
        serde_json::json!([PathBuf::from(root)])
    } else {
        eprintln!("Set RPGMRT_DEV_GUI_LIBRARY to the sample library.");
        return true;
    };
    app.cfg.insert("library_paths".into(), paths);
    app.screenshot = Some(Capture {
        output,
        scenes,
        index: 0,
        frame: 0,
        entries: None,
        activity_seeded: false,
        original_translator: None,
        preview_jobs: Vec::new(),
    });
    load_library
}

impl App {
    pub(super) fn screenshot_scene(&self, expected: &str) -> bool {
        self.screenshot
            .as_ref()
            .and_then(|s| s.scenes.get(s.index))
            .is_some_and(|scene| *scene == expected)
    }
}

pub(super) fn before_draw(app: &mut App, ctx: &egui::Context) {
    let Some(mut capture) = app.screenshot.take() else {
        return;
    };
    if capture.entries.is_none() {
        if app.busy() || app.library_ctl.is_some() {
            // The folder scan is not one of the jobs busy() names, so without
            // this the first frame snapshots an empty library. Every scene that
            // stages a game page then selects nothing and draws the same frame
            // as its neighbours.
            app.screenshot = Some(capture);
            return;
        }
        capture.entries = Some(app.entries.clone());
    }
    if capture.frame == 0 {
        if let Some(scene) = capture.scenes.get(capture.index) {
            let reason = match *scene {
                "disabled-gpu" => super::settings::NO_GAME_GPU,
                "disabled-copy" => "Translate or play to create a working copy.",
                "system-no-proton" => crate::requirements::NO_PROTON,
                _ => "",
            };
            ctx.data_mut(|data| data.insert_temp(disabled_tooltip_id(), reason));
            app.entries = capture.entries.as_ref().unwrap().clone();
            ctx.memory_mut(|memory| memory.close_popup());
            if let Some(cfg) = capture.original_translator.take() {
                app.cfg = cfg;
                app.read_settings();
                app.translator = translator::TranslatorPage::default();
            }
            if is_translator_scene(scene)
                || scene.starts_with("activity")
                || scene.starts_with("editor-")
                || *scene == "connection-privacy"
            {
                capture.original_translator = Some(app.cfg.clone());
            }
            app.system = Default::default();
            app.licence_prompt = None;
            capture.preview_jobs.clear();
            stage(app, scene, &mut capture.preview_jobs);
            if scene.starts_with("system-") {
                stage_system(app, scene);
            }
            if scene.starts_with("activity") {
                app.cfg
                    .insert("api_url".into(), "http://127.0.0.1:11434".into());
                app.cfg.insert("model".into(), "Qwen3.5 2B".into());
                stage_activity(app, scene, &mut capture.activity_seeded);
            }
        }
    }
    app.screenshot = Some(capture);
    ctx.request_repaint();
}

/// A synthetic Linux system with no Proton and no gamescope.
fn stage_system(app: &mut App, scene: &str) {
    use crate::requirements::{evaluate, Display, Facts, Probe};

    let items = evaluate(&Facts {
        protons: Some(Vec::new()),
        gamescope: Some(false),
        bubblewrap: Some(Probe::Found((0, 11))),
        display: Some(Display::Xwayland),
        vc_runtime: None,
        gpu_backends: None,
        free_space: Ok(212_000_000_000),
    });
    app.system.checked = Some("14:02:00".into());
    app.system.popup = (scene == "system-popup" || scene == "system-guide").then(|| {
        items
            .iter()
            .filter(|item| item.needs_attention())
            .cloned()
            .collect()
    });
    app.system.items = items;
    #[cfg(target_os = "linux")]
    app.protons.clear();
    match scene {
        "system-guide" => app.system.guide = Some("proton".into()),
        "system-settings" => app.tab = Tab::Settings,
        "system-no-gamescope" => {
            app.tab = Tab::Settings;
            app.gamescope = true;
            app.system.gamescope_notice = Some(true);
        }
        "system-no-proton" => {
            app.tab = Tab::Library;
            let path = PathBuf::from("synthetic/Forest Promise");
            app.system
                .proton_needed
                .borrow_mut()
                .insert(path.clone(), true);
            app.entries = vec![Entry {
                path,
                name: "Forest Promise".into(),
                title: "Forest Promise".into(),
                engine: crate::engine::EngineKind::Mz,
                source: Some("Japanese".into()),
                target: app.target.clone(),
                progress: Some(library::Progress {
                    total: 986,
                    ..Default::default()
                }),
                supported: true,
                note: String::new(),
                status: library::Status::NeedTranslate,
                copy: None,
                is_copy: false,
                started: false,
                last_started: None,
                package_nw: false,
                native_linux: false,
            }];
            app.selected = Some(0);
        }
        _ => app.tab = Tab::Library,
    }
}

fn disabled_tooltip_id() -> egui::Id {
    egui::Id::new("screenshot disabled reason")
}

pub(super) fn show_disabled_tooltip(response: &egui::Response, reason: &str) -> bool {
    if response
        .ctx
        .data(|data| data.get_temp::<&str>(disabled_tooltip_id()))
        == Some(reason)
    {
        response.show_tooltip_text(reason);
        true
    } else {
        false
    }
}

fn is_gpu_settings_scene(scene: &str) -> bool {
    matches!(
        scene,
        "settings-translation-device" | "settings-game-device"
    )
}

fn is_translator_scene(scene: &str) -> bool {
    matches!(
        scene,
        "translator"
            | "translator-pair-french"
            | "translator-pair-ja-en"
            | "translator-pair-ja-fr"
            | "translator-pair-warning"
            | "translator-licence"
            | "translator-local"
            | "translator-external"
            | "translator-thinking"
            | "translator-add-connection"
            | "translator-network-scan"
            | "translator-downloading"
            | "first-run-translator"
    )
}

/// Neutral hardware for the GPU settings captures: an integrated GPU next to a
/// discrete one, so both device lists have a real choice to show.
fn sample_hardware() -> crate::runtime::Hardware {
    use crate::runtime::{DeviceKind, Gpu, Hardware};
    const GIB: u64 = 1 << 30;
    let gpu = |vendor: &str,
               name: &str,
               kind,
               vram,
               shared: Option<u64>,
               bus: &str,
               cuda: Option<&str>| Gpu {
        vendor: vendor.into(),
        name: name.into(),
        vram_bytes: Some(vram * GIB),
        kind,
        shared_vram_bytes: shared.map(|gib| gib * GIB),
        pci_bus: Some(bus.into()),
        vulkan_uuid: None,
        pci_ids: None,
        cuda_uuid: cuda.map(str::to_owned),
        vulkan_index: Some(0),
    };
    let mut gpus = vec![
        gpu(
            "AMD",
            "Radeon Graphics (integrated)",
            DeviceKind::Integrated,
            2,
            Some(14),
            "0000:0c:00.0",
            None,
        ),
        gpu(
            "NVIDIA",
            "NVIDIA GeForce RTX 4070",
            DeviceKind::Discrete,
            12,
            None,
            "0000:01:00.0",
            Some("preview-sample-discrete"),
        ),
    ];
    gpus[1].vulkan_index = Some(1);
    Hardware {
        ram_bytes: Some(32 * GIB),
        cpu_model: Some("Sample 8-core CPU".into()),
        cpu_cores: Some(8),
        gpus,
        ..Hardware::default()
    }
}

fn preview_translator(app: &mut App, scene: &str) {
    use crate::runtime::{recommendation, Hardware};
    use translator::{LocalService, SourceTab};

    if scene == "translator-pair-french" {
        app.source = "English".into();
        app.target = "French".into();
    } else {
        app.source = "Japanese".into();
    }
    // Pair-specific models: listed but disabled for another pair.
    match scene {
        "translator-pair-ja-en" => app.target = "English".into(),
        "translator-pair-ja-fr" | "translator-pair-warning" => app.target = "French".into(),
        _ => {}
    }
    let name = std::env::var("RPGMRT_DEV_GUI_HARDWARE").unwrap_or_default();
    let hardware = Hardware::preview(&name);
    let (recommended, fast) = recommendation(&hardware, false).expect("catalogue for preview");
    app.translator.hardware = Some(hardware.into());
    app.translator.local = Some(vec![LocalService {
        name: "Ollama",
        address: "http://127.0.0.1:11434".into(),
        models: vec![
            "fixture-quick".into(),
            "fixture-large".into(),
            "fixture-small".into(),
        ],
    }]);
    app.translator.tab = match scene {
        "translator-local" => SourceTab::Local,
        "translator-external"
        | "translator-thinking"
        | "translator-add-connection"
        | "translator-network-scan" => SourceTab::External,
        _ => SourceTab::SelfHost,
    };
    if scene == "translator-thinking" {
        // Use the connection and measured provider profile in the capture home.
        app.translator.tested = true;
        return;
    }
    if scene == "first-run-translator" {
        app.translator.preview_downloaded = None;
        app.translator.last_speed = None;
        app.cfg.insert(
            config::TRANSLATOR_KEY.into(),
            config::Translator::Endpoint.setting(),
        );
        app.cfg.remove("api_url");
        return;
    }
    let model = recommended.expect("recommended preview model");
    app.cfg.insert(
        config::TRANSLATOR_KEY.into(),
        config::Translator::Managed(&model.id).setting(),
    );
    app.translator.preview_downloaded = Some(&model.id);
    app.translator.tested = true;
    if matches!(scene, "translator-pair-warning" | "translator-licence") {
        let plamo = crate::runtime::catalogue_model("plamo-3-translate-0-8b")
            .expect("pair-specific preview model");
        if scene == "translator-licence" {
            app.licence_prompt = Some(translator::DownloadRequest {
                model: plamo,
                finish_setup: false,
            });
        } else {
            app.cfg.insert(
                config::TRANSLATOR_KEY.into(),
                config::Translator::Managed(&plamo.id).setting(),
            );
            app.translator.preview_downloaded = Some(&plamo.id);
        }
    }
    app.translator.last_speed = Some(match name.as_str() {
        "cpu" => 9,
        "laptop" => 30,
        _ => 38,
    });
    if scene == "translator-downloading" {
        let downloading = fast.expect("fast preview model");
        app.translator.download = Some(downloading);
        let total = usize::try_from(downloading.download.bytes).unwrap();
        let ctl = Ctl::default();
        ctl.set_progress(total * 63 / 100, total);
        app.ctl = Some(ctl);
        app.job = Some(JobKind::Download);
        app.phase = JobKind::Download;
    }
    if app.translator.tab == SourceTab::External {
        let profile = crate::connections::Connection {
            id: "fixture-lan".into(),
            name: "Living-room PC".into(),
            address: "http://192.168.1.50:8080".into(),
            model: "fixture-large".into(),
            price_per_million: None,
            has_key: false,
        };
        app.translator.online_connections.insert(profile.id.clone());
        app.cfg
            .insert("connections".into(), serde_json::json!([profile]));
    }
    if scene == "translator-add-connection" {
        app.translator.connecting = true;
        app.translator.draft_name = "Hosted API".into();
        app.api_url = "https://api.example.com".into();
        app.model.clear();
    }
    if scene == "translator-network-scan" {
        let ctl = Ctl::default();
        ctl.set_progress(614, 1518);
        app.translator.scan = Some(ctl);
    }
}

fn stage(app: &mut App, scene: &str, keep: &mut Vec<Sender<Msg>>) {
    app.job = None;
    app.ctl = None;
    app.cancel = None;
    app.scan = None;
    app.run_progress = progress::RunProgress::default();
    app.started = Some(std::time::Instant::now() - std::time::Duration::from_secs(42));
    app.first_run = None;
    app.error = None;
    app.error_details = false;
    app.confirm_clear = false;
    app.confirm_rebuild = false;
    app.confirm_switch = None;
    app.activity.set_open(false);
    app.tab = Tab::Library;
    app.source = "Auto".into();
    app.target = flow::target_language(&app.cfg);
    app.filter.clear();
    app.editor = None;
    // A preview session owns no files; dropping it touches nothing.
    app.auto_fix = None;
    app.auto_fix_last.clear();
    if scene.starts_with("editor-") {
        editor::stage(app, scene);
        return;
    }
    if scene.starts_with("library-") {
        stage_library(app, scene);
        return;
    }
    let script = match scene {
        "japanese" => Script::Hiragana,
        "chinese" => Script::Han,
        "cyrillic" => Script::Cyrillic,
        _ => Script::Hangul,
    };
    let find = |script| {
        app.entries.iter().position(|entry| {
            entry.is_game()
                && entry.title.chars().any(|c| c.script() == script)
                && (script != Script::Han
                    || !entry.title.chars().any(|c| {
                        matches!(
                            c.script(),
                            Script::Hiragana | Script::Katakana | Script::Hangul
                        )
                    }))
        })
    };
    let requested = find(script).or_else(|| {
        (script == Script::Hiragana)
            .then(|| find(Script::Katakana))
            .flatten()
    });
    let override_folder = std::env::var("RPGMRT_DEV_GUI_FOLDER").ok();
    let override_index =
        override_folder.and_then(|folder| app.entries.iter().position(|e| e.name == folder));
    let representative = override_index
        .or(requested)
        .or_else(|| find(Script::Hangul))
        .or_else(|| app.entries.iter().position(Entry::is_game));
    let languages = matches!(scene, "korean" | "japanese" | "chinese" | "cyrillic");
    if languages {
        if let Some(index) = representative {
            if let Ok(title) = std::env::var("RPGMRT_DEV_GUI_TITLE") {
                app.entries[index].title = title;
            } else if requested.is_none() {
                eprintln!("Native preview {scene}: no supported title in that script.");
            }
            app.filter.clone_from(&app.entries[index].name);
        }
    }

    let selected = representative.map(|i| app.entries[i].path.clone());
    if scene != "library" && !languages {
        // A small window on the sample library leaves room to see each group
        // in the same frame. Only these preview counts are simulated.
        let mut count = 0;
        app.entries.retain(|entry| {
            if entry.is_game() && selected.as_ref() != Some(&entry.path) {
                count += 1;
                count <= 4
            } else {
                true
            }
        });
    }
    app.selected = if matches!(scene, "library" | "unsupported") || scene.starts_with("first-run") {
        None
    } else {
        selected.as_ref().and_then(|path| {
            app.entries
                .iter()
                .position(|entry| entry.is_game() && &entry.path == path)
        })
    };
    let mut auto_fix_game = None;
    for (index, entry) in app
        .entries
        .iter_mut()
        .enumerate()
        .filter(|(_, e)| e.is_game())
    {
        if Some(index) != app.selected {
            let translated = match index {
                0 => 2190,
                1 => 1000,
                _ => 0,
            };
            if !matches!(
                scene,
                "library" | "korean" | "japanese" | "chinese" | "cyrillic"
            ) {
                entry.progress = Some(library::Progress {
                    total: 2190,
                    translated,
                    ..Default::default()
                });
            }
            continue;
        }
        let source = match scene {
            "japanese" | "coverage" | "coverage-report" => "Japanese",
            scene if scene.starts_with("mode-") => "Japanese",
            scene if scene.starts_with("autofix-") => "Japanese",
            "chinese" => "Chinese Traditional",
            "cyrillic" => "Russian",
            _ => "Korean",
        };
        entry.source = Some(source.into());
        app.source = source.into();
        let pair = PairKey::new(entry.path.clone(), source, &app.target);
        entry.progress = Some(library::Progress {
            total: 2190,
            translated: match scene {
                "translated" | "more-menu" | "clear" | "untranslated-left" => 2190,
                scene if scene.starts_with("mode-") => 2190,
                "translating" | "translating-switch" | "error" | "error-details" => 1000,
                "autofix-translating" => 3100,
                "autofix-together" => 3100,
                scene if scene.starts_with("autofix-") && scene != "autofix-fresh" => 5000,
                _ => 0,
            },
            title: Some("A translated sample title".into()),
            refused: 0,
            ..Default::default()
        });
        // Pressing Translate puts the game under Translated at once
        // (`translate_selected` marks it started), so a translating preview does too.
        if matches!(
            scene,
            "translating" | "translating-switch" | "autofix-translating"
        ) {
            entry.started = true;
            entry.last_started = Some(std::time::SystemTime::now());
        }
        if scene.starts_with("autofix-") {
            let progress = entry.progress.as_mut().expect("set above");
            progress.total = 5000;
            let path = entry.path.clone();
            let (queued, fixed, couldnt) = match scene {
                "autofix-translating" => (12, 9, 1),
                _ => (3, 27, 2),
            };
            if matches!(scene, "autofix-translating" | "autofix-playing") {
                app.auto_fix = Some(AutoFixState {
                    session: crate::autofix::Session::preview(path.clone(), queued, fixed, couldnt),
                });
            }
            auto_fix_game = Some(path.clone());
            if scene == "autofix-done" {
                app.auto_fix_last.insert(
                    path.clone(),
                    crate::autofix::Summary {
                        skipped: Default::default(),
                        fixed: 36,
                        couldnt: vec![
                            "\\C[2]封印の書\\C[0]を手に入れた！".into(),
                            "……っ、\\N[1]……！".into(),
                            "宝箱は空っぽだ。".into(),
                        ],
                        left: 0,
                        ..Default::default()
                    },
                );
            }
            // Auto fix is on for these previews except the untranslated one.
            if let Ok(key) = crate::cache::game_key(&path) {
                let on = scene != "autofix-fresh";
                app.cfg
                    .playing
                    .games
                    .get_or_insert_default()
                    .entry(key)
                    .or_default()
                    .auto_fix = Some(on);
            }
        }
        if scene.starts_with("mode-") {
            // Each game remembers its mode: a game copy for these two.
            let mode = match scene {
                "mode-copy" | "mode-switching" | "mode-menu-copy" => "copy",
                "mode-menu-draw-time" | "mode-draw-time" => "draw_time",
                _ => "load_time",
            };
            if let Ok(key) = crate::cache::game_key(&entry.path) {
                app.cfg
                    .playing
                    .games
                    .get_or_insert_default()
                    .entry(key)
                    .or_default()
                    .mode = crate::game_mode::GameMode::parse(mode).ok();
            }
            if scene == "mode-switch-confirm" {
                app.confirm_switch = Some((
                    entry.path.clone(),
                    ["data/Map004.json", "data/Map017.json", "data/System.json"]
                        .map(String::from)
                        .to_vec(),
                ));
            }
        }
        if scene == "untranslated-left" {
            let left = [
                "\\C[2]封印の書\\C[0]を手に入れた！\\I[176]",
                "\\V[12]ゴールドを支払いますか？",
                "……っ、\\N[1]……！",
                "宝箱は空っぽだ。",
            ]
            .into_iter()
            .map(String::from)
            .collect();
            app.untranslated.insert(pair, left);
        }
    }

    if let Some(path) = auto_fix_game {
        stage_auto_fix_progress(app, scene, &path);
    }
    if is_translator_scene(scene) {
        preview_translator(app, scene);
    }
    // There is no launching panel, so these two scenes show what the Play
    // button says in its place. The job is real; its worker is not running, so
    // `keep` holds the channel open for as long as the scene is on screen.
    // A real Translate job whose Ctl holds a model switch: the page and the
    // bar show what the running job shows while the switch waits for the
    // batches in flight.
    if scene == "translating-switch" {
        if let Some(path) = app
            .selected
            .and_then(|index| app.entries.get(index))
            .map(|entry| entry.path.clone())
        {
            let (tx, messages) = channel();
            let ctl = Ctl::default();
            ctl.stage("batch 13/27");
            ctl.set_progress(12, 27);
            ctl.bump(12, 27, 0);
            let mut chosen = app.cfg.clone();
            chosen.insert(
                config::TRANSLATOR_KEY.into(),
                config::Translator::Managed("index-translate-9b").setting(),
            );
            ctl.request_switch(chosen.clone(), "Index-Translate 9B".into());
            // The page already shows the new choice; the job takes it next.
            app.cfg = chosen;
            app.game_jobs.insert(
                path,
                GameJob {
                    kind: JobKind::Translate,
                    ctl,
                    started: std::time::Instant::now() - std::time::Duration::from_secs(83),
                    progress: progress::RunProgress::default(),
                    diagnostic: None,
                    messages,
                },
            );
            keep.push(tx);
        }
    }
    if matches!(scene, "launch-preparing" | "launch-starting") {
        if let Some(path) = app
            .selected
            .and_then(|index| app.entries.get(index))
            .map(|entry| entry.path.clone())
        {
            let (tx, messages) = channel();
            let ctl = Ctl::default();
            if scene == "launch-preparing" {
                ctl.stage(flow::PREPARING_COPY);
                ctl.set_progress(1_840, 4_372);
            } else {
                ctl.stage(flow::STARTING_GAME);
            }
            app.launch_jobs.insert(
                path,
                GameJob {
                    kind: JobKind::Launch,
                    ctl,
                    started: std::time::Instant::now(),
                    progress: progress::RunProgress::default(),
                    diagnostic: None,
                    messages,
                },
            );
            keep.push(tx);
        }
    }
    match scene {
        "settings" | "settings-advanced" | "autofix-settings" | "mode-settings" => {
            app.tab = Tab::Settings
        }
        "settings-translation-device" | "settings-game-device" => {
            app.tab = Tab::Settings;
            // A fixed machine, so captures never show the capturing PC's hardware.
            app.set_detected_hardware(sample_hardware().into());
        }
        "disabled-gpu" => {
            app.tab = Tab::Settings;
            app.set_detected_hardware(crate::runtime::Hardware::preview("cpu").into());
        }
        "translator"
        | "translator-pair-french"
        | "translator-pair-ja-en"
        | "translator-pair-ja-fr"
        | "translator-pair-warning"
        | "translator-licence"
        | "translator-local"
        | "translator-external"
        | "translator-thinking"
        | "translator-add-connection"
        | "translator-network-scan"
        | "translator-downloading" => app.tab = Tab::Translator,
        "connection-privacy" | "disabled-copy" => {
            app.cfg.insert(
                "api_url".into(),
                if scene == "connection-privacy" {
                    "https://api.example.com"
                } else {
                    "http://127.0.0.1:1234"
                }
                .into(),
            );
            app.cfg.insert("model".into(), "fixture-hosted".into());
            app.cfg.insert(
                config::TRANSLATOR_KEY.into(),
                config::Translator::Endpoint.setting(),
            );
            app.entries = vec![Entry {
                path: PathBuf::from("synthetic/Cellar"),
                name: "Cellar".into(),
                title: "Cellar".into(),
                engine: crate::engine::EngineKind::Mz,
                source: Some("French".into()),
                target: app.target.clone(),
                progress: Some(library::Progress {
                    total: 42,
                    translated: 10,
                    tokens: crate::connections::TokenEstimate {
                        input: 963,
                        output: 186,
                    },
                    ..Default::default()
                }),
                supported: true,
                note: String::new(),
                status: library::Status::NeedTranslate,
                copy: None,
                is_copy: false,
                started: false,
                last_started: None,
                package_nw: false,
                native_linux: false,
            }];
            app.selected = Some(0);
        }
        "first-run-language" => app.first_run = Some(Step::Language),
        "first-run-translator" => app.first_run = Some(Step::Translator),
        "first-run-folders" => app.first_run = Some(Step::Folders),
        _ => (),
    }
}

/// The six states of Auto fix's progress card, with the mockup's numbers.
fn stage_auto_fix_progress(app: &mut App, scene: &str, path: &Path) {
    use crate::autofix::Session;
    use crate::engine::mvmz::areas::Area;
    let areas = [Area::Map(4), Area::Scene("Scene_Item".into())];
    let second = std::time::Duration::from_secs(1);
    let session = match scene {
        "autofix-working" => {
            let mut session = Session::preview(path.to_owned(), 28, 12, 0);
            session.preview_state(false, false, (0, 0, 0), 48 * second, &areas);
            session
        }
        "autofix-stopped" => {
            let mut session = Session::preview(path.to_owned(), 28, 12, 0);
            session.preview_state(false, true, (0, 0, 0), 48 * second, &areas);
            // Seen since Stop: Queued goes up, the card stays still.
            session.preview_offer(3);
            session
        }
        "autofix-finishing" => {
            let mut session = Session::preview(path.to_owned(), 38, 34, 1);
            session.preview_state(true, false, (12, 12, 0), 72 * second, &[]);
            session
        }
        "autofix-together" => {
            let mut session = Session::preview(path.to_owned(), 14, 6, 0);
            session.preview_handed();
            app.handed_done = Some((path.to_owned(), 6));
            session
        }
        "autofix-finished" => {
            app.auto_fix_last.insert(
                path.to_owned(),
                crate::autofix::Summary {
                    fixed: 59,
                    couldnt: vec!["preview failed 0".into(), "preview failed 1".into()],
                    finished: true,
                    ..Default::default()
                },
            );
            return;
        }
        _ => return,
    };
    app.auto_fix = Some(AutoFixState { session });
}

pub(super) fn translation_preview() -> pipeline::Snapshot {
    pipeline::Snapshot {
        stage: "batch 13/27".into(),
        done: 12,
        total: 27,
        translated: 27,
        failed: 0,
        parallelism: 4,
        processed: 27,
        pending: 70,
        title: None,
    }
}

pub(super) fn after_draw(app: &mut App, ctx: &egui::Context) {
    let Some(capture) = app.screenshot.as_mut() else {
        return;
    };
    if capture.entries.is_none() {
        return;
    }
    if let Some(scene) = capture.scenes.get(capture.index) {
        let image = ctx.input(|input| {
            input.events.iter().find_map(|event| {
                if let egui::Event::Screenshot { image, .. } = event {
                    Some(image.clone())
                } else {
                    None
                }
            })
        });
        if let Some(image) = image {
            let path = capture.output.join(format!("{scene}.ppm"));
            if let Err(error) = write_image(&path, &image) {
                eprintln!("Could not write {}: {error}", path.display());
            }
            capture.frame = 0;
            capture.index += 1;
        } else {
            if capture.frame == 4 {
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
            }
            capture.frame = capture.frame.saturating_add(1);
        }
    }
    if capture.index == capture.scenes.len() {
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }
}

fn write_image(path: &Path, image: &egui::ColorImage) -> std::io::Result<()> {
    use std::io::{BufWriter, Write as _};
    let mut output = BufWriter::new(std::fs::File::create(path)?);
    write!(output, "P6\n{} {}\n255\n", image.width(), image.height())?;
    for pixel in &image.pixels {
        output.write_all(&[pixel.r(), pixel.g(), pixel.b()])?;
    }
    output.flush()
}

fn stage_activity(app: &mut App, scene: &str, seeded: &mut bool) {
    use activity::{
        AiEvent, AppEvent, Disposition, GameRef, GameplayEvent, Location, Problem, RejectedLine,
        Severity, Translation, TranslationResult, TranslatorDevice, TranslatorSource,
    };
    let sample = |original: &str, title: Option<&str>, suffix: &str, done: usize| Entry {
        path: PathBuf::from("synthetic").join(suffix),
        name: suffix.into(),
        engine: crate::engine::EngineKind::Mv,
        title: original.into(),
        progress: Some(library::Progress {
            total: 3011,
            translated: done,
            title: title.map(str::to_owned),
            ..Default::default()
        }),
        source: Some("French".into()),
        target: app.target.clone(),
        supported: true,
        note: String::new(),
        status: if done == 0 {
            library::Status::NeedTranslate
        } else {
            library::Status::Translated
        },
        copy: None,
        is_copy: false,
        started: false,
        last_started: None,
        package_nw: false,
        native_linux: false,
    };
    app.entries = vec![
        sample("Lumière du Lac", Some("Lake Light"), "Sample A", 1264),
        sample(
            "Bibliothèque d'ambre",
            Some("Amber Library"),
            "Sample B",
            3011,
        ),
        sample("Les Trois Horloges", None, "Sample C", 0),
    ];
    app.selected = Some(0);
    app.source = "French".into();
    app.job = Some(JobKind::Translate);
    app.phase = JobKind::Translate;
    app.cancel = Some(Ctl::silent().cancel_trigger());
    let now = std::time::Instant::now();
    for (ago, done, translated) in [(42, 0, 0), (28, 4, 9), (14, 8, 18), (0, 12, 27)] {
        app.run_progress.observe(
            now - std::time::Duration::from_secs(ago),
            &pipeline::Snapshot {
                done,
                translated,
                ..translation_preview()
            },
        );
    }
    let game_ref = |index: usize| GameRef {
        path: app.entries[index].path.clone(),
        title: app.entries[index].title.clone(),
    };
    let a = game_ref(0);
    let b = game_ref(1);
    let location = |file: &str, path: &str| Location {
        file: file.into(),
        path: path.into(),
        script_offset: None,
    };
    let translate = |source: &str, translation: &str, file: &str, path: &str, result| {
        activity::emit(Some(&a), || {
            ActivityKind::Translation(Translation {
                source: source.into(),
                translation: Some(translation.into()),
                location: location(file, path),
                result,
            })
        });
    };
    let problem = || {
        activity::emit(Some(&a), || {
            ActivityKind::Problem(Problem {
                severity: Severity::Error,
                detail: "placeholder %1 missing".into(),
                next: "re-asking alone".into(),
                line: Some(RejectedLine {
                    source: "Vous avez gagné %1 jetons !".into(),
                    answer: Some("You won tokens!".into()),
                    location: location("CommonEvents", "/5/list/2"),
                }),
            })
        });
    };
    let server_problem = || {
        activity::problem(
            Some(&a),
            Severity::Error,
            "Request #32 gave up after 3 tries: model server stopped",
            "Restarting it (attempt 1 of 3)",
        )
    };
    if !*seeded {
        *seeded = true;
        activity::emit(None, || {
            ActivityKind::App(AppEvent::LibraryLoaded {
                games: 3,
                unsupported: 0,
            })
        });
        activity::emit(Some(&a), || {
            ActivityKind::Ai(AiEvent::Translator {
                model: "Qwen3.5 2B".into(),
                quantization: Some("Q4_K_M".into()),
                source: TranslatorSource::SelfHost,
                device: Some(TranslatorDevice::Gpu {
                    id: None,
                    name: "RTX 5080".into(),
                    backend: "CUDA".into(),
                }),
                prompt_profile: Some("compact-v1".into()),
                exact_count: true,
                free_length: false,
            })
        });
        activity::emit(Some(&a), || {
            ActivityKind::App(AppEvent::ScanDone {
                positions: 3011,
                unique: 3011,
                already_translated: Some(1264),
                pending: Some(1747),
                seconds: 1.1,
            })
        });
        activity::emit(Some(&a), || {
            ActivityKind::Ai(AiEvent::Request {
                id: 31,
                batch_size: 40,
                bytes: 4198,
                timeout_seconds: 600,
                attempt: 1,
                label: None,
                in_flight: None,
            })
        });
        activity::emit(Some(&a), || {
            ActivityKind::Ai(AiEvent::Response {
                id: 31,
                status: Some(200),
                seconds: 41.2,
                tokens_in: Some(1180),
                tokens_out: Some(390),
                finish_reason: Some("finished".into()),
            })
        });
        translate(
            r"La barque est prête, \N[1].",
            r"The boat is ready, \N[1].",
            "Map012",
            "/events/2/list/4",
            TranslationResult::Accepted,
        );
        translate(
            "Emprunter",
            "Borrow",
            "System",
            "/terms",
            TranslationResult::Accepted,
        );
        translate(
            "Pont des Cyprès",
            "Pont des Cyprès",
            "Map003",
            "/displayName",
            TranslationResult::KeptUnchanged {
                reason: "place name, re-checked once".into(),
            },
        );
        problem();
        translate(
            "Vous avez gagné %1 jetons !",
            "You won %1 tokens!",
            "CommonEvents",
            "/5/list/2",
            TranslationResult::FixedOnRetry,
        );
        for (text, file, path, disposition) in [
            (
                "La lanterne est éteinte…",
                "Map007",
                "event 12",
                Disposition::NextTranslate,
            ),
            (
                "[picture text]",
                "",
                "drawn by a plugin",
                Disposition::CoverageReport,
            ),
        ] {
            activity::emit(Some(&b), || {
                ActivityKind::Gameplay(GameplayEvent::Untranslated {
                    text: text.into(),
                    location: location(file, path),
                    disposition,
                })
            });
        }
        server_problem();
    } else if scene == "activity-badge" {
        problem();
        server_problem();
    }
    app.activity.preview_filter(
        match scene {
            "activity-translations" => Some(Category::Translation),
            "activity-ai" => Some(Category::Ai),
            "activity-gameplay" => Some(Category::Gameplay),
            "activity-problems" => Some(Category::Problem),
            "activity-app" => Some(Category::App),
            _ => None,
        },
        if scene == "activity-search" {
            "jetons"
        } else {
            ""
        },
    );
    app.activity.set_open(scene != "activity-badge");
}

/// A synthetic library with complete, started (partial and
/// empty) and untouched games, and unsupported folders labelled by engine.
fn stage_library(app: &mut App, scene: &str) {
    let minutes =
        |ago: u64| Some(std::time::SystemTime::now() - std::time::Duration::from_secs(ago * 60));
    let game = |name: &str,
                original: &str,
                title: Option<&str>,
                (done, total): (usize, usize),
                source: &str,
                started: Option<u64>| Entry {
        path: PathBuf::from("synthetic").join(name),
        name: name.into(),
        engine: crate::engine::EngineKind::Mz,
        title: original.into(),
        progress: Some(library::Progress {
            total,
            translated: done,
            title: title.map(str::to_owned),
            ..Default::default()
        }),
        source: Some(source.into()),
        target: "English".into(),
        supported: true,
        note: String::new(),
        status: if started.is_some() {
            library::Status::Translated
        } else {
            library::Status::NeedTranslate
        },
        copy: None,
        is_copy: false,
        started: started.is_some(),
        last_started: started.and_then(minutes),
        package_nw: false,
        native_linux: false,
    };
    let folder = |name: &str, engine, note: &str| Entry {
        path: PathBuf::from("synthetic").join(name),
        name: name.into(),
        engine,
        title: String::new(),
        progress: None,
        source: None,
        target: String::new(),
        supported: false,
        note: note.into(),
        status: library::Status::Unsupported,
        copy: None,
        is_copy: false,
        started: false,
        last_started: None,
        package_nw: false,
        native_linux: false,
    };
    app.entries = vec![
        game(
            "Sample A",
            "유령 아파트",
            Some("Ghost Apartment"),
            (986, 986),
            "Korean",
            Some(2880),
        ),
        game(
            "Sample B",
            "森の約束",
            Some("The Forest Promise"),
            (2104, 2104),
            "Japanese",
            Some(3),
        ),
        game(
            "Sample C",
            "Lumière du Nord",
            Some("Northern Light"),
            (1264, 3011),
            "French",
            Some(4320),
        ),
        game(
            "Sample D",
            "Ночной поезд",
            Some("Midnight Express"),
            (3100, 5000),
            "Russian",
            Some(12),
        ),
        game(
            "Sample F",
            "星降る丘",
            None,
            (0, 2400),
            "Japanese",
            Some(25),
        ),
        game("Sample G", "海辺の灯台", None, (0, 1800), "Japanese", None),
        game(
            "Sample H",
            "Каменный город",
            None,
            (120, 2950),
            "Russian",
            None,
        ),
        folder(
            "SampleUnityGame",
            crate::engine::EngineKind::Unity,
            "Unity — not supported",
        ),
        folder(
            "SampleVN",
            crate::engine::EngineKind::RenPy,
            "Ren'Py — not supported",
        ),
        folder(
            "SampleXp",
            crate::engine::EngineKind::Xp,
            "RPG Maker XP — not supported",
        ),
        folder(
            "audacity-win-3.7.7",
            crate::engine::EngineKind::Unknown,
            "Not a game",
        ),
    ];
    app.entries[5].package_nw = true;
    app.selected = Some(3);
    app.source = "Russian".into();
    if scene == "library-unsupported" {
        app.selected = Some(0);
        app.source = "Korean".into();
    }
}
