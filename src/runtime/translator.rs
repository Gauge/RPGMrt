use super::{catalogue_models, CatalogueEntry, DownloadProgress, Fit, Hardware, ManagedModel};
use anyhow::{bail, Context, Result};
use std::ops::ControlFlow;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// A release catalogue model, or a GGUF the user added (`user-…` IDs).
pub fn catalogue_model(id: &str) -> Result<&'static CatalogueEntry> {
    if id.starts_with(super::user_model::ID_PREFIX) {
        return super::user_model::entry(&crate::config::app_dir(), id);
    }
    catalogue_models()?
        .find(|entry| entry.id == id)
        .with_context(|| format!("Catalogue model {id} is unavailable"))
}

const FAST: &str = "index-translate-2b";
const RECOMMENDED: &str = "index-translate-9b";

/// Returns the recommended model and the fast option, when available.
///
/// Follows the hardware tiers. The low and
/// mid tiers (no usable GPU, a built-in GPU whatever its shared memory, or up
/// to 6 GB of dedicated VRAM) get the fast small model: Index 9B on the CPU
/// runs about 14 lines/min, and in one tight slot on 6 GB it misses the
/// mid-tier target. From 8 GB of dedicated VRAM the 9B is recommended when it
/// fits the GPU. A GPU the probe cannot classify counts as discrete.
pub fn recommendation(
    hardware: &Hardware,
    cpu_only: bool,
) -> Result<(
    Option<&'static CatalogueEntry>,
    Option<&'static CatalogueEntry>,
)> {
    // Above the mid tier; 8 GB cards that report a little under 8 GiB count.
    const MID_TIER_MAX_VRAM_BYTES: u64 = 6 << 30;
    let fast = catalogue_model(FAST)?;
    let fast = (fast.match_hardware(hardware, cpu_only).fit != Fit::WontFit).then_some(fast);
    // The MVP recommendation uses the Japanese → English quality trial.
    // Per-pair recommendations need their own measurements.
    let preferred = catalogue_model(RECOMMENDED)?;
    let upper_tier = hardware
        .select(cpu_only)
        .gpu_index
        .map(|index| &hardware.gpus[index])
        .filter(|gpu| gpu.kind != super::DeviceKind::Integrated)
        .and_then(|gpu| gpu.vram_bytes)
        .is_some_and(|bytes| bytes > MID_TIER_MAX_VRAM_BYTES);
    let fits_gpu = matches!(
        preferred.match_hardware(hardware, cpu_only).fit,
        Fit::Recommended | Fit::TightGpu
    );
    Ok(((upper_tier && fits_gpu).then_some(preferred).or(fast), fast))
}

#[derive(Default)]
pub struct ManagedSession {
    state: Mutex<SessionState>,
    #[cfg(all(test, target_os = "linux"))]
    fixture: Option<std::path::PathBuf>,
}

#[derive(Default)]
struct SessionState {
    generation: u64,
    starting: bool,
    model: Option<(&'static str, super::Device, Arc<ManagedModel>)>,
}

impl ManagedSession {
    pub fn ensure(
        &self,
        home: &Path,
        id: &str,
        hardware: &Hardware,
        cpu_only: bool,
        progress: impl FnMut(DownloadProgress) -> ControlFlow<()>,
    ) -> Result<Arc<ManagedModel>> {
        let entry = catalogue_model(id)?;
        let (_, device, _) = entry.placement(hardware, cpu_only);
        self.ensure_model(entry, device, || {
            #[cfg(all(test, target_os = "linux"))]
            if let Some(executable) = &self.fixture {
                return ManagedModel::start_fixture(home, entry, executable);
            }
            ManagedModel::start(home, entry, hardware, cpu_only, progress)
        })
    }

    #[cfg(all(test, target_os = "linux"))]
    fn with_fake_server(executable: std::path::PathBuf) -> Self {
        Self {
            fixture: Some(executable),
            ..Self::default()
        }
    }

    fn ensure_model(
        &self,
        entry: &'static CatalogueEntry,
        device: super::Device,
        start: impl FnOnce() -> Result<ManagedModel>,
    ) -> Result<Arc<ManagedModel>> {
        let (generation, previous) = {
            let mut state = self.state.lock().expect("managed session state");
            if let Some((active, current, model)) = &state.model {
                if *active == entry.id
                    && current.same_placement(&device)
                    && model.endpoint(Duration::ZERO).is_ok()
                {
                    return Ok(model.clone());
                }
            }
            if state.starting {
                bail!("The managed translator is already starting");
            }
            state.starting = true;
            (state.generation, state.model.take())
        };
        let result = (|| {
            if let Some((_, _, old)) = previous {
                old.shutdown()?;
            }
            start().map(Arc::new)
        })();
        let mut state = self.state.lock().expect("managed session state");
        state.starting = false;
        let model = result?;
        if state.generation != generation {
            drop(state);
            model.shutdown()?;
            bail!("The managed translator selection changed during startup");
        }
        state.model = Some((&entry.id, device, model.clone()));
        Ok(model)
    }

    /// The model this session's server is running, if one is.
    pub(crate) fn active_model_id(&self) -> Option<&'static str> {
        self.state
            .lock()
            .expect("managed session state")
            .model
            .as_ref()
            .map(|(id, _, _)| *id)
    }

    pub(crate) fn active_device(&self) -> Option<crate::activity::TranslatorDevice> {
        self.state
            .lock()
            .expect("managed session state")
            .model
            .as_ref()
            .map(|(_, _, model)| model.activity_identity().2)
    }

    pub fn stop(&self) -> Result<()> {
        let model = {
            let mut state = self.state.lock().expect("managed session state");
            state.generation = state.generation.wrapping_add(1);
            state.model.take()
        };
        if let Some((_, _, model)) = model {
            model.shutdown()?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::{DeviceKind, Gpu};

    const GIB: u64 = 1 << 30;

    fn synthetic(ram_gib: u64, vram_gib: Option<u64>) -> Hardware {
        Hardware {
            ram_bytes: Some(ram_gib * GIB),
            gpus: vram_gib
                .map(|vram| Gpu {
                    vendor: "Synthetic".into(),
                    name: "Synthetic GPU".into(),
                    vram_bytes: Some(vram * GIB),
                    kind: DeviceKind::Discrete,
                    shared_vram_bytes: None,
                    pci_bus: None,
                    pci_ids: None,
                    vulkan_uuid: None,
                    cuda_uuid: Some("synthetic".into()),
                    vulkan_index: None,
                })
                .into_iter()
                .collect(),
            ..Hardware::default()
        }
    }

    fn picks(hardware: &Hardware, cpu_only: bool) -> (Option<&'static str>, Option<&'static str>) {
        let (recommended, fast) = recommendation(hardware, cpu_only).unwrap();
        (
            recommended.map(|model| model.id.as_str()),
            fast.map(|model| model.id.as_str()),
        )
    }

    #[test]
    fn cpu_only_pcs_get_index_2b_never_the_slow_9b() {
        // Plenty of RAM for the 9B on the CPU, but it would take hours.
        let no_gpu = synthetic(64, None);
        assert_eq!(picks(&no_gpu, false), (Some(FAST), Some(FAST)));
        // A capable GPU with the CPU-only switch on is the CPU tier too.
        let laptop = synthetic(22, Some(8));
        assert_eq!(picks(&laptop, true), (Some(FAST), Some(FAST)));
        let mut unverified = synthetic(32, Some(8));
        unverified.gpus[0].vram_bytes = None;
        assert_eq!(picks(&unverified, false), (Some(FAST), Some(FAST)));
    }

    #[test]
    fn four_gb_gpus_get_index_2b() {
        assert_eq!(
            picks(&synthetic(16, Some(4)), false),
            (Some(FAST), Some(FAST))
        );
        assert_eq!(
            picks(&synthetic(7, Some(4)), false),
            (Some(FAST), Some(FAST))
        );
        assert_eq!(
            picks(&synthetic(16, Some(2)), false),
            (Some(FAST), Some(FAST))
        );
    }

    #[test]
    fn six_gb_and_smaller_mid_tier_gpus_get_index_2b() {
        // The 9B fits 6 GB in one tight slot, but misses the mid-tier target.
        for vram in [5, 6] {
            assert_eq!(
                picks(&synthetic(16, Some(vram)), false),
                (Some(FAST), Some(FAST)),
                "{vram} GB"
            );
        }
    }

    #[test]
    fn built_in_gpus_get_index_2b_whatever_their_shared_memory() {
        let mut igpu = synthetic(32, Some(2));
        igpu.gpus[0].kind = DeviceKind::Integrated;
        igpu.gpus[0].shared_vram_bytes = Some(16 * GIB);
        assert_eq!(picks(&igpu, false), (Some(FAST), Some(FAST)));
        igpu.gpus[0].vram_bytes = Some(8 * GIB);
        assert_eq!(picks(&igpu, false), (Some(FAST), Some(FAST)));
        igpu.gpus[0].vram_bytes = None;
        assert_eq!(picks(&igpu, false), (Some(FAST), Some(FAST)));
    }

    #[test]
    fn gpus_the_probe_cannot_classify_count_as_discrete() {
        let mut unknown = synthetic(22, Some(8));
        unknown.gpus[0].kind = DeviceKind::Unknown;
        assert_eq!(picks(&unknown, false), (Some(RECOMMENDED), Some(FAST)));
        unknown.gpus[0].vram_bytes = Some(6 * GIB);
        assert_eq!(picks(&unknown, false), (Some(FAST), Some(FAST)));
    }

    #[test]
    fn eight_gb_gpus_get_index_9b() {
        assert_eq!(
            picks(&synthetic(22, Some(8)), false),
            (Some(RECOMMENDED), Some(FAST))
        );
        // An 8 GB card that reports a little under 8 GiB (8176 MiB).
        let mut reported = synthetic(22, Some(8));
        reported.gpus[0].vram_bytes = Some(8176 << 20);
        assert_eq!(picks(&reported, false), (Some(RECOMMENDED), Some(FAST)));
    }

    #[test]
    fn twelve_gb_and_larger_gpus_get_index_9b() {
        for vram in [12, 16, 24] {
            assert_eq!(
                picks(&synthetic(32, Some(vram)), false),
                (Some(RECOMMENDED), Some(FAST)),
                "{vram} GB"
            );
        }
    }

    #[test]
    fn nothing_is_recommended_when_no_model_fits_the_ram() {
        assert_eq!(picks(&synthetic(2, None), true), (None, None));
    }
}

#[cfg(all(test, target_os = "linux"))]
mod flow_tests {
    use super::*;
    use crate::runtime::tests::TestHome;
    use serde_json::{json, Value};
    use std::fs;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use std::ops::ControlFlow;
    use std::os::unix::fs::PermissionsExt;
    use std::process::Command;

    const FLOW_TEST: &str = "runtime::translator::flow_tests::managed_translation_child";
    const SERVER_TEST: &str = "runtime::translator::flow_tests::fake_managed_http_server";
    const SOURCE: &str = "地下室の扉を開けてください。";
    const ANSWER: &str = "Please open the cellar door.";

    #[test]
    fn managed_translate_uses_the_fake_binary_and_injects_only_the_copy() {
        let home = TestHome::new();
        let output = Command::new(std::env::current_exe().unwrap())
            .args(["--ignored", "--exact", FLOW_TEST, "--nocapture"])
            .env("RPGMRT_HOME", home.path())
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "stdout: {}\nstderr: {}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }

    #[test]
    #[ignore = "started in a fresh process with an isolated app home"]
    fn managed_translation_child() {
        let home = crate::config::app_dir();
        let launcher = home.join("fake-llama");
        let binary = std::env::current_exe().unwrap();
        fs::write(
            &launcher,
            format!(
                "#!/bin/sh\nset -eu\n[ \"$1 $2 $3\" = '--host 127.0.0.1 --port' ]\n\
                 export RPGMRT_FIXTURE_PORT=\"$4\"\nexec '{}' --ignored --exact {SERVER_TEST} --nocapture\n",
                binary.display()
            ),
        )
        .unwrap();
        fs::set_permissions(&launcher, fs::Permissions::from_mode(0o700)).unwrap();
        let game = home.join("synthetic-original");
        fs::create_dir_all(game.join("data")).unwrap();
        fs::create_dir(game.join("js")).unwrap();
        fs::write(game.join("js/rmmz_core.js"), "// engine stub").unwrap();
        let source = format!(r"\C[2]{SOURCE}\C[0]");
        let original =
            json!({"events":[null,{"pages":[{"list":[{"code":401,"parameters":[source]}]}]}]})
                .to_string();
        let map = "data/Map001.json";
        fs::write(game.join(map), &original).unwrap();

        let mut cfg = crate::config::defaults();
        cfg.extend([
            (
                "translator".into(),
                crate::config::Translator::Managed(FAST).setting(),
            ),
            ("api_url".into(), "".into()),
            ("source_language".into(), "Japanese".into()),
            ("target_language".into(), "English".into()),
            ("cpu_only".into(), true.into()),
        ]);
        let game = crate::detect::Game::detect(game.to_str().unwrap()).unwrap();
        let session = ManagedSession::with_fake_server(launcher);
        let hardware = Hardware::preview("cpu");
        let mut automatic = cfg.clone();
        automatic.insert("source_language".into(), "auto".into());
        let refused = crate::flow::translate_with_session(
            &game,
            &mut automatic,
            None,
            false,
            false,
            &mut |_| {},
            &crate::pipeline::Ctl::silent(),
            || {},
            Some((&session, &hardware)),
        )
        .err()
        .expect("translation-only model must refuse an uncertain source");
        assert!(refused.to_string().contains("Could not confidently detect"));
        assert!(
            !home.join("runtime").exists(),
            "translation-only model was started for detection"
        );
        let run = |cfg: &mut _| {
            crate::flow::translate_with_session(
                &game,
                cfg,
                None,
                false,
                false,
                &mut |line| println!("{line}"),
                &crate::pipeline::Ctl::silent(),
                || {},
                Some((&session, &hardware)),
            )
            .unwrap()
        };
        let (stats, injected) = run(&mut cfg);
        let injected = injected.unwrap();
        assert_eq!(stats.translated, 1);
        assert!(stats.failed.is_empty());
        assert_eq!(fs::read_to_string(game.path.join(map)).unwrap(), original);
        assert!(fs::read_to_string(injected.workdir.join(map))
            .unwrap()
            .contains(ANSWER));
        let speeds = super::super::speed::History::load(&home).unwrap();
        let rows = super::super::speed::ranked_models(
            None,
            &hardware,
            true,
            &super::super::speed::Resources::default(),
            &speeds,
        )
        .unwrap();
        assert!(rows
            .iter()
            .any(|row| row.entry.id == FAST && row.speed.is_some_and(|speed| speed.measured)));
        let history_before_cache_hit = fs::read(home.join("model-speeds.json")).unwrap();
        let pid_record = home.join("runtime/llama-server.pid.json");
        let before = fs::read(&pid_record).unwrap();
        assert_eq!(run(&mut cfg).0.cached_before, 1);
        assert_eq!(
            fs::read(home.join("model-speeds.json")).unwrap(),
            history_before_cache_hit
        );
        assert_eq!(
            fs::read(&pid_record).unwrap(),
            before,
            "the GUI session lost its server"
        );
        session.stop().unwrap();
        assert!(!pid_record.exists());
    }

    const USER_FLOW_TEST: &str = "runtime::translator::flow_tests::user_model_translation_child";

    #[test]
    fn an_added_gguf_is_load_checked_and_translates_with_the_generic_profile() {
        let home = TestHome::new();
        let output = Command::new(std::env::current_exe().unwrap())
            .args(["--ignored", "--exact", USER_FLOW_TEST, "--nocapture"])
            .env("RPGMRT_HOME", home.path())
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "stdout: {}\nstderr: {}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }

    #[test]
    #[ignore = "started in a fresh process with an isolated app home"]
    fn user_model_translation_child() {
        use crate::runtime::user_model;
        let home = crate::config::app_dir();
        let launcher = home.join("fake-llama");
        let binary = std::env::current_exe().unwrap();
        fs::write(
            &launcher,
            format!(
                "#!/bin/sh\nset -eu\n[ \"$1 $2 $3\" = '--host 127.0.0.1 --port' ]\n\
                 export RPGMRT_FIXTURE_PORT=\"$4\"\nexec '{}' --ignored --exact {SERVER_TEST} --nocapture\n",
                binary.display()
            ),
        )
        .unwrap();
        fs::set_permissions(&launcher, fs::Permissions::from_mode(0o700)).unwrap();
        let file = home.join("My-Translator-3B.Q4_K_M.gguf");
        fs::write(
            &file,
            super::super::gguf::synthetic(
                "llama",
                "My-Translator-3B",
                &["a", "b"],
                "{% if enable_thinking %}<think>{% endif %}",
                &[&[64, 64]],
            ),
        )
        .unwrap();
        let hardware = Hardware::preview("cpu");
        // The load check runs the fake llama-server through the real bounded
        // start and /health wait, then stops it.
        let mut loads = 0;
        let model = user_model::add_with(
            &home,
            &file,
            &hardware,
            true,
            &mut |_| ControlFlow::Continue(()),
            &mut |path, _, config| {
                loads += 1;
                assert_eq!(config.max_restarts, 0);
                super::super::Server::start_fixture(
                    &home,
                    launcher.clone(),
                    path.to_owned(),
                    config,
                )?
                .stop()
            },
        )
        .unwrap();
        assert_eq!(loads, 1);
        assert_eq!(model.recognition, user_model::Recognition::Untested);
        assert!(!home.join("runtime/llama-server.pid.json").exists());

        let game = home.join("synthetic-original");
        fs::create_dir_all(game.join("data")).unwrap();
        fs::create_dir(game.join("js")).unwrap();
        fs::write(game.join("js/rmmz_core.js"), "// engine stub").unwrap();
        let source = format!(r"\C[2]{SOURCE}\C[0]");
        let original =
            json!({"events":[null,{"pages":[{"list":[{"code":401,"parameters":[source]}]}]}]})
                .to_string();
        let map = "data/Map001.json";
        fs::write(game.join(map), &original).unwrap();
        let mut cfg = crate::config::defaults();
        cfg.extend([
            (
                "translator".into(),
                crate::config::Translator::Managed(&model.id).setting(),
            ),
            ("api_url".into(), "".into()),
            ("source_language".into(), "Japanese".into()),
            ("target_language".into(), "English".into()),
            ("cpu_only".into(), true.into()),
        ]);
        let game = crate::detect::Game::detect(game.to_str().unwrap()).unwrap();
        let session = ManagedSession::with_fake_server(launcher);
        let (stats, injected) = crate::flow::translate_with_session(
            &game,
            &mut cfg,
            None,
            false,
            false,
            &mut |line| println!("{line}"),
            &crate::pipeline::Ctl::silent(),
            || {},
            Some((&session, &hardware)),
        )
        .unwrap();
        assert_eq!(stats.translated, 1);
        assert!(stats.failed.is_empty());
        assert_eq!(fs::read_to_string(game.path.join(map)).unwrap(), original);
        assert!(fs::read_to_string(injected.unwrap().workdir.join(map))
            .unwrap()
            .contains(ANSWER));
        let request: Value =
            serde_json::from_slice(&fs::read(home.join("fixture-translate-request.json")).unwrap())
                .unwrap();
        let system = request["messages"][0]["content"].as_str().unwrap();
        let user = request["messages"][1]["content"].as_str().unwrap();
        assert!(system.contains("Copy numbered markers such as §1§ exactly"));
        assert!(!system.contains("ACCEPTED TRANSLATIONS"));
        // Lesson 3: a plain JSON string array, no per-line context objects.
        assert!(
            !user.contains("\"c\":") && !user.contains("\"t\":"),
            "{user}"
        );
        assert_eq!(request["json_schema"]["type"], "array");
        assert_eq!(
            request["chat_template_kwargs"]["enable_thinking"],
            Value::Bool(false)
        );
        assert_eq!(request["model"], "My-Translator-3B.Q4_K_M.gguf");
        session.stop().unwrap();
    }

    const SWITCH_TEST: &str = "runtime::translator::flow_tests::model_switch_child";
    const SWITCH_SERVER_TEST: &str = "runtime::translator::flow_tests::fake_switch_server";
    const SWITCH_TO: &str = RECOMMENDED;
    /// Twelve maps with two lines each: one scene, so one batch, per map.
    const MAPS: usize = 12;

    fn switch_source(n: usize) -> String {
        format!("第{n}の扉を開けてください。")
    }

    fn switch_answer(n: usize) -> String {
        format!("Please open door number {n}.")
    }

    fn run_switch_child(scenario: &str) {
        let home = TestHome::new();
        let output = Command::new(std::env::current_exe().unwrap())
            .args(["--ignored", "--exact", SWITCH_TEST, "--nocapture"])
            .env("RPGMRT_HOME", home.path())
            .env("RPGMRT_SWITCH_SCENARIO", scenario)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "stdout: {}\nstderr: {}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }

    /// Translate starts on model A and the user picks B while a batch is in
    /// flight. That batch completes on A, the rest goes to B, no line is
    /// asked twice, and only one Self Host server runs at any time.
    #[test]
    fn a_model_switch_mid_translate_finishes_the_batch_and_moves_the_rest() {
        run_switch_child("switch");
    }

    /// B cannot start: Translate pauses with a clear message and no server
    /// running. Choosing B again once it can start continues the same run.
    #[test]
    fn a_failed_switch_pauses_translate_until_another_choice() {
        run_switch_child("fail");
    }

    #[test]
    #[ignore = "started in a fresh process with an isolated app home"]
    fn model_switch_child() {
        let scenario = std::env::var("RPGMRT_SWITCH_SCENARIO").unwrap();
        let home = crate::config::app_dir();
        let launcher = home.join("fake-llama");
        let binary = std::env::current_exe().unwrap();
        fs::write(
            &launcher,
            format!(
                "#!/bin/sh\nset -eu\n[ \"$1 $2 $3\" = '--host 127.0.0.1 --port' ]\n\
                 export RPGMRT_FIXTURE_PORT=\"$4\"\nexec '{}' --ignored --exact {SWITCH_SERVER_TEST} --nocapture\n",
                binary.display()
            ),
        )
        .unwrap();
        fs::set_permissions(&launcher, fs::Permissions::from_mode(0o700)).unwrap();
        let game = home.join("synthetic-original");
        fs::create_dir_all(game.join("data")).unwrap();
        fs::create_dir(game.join("js")).unwrap();
        fs::write(game.join("js/rmmz_core.js"), "// engine stub").unwrap();
        for map in 1..=MAPS {
            let list: Vec<Value> = [map, map + 100]
                .into_iter()
                .map(|n| json!({"code": 401, "parameters": [switch_source(n)]}))
                .collect();
            let data = json!({"events": [null, {"pages": [{"list": list}]}]});
            fs::write(
                game.join(format!("data/Map{map:03}.json")),
                data.to_string(),
            )
            .unwrap();
        }
        let mut cfg = crate::config::defaults();
        cfg.extend([
            (
                "translator".into(),
                crate::config::Translator::Managed(FAST).setting(),
            ),
            ("api_url".into(), "".into()),
            ("source_language".into(), "Japanese".into()),
            ("target_language".into(), "English".into()),
            ("cpu_only".into(), true.into()),
        ]);
        let mut chosen = cfg.clone();
        chosen.insert(
            "translator".into(),
            crate::config::Translator::Managed(SWITCH_TO).setting(),
        );
        let game = crate::detect::Game::detect(game.to_str().unwrap()).unwrap();
        let session = ManagedSession::with_fake_server(launcher);
        let hardware = Hardware::preview("cpu");
        let ctl = crate::pipeline::Ctl::silent();
        let fail = scenario == "fail";
        let lines = std::sync::Mutex::new(Vec::<String>::new());
        let stats = std::thread::scope(|scope| {
            // The user: waits for a batch to be in flight on A, then picks B.
            let user = scope.spawn(|| {
                let wait_for = |path: &std::path::Path| {
                    let started = std::time::Instant::now();
                    while !path.exists() {
                        assert!(started.elapsed() < Duration::from_secs(60), "{path:?}");
                        std::thread::sleep(Duration::from_millis(20));
                    }
                };
                wait_for(&home.join("fixture-inflight"));
                if fail {
                    fs::write(home.join("fixture-fail-start"), "").unwrap();
                }
                ctl.request_switch(chosen.clone(), "Index-Translate 9B".into());
                assert_eq!(ctl.snapshot().stage, "Switching to Index-Translate 9B…");
                fs::write(home.join("fixture-switch-requested"), "").unwrap();
                if fail {
                    // Paused: a clear message, and no server left running.
                    let started = std::time::Instant::now();
                    while !ctl.snapshot().stage.starts_with("Paused:") {
                        assert!(started.elapsed() < Duration::from_secs(60));
                        std::thread::sleep(Duration::from_millis(20));
                    }
                    let stage = ctl.snapshot().stage;
                    assert!(
                        stage.contains("Index-Translate 9B could not translate")
                            && stage.contains("Choose another model in Translator"),
                        "{stage}"
                    );
                    assert!(alive_servers(&home).is_empty(), "a server half-runs");
                    assert!(session.active_model_id().is_none());
                    std::thread::sleep(Duration::from_millis(300));
                    assert!(ctl.snapshot().stage.starts_with("Paused:"), "still paused");
                    // B can start now; the user chooses it again.
                    fs::remove_file(home.join("fixture-fail-start")).unwrap();
                    ctl.request_switch(chosen.clone(), "Index-Translate 9B".into());
                }
            });
            let stats = crate::flow::translate_drafts_with_session(
                &game,
                &mut cfg.clone(),
                None,
                false,
                &mut |line| {
                    println!("{line}");
                    lines.lock().unwrap().push(line.to_owned());
                },
                &ctl,
                Some((&session, &hardware)),
            );
            user.join().unwrap();
            stats.unwrap()
        });
        let all: Vec<String> = (1..=MAPS)
            .flat_map(|n| [n, n + 100])
            .map(switch_source)
            .collect();
        assert_eq!(stats.translated, all.len(), "every line once");
        assert!(stats.failed.is_empty() && stats.partial.is_empty());
        assert!(
            !home.join("fixture-overlap").exists(),
            "two servers ran at once"
        );
        let log = lines.into_inner().unwrap();
        assert!(log
            .iter()
            .any(|line| line == "Switching to Index-Translate 9B…"));
        if fail {
            assert!(
                log.iter().any(|line| line.starts_with("Paused: ")),
                "{log:?}"
            );
        }

        // Every line was asked exactly once, the batch in flight on A, the
        // rest on B, and A never again after B started.
        let a = catalogue_model(FAST).unwrap().download.file_name.clone();
        let b = catalogue_model(SWITCH_TO)
            .unwrap()
            .download
            .file_name
            .clone();
        let requests: Vec<Value> = fs::read_to_string(home.join("fixture-requests.jsonl"))
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        let mut asked = std::collections::HashMap::<String, String>::new();
        let mut seen_b = false;
        for request in &requests {
            let model = request["model"].as_str().unwrap();
            seen_b |= model == b;
            assert!(!(seen_b && model == a), "A was asked after the switch");
            for item in request["items"].as_array().unwrap() {
                let item = item.as_str().unwrap();
                if all.iter().any(|line| line == item) {
                    let previous = asked.insert(item.to_owned(), model.to_owned());
                    assert!(previous.is_none(), "{item} was asked twice");
                }
            }
        }
        assert_eq!(asked.len(), all.len());
        let inflight: Vec<String> =
            serde_json::from_slice(&fs::read(home.join("fixture-inflight")).unwrap()).unwrap();
        for item in &inflight {
            assert_eq!(asked[item], a, "the batch in flight finished on A");
        }
        let on_b = asked.values().filter(|model| **model == b).count();
        assert!(
            on_b > 0 && on_b < all.len(),
            "the rest went to B: {asked:?}"
        );
        // The cache keeps the model per line.
        let cache =
            crate::cache::TranslationCache::for_game(&game.path, "Japanese", "English").unwrap();
        for (n, line) in (1..=MAPS).flat_map(|n| [n, n + 100]).zip(&all) {
            let (text, meta) = cache.get_with_meta(line).unwrap();
            assert_eq!(text, switch_answer(n));
            assert_eq!(meta["model"], asked[line].as_str(), "{line}");
        }
        assert_eq!(session.active_model_id(), Some(SWITCH_TO));
        session.stop().unwrap();
        assert!(alive_servers(&home).is_empty());
    }

    /// Fake servers whose process is still running (not exited or reaped).
    fn alive_servers(home: &std::path::Path) -> Vec<u32> {
        fs::read_dir(home)
            .unwrap()
            .filter_map(|entry| {
                let name = entry.unwrap().file_name().into_string().ok()?;
                name.strip_prefix("fixture-server-")?.parse::<u32>().ok()
            })
            .filter(|pid| crate::platform::linux::process_running(*pid))
            .collect()
    }

    #[test]
    #[ignore = "launched by the managed server supervisor as a fake llama-server"]
    fn fake_switch_server() {
        let home = crate::config::app_dir();
        if home.join("fixture-fail-start").exists() {
            // The new model cannot load.
            std::process::exit(3);
        }
        let pid = std::process::id();
        let overlap = move |home: &std::path::Path| {
            if alive_servers(home).iter().any(|other| *other != pid) {
                fs::write(home.join("fixture-overlap"), pid.to_string()).unwrap();
            }
        };
        fs::write(home.join(format!("fixture-server-{pid}")), "").unwrap();
        overlap(&home);
        let port: u16 = std::env::var("RPGMRT_FIXTURE_PORT")
            .unwrap()
            .parse()
            .unwrap();
        let listener = TcpListener::bind(("127.0.0.1", port)).unwrap();
        for connection in listener.incoming() {
            let mut stream = connection.unwrap();
            let home = home.clone();
            // Requests in flight are answered side by side.
            std::thread::spawn(move || {
                stream
                    .set_read_timeout(Some(Duration::from_secs(5)))
                    .unwrap();
                let mut input = BufReader::new(&stream);
                let mut request = String::new();
                if input.read_line(&mut request).unwrap_or(0) == 0 {
                    return;
                }
                let mut content_length: usize = 0;
                loop {
                    let mut line = String::new();
                    if input.read_line(&mut line).unwrap() == 0 || line == "\r\n" {
                        break;
                    }
                    if let Some(length) = line.to_ascii_lowercase().strip_prefix("content-length:")
                    {
                        content_length = length.trim().parse().unwrap();
                    }
                }
                let mut bytes = vec![0; content_length];
                input.read_exact(&mut bytes).unwrap();
                let response = if request.starts_with("GET /health ") {
                    json!({"status":"ok"})
                } else if request.starts_with("POST /tokenize ") {
                    json!({"tokens": vec![1; 40]})
                } else {
                    assert!(
                        request.starts_with("POST /v1/chat/completions "),
                        "{request}"
                    );
                    overlap(&home);
                    let req: Value = serde_json::from_slice(&bytes).unwrap();
                    let user = req["messages"][1]["content"].as_str().unwrap();
                    let start = user.find('[').unwrap();
                    let items: Vec<String> = serde_json::Deserializer::from_str(&user[start..])
                        .into_iter::<Vec<String>>()
                        .next()
                        .unwrap()
                        .unwrap();
                    let answers: Vec<String> = items
                        .iter()
                        .map(|item| {
                            match (1..=MAPS)
                                .flat_map(|n| [n, n + 100])
                                .find(|n| switch_source(*n) == *item)
                            {
                                Some(n) => switch_answer(n),
                                None if item.contains("§1§") => {
                                    "Ask §1§ for §2§ before leaving.".into()
                                }
                                None => "Hello there!".into(),
                            }
                        })
                        .collect();
                    let game_line = items.iter().any(|item| item.starts_with('第'));
                    let first = game_line
                        && fs::OpenOptions::new()
                            .write(true)
                            .create_new(true)
                            .open(home.join("fixture-inflight.tmp"))
                            .is_ok();
                    let record =
                        json!({"model": req["model"], "items": items, "pid": pid, "user": user});
                    {
                        let mut log = fs::OpenOptions::new()
                            .append(true)
                            .create(true)
                            .open(home.join("fixture-requests.jsonl"))
                            .unwrap();
                        writeln!(log, "{record}").unwrap();
                    }
                    if first {
                        // Hold the first game batch until the user has
                        // picked the other model.
                        fs::write(
                            home.join("fixture-inflight"),
                            Value::from(items.clone()).to_string(),
                        )
                        .unwrap();
                        let started = std::time::Instant::now();
                        while !home.join("fixture-switch-requested").exists() {
                            assert!(started.elapsed() < Duration::from_secs(60));
                            std::thread::sleep(Duration::from_millis(20));
                        }
                    }
                    let content = Value::from(answers).to_string();
                    json!({"choices":[{"message":{"content": content},"finish_reason":"stop"}]})
                }
                .to_string();
                let _ = write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{response}", response.len());
            });
        }
    }

    #[test]
    #[ignore = "launched by the managed server supervisor as a fake llama-server"]
    fn fake_managed_http_server() {
        let port: u16 = std::env::var("RPGMRT_FIXTURE_PORT")
            .unwrap()
            .parse()
            .unwrap();
        let listener = TcpListener::bind(("127.0.0.1", port)).unwrap();
        let home = crate::config::app_dir();
        fs::write(home.join("fixture-port"), port.to_string()).unwrap();
        for connection in listener.incoming() {
            let mut stream = connection.unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            let mut input = BufReader::new(&stream);
            let mut request = String::new();
            if input.read_line(&mut request).unwrap() == 0 {
                continue;
            }
            let mut content_length: usize = 0;
            loop {
                let mut line = String::new();
                if input.read_line(&mut line).unwrap() == 0 || line == "\r\n" {
                    break;
                }
                if let Some(length) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    content_length = length.trim().parse().unwrap();
                }
            }
            let mut bytes = vec![0; content_length];
            input.read_exact(&mut bytes).unwrap();
            let response = if request.starts_with("GET /health ") {
                json!({"status":"ok"})
            } else if request.starts_with("POST /tokenize ") {
                let req: Value = serde_json::from_slice(&bytes).unwrap();
                assert_eq!(req["add_special"], false);
                let _: Vec<String> = serde_json::from_str(req["content"].as_str().unwrap()).unwrap();
                json!({"tokens": vec![1; 40]})
            } else {
                assert!(request.starts_with("POST /v1/chat/completions "), "{request}");
                let req: Value = serde_json::from_slice(&bytes).unwrap();
                let system = req["messages"][0]["content"].as_str().unwrap();
                let user = req["messages"][1]["content"].as_str().unwrap();
                assert!(system.starts_with("Translate game text from "), "{system}");
                let answers = if user.contains("Hello, adventurer!") {
                    assert!(user.contains("§1§") && user.contains("§2§"), "{user}");
                    json!(["Hello there!", "Ask §1§ for §2§ before leaving."])
                } else {
                    assert!(user.contains(&format!("§1§{SOURCE}§2§")), "{user}");
                    fs::write(home.join("fixture-translate-request.json"), &bytes).unwrap();
                    json!([format!("§1§{ANSWER}§2§")])
                };
                let rows = answers.as_array().unwrap().len();
                assert_eq!(req["json_schema"]["minItems"], rows);
                assert_eq!(req["max_tokens"], 224 + 8 * rows);
                json!({"choices":[{"message":{"content": answers.to_string()},"finish_reason":"stop"}]})
            }.to_string();
            write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{response}", response.len()).unwrap();
        }
    }
}
