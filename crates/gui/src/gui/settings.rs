use super::theme::{self, ACCENT, ERROR, TOUCH};
use super::*;
use crate::engine::unity::IL2CPP_KEY;

pub(super) const NO_GAME_GPU: &str = "No GPU could be identified. Connect a GPU and restart RPGT.";
const WINDOWS_GPU_REASON: &str = "RPGT cannot choose the GPU for native Windows games. Choose a GPU for the game in Windows Graphics settings.";

fn game_gpu_disabled_reason(detected: bool, has_gpu: bool) -> Option<&'static str> {
    if cfg!(target_os = "windows") {
        Some(WINDOWS_GPU_REASON)
    } else if !detected {
        Some("Wait for RPGT to detect the GPUs on this PC.")
    } else if !has_gpu {
        Some(NO_GAME_GPU)
    } else {
        None
    }
}

fn gpu_menu(ui: &mut egui::Ui, id: &str, choices: &[(String, String)], choice: &mut String) {
    let label = choices
        .iter()
        .find(|(key, _)| key == choice)
        .map_or_else(|| choices[0].1.as_str(), |(_, label)| label.as_str());
    egui::ComboBox::from_id_salt(id)
        .width(260.0)
        .selected_text(label)
        .show_ui(ui, |ui| {
            for (key, label) in choices {
                ui.selectable_value(choice, key.clone(), label);
            }
        });
}

impl App {
    #[allow(
        clippy::disallowed_methods,
        reason = "Legacy preference callers consume the confirmed write inline"
    )]
    pub(super) fn set_setting(&mut self, key: &str, value: Value) -> bool {
        if self.cfg.value(key).as_ref() == Some(&value) {
            self.settings_error = None;
            return true;
        }
        let mut changes = Map::new();
        changes.insert(key.into(), value.clone());
        match config::save_config(&changes) {
            Ok(()) => {
                self.cfg.insert(key.into(), value);
                self.settings_error = None;
                true
            }
            Err(error) => {
                self.settings_error = Some(format!("Could not save {key}. {error:#}"));
                false
            }
        }
    }

    /// The default is also the selected game's target until that game has its
    /// own pair, so it waits for that game as the game page's pair does.
    fn default_target_reason(&self) -> Option<&'static str> {
        let entry = self.selected_entry()?;
        (!self.pairs.contains_key(&entry.path))
            .then(|| self.pair_reason())
            .flatten()
    }

    pub(super) fn save_target(&mut self, before: &str, target: String) {
        if before != target && self.set_setting("target_language", target.clone().into()) {
            if let Some(entry) = self.selected_entry() {
                if !self.pairs.contains_key(&entry.path) {
                    self.target = target;
                }
            } else {
                self.target = target;
            }
            self.scan = None;
            self.refresh_library();
        }
    }

    pub(super) fn folders(&mut self, ui: &mut egui::Ui) {
        let mut paths = self
            .cfg
            .paths
            .library_paths
            .as_ref()
            .cloned()
            .unwrap_or_default();
        let mut remove = None;
        for (i, path) in paths.iter().enumerate() {
            ui.push_id(i, |ui| {
                theme::card().inner_margin(3).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let text_width = (ui.available_width() - TOUCH - 12.0).max(120.0);
                        let raw = path.as_str().unwrap_or_default();
                        ui.add_sized(
                            [text_width, TOUCH],
                            egui::Label::new(mono(raw))
                                .halign(egui::Align::Min)
                                .truncate(),
                        )
                        .on_hover_text(raw);
                        if ui
                            .button("✕")
                            .on_hover_text("Remove this folder from the library")
                            .clicked()
                        {
                            remove = Some(i);
                        }
                    });
                });
            });
        }
        if let Some(i) = remove {
            paths.remove(i);
            if self.set_setting("library_paths", paths.clone().into()) {
                self.refresh_library();
            }
        }

        let mut add = false;
        ui.horizontal(|ui| {
            let reason = self
                .checking_library_folder
                .then_some("Wait for RPGT to check the folder.");
            add = available(ui, reason, egui::Button::new("＋ Add folder")).clicked();
            let response = entry_field(ui, &mut self.folder_input, "Path to a game folder", 390.0);
            add |= reason.is_none()
                && response.lost_focus()
                && ui.input(|i| i.key_pressed(egui::Key::Enter));
        });
        if add {
            self.checking_library_folder = true;
            let raw = self.folder_input.trim().to_owned();
            let paths = library::library_paths(&self.cfg);
            let tx = self.tx.clone();
            let ctx = ui.ctx().clone();
            std::thread::spawn(move || {
                let result = check_library_folder(&raw, &paths);
                let _ = tx.send(Msg::LibraryFolderChecked(raw, result));
                ctx.request_repaint();
            });
        }
    }

    pub(super) fn finish_library_folder(&mut self, raw: String, result: Result<(), String>) {
        self.checking_library_folder = false;
        if let Err(error) = result {
            self.settings_error = Some(error);
            return;
        }
        let mut paths = self.cfg.paths.library_paths.clone().unwrap_or_default();
        paths.push(raw.clone().into());
        if self.set_setting("library_paths", paths.into()) {
            if self.folder_input.trim() == raw {
                self.folder_input.clear();
            }
            self.refresh_library();
        }
    }

    pub(super) fn settings_tab(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.heading("Settings");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.colored_label(ACCENT, "✓ Changes save automatically");
            });
        });
        ui.add_space(4.0);
        if let Some(error) = &self.settings_error {
            ui.colored_label(ERROR, error);
        }
        // The system-check screenshots show their section without scrolling.
        #[cfg(all(debug_assertions, not(test)))]
        let (playing_only, system_only) = (
            self.screenshot_scene("system-no-gamescope"),
            self.screenshot_scene("system-settings"),
        );
        #[cfg(not(all(debug_assertions, not(test))))]
        let (playing_only, system_only) = (false, false);
        if !playing_only && !system_only {
            section(ui, "GENERAL", |ui| {
                let old = self
                    .cfg
                    .translation
                    .target_language
                    .as_deref()
                    .unwrap_or("English")
                    .to_owned();
                let mut target = old.clone();
                ui.horizontal(|ui| {
                    caption(ui, "Translate games into", "Default target for new games");
                    available_ui(ui, self.default_target_reason(), |ui| {
                        language_combo(ui, "default_target", &mut target, false);
                    });
                });
                self.save_target(&old, target);
                ui.separator();
                ui.horizontal(|ui| {
                    caption(ui, "Game folders", "Where RPGT looks for games");
                    ui.vertical(|ui| self.folders(ui));
                });
                ui.separator();
                ui.horizontal(|ui| {
                    caption(ui, "RPGT data", "Translations, working copies, saves");
                    if ui.button("Open").clicked() {
                        let tx = self.tx.clone();
                        #[allow(
                            clippy::disallowed_methods,
                            reason = "The desktop helper runs on a worker"
                        )]
                        std::thread::spawn(move || {
                            let dir = config::app_dir();
                            if let Err(error) =
                                std::fs::create_dir_all(&dir).and_then(|()| reveal_path(&dir))
                            {
                                let _ = tx.send(Msg::SettingsProblem(format!(
                                    "Could not open {}. {error}",
                                    dir.display()
                                )));
                            }
                        });
                    }
                    let size = match &self.data_size {
                        Some(Ok(bytes)) => format_size(*bytes),
                        Some(Err(error)) => format!("Size unavailable ({error})"),
                        None => "Measuring size…".into(),
                    };
                    ui.add(
                        egui::Label::new(mono(&format!(
                            "{} · {size}",
                            config::app_dir().display()
                        )))
                        .truncate(),
                    );
                });
            });
            section(ui, "TRANSLATION HARDWARE", |ui| {
                self.translation_hardware(ui, "settings-translation-device");
            });
        }
        if !system_only {
            section(ui, "PLAYING GAMES", |ui| {
                self.monitoring_settings(ui);
                self.game_hardware(ui);
                ui.separator();
                self.gamescope_modes(ui);
                ui.separator();
                ui.horizontal(|ui| {
                    caption(ui, "Text fitting", "Fix text that doesn’t fit");
                    let old = self.fit_enabled;
                    state_toggle(ui, &mut self.fit_enabled);
                    if self.fit_enabled != old
                        && !self.set_setting("text_fit_enabled", self.fit_enabled.into())
                    {
                        self.fit_enabled = old;
                    }
                    ui.label("Smallest font size").on_hover_text(
                    "The smallest font RPGT can shrink text to while fitting. Default 8 pixels.",
                );
                    if let Some(value) = number_field(
                        ui,
                        &mut self.fit_min_font,
                        config::DEFAULT_TEXT_FIT_MIN_FONT_SIZE..=96,
                    ) {
                        self.apply_field("text_fit_min_font_size", value);
                    }
                    ui.label("px");
                    self.il2cpp_setting(ui);
                });
            });
            let advanced = egui::CollapsingHeader::new(egui::RichText::new("ADVANCED").strong());
            #[cfg(all(debug_assertions, not(test)))]
            let advanced =
                advanced.open(self.screenshot_scene("settings-advanced").then_some(true));
            let advanced = advanced
                .id_salt("advanced_settings")
                .show(ui, |ui| self.advanced_settings(ui));
            if advanced.body_returned.is_none() {
                ui.label(dim("Request logging"));
            }
            self.activity_settings(ui);
        }
        // Last, so the minimum window still shows the everyday settings; the
        // first-run popup and the game page surface problems on their own.
        section(ui, "SYSTEM CHECK", |ui| self.system_check_settings(ui));
    }

    /// The Proton picker shares the Game display GPU line so Playing games
    /// fits the minimum window with its two monitoring rows.
    #[cfg(target_os = "linux")]
    fn proton_choice(&mut self, ui: &mut egui::Ui) {
        ui.label("Proton").on_hover_text("Linux game launcher");
        if !self.proton_installed() {
            let mut none = String::new();
            available_ui(ui, Some(crate::requirements::NO_PROTON), |ui| {
                egui::ComboBox::from_id_salt("proton")
                    .width(200.0)
                    .selected_text("Not installed")
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut none, String::new(), "Newest installed");
                    })
            });
            return;
        }
        let before = self.proton.clone();
        egui::ComboBox::from_id_salt("proton")
            .width(200.0)
            .selected_text(if self.proton.is_empty() {
                "Newest installed"
            } else {
                &self.proton
            })
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut self.proton, String::new(), "Newest installed");
                for proton in &self.protons {
                    ui.selectable_value(&mut self.proton, proton.clone(), proton);
                }
            });
        if self.proton != before && !self.set_setting("proton", self.proton.clone().into()) {
            self.proton = before;
        }
    }

    /// Active Translation Monitoring (the `measure_coverage` key) and Auto
    /// fix's default, side by side.
    fn monitoring_settings(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            caption(ui, MONITORING_LABEL, MONITORING_NOTE);
            let before = self.monitor;
            state_toggle(ui, &mut self.monitor).on_hover_text(MONITORING_HELP);
            if self.monitor != before && !self.set_setting("measure_coverage", self.monitor.into())
            {
                self.monitor = before;
            }
            ui.add_space(24.0);
            caption(ui, "Auto fix by default", AUTO_FIX_NOTE);
            let before = self.cfg.playing.auto_fix_default.unwrap_or(true);
            let mut on = before;
            state_toggle(ui, &mut on).on_hover_text(AUTO_FIX_HELP);
            if on != before {
                self.set_setting(crate::autofix::DEFAULT_KEY, on.into());
            }
            // Beside Auto fix's default, the other choice new games start
            // with: the page has to fit the smallest window without scrolling.
            ui.add_space(24.0);
            caption(ui, "Write new games into a game copy", GAME_COPY_NOTE);
            let before = crate::game_mode::default_copy(&self.cfg);
            let mut on = before;
            state_toggle(ui, &mut on).on_hover_text(GAME_COPY_HELP);
            if on != before {
                self.set_setting(crate::game_mode::DEFAULT_KEY, on.into());
            }
        });
    }

    fn il2cpp_setting(&mut self, ui: &mut egui::Ui) {
        ui.add_space(24.0);
        caption(
            ui,
            "Unity IL2CPP games",
            "First start takes longer, downloads more",
        );
        let before = self.cfg.playing.unity_il2cpp == Some(true);
        let mut on = before;
        state_toggle(ui, &mut on);
        if on != before {
            self.set_setting(IL2CPP_KEY, on.into());
        }
    }

    fn gamescope_modes(&mut self, ui: &mut egui::Ui) {
        use crate::runner::PlayDisplay;

        let display = PlayDisplay::from_config(&self.cfg);
        let mut size = display.size;
        let mut refresh = display.refresh;
        let size_label = |(width, height)| format!("{width} × {height}");
        ui.horizontal(|ui| {
            let installed = self.gamescope_installed();
            let note = if cfg!(target_os = "linux") && !installed {
                crate::requirements::NO_GAMESCOPE
            } else if display.native.is_none() {
                "Display size unavailable. Showing all presets."
            } else {
                "Run games inside Gamescope"
            };
            caption(ui, "Gamescope", note);
            const MISSING: &str =
                "Gamescope isn't installed. Install it to run games inside Gamescope.";
            #[cfg(target_os = "linux")]
            {
                let mut gamescope = self.gamescope && installed;
                let gamescope_word = state_word(gamescope);
                if available(
                    ui,
                    (!installed).then_some(MISSING),
                    egui::Checkbox::new(&mut gamescope, gamescope_word),
                )
                .changed()
                    && self.set_setting("gamescope", gamescope.into())
                {
                    self.gamescope = gamescope;
                }
            }
            let reason = if cfg!(target_os = "windows") {
                Some("Gamescope is available on Linux.")
            } else if !installed {
                Some(MISSING)
            } else {
                (!self.gamescope).then_some("Turn on Gamescope to use this.")
            };
            ui.separator();
            let mut fullscreen = self.gamescope_fullscreen;
            available(
                ui,
                reason,
                egui::Checkbox::new(&mut fullscreen, "Start games full screen"),
            );
            if fullscreen != self.gamescope_fullscreen
                && self.set_setting("gamescope_fullscreen", fullscreen.into())
            {
                self.gamescope_fullscreen = fullscreen;
            }
            ui.separator();
            available_ui(ui, reason, |ui| {
                ui.label("Resolution");
                egui::ComboBox::from_id_salt("gamescope_size")
                    .width(115.0)
                    .selected_text(size_label(size))
                    .show_ui(ui, |ui| {
                        for mode in display.resolutions {
                            ui.selectable_value(&mut size, mode, size_label(mode));
                        }
                    });
            });
            ui.separator();
            available_ui(ui, reason, |ui| {
                ui.label("Frame rate");
                egui::ComboBox::from_id_salt("gamescope_refresh")
                    .width(65.0)
                    .selected_text(format!("{refresh} Hz"))
                    .show_ui(ui, |ui| {
                        for rate in PlayDisplay::RATES {
                            ui.selectable_value(&mut refresh, rate, format!("{rate} Hz"));
                        }
                    });
            });
        });
        if size != display.size {
            let changes = Map::from_iter([
                ("launch_width".into(), size.0.into()),
                ("launch_height".into(), size.1.into()),
            ]);
            #[allow(
                clippy::disallowed_methods,
                reason = "The legacy resolution control commits both dimensions together before updating the selection"
            )]
            match config::save_config(&changes) {
                Ok(()) => {
                    self.cfg.extend(changes);
                    self.settings_error = None;
                }
                Err(error) => {
                    self.settings_error =
                        Some(format!("Could not save Gamescope resolution. {error:#}"));
                }
            }
        }
        if refresh != display.refresh {
            self.set_setting("launch_refresh", refresh.into());
        }
    }

    pub(super) fn translation_hardware(&mut self, ui: &mut egui::Ui, id: &str) {
        let hardware = self.translator.hardware.clone();
        let preference = crate::runtime::translation_preference(&self.cfg);
        let mut choices = vec![("auto".to_owned(), "Automatic (recommended)".to_owned())];
        if let Some(hardware) = &hardware {
            choices.extend(hardware.gpus.iter().filter_map(|gpu| {
                gpu.backends().next()?;
                Some((gpu.identity()?, gpu.choice_label()))
            }));
        }
        choices.push(("cpu".into(), "CPU only".into()));
        let selected = hardware
            .as_ref()
            .and_then(|hardware| {
                hardware
                    .gpus
                    .iter()
                    .find(|gpu| gpu.backends().next().is_some() && gpu.matches_identity(preference))
            })
            .and_then(crate::runtime::Gpu::identity)
            .unwrap_or_else(|| preference.to_owned());
        ui.horizontal_wrapped(|ui| {
            ui.label("Translation device");
            let mut choice = selected.clone();
            available_ui(ui, self.busy_reason(), |ui| {
                #[cfg(all(debug_assertions, not(test)))]
                self.open_gpu_screenshot_menu(ui, id);
                gpu_menu(ui, id, &choices, &mut choice);
            });
            if choice != selected && self.set_setting("translation_gpu", choice.into()) {
                if let Some(hardware) = hardware.clone() {
                    self.set_detected_hardware(hardware);
                }
                self.reset_managed_session();
            }
            if let Some(device) = self.active_translation_device() {
                ui.label(dim(&format!("Translating on {device}")));
            } else if let Some(hardware) = self.translator.hardware.as_ref() {
                ui.label(dim(&format!(
                    "Selected device · {}",
                    hardware.select(self.cpu_only()).label(hardware)
                )));
            } else {
                ui.label(dim("Detecting the hardware on this PC…"));
            }
        });
        let Some(hardware) = self.translator.hardware.as_ref() else {
            return;
        };
        if hardware.missing_preference().is_some() {
            ui.colored_label(
                theme::WARN,
                "The selected GPU is unavailable. Using Automatic.",
            );
        }
        let selected = hardware.select(self.cpu_only());
        if let Some(gpu) = selected.gpu_index.map(|index| &hardware.gpus[index]) {
            if crate::runtime::catalogue_models().is_ok_and(|mut entries| {
                !entries.any(|entry| {
                    !entry.fixture
                        && !entry.cpu_only_option()
                        && matches!(
                            entry.match_hardware(hardware, self.cpu_only()).fit,
                            crate::runtime::Fit::Recommended | crate::runtime::Fit::TightGpu
                        )
                })
            }) {
                ui.colored_label(theme::WARN, format!(
                    "No catalogue model fits on {}. Models that fit in system memory will use the CPU.",
                    gpu.name
                ));
            }
        }
    }

    fn game_hardware(&mut self, ui: &mut egui::Ui) {
        let mut choices = vec![("auto".to_owned(), "Automatic".to_owned())];
        let hardware = self.translator.hardware.as_ref();
        if cfg!(target_os = "linux") {
            if let Some(hardware) = hardware {
                choices.extend(
                    hardware
                        .gpus
                        .iter()
                        .filter_map(|gpu| Some((gpu.identity()?, gpu.choice_label()))),
                );
            }
        }
        let before = self.cfg.playing.game_gpu.as_deref().unwrap_or("auto");
        let previous = hardware
            .and_then(|hardware| {
                hardware
                    .gpus
                    .iter()
                    .find(|gpu| gpu.matches_identity(before))
            })
            .and_then(crate::runtime::Gpu::identity)
            .filter(|id| choices.iter().any(|(key, _)| key == id))
            .unwrap_or_else(|| before.to_owned());
        let mut choice = previous.clone();
        let reason = game_gpu_disabled_reason(hardware.is_some(), choices.len() > 1);
        ui.horizontal_wrapped(|ui| {
            ui.label("Game display GPU");
            available_ui(ui, reason, |ui| {
                #[cfg(all(debug_assertions, not(test)))]
                self.open_gpu_screenshot_menu(ui, "settings-game-device");
                gpu_menu(ui, "settings-game-device", &choices, &mut choice);
            });
            if cfg!(target_os = "linux") {
                let info = ui.label(dim("Automatic uses the desktop GPU or integrated graphics during translation."));
                explain_control(info, "Automatic uses the desktop GPU. MV and MZ games can use integrated graphics if a translation running on a discrete GPU leaves little free GPU memory.");
            }
            #[cfg(target_os = "linux")]
            {
                ui.separator();
                self.proton_choice(ui);
            }
        });
        if !self.proton_installed() {
            self.proton_note_line(ui);
        }
        if choice != previous {
            self.set_setting("game_gpu", choice.into());
        }
    }

    #[cfg(all(debug_assertions, not(test)))]
    fn open_gpu_screenshot_menu(&self, ui: &egui::Ui, id: &str) {
        if self.screenshot_scene(id) {
            ui.memory_mut(|memory| {
                memory.open_popup(ui.make_persistent_id(egui::Id::new(id)).with("popup"))
            });
        }
    }

    fn activity_settings(&mut self, ui: &mut egui::Ui) {
        self.activity.poll_activity_deletion(ui.ctx());
        section(ui, "ACTIVITY", |ui| {
            use crate::activity::{session, KEEP_KEY};
            let old = self.cfg.diagnostics.keep_activity_log.unwrap_or(true);
            let mut keep = old;
            ui.horizontal(|ui| {
                caption(
                    ui,
                    "Keep the activity log between sessions",
                    "Save Activity locally",
                );
                state_toggle(ui, &mut keep);
            });
            if old != keep && self.set_setting(KEEP_KEY, keep.into()) {
                if let Some(log) = session() {
                    log.keep_between_sessions(keep);
                }
            }
            ui.separator();
            let id = egui::Id::new("confirm_delete_saved_activity");
            let mut confirming = ui
                .ctx()
                .data(|data| data.get_temp::<bool>(id))
                .unwrap_or(false);
            ui.horizontal(|ui| {
                caption(ui, "Saved activity", "Clear the history on this computer");
                let deleting = self.activity.history.deleting();
                let reason = deleting
                    .then_some("Wait for saved Activity to finish deleting.")
                    .or_else(|| {
                        session()
                            .is_none()
                            .then_some("Open an Activity session first.")
                    });
                if available(ui, reason, egui::Button::new("Delete saved activity")).clicked() {
                    confirming = true;
                }
            });
            if let Some(notice) = &self.activity.history.delete_notice {
                match notice {
                    Ok(()) => ui.colored_label(ACCENT, "Saved Activity deleted."),
                    Err(error) => {
                        ui.colored_label(ERROR, format!("Could not delete saved Activity. {error}"))
                    }
                };
            }
            if confirming {
                let modal = egui::Modal::new(id).show(ui.ctx(), |ui| {
                    ui.heading("Delete saved activity?");
                    ui.set_max_width(420.0);
                    ui.label("This removes earlier sessions and the saved part of this session. The live Activity view stays available.");
                    ui.horizontal(|ui| {
                        if ui.add(egui::Button::new("Cancel").min_size(egui::vec2(0.0, TOUCH))).clicked() {
                            confirming = false;
                        }
                        if ui.add(egui::Button::new("Delete saved activity").min_size(egui::vec2(0.0, TOUCH))).clicked() {
                            self.activity.history.delete();
                            confirming = false;
                        }
                    });
                });
                confirming &= !modal.should_close();
            }
            ui.ctx().data_mut(|data| data.insert_temp(id, confirming));
        });
    }

    fn advanced_settings(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            caption(
                ui,
                "Request logging",
                "Record request and response text locally",
            );
            let old = self.tracer;
            ui.add_sized([55.0, TOUCH], egui::Checkbox::new(&mut self.tracer, "On"));
            if self.tracer != old && !self.set_setting("trace_api", self.tracer.into()) {
                self.tracer = old;
            }
        });
    }

    fn apply_field(&mut self, key: &str, value: Result<Value, String>) {
        save_field(&mut self.cfg, &mut self.settings_error, key, value);
    }

    pub(super) fn read_data_size(&mut self, ctx: &egui::Context) {
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let size = directory_size(&config::app_dir()).map_err(|e| e.to_string());
            let _ = tx.send(Msg::DataSize(size));
            ctx.request_repaint();
        });
    }
}

#[allow(
    clippy::disallowed_methods,
    reason = "Legacy field validation returns its confirmed write to the editing control"
)]
fn save_field(
    cfg: &mut crate::config::Settings,
    error: &mut Option<String>,
    key: &str,
    value: Result<Value, String>,
) {
    match value {
        Ok(value) if cfg.value(key).as_ref() == Some(&value) => *error = None,
        Ok(value) => match config::save_config(&Map::from_iter([(key.into(), value.clone())])) {
            Ok(()) => {
                cfg.insert(key.into(), value);
                *error = None;
            }
            Err(e) => *error = Some(format!("Could not save {key}. {e:#}")),
        },
        Err(message) => *error = Some(format!("{key}: {message}")),
    }
}

pub(super) const MONITORING_LABEL: &str = "Active Translation Monitoring";
const MONITORING_NOTE: &str = "Watches game text for coverage and Auto fix";
const AUTO_FIX_NOTE: &str = "New games start with Auto fix on";
const GAME_COPY_NOTE: &str = "New games start in a full game copy";
const GAME_COPY_HELP: &str = "Each game remembers its own choice. Change one game from its ⋯ menu.";
const MONITORING_HELP: &str = "Watches the text the game draws, to measure coverage and to let Auto fix find untranslated text.";
const AUTO_FIX_HELP: &str = "New games start with Auto fix on. Each game remembers its own choice.";

fn section(ui: &mut egui::Ui, title: &str, content: impl FnOnce(&mut egui::Ui)) {
    ui.label(egui::RichText::new(title).size(12.0).color(ACCENT).strong());
    theme::card().inner_margin(8).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        content(ui);
    });
    ui.add_space(6.0);
}

fn caption(ui: &mut egui::Ui, title: &str, note: &str) {
    ui.allocate_ui_with_layout(
        egui::vec2(252.0, TOUCH),
        egui::Layout::top_down(egui::Align::Min),
        |ui| {
            ui.set_width(252.0);
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.strong(title);
            ui.label(dim(note));
        },
    );
}

fn number_field(
    ui: &mut egui::Ui,
    field: &mut String,
    range: std::ops::RangeInclusive<i64>,
) -> Option<Result<Value, String>> {
    entry_field(ui, field, "", 65.0).lost_focus().then(|| {
        let raw = field.trim();
        let result = raw
            .replace(',', "")
            .parse::<i64>()
            .ok()
            .filter(|n| range.contains(n))
            .filter(|n| !raw.contains(',') || format_count(n) == raw);
        match result {
            Some(n) => {
                *field = format_count(n);
                Ok(Value::from(n))
            }
            None => Err(format!(
                "Enter a whole number from {} to {}.",
                format_count(range.start()),
                format_count(range.end())
            )),
        }
    })
}

pub(super) fn validated_endpoint(raw: &str) -> Result<String, String> {
    if raw.is_empty() {
        return Ok(String::new());
    }
    let valid = raw.parse::<ureq::http::Uri>().is_ok_and(|uri| {
        matches!(uri.scheme_str(), Some("http" | "https"))
            && uri
                .host()
                .is_some_and(|host| !host.is_empty() && !host.contains('@'))
            && uri.query().is_none()
            && uri
                .authority()
                .is_some_and(|authority| !authority.as_str().contains('@'))
    });
    if valid && !raw.contains('#') {
        Ok(raw.to_owned())
    } else {
        Err("Enter a valid HTTP or HTTPS endpoint without credentials or a query.".into())
    }
}

#[allow(
    clippy::disallowed_methods,
    reason = "The library folder worker resolves paths"
)]
fn check_library_folder(raw: &str, paths: &[PathBuf]) -> Result<(), String> {
    let folder = library::expand_tilde(raw);
    if raw.is_empty() || !folder.is_dir() {
        return Err("Enter the path to an existing folder containing games.".into());
    }
    let canonical = folder
        .canonicalize()
        .map_err(|error| format!("Could not open {}. {error}", folder.display()))?;
    if paths
        .iter()
        .any(|path| path.canonicalize().is_ok_and(|path| path == canonical))
    {
        return Err("This folder is already in the library.".into());
    }
    Ok(())
}

#[allow(
    clippy::disallowed_methods,
    reason = "The data-size worker walks the directory"
)]
fn directory_size(path: &Path) -> std::io::Result<u64> {
    let mut bytes = 0u64;
    let mut directories = vec![path.to_path_buf()];
    while let Some(dir) = directories.pop() {
        let entries = match std::fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(error) if dir == path && error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(0)
            }
            Err(error) => return Err(error),
        };
        for entry in entries {
            let entry = entry?;
            let metadata = std::fs::symlink_metadata(entry.path())?;
            if metadata.is_dir() {
                directories.push(entry.path());
            } else if metadata.is_file() {
                bytes = bytes.saturating_add(metadata.len());
            }
        }
    }
    Ok(bytes)
}

fn format_size(bytes: u64) -> String {
    if bytes < 1024 {
        return format!("{} B", format_count(bytes));
    }
    let mut size = bytes as f64;
    for unit in ["KiB", "MiB", "GiB", "TiB", "PiB"] {
        size /= 1024.0;
        if size < 1024.0 || unit == "PiB" {
            return format!("{size:.1} {unit}");
        }
    }
    unreachable!()
}

#[cfg(test)]
mod gpu_tests {
    use super::*;

    #[test]
    fn game_gpu_disabled_reason_explains_platform_and_detection() {
        if cfg!(target_os = "windows") {
            assert_eq!(
                game_gpu_disabled_reason(true, true),
                Some(WINDOWS_GPU_REASON)
            );
            assert!(WINDOWS_GPU_REASON.contains("Windows Graphics settings"));
        } else {
            assert!(game_gpu_disabled_reason(false, false)
                .unwrap()
                .contains("detect"));
            assert_eq!(game_gpu_disabled_reason(true, false), Some(NO_GAME_GPU));
            assert_eq!(game_gpu_disabled_reason(true, true), None);
        }
    }

    #[test]
    fn translation_gpu_menu_keeps_a_small_gpu_selectable_and_reports_fallback() {
        let mut app = App::default();
        let mut hardware = crate::runtime::Hardware::preview("desktop");
        let mut small = hardware.gpus[0].clone();
        small.name = "Small GPU".into();
        small.pci_bus = Some("0000:03:00.0".into());
        small.cuda_uuid = None;
        small.vulkan_uuid = Some("small-gpu-uuid".into());
        small.vulkan_index = Some(2);
        small.vram_bytes = Some(8 << 20);
        let id = small.identity().unwrap();
        hardware.gpus.push(small);
        app.cfg.insert("translation_gpu".into(), id.into());
        app.set_detected_hardware(hardware.clone().into());
        let ctx = egui::Context::default();
        let draw = |app: &mut App| {
            let out = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    app.translation_hardware(ui, "test-translation-device");
                });
            });
            out.shapes
                .into_iter()
                .filter_map(|shape| match shape.shape {
                    egui::Shape::Text(text) => Some(text.galley.text().to_owned()),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join(" ")
        };
        let labels = draw(&mut app);
        assert!(labels.contains("Small GPU"), "{labels}");
        assert!(labels.contains("No catalogue model fits"), "{labels}");
        assert!(
            labels.contains("Selected device · Small GPU (Vulkan)"),
            "{labels}"
        );

        hardware.gpus.pop();
        app.set_detected_hardware(hardware.into());
        let labels = draw(&mut app);
        assert!(labels.contains("Automatic (recommended)"), "{labels}");
        assert!(
            labels.contains("The selected GPU is unavailable"),
            "{labels}"
        );
    }
}
