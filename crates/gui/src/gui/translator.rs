use super::theme::{self, ACCENT, ERROR, WARN};
use super::*;
use crate::config::{Translator, TRANSLATOR_KEY};
pub(super) use crate::connections::Service as LocalService;
use crate::connections::{self, Connection, Privacy, PORTS};
use crate::provider::ThinkingSupport;
use crate::runtime::speed::{self, History, Resources};
use crate::runtime::{
    self, CatalogueEntry, DownloadStore, Fit, Hardware, LanguagePair, ManagedSession, ModelState,
    PairMeasurement, PairRating,
};
use egui::{Align, Color32, Layout, RichText};
use std::ops::ControlFlow;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum SourceTab {
    #[default]
    SelfHost,
    Local,
    External,
}

#[derive(Clone, Copy)]
pub(super) struct DownloadRequest {
    pub model: &'static CatalogueEntry,
    pub finish_setup: bool,
}

type TestKey = (String, String, LanguagePair);

impl TranslatorPage {
    pub(super) fn pair_result(
        &self,
        service_or_profile: &str,
        model: &str,
        pair: &LanguagePair,
    ) -> Option<&PairMeasurement> {
        self.pair_tests.get(&(
            service_or_profile.to_owned(),
            model.to_owned(),
            pair.clone(),
        ))
    }
}

#[derive(Default)]
pub(super) struct TranslatorPage {
    pub tab: SourceTab,
    pub hardware: Option<Arc<Hardware>>,
    pub local: Option<Vec<LocalService>>,
    pub session: Arc<ManagedSession>,
    pub download: Option<&'static CatalogueEntry>,
    /// The model the last download failed for: what Retry downloads.
    pub failed_download: Option<&'static CatalogueEntry>,
    pub last_speed: Option<usize>,
    pub tested: bool,
    pair_source: Option<String>,
    speed_data: Option<(Instant, Resources, anyhow::Result<History>)>,
    pair_target: Option<String>,
    pair_tests: std::collections::HashMap<TestKey, PairMeasurement>,
    latest_pair_tests: std::collections::HashMap<(String, LanguagePair), String>,
    pub(super) pending_pair: Option<Receiver<(TestKey, PairMeasurement)>>,
    pub(super) own: super::own_models::OwnModels,
    pub connecting: bool,
    pub draft_name: String,
    pub draft_price: String,
    draft_connection: Option<Connection>,
    pub scan: Option<Ctl>,
    pub scan_results: Option<Vec<LocalService>>,
    pub scan_error: Option<String>,
    pub online_connections: std::collections::HashSet<String>,
    /// A model drawn as downloaded, for screenshots and GUI tests.
    #[cfg(debug_assertions)]
    pub preview_downloaded: Option<&'static str>,
}

impl App {
    pub(super) fn discover_translators(&self, ctx: &egui::Context) {
        let ctx = ctx.clone();
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(Msg::Hardware(Arc::new(Hardware::detect())));
            ctx.request_repaint();
        });
        self.check_local();
    }

    pub(super) fn check_local(&self) {
        let tx = self.tx.clone();
        // After a click, or while waiting on first-run discovery, the page
        // requests periodic repaints until this result arrives.
        std::thread::spawn(move || {
            let _ = tx.send(Msg::Local(connections::local_services()));
        });
    }

    pub(super) fn managed_entry(&self) -> anyhow::Result<Option<&'static CatalogueEntry>> {
        match config::translator(&self.cfg)? {
            Translator::Managed(id) => runtime::catalogue_model(id).map(Some),
            Translator::Endpoint => Ok(None),
        }
    }

    pub(super) fn model_state(&self, model: &CatalogueEntry) -> anyhow::Result<ModelState> {
        #[cfg(debug_assertions)]
        if self.translator.preview_downloaded == Some(&model.id) {
            return Ok(ModelState::Downloaded);
        }
        DownloadStore::new(config::app_dir()).model_state(model)
    }

    pub(super) fn model_pending(&self) -> anyhow::Result<Option<&'static CatalogueEntry>> {
        self.managed_entry()?
            .map(|entry| Ok((self.model_state(entry)? != ModelState::Downloaded).then_some(entry)))
            .transpose()
            .map(Option::flatten)
    }

    pub(super) fn managed_fit_issue(&self) -> Option<String> {
        let entry = self.managed_entry().ok().flatten()?;
        let hardware = self.translator.hardware.as_ref()?;
        self.model_fit_reason(entry, hardware)
    }

    /// Why the selected Self Host model cannot translate `source` into
    /// `target`, naming the pairs it does. `None` for an unknown source.
    pub(super) fn managed_pair_issue(&self, source: &str, target: &str) -> Option<String> {
        if source.trim().is_empty() {
            return None;
        }
        let entry = self.managed_entry().ok().flatten()?;
        runtime::prompt_profile(&entry.prompt_profile)
            .ok()?
            .pair_refusal(source, target)
    }

    /// The pair the Translator page's picker shows.
    pub(super) fn picker_pair(&self) -> (String, String) {
        (
            self.translator
                .pair_source
                .clone()
                .unwrap_or_else(|| default_pair_source(&self.entries, &self.source)),
            self.translator
                .pair_target
                .clone()
                .unwrap_or_else(|| self.target.clone()),
        )
    }

    pub(super) fn model_fit_reason(
        &self,
        model: &CatalogueEntry,
        hardware: &Hardware,
    ) -> Option<String> {
        let cpu_only = self.cpu_only();
        let fit = model.match_hardware(hardware, cpu_only);
        (fit.fit == Fit::WontFit).then(|| {
            let fits_on_gpu = cpu_only && {
                let mut automatic = hardware.clone();
                automatic.gpu_preference = None;
                can_download(model, &automatic, false)
            };
            let next = if fits_on_gpu {
                "Choose Automatic or a GPU under Translation hardware."
            } else {
                "Choose a smaller model."
            };
            format!("{} {next}", fit.reason)
        })
    }

    pub(super) fn cpu_only(&self) -> bool {
        runtime::cpu_only(&self.cfg)
    }

    pub(super) fn reset_managed_session(&mut self) {
        // Lines that failed once get their one more try with the new model.
        if let Some(state) = self.auto_fix.as_mut() {
            let retried = state.session.retry_failed();
            if retried > 0 {
                self.push_log(&format!(
                    "Auto fix: {} lines that failed get one more try with the new model",
                    format_count(retried)
                ));
            }
        }
        self.translator.last_speed = None;
        self.translator.speed_data = None;
        self.translator.tested = false;
        if self.switch_running_jobs() {
            // The running workers stop the old server once their batches
            // in flight finish; stopping it here would cut those short.
            return;
        }
        self.stop_managed_server();
    }

    fn stop_managed_server(&self) {
        let stop = self.translator.session.stop_task();
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            if let Err(error) = stop() {
                let line = format!("Could not stop managed translator: {error:#}");
                crate::activity::problem(None, crate::activity::Severity::Error, &line, "");
                let _ = tx.send(Msg::Line(line));
            }
        });
    }

    /// Hand the newly selected model to every running Translate. Auto fix
    /// reads the selection when its next batch starts. Whether any job will
    /// take the switch.
    fn switch_running_jobs(&mut self) -> bool {
        let cfg = self.cfg_form();
        let name = self.translator_name();
        let mut switching = false;
        for job in self.game_jobs.values() {
            match job.kind {
                JobKind::Translate => {
                    job.ctl.request_switch(cfg.clone(), name.clone());
                    switching = true;
                }
                JobKind::AutoFix => switching = true,
                _ => {}
            }
        }
        if switching {
            self.push_log(&format!(
                "Switching to {name} once the lines being translated finish"
            ));
        }
        switching
    }

    /// After the last Translate or Auto fix ends, stop a Self Host server the
    /// selection no longer uses (a switch to a connection, or one asked for
    /// after the last batch).
    pub(super) fn release_unused_server(&mut self) {
        if self
            .game_jobs
            .values()
            .any(|job| matches!(job.kind, JobKind::Translate | JobKind::AutoFix))
        {
            return;
        }
        let wanted = match config::translator(&self.cfg) {
            Ok(Translator::Managed(id)) => Some(id.to_owned()),
            _ => None,
        };
        let Some(active) = self.translator.session.active_model_id() else {
            return;
        };
        if wanted.as_deref() != Some(active) {
            self.stop_managed_server();
        }
    }

    pub(super) fn select_managed(&mut self, model: &'static CatalogueEntry) -> bool {
        let selection = Translator::Managed(&model.id).setting();
        let changed = config::translator(&self.cfg)
            .map(Translator::setting)
            .ok()
            .as_ref()
            != Some(&selection);
        if self.set_setting(TRANSLATOR_KEY, selection) {
            if changed {
                self.reset_managed_session();
            }
            true
        } else {
            false
        }
    }

    pub(super) fn apply_connection(&mut self, changes: Map<String, Value>) {
        self.cfg.remove("api_key");
        self.cfg.remove("connection_key_warning");
        self.cfg.extend(changes);
        self.settings_error = None;
        self.reset_managed_session();
        self.translator.tested = config::active_connection(&self.cfg)
            .ok()
            .flatten()
            .is_some_and(|profile| self.translator.online_connections.contains(&profile.id));
        self.load_model_choices();
        self.refresh_models();
    }

    pub(super) fn text_leaves_machine(&self) -> Option<Privacy> {
        let address = self.cfg.connection.api_url.as_deref().unwrap_or("");
        if address.is_empty() || !matches!(config::translator(&self.cfg), Ok(Translator::Endpoint))
        {
            return None;
        }
        let privacy = Privacy::for_address(address);
        (privacy != Privacy::ThisMachine).then_some(privacy)
    }

    pub(super) fn download_model(&mut self, model: &'static CatalogueEntry) {
        self.request_model_download(DownloadRequest {
            model,
            finish_setup: false,
        });
    }

    pub(super) fn request_model_download(&mut self, request: DownloadRequest) {
        let model = request.model;
        let Some(hardware) = self.translator.hardware.clone() else {
            return;
        };
        let cpu_only = self.cpu_only();
        if !can_download(model, &hardware, cpu_only) {
            return;
        }
        // Licence conditions are accepted before selecting a setup model or
        // fetching its file.
        if !config::licence_accepted(&self.cfg, &model.licence) {
            self.licence_prompt = Some(request);
            return;
        }
        if self.busy() || (request.finish_setup && !self.select_managed(model)) {
            return;
        }
        self.translator.download = Some(model);
        self.spawn(JobKind::Download, move |_tx, ctl, log| {
            ctl.stage("Downloading model");
            log(&format!("Downloading {}", model.display_name));
            DownloadStore::new(config::app_dir())
                .download_model(model, &hardware, cpu_only, |progress| {
                    download_progress(&ctl, progress)
                })
                .map_err(|error| format!("{error:#}"))?;
            Ok(format!("Verified {}", model.display_name))
        });
        if request.finish_setup {
            self.tab = Tab::Translator;
            self.advance(first_run::Step::Translator);
        }
    }

    pub(super) fn translator_location(&self) -> (SourceTab, String) {
        if let Ok(Some(model)) = self.managed_entry() {
            if let Some(device) = self.active_translation_device() {
                return (SourceTab::SelfHost, format!("Translating on {device}"));
            }
            let location = self.translator.hardware.as_ref().map_or_else(
                || "This PC".into(),
                |hardware| model.device_label(hardware, self.cpu_only()),
            );
            return (SourceTab::SelfHost, location);
        }
        let url = self.cfg.connection.api_url.as_deref().unwrap_or("");
        if url.is_empty() {
            (SourceTab::External, String::new())
        } else if Privacy::for_address(url) != Privacy::ThisMachine {
            (SourceTab::External, provider::normalize_base(url))
        } else {
            (SourceTab::Local, provider::normalize_base(url))
        }
    }

    pub(super) fn active_translation_device(&self) -> Option<crate::activity::TranslatorDevice> {
        self.game_jobs
            .values()
            .any(|job| job.kind == JobKind::Translate)
            .then(|| self.translator.session.active_device())
            .flatten()
    }

    pub(super) fn set_detected_hardware(&mut self, hardware: Arc<Hardware>) {
        let hardware = hardware.as_ref().clone().with_preference(&self.cfg);
        hardware.report_missing_preference();
        self.translator.hardware = Some(hardware.into());
        // Windows reports GPU driver status once detection finishes; the
        // check has run only in a real session (never in tests).
        if cfg!(target_os = "windows") && self.system.checked.is_some() {
            self.run_system_check();
        }
    }

    pub(super) fn translator_summary(&self) -> String {
        let (source, place) = self.translator_location();
        let mut summary = self.translator_name();
        if !place.is_empty() {
            summary.push_str(&format!(" · {} · {place}", source.label()));
        }
        if let Some(speed) = self.translator.last_speed {
            summary.push_str(&format!(" · {} lines/min last run", format_count(speed)));
        }
        summary
    }

    pub(super) fn test_active(&mut self) {
        let model = match self.managed_entry() {
            Ok(Some(model)) => model,
            Ok(None) => {
                self.probe();
                return;
            }
            Err(error) => {
                self.settings_error = Some(format!("{error:#}"));
                return;
            }
        };
        let Some(hardware) = self.translator.hardware.clone() else {
            return;
        };
        let session = self.translator.session.clone();
        let cpu_only = self.cpu_only();
        self.spawn(JobKind::Probe, move |tx, ctl, _log| {
            let active = session
                .ensure(
                    &config::app_dir(),
                    &model.id,
                    &hardware,
                    cpu_only,
                    |progress| download_progress(&ctl, progress),
                )
                .map_err(|error| format!("{error:#}"))?;
            active
                .health(Duration::from_secs(2))
                .map_err(|error| format!("{error:#}"))?;
            let _ = tx.send(Msg::EndpointReady);
            Ok(format!("{} is ready", model.display_name))
        });
    }

    pub(super) fn translator_tab(&mut self, ui: &mut egui::Ui) {
        ui.spacing_mut().item_spacing.y = 9.0;
        if let Some(result) = self.translator.pending_pair.as_ref() {
            match result.try_recv() {
                Ok((key, measurement)) => {
                    self.translator
                        .latest_pair_tests
                        .insert((key.0.clone(), key.2.clone()), key.1.clone());
                    self.translator.pair_tests.insert(key, measurement);
                    self.translator.pending_pair = None;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.translator.pending_pair = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
        ui.heading("Translator");
        self.in_use_strip(ui);
        ui.horizontal(|ui| {
            for tab in [SourceTab::SelfHost, SourceTab::Local, SourceTab::External] {
                let label = match tab {
                    SourceTab::SelfHost => {
                        let store = DownloadStore::new(config::app_dir());
                        let catalogue = runtime::catalogue_models()
                            .map_or(0, |models| models.filter(|m| store.offered(m)).count());
                        match self.translator.own.models().as_ref().map_or(0, Vec::len) {
                            0 => format!("Self Host   {catalogue}"),
                            own => format!("Self Host   {catalogue} + {own}"),
                        }
                    }
                    SourceTab::Local => format!(
                        "Local   {}",
                        self.translator.local.as_ref().map_or(0, Vec::len)
                    ),
                    SourceTab::External => format!(
                        "External   {}",
                        self.external_connections()
                            .map_or(0, |profiles| profiles.len())
                    ),
                };
                tab_button(ui, tab, label, &mut self.translator.tab);
            }
        });
        ui.separator();
        match self.translator.tab {
            SourceTab::SelfHost => self.self_host(ui),
            SourceTab::Local => self.local_tab(ui),
            SourceTab::External => self.external_tab(ui),
        }
        if let Some(warning) = config::connection_key_warning(&self.cfg) {
            ui.colored_label(WARN, warning);
        }
        if let Some(error) = &self.settings_error {
            ui.colored_label(ERROR, error);
        }
        if let Some((error, JobKind::Probe | JobKind::Download)) = &self.error {
            ui.colored_label(ERROR, error);
        }
        if self.translator.tab != SourceTab::SelfHost {
            let address = if self.translator.connecting {
                &self.api_url
            } else {
                self.cfg.connection.api_url.as_deref().unwrap_or("")
            };
            if let Some((base, error)) = &self.model_list_error {
                if *base == provider::normalize_base(address) {
                    ui.colored_label(ERROR, error);
                }
            }
        }
    }

    fn in_use_strip(&mut self, ui: &mut egui::Ui) {
        let (source, place) = self.translator_location();
        let support = if source != SourceTab::SelfHost && !place.is_empty() {
            let model = self.cfg.connection.model.as_deref().unwrap_or_default();
            provider::cached_thinking_support(&place, model).unwrap_or(ThinkingSupport::None)
        } else {
            ThinkingSupport::None
        };
        theme::card().show(ui, |ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(ui.available_width(), theme::TOUCH),
                Layout::right_to_left(Align::Center),
                |ui| {
                    let status = if place.is_empty() {
                        "Set up a translator"
                    } else if self.managed_fit_issue().is_some() {
                        "Can't run on this PC"
                    } else if self.model_pending().is_ok_and(|model| model.is_some()) {
                        "Download needed"
                    } else if self.translator.tested || self.translator.last_speed.is_some() {
                        "Ready"
                    } else {
                        "Selected"
                    };
                    let setup = self.translation_setup_reason();
                    if available(
                        ui,
                        setup
                            .as_deref()
                            .or_else(|| place.is_empty().then_some("Choose a translator first."))
                            .or_else(|| self.busy_reason()),
                        egui::Button::new("Test"),
                    )
                    .clicked()
                    {
                        self.test_active();
                    }
                    compact_pill(ui, status, self.status_color());
                    if let Some(choice) = thinking_menu(ui, &self.cfg, support, self.busy_reason())
                    {
                        self.save_thinking_choice(choice);
                    }
                    // Draw the actions first so long model names and addresses
                    // can only use the space left over on the strip.
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        ui.colored_label(ACCENT, "IN USE");
                        let max_text = ui.available_width() / 3.0;
                        let name = self.translator_name();
                        ui.scope(|ui| {
                            ui.set_max_width(max_text);
                            ui.add(
                                egui::Label::new(RichText::new(&name).strong().color(theme::INK))
                                    .truncate(),
                            )
                            .on_hover_text(name);
                        });
                        if !place.is_empty() {
                            pill(ui, source.label(), theme::MUTED);
                            ui.scope(|ui| {
                                ui.set_max_width(max_text);
                                ui.add(egui::Label::new(dim(&place)).truncate())
                                    .on_hover_text(&place);
                            });
                        }
                        if let Some(speed) = self.translator.last_speed {
                            ui.add(
                                egui::Label::new(dim(&format!(
                                    "{} lines/min last run",
                                    format_count(speed)
                                )))
                                .truncate(),
                            );
                        }
                    });
                },
            );
            // Inside the same card: the page must still fit the smallest window.
            ui.spacing_mut().item_spacing.y = 4.0;
            let (source, target) = self.picker_pair();
            if let Some(issue) = self.managed_pair_issue(&source, &target) {
                ui.colored_label(WARN, issue);
            }
            ui.label(dim(ONE_MODEL)).on_hover_text(ONE_MODEL_DETAIL);
        });
    }

    #[allow(
        clippy::disallowed_methods,
        reason = "The legacy model controls apply the confirmed preference before the next job"
    )]
    fn save_thinking_choice(&mut self, choice: &str) {
        let mut changes = Map::from_iter([("no_thinking".into(), (choice == "off").into())]);
        match choice {
            "off" => (),
            "on" => {
                if config::thinking_level(&self.cfg) == "off" {
                    changes.insert(
                        "thinking_effort".into(),
                        config::DEFAULT_THINKING_EFFORT.into(),
                    );
                }
            }
            level => {
                changes.insert("thinking_effort".into(), level.into());
            }
        }
        match config::save_config(&changes) {
            Ok(()) => {
                self.cfg.extend(changes);
                self.settings_error = None;
            }
            Err(error) => self.settings_error = Some(format!("Could not save Thinking. {error:#}")),
        }
    }

    fn pair_picker(&mut self, ui: &mut egui::Ui) -> Result<LanguagePair, String> {
        let mut source = self
            .translator
            .pair_source
            .clone()
            .unwrap_or_else(|| default_pair_source(&self.entries, &self.source));
        let mut target = self
            .translator
            .pair_target
            .clone()
            .unwrap_or_else(|| self.target.clone());
        let initial_source = source.clone();
        let initial_target = target.clone();
        ui.label(dim("Language pair"));
        language_combo(ui, "translator_pair_source", &mut source, false);
        ui.label(dim("→"));
        language_combo(ui, "translator_pair_target", &mut target, false);
        if source != initial_source {
            self.translator.pair_source = Some(source.clone());
        }
        if target != initial_target {
            self.translator.pair_target = Some(target.clone());
        }
        if source.is_empty() {
            return Err("Choose a source language first.".into());
        }
        LanguagePair::new(&source, &target).map_err(|error| error.to_string())
    }

    fn self_host(&mut self, ui: &mut egui::Ui) {
        let Some(hardware) = self.translator.hardware.clone() else {
            ui.label(dim("Detecting the hardware on this PC…"));
            return;
        };
        self.translation_hardware(ui, "self-host-device");
        let hardware = self.translator.hardware.clone().unwrap_or(hardware);
        let cpu_only = self.cpu_only();
        let pair = ui
            .horizontal(|ui| {
                let pair = self.pair_picker(ui);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    pill(
                        ui,
                        &format!(
                            "CPU · {} · {}",
                            hardware.cpu_model.as_deref().unwrap_or("unknown"),
                            memory(hardware.ram_bytes)
                        ),
                        theme::MUTED,
                    );
                });
                pair
            })
            .inner;
        if let Err(reason) = &pair {
            ui.label(dim(reason));
        }
        // Keep the inventory fast while drawing repeatedly, and refresh it
        // after Translate updates the rolling measurement on the worker thread.
        const SPEED_REFRESH: Duration = Duration::from_secs(3);
        if self
            .translator
            .speed_data
            .as_ref()
            .is_none_or(|(at, _, _)| at.elapsed() >= SPEED_REFRESH)
        {
            self.translator.speed_data = Some((
                Instant::now(),
                Resources::detect(&hardware),
                History::load(&config::app_dir()),
            ));
        }
        ui.ctx().request_repaint_after(SPEED_REFRESH);
        let (_, resources, history) = self
            .translator
            .speed_data
            .as_ref()
            .expect("speed data refreshed");
        let empty = History::default();
        let history = match history {
            Ok(history) => history,
            Err(error) => {
                ui.colored_label(
                    WARN,
                    format!("Could not read this PC's model speeds: {error:#}"),
                );
                &empty
            }
        };
        let mut rows =
            match speed::ranked_models(pair.as_ref().ok(), &hardware, cpu_only, resources, history)
            {
                Ok(rows) => rows,
                Err(error) => {
                    ui.colored_label(ERROR, format!("{error:#}"));
                    return;
                }
            };
        let store = DownloadStore::new(config::app_dir());
        rows.retain(|row| store.offered(row.entry));
        let recommended = match pair
            .as_ref()
            .ok()
            .map(|pair| runtime::recommendation_for_pair(pair, &hardware, cpu_only))
            .transpose()
        {
            Ok(recommended) => recommended.flatten(),
            Err(error) => {
                ui.colored_label(ERROR, format!("{error:#}"));
                return;
            }
        };
        let active = self.managed_entry().ok().flatten();
        theme::card().show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 5.0;
            let width = ui.available_width();
            const COLUMNS: [f32; 6] = [0.31, 0.12, 0.11, 0.12, 0.12, 0.22];
            table_row(ui, width, COLUMNS, 24.0, |column, ui| {
                ui.label(dim(
                    ["MODEL", "RATING", "SIZE", "SPEED", "QUALITY", ""][column]
                ));
            });
            for row in rows {
                ui.separator();
                let model = row.entry;
                let fit = &row.fit;
                let selected = active.is_some_and(|active| active.id == model.id);
                let state = self.model_state(model);
                let download_now = self
                    .translator
                    .download
                    .is_some_and(|active| active.id == model.id);
                let evidence = row.evidence;
                let speed = row.speed;
                let unsupported = row.unsupported.as_deref();
                table_row(ui, width, COLUMNS, 48.0, |column, ui| match column {
                    0 => {
                        let name = ui
                            .add(
                                egui::Label::new(
                                    RichText::new(&model.display_name).strong().color(
                                        if unsupported.is_some() {
                                            theme::MUTED
                                        } else {
                                            theme::INK
                                        },
                                    ),
                                )
                                .truncate(),
                            )
                            .on_hover_text(&model.display_name);
                        if let Some(reason) = unsupported {
                            name.on_hover_text(reason);
                        }
                        if fit.fit != Fit::Recommended {
                            let color = if fit.fit == Fit::WontFit { ERROR } else { WARN };
                            compact_pill(ui, "!", color).on_hover_text(&fit.reason);
                        } else if speed.is_some_and(|speed| speed.low_vram) {
                            compact_pill(ui, "!", WARN).on_hover_text(speed::LOW_VRAM_WARNING);
                        }
                        if model.cpu_only_option() && unsupported.is_none() {
                            compact_pill(ui, "fastest on CPU", ACCENT);
                        }
                        if recommended.is_some_and(|entry| entry.id == model.id) {
                            compact_pill(ui, "best for this pair", ACCENT)
                                .on_hover_text(model.licence.notice());
                        }
                    }
                    1 => {
                        if let Some(reason) = unsupported {
                            ui.label(dim("Other pair")).on_hover_text(reason);
                        } else if let Some(row) = evidence {
                            let mut details =
                                format!("Synthetic {}", row.synthetic.rating_detail());
                            if let Some(human) = row.human {
                                details.push_str(&format!(
                                    "\nHuman reference {}",
                                    human.rating_detail()
                                ));
                            }
                            rating_pill(ui, row.rating()).on_hover_text(&details);
                            if row.rating() == PairRating::Poor {
                                compact_pill(ui, "!", WARN).on_hover_text(details);
                            }
                        } else {
                            ui.label(dim("Unrated"));
                        }
                    }
                    2 => {
                        ui.label(dim(&file_size(model.download_bytes())));
                    }
                    3 => {
                        if let Some(speed) = speed {
                            let filled = [30.0, 120.0, 300.0, 700.0]
                                .into_iter()
                                .filter(|&cutoff| speed.lines_per_minute >= cutoff)
                                .count()
                                + 1;
                            metric_meter(ui, filled, &speed.absolute(), speed.tooltip());
                        } else {
                            ui.label(dim("—"))
                                .on_hover_text(if fit.fit == Fit::WontFit {
                                    &fit.reason
                                } else {
                                    "No speed benchmark for this model"
                                });
                        }
                    }
                    4 => {
                        if let Some(quality) = row.quality_score() {
                            metric_meter(
                                ui,
                                (quality / 20.0).round() as usize,
                                &format!("{quality:.1}"),
                                "Composite quality score from the held-out benchmark",
                            );
                        } else {
                            ui.label(dim("—"));
                        }
                    }
                    _ => {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if download_now {
                                pill(ui, "downloading", ACCENT);
                            } else {
                                self.model_actions(
                                    ui,
                                    model,
                                    selected,
                                    &state,
                                    &hardware,
                                    unsupported,
                                );
                            }
                        });
                    }
                });
            }
        });
        // The pair captures show the end of the table, where pair-specific
        // models are listed.
        #[cfg(all(debug_assertions, not(test)))]
        if self.screenshot_scene("translator-pair-ja-en")
            || self.screenshot_scene("translator-pair-ja-fr")
        {
            ui.scroll_to_cursor(Some(Align::BOTTOM));
        }
        if let Some(model) = self.translator.download {
            let snapshot = self.snapshot();
            let fraction = snapshot.done as f32 / snapshot.total.max(1) as f32;
            theme::card().show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("Downloading {}", model.display_name)).strong());
                    ui.label(dim(&format!(
                        "{} of {}",
                        file_size(snapshot.done as u64),
                        file_size(model.download_bytes())
                    )));
                    if ui.button("Cancel").clicked() {
                        if let Some(cancel) = &self.cancel {
                            cancel();
                        }
                    }
                });
                ui.add(egui::ProgressBar::new(fraction).show_percentage());
                ui.label(dim("Resumes if interrupted · checked before first use"));
                licence_notice(ui, &model.licence);
            });
        }
        self.your_models(ui, &hardware, pair.as_ref().ok());
    }

    fn model_actions(
        &mut self,
        ui: &mut egui::Ui,
        model: &'static CatalogueEntry,
        selected: bool,
        state: &anyhow::Result<ModelState>,
        hardware: &Hardware,
        unsupported: Option<&str>,
    ) {
        let state = match state {
            Ok(state) => *state,
            Err(error) => {
                pill(ui, "File error", ERROR).on_hover_text(format!("{error:#}"));
                return;
            }
        };
        if state != ModelState::Missing {
            available_ui(ui, self.busy_reason(), |ui| {
                ui.menu_button("⋯", |ui| {
                    if ui.button("Remove").clicked() {
                        if selected {
                            self.reset_managed_session();
                        }
                        if let Err(error) =
                            DownloadStore::new(config::app_dir()).remove_catalogue_model(model)
                        {
                            self.settings_error =
                                Some(format!("Could not remove model: {error:#}"));
                        }
                        ui.close_menu();
                    }
                });
            });
        }
        if state == ModelState::Downloaded {
            if selected {
                pill(ui, "✓ in use", theme::OK);
            } else if available(
                ui,
                unsupported
                    .map(str::to_owned)
                    .or_else(|| self.model_fit_reason(model, hardware))
                    .as_deref()
                    .or_else(|| self.switch_reason()),
                egui::Button::new("Use"),
            )
            .clicked()
            {
                self.select_managed(model);
            }
        } else {
            let label = if matches!(state, ModelState::Partial(_)) {
                "Resume"
            } else {
                "Download"
            };
            if available(
                ui,
                unsupported
                    .map(str::to_owned)
                    .or_else(|| self.model_action_reason(model, hardware))
                    .as_deref(),
                egui::Button::new(label),
            )
            .on_hover_text(model.licence.notice())
            .on_disabled_hover_text(model.licence.notice())
            .clicked()
            {
                self.download_model(model);
            }
        }
    }

    fn model_action_reason(&self, model: &CatalogueEntry, hardware: &Hardware) -> Option<String> {
        self.model_fit_reason(model, hardware)
            .or_else(|| self.busy_reason().map(str::to_owned))
    }

    fn local_tab(&mut self, ui: &mut egui::Ui) {
        let pair = ui
            .horizontal(|ui| {
                let pair = self.pair_picker(ui);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if available(
                        ui,
                        self.translator
                            .local
                            .is_none()
                            .then_some("Wait for the local service check to finish."),
                        egui::Button::new("↻ Check again").min_size(egui::vec2(0.0, theme::TOUCH)),
                    )
                    .clicked()
                    {
                        self.translator.local = None;
                        self.check_local();
                        self.refresh_models();
                    }
                });
                pair
            })
            .inner;
        let Some(services) = self.translator.local.clone() else {
            ui.label(dim("Checking services on this PC…"));
            return;
        };
        theme::card().show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 5.0;
            let width = ui.available_width();
            const COLUMNS: [f32; 5] = [0.22, 0.24, 0.23, 0.17, 0.14];
            table_row(ui, width, COLUMNS, 24.0, |column, ui| {
                ui.label(dim(
                    ["SERVICE", "ADDRESS", "MODELS", "PAIR TEST", ""][column]
                ));
            });
            for &(expected, port) in PORTS {
                let address = format!("http://127.0.0.1:{port}");
                let service = services.iter().find(|service| service.address == address);
                ui.separator();
                table_row(ui, width, COLUMNS, 36.0, |column, ui| match column {
                    0 => {
                        let name = service.map_or(expected, |service| service.name);
                        ui.label(RichText::new(name).strong().color(theme::INK));
                        let (label, color) = if service.is_some() {
                            ("running", theme::OK)
                        } else {
                            ("not running", theme::MUTED)
                        };
                        pill(ui, label, color);
                    }
                    1 => {
                        ui.label(mono(&address));
                    }
                    2 => {
                        if let Some(service) = service {
                            service_models(ui, &service.models);
                        } else {
                            ui.label(dim(&format!("Start {expected} to see its models")));
                        }
                    }
                    3 => {
                        if let Some(service) = service {
                            self.local_pair_test(ui, service, &pair);
                        } else {
                            ui.label(dim("—"));
                        }
                    }
                    _ => {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if let Some(service) = service {
                                self.service_picker(ui, service);
                            } else {
                                ui.label(dim("—"));
                            }
                        });
                    }
                });
            }
        });
        theme::card().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(dim("First use of a model runs a short probe to check how it answers and which settings it accepts."));
        });
    }

    pub(super) fn service_picker(&mut self, ui: &mut egui::Ui, service: &LocalService) -> bool {
        let mut selected = false;
        available_ui(
            ui,
            service
                .models
                .is_empty()
                .then_some("Load a model in this service, then check again.")
                .or_else(|| self.switch_reason()),
            |ui| {
                ui.push_id(&service.address, |ui| {
                    ui.menu_button("Use ▾", |ui| {
                        for model in &service.models {
                            if ui.button(model).clicked() {
                                let profile = Connection {
                                    id: config::connection_id("", &service.address, model),
                                    name: service.name.into(),
                                    address: service.address.clone(),
                                    model: model.clone(),
                                    price_per_million: None,
                                    has_key: false,
                                };
                                match config::save_connection(profile, "") {
                                    Ok(changes) => {
                                        self.apply_connection(changes);
                                        selected = true;
                                    }
                                    Err(error) => self.settings_error = Some(format!("{error:#}")),
                                }
                                ui.close_menu();
                            }
                        }
                    });
                });
            },
        );
        selected
    }

    fn external_connections(&self) -> anyhow::Result<Vec<Connection>> {
        let mut profiles = config::connections(&self.cfg)?;
        profiles.retain(|profile| {
            profile.id != config::connection_id("", &profile.address, &profile.model)
        });
        Ok(profiles)
    }

    fn external_tab(&mut self, ui: &mut egui::Ui) {
        let profiles = match self.external_connections() {
            Ok(profiles) => profiles,
            Err(error) => {
                ui.colored_label(ERROR, format!("{error:#}"));
                return;
            }
        };
        let internet_tests = profiles
            .iter()
            .any(|profile| profile.privacy() == Privacy::Internet);
        let active = config::active_connection(&self.cfg).ok().flatten();
        let pair = ui
            .horizontal(|ui| {
                let pair = self.pair_picker(ui);
                if internet_tests {
                    ui.colored_label(WARN, "Internet tests send synthetic text.");
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if available(ui, self.busy_reason(), primary_button("＋ Add connection"))
                        .clicked()
                    {
                        self.begin_connection("", "", "");
                    }
                    if available(
                        ui,
                        self.translator
                            .scan
                            .is_some()
                            .then_some("Wait for this scan to finish or press Cancel."),
                        egui::Button::new("Scan network").min_size(egui::vec2(0.0, theme::TOUCH)),
                    )
                    .clicked()
                    {
                        self.start_network_scan(ui.ctx().clone());
                    }
                });
                pair
            })
            .inner;
        theme::card().show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 5.0;
            let width = ui.available_width();
            const COLUMNS: [f32; 6] = [0.20, 0.23, 0.19, 0.11, 0.13, 0.14];
            table_row(ui, width, COLUMNS, 24.0, |column, ui| {
                ui.label(dim([
                    "CONNECTION",
                    "ADDRESS",
                    "MODEL",
                    "PRIVACY",
                    "PAIR TEST",
                    "",
                ][column]));
            });
            if profiles.is_empty() {
                ui.separator();
                ui.label(dim("No saved connections"));
            }
            for profile in profiles {
                ui.separator();
                table_row(ui, width, COLUMNS, 36.0, |column, ui| match column {
                    0 => {
                        ui.add(egui::Label::new(RichText::new(&profile.name).strong()).truncate());
                        if self.translator.online_connections.contains(&profile.id) {
                            pill(ui, "online", theme::OK);
                        }
                    }
                    1 => {
                        ui.add(egui::Label::new(mono(&profile.address)).truncate())
                            .on_hover_text(&profile.address);
                    }
                    2 => {
                        ui.add(egui::Label::new(&profile.model).truncate())
                            .on_hover_text(&profile.model);
                    }
                    3 => {
                        let privacy = profile.privacy();
                        let color = if privacy == Privacy::Internet {
                            WARN
                        } else {
                            theme::MUTED
                        };
                        pill(ui, privacy.label(), color);
                    }
                    4 => {
                        self.connection_pair_test(ui, &profile, &pair);
                    }
                    _ => {
                        let in_use =
                            matches!(config::translator(&self.cfg), Ok(Translator::Endpoint))
                                && active
                                    .as_ref()
                                    .is_some_and(|current| current.id == profile.id);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.push_id(&profile.id, |ui| {
                                ui.menu_button("⋯", |ui| {
                                    if ui.button("Copy address").clicked() {
                                        ui.ctx().copy_text(profile.address.clone());
                                        ui.close_menu();
                                    }
                                    if available(
                                        ui,
                                        self.busy_reason(),
                                        egui::Button::new("Edit connection"),
                                    )
                                    .clicked()
                                    {
                                        self.begin_connection(
                                            &profile.name,
                                            &profile.address,
                                            &profile.model,
                                        );
                                        self.translator.draft_connection = Some(profile.clone());
                                        self.refresh_models();
                                        self.translator.draft_price = profile
                                            .price_per_million
                                            .map_or_else(String::new, |price| price.to_string());
                                        ui.close_menu();
                                    }
                                });
                            });
                            if in_use {
                                pill(ui, "✓ in use", theme::OK);
                            } else if available(
                                ui,
                                profile
                                    .address
                                    .is_empty()
                                    .then_some("Add a connection with a server address.")
                                    .or_else(|| self.switch_reason()),
                                egui::Button::new("Use").min_size(egui::vec2(0.0, theme::TOUCH)),
                            )
                            .clicked()
                            {
                                self.use_connection(profile.id.clone(), profile.name.clone());
                            }
                        });
                    }
                });
            }
        });
        self.network_scan_results(ui);
        if self.translator.connecting {
            self.external_form(ui);
        }
    }

    fn start_pair_test(&mut self, connection: Connection, pair: LanguagePair) {
        let subject = if connection.id.is_empty() {
            &connection.address
        } else {
            &connection.id
        };
        let key = (subject.clone(), connection.model.clone(), pair.clone());
        let (send, receive) = channel();
        let cfg = self.cfg.clone();
        self.translator.pending_pair = Some(receive);
        self.spawn(JobKind::Probe, move |_, ctl, log| {
            let stats = runtime::test_connection_pair(&cfg, Some(&connection), &pair, &ctl, log)
                .map_err(|error| format!("{error:#}"))?;
            send.send((key, stats))
                .map_err(|_| "The pair test view was closed".to_owned())?;
            Ok(format!(
                "{} · {pair} · {}",
                connection.model,
                stats.rating()
            ))
        });
    }

    fn connection_pair_test(
        &mut self,
        ui: &mut egui::Ui,
        connection: &Connection,
        pair: &Result<LanguagePair, String>,
    ) {
        let reason = pair
            .as_ref()
            .err()
            .map(String::as_str)
            .or_else(|| {
                connection
                    .model
                    .trim()
                    .is_empty()
                    .then_some("Set a model for this connection first.")
            })
            .or_else(|| {
                connection
                    .address
                    .trim()
                    .is_empty()
                    .then_some("Set a server address first.")
            })
            .or_else(|| self.busy_reason());
        if let Ok(pair) = pair {
            if let Some(stats) =
                self.translator
                    .pair_result(&connection.id, &connection.model, pair)
            {
                rating_pill(ui, stats.rating()).on_hover_text(stats.rating_detail());
            }
        }
        if available(ui, reason, egui::Button::new("Test"))
            .on_hover_text("Translate synthetic lines for the chosen pair")
            .clicked()
        {
            if let Ok(pair) = pair {
                self.start_pair_test(connection.clone(), pair.clone());
            }
        }
    }

    fn local_pair_test(
        &mut self,
        ui: &mut egui::Ui,
        service: &LocalService,
        pair: &Result<LanguagePair, String>,
    ) {
        let reason = pair
            .as_ref()
            .err()
            .map(String::as_str)
            .or_else(|| {
                service
                    .models
                    .is_empty()
                    .then_some("Load a model in this service, then check again.")
            })
            .or_else(|| self.busy_reason());
        let mut test = None;
        if let Ok(pair) = pair {
            if let Some(model) = self
                .translator
                .latest_pair_tests
                .get(&(service.address.clone(), pair.clone()))
            {
                if let Some(stats) = self
                    .translator
                    .pair_result(&service.address, model, pair)
                    .filter(|_| service.models.contains(model))
                {
                    rating_pill(ui, stats.rating())
                        .on_hover_text(format!("{model}\n{}", stats.rating_detail()));
                }
            }
        }
        available_ui(ui, reason, |ui| {
            ui.menu_button("Test ▾", |ui| {
                for model in &service.models {
                    ui.horizontal(|ui| {
                        if let Ok(pair) = pair {
                            if let Some(stats) =
                                self.translator.pair_result(&service.address, model, pair)
                            {
                                rating_pill(ui, stats.rating())
                                    .on_hover_text(stats.rating_detail());
                            }
                            if ui.button(model).clicked() {
                                test = Some((model.clone(), pair.clone()));
                                ui.close_menu();
                            }
                        }
                    });
                }
            });
        });
        if let Some((model, pair)) = test {
            self.start_pair_test(
                Connection {
                    id: String::new(),
                    name: service.name.into(),
                    address: service.address.clone(),
                    model,
                    price_per_million: None,
                    has_key: false,
                },
                pair,
            );
        }
    }

    fn start_network_scan(&mut self, ctx: egui::Context) {
        let ctl = Ctl::default();
        self.translator.scan = Some(ctl.clone());
        self.translator.scan_results = None;
        self.translator.scan_error = None;
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let result = connections::scan_network(&ctl).map_err(|error| format!("{error:#}"));
            let _ = tx.send(Msg::NetworkScan(result, ctl.cancelled()));
            ctx.request_repaint();
        });
    }

    fn network_scan_results(&mut self, ui: &mut egui::Ui) {
        if let Some(ctl) = &self.translator.scan {
            let snapshot = ctl.snapshot();
            ui.ctx().request_repaint_after(Duration::from_millis(100));
            theme::card().show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.strong(if ctl.cancelled() {
                        "Cancelling network scan…"
                    } else {
                        "Scanning your network…"
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if available(
                            ui,
                            ctl.cancelled().then_some(
                                "The scan is stopping. Start another scan to cancel it.",
                            ),
                            egui::Button::new("Cancel"),
                        )
                        .clicked()
                        {
                            ctl.cancel_trigger()();
                        }
                    });
                });
                ui.add(
                    egui::ProgressBar::new(snapshot.done as f32 / snapshot.total.max(1) as f32)
                        .text(format!(
                            "{} of {} addresses and ports",
                            format_count(snapshot.done),
                            format_count(snapshot.total)
                        )),
                );
            });
        }
        if let Some(error) = &self.translator.scan_error {
            ui.colored_label(ERROR, error);
        }
        if let Some(results) = self.translator.scan_results.clone() {
            theme::card().show(ui, |ui| {
                ui.strong("Services found on your network");
                if results.is_empty() {
                    ui.label(dim("No AI services answered."));
                }
                for service in results {
                    ui.horizontal(|ui| {
                        ui.strong(service.name);
                        ui.label(mono(&service.address));
                        pill(ui, "your network", theme::MUTED);
                        if ui.button("Add connection").clicked() {
                            self.begin_connection(
                                service.name,
                                &service.address,
                                service.models.first().map_or("", String::as_str),
                            );
                            self.refresh_models();
                        }
                    });
                }
            });
        }
    }

    fn begin_connection(&mut self, name: &str, address: &str, model: &str) {
        self.translator.connecting = true;
        self.translator.draft_name = name.into();
        self.translator.draft_price.clear();
        self.translator.draft_connection = None;
        self.model_list_error = None;
        self.model_list_request += 1;
        self.model_list_pending = false;
        self.api_url = address.into();
        self.api_key.clear();
        self.model = model.into();
        self.model_filter.clear();
    }

    pub(super) fn draft_endpoint_settings(&self) -> Result<config::Settings, String> {
        let address = settings::validated_endpoint(self.api_url.trim())?;
        let base = provider::normalize_base(&address);
        let mut cfg = self.cfg.clone();
        let active = config::active_connection(&cfg).map_err(|error| error.to_string())?;
        let draft = self
            .translator
            .draft_connection
            .as_ref()
            .filter(|profile| provider::normalize_base(&profile.address) == base);
        let use_config_key =
            provider::normalize_base(cfg.connection.api_url.as_deref().unwrap_or("")) == base
                && active.as_ref().map(|profile| &profile.id) == draft.map(|profile| &profile.id);
        if !use_config_key {
            cfg.connection.api_key = None;
        }
        if !self.api_key.trim().is_empty() {
            cfg.connection.api_key = Some(self.api_key.trim().to_owned());
        }
        cfg.connection.active_connection = draft.map(|profile| profile.id.clone());
        cfg.connection.api_url = Some(base);
        cfg.connection.model = Some(self.model.trim().to_owned());
        Ok(cfg)
    }

    pub(super) fn external_form(&mut self, ui: &mut egui::Ui) {
        theme::card().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(if self.translator.draft_connection.is_some() {
                        "Edit connection"
                    } else {
                        "Add connection"
                    })
                    .strong(),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(dim("Any OpenAI-compatible server"));
                });
            });
            available_ui(ui, self.busy_reason(), |ui| {
                egui::Grid::new("external_fields")
                    .num_columns(2)
                    .spacing([16.0, 10.0])
                    .show(ui, |ui| {
                        ui.label(dim("Name"));
                        entry_field(ui, &mut self.translator.draft_name, "e.g. My server", 480.0);
                        ui.end_row();
                        ui.label(dim("Address"));
                        if entry_field(
                            ui,
                            &mut self.api_url,
                            "https://api.example.com or http://192.168.1.50:8080",
                            480.0,
                        )
                        .changed()
                        {
                            self.api_key.clear();
                            self.model_list_request += 1;
                            self.model_list_pending = false;
                        }
                        ui.end_row();
                        ui.label(dim("API key"));
                        ui.add(
                            egui::TextEdit::singleline(&mut self.api_key)
                                .password(true)
                                .hint_text("optional")
                                .desired_width(480.0)
                                .min_size(egui::vec2(0.0, theme::TOUCH)),
                        );
                        ui.end_row();
                        ui.label(dim("Model"));
                        let base = provider::normalize_base(&self.api_url);
                        let (served, verdicts) = if self.models_at == base {
                            (&self.models[..], provider::thinking_verdicts(&base))
                        } else {
                            (&[][..], Vec::new())
                        };
                        let rows = model_menu(&self.model, served, &verdicts);
                        let list_clicked = ui
                            .horizontal(|ui| {
                                model_combo(ui, &mut self.model, &mut self.model_filter, &rows);
                                available(
                                    ui,
                                    if base.is_empty() {
                                        Some("Enter a server address first.")
                                    } else {
                                        self.model_list_pending
                                            .then_some("Wait for the current model listing.")
                                    },
                                    egui::Button::new(if self.model_list_pending {
                                        "Listing models…"
                                    } else {
                                        "List models"
                                    }),
                                )
                                .clicked()
                            })
                            .inner;
                        ui.end_row();
                        if !self.model.trim().is_empty()
                            && !served.is_empty()
                            && !served.iter().any(|model| model.id == self.model.trim())
                        {
                            ui.label("");
                            ui.colored_label(WARN, unlisted_model_note(self.model.trim(), &base));
                            ui.end_row();
                        }
                        if list_clicked {
                            self.refresh_models();
                        }
                        ui.label(dim("USD per million tokens"));
                        entry_field(ui, &mut self.translator.draft_price, "optional", 160.0);
                        ui.end_row();
                    });
                ui.horizontal_wrapped(|ui| {
                    if available(
                        ui,
                        self.api_url
                            .trim()
                            .is_empty()
                            .then_some("Enter a server address first.")
                            .or_else(|| {
                                self.translator
                                    .draft_name
                                    .trim()
                                    .is_empty()
                                    .then_some("Enter a name for the connection.")
                            }),
                        primary_button("Test and save"),
                    )
                    .clicked()
                    {
                        self.test_and_save();
                    }
                    if ui.button("Cancel").clicked() {
                        self.translator.connecting = false;
                        self.api_key.clear();
                        self.model_list_error = None;
                        self.model_list_request += 1;
                        self.model_list_pending = false;
                    }
                    if !self.api_url.trim().is_empty()
                        && Privacy::for_address(&self.api_url) == Privacy::Internet
                    {
                        pill(
                            ui,
                            "⚠ Internet address: game text will be sent to this service",
                            WARN,
                        );
                    }
                });
            });
        });
    }

    /// Make a saved connection the translator. A running Translate or Auto
    /// fix takes it between batches, so it is chosen without waiting.
    fn use_connection(&mut self, id: String, name: String) {
        let select = move || config::select_connection(&id).map_err(|error| format!("{error:#}"));
        if self.busy() && self.switch_reason().is_none() {
            let tx = self.tx.clone();
            std::thread::spawn(move || {
                let message = match select() {
                    Ok(changes) => Msg::ConnectionSelected(changes),
                    Err(error) => Msg::Line(format!("Could not use {name}: {error}")),
                };
                let _ = tx.send(message);
            });
            return;
        }
        self.spawn(JobKind::Probe, move |tx, _, _| {
            let changes = select()?;
            let _ = tx.send(Msg::ConnectionSelected(changes));
            Ok(format!("Using {name}"))
        });
    }

    pub(super) fn test_and_save(&mut self) {
        let cfg = match self.draft_endpoint_settings() {
            Ok(cfg) => cfg,
            Err(error) => {
                self.settings_error = Some(error);
                return;
            }
        };
        let base = cfg.connection.api_url.clone().unwrap_or_default();
        if base.is_empty() {
            return;
        }
        let price = self.translator.draft_price.trim();
        let price_per_million = if price.is_empty() {
            None
        } else if let Some(price) = price
            .parse::<f64>()
            .ok()
            .filter(|price| price.is_finite() && *price >= 0.0)
        {
            Some(price)
        } else {
            self.settings_error =
                Some("Enter a finite, non-negative price per million tokens.".into());
            return;
        };
        let name = self.translator.draft_name.trim().to_owned();
        // The typed key stays in the form until the connection is saved.
        let explicit_key = !self.api_key.trim().is_empty();
        let model = self.model.trim().to_owned();
        let saved_id = cfg.connection.active_connection.clone();
        self.settings_error = None;
        self.model_list_error = None;
        self.spawn(JobKind::Probe, move |tx, _, _| {
            let key = config::endpoint_key(&cfg).map_err(|error| error.to_string())?;
            let model = provider::test_connection(&base, &model, &key)
                .map_err(|error| format!("{error:#}"))?;
            let key_to_store = if saved_id.is_some() && !explicit_key {
                ""
            } else {
                &key
            };
            let profile = Connection {
                id: saved_id.unwrap_or_else(|| config::connection_id(&name, &base, &model)),
                name,
                address: base,
                model: model.clone(),
                price_per_million,
                has_key: !key.is_empty(),
            };
            let changes = config::save_connection(profile, key_to_store)
                .map_err(|error| format!("{error:#}"))?;
            let _ = tx.send(Msg::ConnectionSaved(changes));
            Ok(format!("{model} answered the connection test"))
        });
    }
}

fn service_models(ui: &mut egui::Ui, models: &[String]) {
    if models.is_empty() {
        ui.label(dim("No models listed"));
    }
    for model in models.iter().take(2) {
        let short: String = model.chars().take(22).collect();
        pill(ui, &short, theme::MUTED).on_hover_text(model);
    }
    if models.len() > 2 {
        pill(ui, &format!("+{}", models.len() - 2), theme::MUTED);
    }
}

impl SourceTab {
    fn label(self) -> &'static str {
        match self {
            Self::SelfHost => "Self Host",
            Self::Local => "Local",
            Self::External => "External",
        }
    }
}

pub(super) fn primary_button(label: &str) -> egui::Button<'_> {
    egui::Button::new(RichText::new(label).color(theme::BACKGROUND).strong())
        .fill(ACCENT)
        .min_size(egui::vec2(0.0, theme::TOUCH))
}

fn tab_button(ui: &mut egui::Ui, tab: SourceTab, label: String, selected: &mut SourceTab) {
    let response = ui.add(
        egui::Button::new(RichText::new(label).strong())
            .frame(false)
            .min_size(egui::vec2(94.0, 36.0)),
    );
    if response.clicked() {
        *selected = tab;
    }
    if *selected == tab {
        ui.painter().hline(
            response.rect.x_range(),
            response.rect.bottom(),
            (2.0, ACCENT),
        );
    }
}

fn thinking_menu(
    ui: &mut egui::Ui,
    cfg: &Settings,
    support: ThinkingSupport,
    busy: Option<&str>,
) -> Option<&'static str> {
    const LEVELS: &[(&str, &str)] = &[
        ("off", "Off"),
        ("low", "Low"),
        ("medium", "Medium"),
        ("high", "High"),
        ("xhigh", "Extra high"),
    ];
    const SWITCH: &[(&str, &str)] = &[("off", "Off"), ("on", "On")];
    let level = if cfg.translation.no_thinking == Some(true) {
        "off"
    } else {
        config::thinking_level(cfg)
    };
    let (current, options) = match support {
        ThinkingSupport::None => return None,
        ThinkingSupport::OnOff => (if level == "off" { "off" } else { "on" }, SWITCH),
        ThinkingSupport::Levels => (level, LEVELS),
    };
    let label = match current {
        "minimal" => "Minimal",
        "max" => "Max",
        _ => options.iter().find(|(value, _)| *value == current)?.1,
    };
    available_ui(ui, busy, |ui| {
        ui.allocate_ui_with_layout(
            egui::vec2(190.0, theme::TOUCH),
            Layout::left_to_right(Align::Center),
            |ui| {
                let label_id = ui.label(dim("Thinking")).id;
                let combo = egui::ComboBox::from_id_salt("translator_thinking")
                    .width(116.0)
                    .selected_text(label)
                    .show_ui(ui, |ui| {
                        let mut choice = None;
                        for &(value, label) in options {
                            if ui.selectable_label(current == value, label).clicked()
                                && current != value
                            {
                                choice = Some(value);
                            }
                        }
                        choice
                    });
                combo.response.labelled_by(label_id);
                combo.inner.flatten()
            },
        )
        .inner
    })
    .inner
}

fn pill(ui: &mut egui::Ui, label: &str, color: Color32) -> egui::Response {
    egui::Frame::new()
        .fill(theme::POPUP_FILL)
        .corner_radius(5)
        .inner_margin(egui::Margin::symmetric(7, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(label).color(color).size(12.0))
        })
        .response
}

pub(super) fn file_size(bytes: u64) -> String {
    if bytes < 1_000_000_000 {
        format!("{:.1} MB", bytes as f64 / 1_000_000.0)
    } else {
        format!("{:.2} GB", bytes as f64 / 1_000_000_000.0)
    }
}

fn memory(bytes: Option<u64>) -> String {
    bytes.map_or("unknown".into(), |b| {
        format!("{:.0} GiB", b as f64 / (1u64 << 30) as f64)
    })
}

fn table_row<const N: usize>(
    ui: &mut egui::Ui,
    width: f32,
    columns: [f32; N],
    height: f32,
    mut cell: impl FnMut(usize, &mut egui::Ui),
) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        for (column, fraction) in columns.into_iter().enumerate() {
            ui.allocate_ui_with_layout(
                egui::vec2(width * fraction, height),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.set_min_size(egui::vec2(width * fraction, height));
                    ui.set_max_width(width * fraction);
                    ui.spacing_mut().item_spacing.x = 6.0;
                    cell(column, ui);
                },
            );
        }
    });
}

fn compact_pill(ui: &mut egui::Ui, label: &str, color: Color32) -> egui::Response {
    let text = egui::WidgetText::from(RichText::new(label).size(12.0));
    let galley = text.into_galley(
        ui,
        Some(egui::TextWrapMode::Extend),
        f32::INFINITY,
        egui::TextStyle::Small,
    );
    let (rect, response) =
        ui.allocate_exact_size(galley.size() + egui::vec2(14.0, 4.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, 5, theme::POPUP_FILL);
    ui.painter()
        .galley(rect.center() - galley.size() / 2.0, galley, color);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, label));
    response
}

fn rating_pill(ui: &mut egui::Ui, rating: PairRating) -> egui::Response {
    let color = match rating {
        PairRating::Good => theme::OK,
        PairRating::Ok => theme::MUTED,
        PairRating::Poor => ERROR,
    };
    compact_pill(ui, &rating.to_string(), color)
}

fn metric_meter(ui: &mut egui::Ui, filled: usize, label: &str, description: &str) {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(53.0, 16.0), egui::Sense::hover());
    for segment in 0..5 {
        let start = egui::pos2(rect.left() + segment as f32 * 11.0, rect.center().y - 3.0);
        let color = if segment < filled {
            ACCENT
        } else {
            theme::POPUP_FILL
        };
        ui.painter().rect_filled(
            egui::Rect::from_min_size(start, egui::vec2(9.0, 6.0)),
            2,
            color,
        );
    }
    response
        .union(ui.label(dim(label)))
        .on_hover_text(description);
}

fn default_pair_source(entries: &[Entry], configured: &str) -> String {
    let mut counts = std::collections::BTreeMap::new();
    for entry in entries.iter().filter(|entry| entry.supported) {
        if let Some(source) = &entry.source {
            let key = crate::lang::canonical_lang_key(source);
            counts.entry(key).or_insert((0, source.as_str())).0 += 1;
        }
    }
    counts
        .into_values()
        .max_by_key(|(count, _)| *count)
        .map(|(_, source)| source)
        .or_else(|| (!configured.eq_ignore_ascii_case("auto")).then_some(configured))
        .unwrap_or_default()
        .to_owned()
}

impl App {
    /// The licence confirmation a download waits for, in the style of the
    /// other confirmations: the licence, its conditions and link, then
    /// Cancel or accept and download.
    pub(super) fn licence_overlay(&mut self, ctx: &egui::Context) {
        let Some(request) = self.licence_prompt else {
            return;
        };
        let model = request.model;
        egui::Modal::new(egui::Id::new("licence_confirm")).show(ctx, |ui| {
            ui.heading(format!("Accept the licence for {}?", model.display_name));
            ui.set_max_width(510.0);
            licence_notice(ui, &model.licence);
            ui.add(egui::Label::new(dim(&model.licence.reason)).wrap());
            ui.add(
                egui::Label::new(dim(
                    "RPGT remembers your answer and asks again only if these conditions change.",
                ))
                .wrap(),
            );
            if let Some(error) = &self.settings_error {
                ui.colored_label(ERROR, error);
            }
            ui.horizontal(|ui| {
                if ui.button("Cancel").clicked() {
                    self.licence_prompt = None;
                }
                if available(
                    ui,
                    self.busy_reason(),
                    egui::Button::new("Accept and download"),
                )
                .clicked()
                {
                    self.accept_licence();
                }
            });
        });
    }

    /// Record the waiting download's licence as accepted, then download.
    pub(super) fn accept_licence(&mut self) {
        let Some(request) = self.licence_prompt else {
            return;
        };
        let accepted = config::with_accepted_licence(&self.cfg, &request.model.licence);
        if self.set_setting(config::ACCEPTED_LICENCES_KEY, accepted) {
            self.licence_prompt = None;
            self.request_model_download(request);
        }
    }
}

/// The model's licence with the download, with a link when it has one.
fn licence_notice(ui: &mut egui::Ui, licence: &runtime::Licence) {
    ui.horizontal_wrapped(|ui| {
        let mut text = format!("Licence: {}", licence.id);
        if let Some(terms) = &licence.terms {
            text.push_str(" · ");
            text.push_str(terms);
        }
        ui.label(dim(&text));
        if let Some(url) = &licence.url {
            ui.hyperlink_to("Licence terms", url);
        }
    });
}

fn can_download(entry: &CatalogueEntry, hardware: &Hardware, cpu_only: bool) -> bool {
    entry.match_hardware(hardware, cpu_only).fit != Fit::WontFit
}

fn download_progress(ctl: &Ctl, progress: runtime::DownloadProgress) -> ControlFlow<()> {
    ctl.set_progress(
        usize::try_from(progress.received).unwrap_or(usize::MAX),
        usize::try_from(progress.total).unwrap_or(usize::MAX),
    );
    if ctl.cancelled() {
        ControlFlow::Break(())
    } else {
        ControlFlow::Continue(())
    }
}

/// The strip's help line: the selected model does all the work.
const ONE_MODEL: &str = "This model does everything: Translate, Auto fix and the editor's \
                         Improve. Switch at any time, even while translating.";

const ONE_MODEL_DETAIL: &str = "Translate asks every line with this model, and asks the lines \
it couldn't do again on the next run. Auto fix and the editor's Improve and judge use it too.\n\
Choosing another model while Translate runs lets the lines being asked finish, then the rest \
go to the new model. Lines already translated are not asked again.";

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn thinking_test_home(test: &str) -> bool {
        const CHILD: &str = "RPGMRT_GUI_THINKING_SUBPROCESS";
        if std::env::var_os(CHILD).is_some() {
            return true;
        }
        let home = crate::test_home::TestHome::new();
        let (_, module) = module_path!().split_once("::").unwrap();
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", &format!("{module}::{test}")])
            .env(CHILD, "1")
            .env("RPGMRT_HOME", home.path())
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stdout)
        );
        false
    }

    fn thinking_test_app(model: &str) -> App {
        let mut app = App::default();
        app.cfg
            .insert(TRANSLATOR_KEY.into(), Translator::Endpoint.setting());
        app.cfg
            .insert("api_url".into(), "http://fixture.invalid".into());
        app.cfg.insert("model".into(), model.into());
        app.translator.tested = true;
        app
    }

    fn save_thinking_fixture(app: &App, knob: Option<Value>) {
        let mut profile = provider::Profile {
            base: app.cfg.connection.api_url.clone().unwrap(),
            model: app.cfg.connection.model.clone().unwrap(),
            think_knob: knob,
            ..Default::default()
        };
        let version = profile.to_value()["verdict_version"].clone();
        profile.verified.insert("reason_probe".into(), version);
        provider::store_profile(&profile);
    }

    fn draw_thinking_strip(
        ctx: &egui::Context,
        app: &mut App,
        events: Vec<egui::Event>,
    ) -> Vec<(String, egui::Rect)> {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                super::super::window_state::MIN_SIZE,
            )),
            events,
            ..Default::default()
        };
        ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.in_use_strip(ui));
        })
        .shapes
        .into_iter()
        .filter_map(|shape| match shape.shape {
            egui::Shape::Text(text) => Some((
                text.galley.text().to_owned(),
                egui::Rect::from_min_size(text.pos, text.galley.size()),
            )),
            _ => None,
        })
        .collect()
    }

    fn thinking_text(painted: &[(String, egui::Rect)], label: &str) -> egui::Rect {
        painted
            .iter()
            .find(|(text, _)| text == label)
            .unwrap_or_else(|| panic!("missing {label} in {painted:?}"))
            .1
    }

    fn click_thinking_text(ctx: &egui::Context, app: &mut App, position: egui::Pos2) {
        for pressed in [true, false] {
            draw_thinking_strip(
                ctx,
                app,
                vec![
                    egui::Event::PointerMoved(position),
                    egui::Event::PointerButton {
                        pos: position,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
            );
        }
    }

    #[test]
    fn thinking_menu_draws_levels_a_switch_or_nothing() {
        if !thinking_test_home("thinking_menu_draws_levels_a_switch_or_nothing") {
            return;
        }
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let model = "Example model ".repeat(20);
        let mut app = thinking_test_app(model.trim_end());
        let has_menu = |app: &mut App| {
            draw_thinking_strip(&ctx, app, vec![])
                .iter()
                .any(|(text, _)| text == "Thinking")
        };
        assert!(!has_menu(&mut app));
        save_thinking_fixture(&app, None);
        assert!(!has_menu(&mut app));

        save_thinking_fixture(&app, Some(json!({"reasoning_effort": "none"})));
        for (effort, label) in [("minimal", "Minimal"), ("max", "Max")] {
            app.cfg.translation.thinking_effort = Some(effort.into());
            let strip = draw_thinking_strip(&ctx, &mut app, vec![]);
            let menu = thinking_text(&strip, "Thinking");
            let selected = thinking_text(&strip, label);
            let status = thinking_text(&strip, "Ready");
            let test = thinking_text(&strip, "Test");
            assert!(
                menu.right() < selected.left() && selected.right() < status.left(),
                "{strip:?}"
            );
            assert!(
                status.right() < test.left()
                    && test.right() < super::super::window_state::MIN_SIZE.x
            );
            assert!((test.center().y - menu.center().y).abs() < 5.0);
            assert!(test.bottom() < 60.0);
            assert_eq!(app.cfg.translation.thinking_effort.as_deref(), Some(effort));
        }
        let strip = draw_thinking_strip(&ctx, &mut app, vec![]);
        click_thinking_text(&ctx, &mut app, thinking_text(&strip, "Max").center());
        let popup = draw_thinking_strip(&ctx, &mut app, vec![]);
        for level in ["Off", "Low", "Medium", "High", "Extra high"] {
            thinking_text(&popup, level);
        }

        let switch_ctx = egui::Context::default();
        theme::install(&switch_ctx);
        save_thinking_fixture(&app, Some(json!({"think": false})));
        let strip = draw_thinking_strip(&switch_ctx, &mut app, vec![]);
        click_thinking_text(&switch_ctx, &mut app, thinking_text(&strip, "On").center());
        let popup = draw_thinking_strip(&switch_ctx, &mut app, vec![]);
        thinking_text(&popup, "Off");
        assert!(!popup.iter().any(|(text, _)| text == "Low"));

        app.job = Some(JobKind::Probe);
        let busy_ctx = egui::Context::default();
        theme::install(&busy_ctx);
        let strip = draw_thinking_strip(&busy_ctx, &mut app, vec![]);
        click_thinking_text(&busy_ctx, &mut app, thinking_text(&strip, "On").center());
        let strip = draw_thinking_strip(&busy_ctx, &mut app, vec![]);
        assert!(!strip.iter().any(|(text, _)| text == "Off"));
        app.job = None;

        app.cfg.insert("model".into(), "index-translate-9b".into());
        save_thinking_fixture(&app, Some(json!({"reasoning_effort": "none"})));
        assert!(!has_menu(&mut app));
        app.cfg.insert(
            TRANSLATOR_KEY.into(),
            Translator::Managed("index-translate-9b").setting(),
        );
        assert!(!has_menu(&mut app));
    }

    #[test]
    fn thinking_menu_saves_the_choice_and_keeps_a_switch_level() {
        if !thinking_test_home("thinking_menu_saves_the_choice_and_keeps_a_switch_level") {
            return;
        }
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let mut app = thinking_test_app("fixture-model");
        app.cfg.translation.no_thinking = Some(true);
        app.cfg.translation.thinking_effort = Some("max".into());
        save_thinking_fixture(&app, Some(json!({"reasoning_effort": "none"})));
        let strip = draw_thinking_strip(&ctx, &mut app, vec![]);
        click_thinking_text(&ctx, &mut app, thinking_text(&strip, "Off").center());
        let popup = draw_thinking_strip(&ctx, &mut app, vec![]);
        click_thinking_text(&ctx, &mut app, thinking_text(&popup, "High").center());
        let saved = config::try_load_config().unwrap();
        assert_eq!(saved.translation.no_thinking, Some(false));
        assert_eq!(saved.translation.thinking_effort.as_deref(), Some("high"));

        app.save_thinking_choice("off");
        assert_eq!(
            config::try_load_config().unwrap().translation.no_thinking,
            Some(true)
        );
        app.save_thinking_choice("on");
        let saved = config::try_load_config().unwrap();
        assert_eq!(saved.translation.no_thinking, Some(false));
        assert_eq!(saved.translation.thinking_effort.as_deref(), Some("high"));

        app.cfg.translation.thinking_effort = Some("off".into());
        app.save_thinking_choice("on");
        let saved = config::try_load_config().unwrap();
        assert_eq!(
            saved.translation.thinking_effort.as_deref(),
            Some(config::DEFAULT_THINKING_EFFORT)
        );
    }

    #[test]
    fn default_pair_uses_the_most_common_known_source_and_counts_aliases_together() {
        let entry = |source: Option<&str>, supported| Entry {
            path: PathBuf::from("synthetic"),
            name: String::new(),
            engine: crate::engine::EngineKind::Unknown,
            title: String::new(),
            progress: None,
            source: source.map(str::to_owned),
            target: "English".into(),
            supported,
            note: String::new(),
            status: library::Status::NeedTranslate,
            copy: None,
            is_copy: false,
            started: false,
            last_started: None,
            package_nw: false,
            native_linux: false,
            il2cpp: false,
        };
        let entries = [
            entry(Some("ja"), true),
            entry(Some("日本語"), true),
            entry(Some("Korean"), true),
            entry(Some("Korean"), false),
            entry(None, true),
        ];
        assert_eq!(
            crate::lang::canonical_lang_key(&default_pair_source(&entries, "French")),
            "japanese"
        );
        assert_eq!(default_pair_source(&[], "French"), "French");
        assert_eq!(default_pair_source(&[], "auto"), "");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn test_active_accepts_a_ready_pipe_sidecar() {
        use std::os::unix::fs::PermissionsExt;

        let home = crate::test_home::TestHome::new();
        let script = home.path().join("sidecar");
        std::fs::write(&script, "#!/bin/bash\nprintf RCT1\nIFS= read -r command\n").unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)).unwrap();
        let id = "quickmt-ja-en-v2";
        let mut app = App::default();
        let hardware = Arc::new(Hardware::default());
        app.cfg.insert(
            config::TRANSLATOR_KEY.into(),
            Translator::Managed(id).setting(),
        );
        app.translator.hardware = Some(hardware.clone());
        let session = runtime::ManagedSession::with_fake_server(script);
        session
            .ensure(home.path(), id, &hardware, app.cpu_only(), |_| {
                ControlFlow::Continue(())
            })
            .unwrap();
        app.translator.session = Arc::new(session);
        app.test_active();
        let ctx = egui::Context::default();
        let started = Instant::now();
        while app.job.is_some() && started.elapsed() < Duration::from_secs(5) {
            app.pump(&ctx);
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(app.translator.tested, "{:?}", app.settings_error);
    }

    #[test]
    fn a_model_that_cannot_fit_disables_download() {
        let model = runtime::catalogue_model("gemma-4-12b").unwrap();
        let hardware = Hardware::preview("cpu");
        assert!(!can_download(model, &hardware, false));
        let mut app = App::default();
        app.translator.hardware = Some(hardware.into());
        app.download_model(model);
        assert!(app.job.is_none());
        assert!(app.translator.download.is_none());
        assert!(can_download(model, &Hardware::preview("laptop"), false));
    }

    #[test]
    fn self_host_draws_the_selected_pairs_in_quality_order_and_puts_unrunnable_models_last() {
        let ctx = egui::Context::default();
        let mut app = App::default();
        // A replaced model is listed only where its download is complete.
        let store = DownloadStore::new(config::app_dir());
        let entries: Vec<_> = runtime::catalogue_models()
            .unwrap()
            .filter(|entry| store.offered(entry))
            .map(|entry| entry.display_name.as_str())
            .collect();
        let mut draw = |source: &str, target: &str, hardware: Hardware| {
            app.translator.pair_source = Some(source.into());
            app.translator.pair_target = Some(target.into());
            app.translator.hardware = Some(Arc::new(hardware));
            app.translator.speed_data = Some((
                Instant::now(),
                Resources {
                    free_vram_bytes: Some(15 << 30),
                    free_ram_bytes: Some(64 << 30),
                    cpu_cores: 16,
                },
                Ok(History::default()),
            ));
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1280.0, 800.0),
                )),
                ..Default::default()
            };
            let out = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| app.self_host(ui));
            });
            out.shapes
                .into_iter()
                .filter_map(|shape| {
                    let egui::Shape::Text(text) = shape.shape else {
                        return None;
                    };
                    entries
                        .contains(&text.galley.text())
                        .then(|| text.galley.text().to_owned())
                })
                .collect::<Vec<_>>()
        };
        // A pair-specific model stays listed for other pairs, last.
        let japanese = draw("Japanese", "English", Hardware::preview("desktop"));
        let french = draw("English", "French", Hardware::preview("desktop"));
        assert_eq!(japanese.len(), entries.len(), "{japanese:?}");
        assert_eq!(french.len(), entries.len(), "{french:?}");
        let restricted: Vec<_> = runtime::catalogue_models()
            .unwrap()
            .filter(|entry| {
                !runtime::prompt_profile(&entry.prompt_profile)
                    .unwrap()
                    .directions
                    .is_empty()
            })
            .map(|entry| entry.display_name.clone())
            .collect();
        assert!(!restricted.is_empty());
        assert!(french[french.len() - restricted.len()..]
            .iter()
            .all(|name| restricted.contains(name)));
        assert_ne!(japanese, french);
        let index =
            |rows: &[String], name: &str| rows.iter().position(|entry| entry == name).unwrap();
        assert!(index(&japanese, "Index-Translate 9B") < index(&japanese, "Index-Translate 2B"));
        assert!(index(&japanese, "Index-Translate 9B") < index(&japanese, "Hunyuan Hy-MT3 1.8B"));
        assert!(index(&french, "Hunyuan Hy-MT3 1.8B") < index(&french, "Index-Translate 2B"));

        let mut low = Hardware::preview("cpu");
        low.ram_bytes = Some(6 << 30);
        let constrained = draw("Japanese", "English", low);
        assert!(
            index(&constrained, "Index-Translate 2B") < index(&constrained, "Index-Translate 9B")
        );
    }

    #[test]
    fn a_pair_specific_model_is_listed_disabled_for_another_pair_and_warned_in_use() {
        let ctx = egui::Context::default();
        let mut app = App::default();
        app.translator.hardware = Some(Arc::new(Hardware::preview("desktop")));
        app.translator.speed_data = Some((
            Instant::now(),
            Resources {
                free_vram_bytes: Some(15 << 30),
                free_ram_bytes: Some(64 << 30),
                cpu_cores: 16,
            },
            Ok(History::default()),
        ));
        let plamo = runtime::catalogue_model("plamo-3-translate-0-8b").unwrap();
        let hy = runtime::catalogue_model("hunyuan-hy-mt3-1-8b").unwrap();
        app.cfg.insert(
            TRANSLATOR_KEY.into(),
            Translator::Managed(&plamo.id).setting(),
        );
        // Downloaded, so the rows offer Use; Hy-MT3 too, for an enabled Use.
        app.translator.preview_downloaded = Some(&plamo.id);
        let input = || egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 2000.0),
            )),
            ..Default::default()
        };
        // (text, row y, colours) of every painted text. A disabled widget
        // is painted faded, so its colours differ from an enabled button's.
        type Painted = (String, f32, String);
        let draw = |app: &mut App, target: &str| -> Vec<Painted> {
            app.translator.pair_source = Some("Japanese".into());
            app.translator.pair_target = Some(target.into());
            let out = ctx.run(input(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    app.in_use_strip(ui);
                    app.self_host(ui);
                });
            });
            out.shapes
                .into_iter()
                .filter_map(|shape| match shape.shape {
                    egui::Shape::Text(text) => Some((
                        text.galley.text().to_owned(),
                        text.pos.y,
                        format!(
                            "{:?} {:?} {:?} {}",
                            text.fallback_color,
                            text.override_text_color,
                            text.galley
                                .job
                                .sections
                                .iter()
                                .map(|section| section.format.color)
                                .collect::<Vec<_>>(),
                            text.opacity_factor
                        ),
                    )),
                    _ => None,
                })
                .collect()
        };
        let row_of = |texts: &[Painted], name: &str| {
            // The last match: the in-use strip above the table names it too.
            let y = texts
                .iter()
                .rev()
                .find(|(text, ..)| text == name)
                .unwrap()
                .1;
            texts
                .iter()
                .filter(|(_, row, _)| (row - y).abs() < 20.0)
                .cloned()
                .collect::<Vec<_>>()
        };
        // The row's Download or Use button, whichever this PC's files offer.
        let paint = |row: &[Painted], label: &str| {
            row.iter()
                .find(|(text, ..)| {
                    text == label || (label == "action" && (text == "Download" || text == "Use"))
                })
                .map(|(.., colours)| colours.clone())
                .unwrap_or_else(|| panic!("{label} missing from {row:?}"))
        };

        let french = draw(&mut app, "French");
        let all: Vec<_> = french.iter().map(|(text, ..)| text.as_str()).collect();
        assert!(
            all.iter().any(|text| text
                .contains("This model translates only Japanese → English, not Japanese → French")),
            "{all:?}"
        );
        // Hy-MT3 translates any pair: its button is the enabled reference.
        let enabled = paint(&row_of(&french, &hy.display_name), "action");
        let plamo_row = row_of(&french, &plamo.display_name);
        assert!(
            plamo_row.iter().any(|(text, ..)| text == "Other pair"),
            "{plamo_row:?}"
        );
        // The 2B's Download (or Use) is disabled.
        let other = runtime::catalogue_model("plamo-3-translate-2b").unwrap();
        let other_row = row_of(&french, &other.display_name);
        assert!(other_row.iter().any(|(text, ..)| text == "Other pair"));
        assert_ne!(paint(&other_row, "action"), enabled, "{other_row:?}");

        // Another model in use, the 0.8B downloaded: its Use is disabled.
        app.cfg
            .insert(TRANSLATOR_KEY.into(), Translator::Managed(&hy.id).setting());
        let french = draw(&mut app, "French");
        assert_ne!(paint(&row_of(&french, &plamo.display_name), "Use"), enabled);
        assert!(!french
            .iter()
            .any(|(text, ..)| text.contains("translates only")));

        // Its own pair: enabled, no warning.
        let english = draw(&mut app, "English");
        let plamo_row = row_of(&english, &plamo.display_name);
        assert_eq!(paint(&plamo_row, "Use"), enabled, "{plamo_row:?}");
        assert!(!plamo_row.iter().any(|(text, ..)| text == "Other pair"));
    }

    #[test]
    fn self_host_draws_one_speed_value_per_runnable_model() {
        let ctx = egui::Context::default();
        let mut app = App::default();
        let hardware = Hardware::preview("desktop");
        let model = runtime::catalogue_model("index-translate-9b").unwrap();
        let history = serde_json::from_value(serde_json::json!({
            "version": 1,
            "measurements": [{
                "identity": {
                    "model": model.id, "sha256": model.download.sha256,
                    "backend": "CUDA", "processor": hardware.gpus[0].name,
                    "device_id": hardware.gpus[0].identity(),
                },
                "lines_per_minute": 380.0,
            }],
        }))
        .unwrap();
        let store = DownloadStore::new(config::app_dir());
        let models = runtime::catalogue_models()
            .unwrap()
            .filter(|model| {
                store.offered(model) && model.match_hardware(&hardware, false).fit != Fit::WontFit
            })
            .count();
        app.translator.hardware = Some(hardware.into());
        app.translator.pair_source = Some("Japanese".into());
        app.translator.pair_target = Some("English".into());
        app.translator.speed_data = Some((
            Instant::now(),
            Resources {
                free_vram_bytes: Some(15 << 30),
                free_ram_bytes: Some(64 << 30),
                cpu_cores: 16,
            },
            Ok(history),
        ));
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 800.0),
            )),
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.self_host(ui));
        });
        let labels: Vec<_> = out
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Text(text) => Some(text.galley.text()),
                _ => None,
            })
            .collect();
        let speeds: Vec<_> = labels
            .iter()
            .copied()
            .filter(|label| label.ends_with("/min"))
            .collect();
        assert_eq!(speeds.len(), models, "{labels:?}");
        assert_eq!(
            speeds
                .into_iter()
                .filter(|label| !label.starts_with('~'))
                .collect::<Vec<_>>(),
            ["380/min"]
        );
        assert!(labels.iter().all(|label| !label.contains("estimate")
            && !label.contains("Speed compared with")
            && !label.contains('×')));
    }
}
