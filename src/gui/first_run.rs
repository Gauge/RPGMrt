use super::theme::{self, ACCENT, ERROR};
use super::*;

#[derive(Clone, Copy)]
pub(super) enum Step {
    Language,
    Translator,
    Folders,
}

impl Step {
    fn index(self) -> usize {
        match self {
            Self::Language => 1,
            Self::Translator => 2,
            Self::Folders => 3,
        }
    }

    fn previous(self) -> Option<Self> {
        match self {
            Self::Language => None,
            Self::Translator => Some(Self::Language),
            Self::Folders => Some(Self::Translator),
        }
    }

    fn next(self) -> Option<Self> {
        match self {
            Self::Language => Some(Self::Translator),
            Self::Translator => Some(Self::Folders),
            Self::Folders => None,
        }
    }
}

pub(super) fn initial_step(path: &Path) -> std::io::Result<Option<Step>> {
    // A corrupt or unreadable config is an error to preserve and report. It is
    // not a signal to offer setup over the top of an existing configuration.
    path.symlink_metadata().map(|_| None).or_else(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            Ok(Some(Step::Language))
        } else {
            Err(error)
        }
    })
}

impl App {
    pub(super) fn setup_overlay(&mut self, ctx: &egui::Context) {
        let Some(step) = self.first_run else { return };
        egui::Modal::new(egui::Id::new("first_run")).show(ctx, |ui| {
            ui.set_width(702.0);
            ui.spacing_mut().item_spacing.y = 10.0;
            ui.horizontal(|ui| {
                ui.colored_label(ACCENT, format!("Step {} of 3", step.index()));
                ui.label(dim("Language · Translator · Game folders"));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Skip for now").clicked() {
                        self.advance(step);
                    }
                });
            });
            ui.separator();
            if let Some(error) = &self.settings_error {
                ui.colored_label(ERROR, error);
            }
            match step {
                Step::Language => {
                    ui.heading("Choose your target language");
                    ui.label(dim(
                        "This is the language you want to play in. You can change it per game.",
                    ));
                    let old = self
                        .cfg
                        .translation
                        .target_language
                        .as_deref()
                        .unwrap_or("English")
                        .to_owned();
                    let mut target = old.clone();
                    ui.horizontal(|ui| language_combo(ui, "setup_language", &mut target, false));
                    self.save_target(&old, target);
                }
                Step::Translator => {
                    ui.heading("Choose your translator");
                    ui.label(dim("You can change it any time on the Translator page."));
                    let hardware = self.translator.hardware.clone();
                    let (source, target) = self.picker_pair();
                    let pair = crate::runtime::LanguagePair::new(&source, &target);
                    let recommended = hardware.as_ref().map(|hardware| match &pair {
                        Ok(pair) => {
                            crate::runtime::recommendation_for_pair(pair, hardware, self.cpu_only())
                        }
                        Err(_) => crate::runtime::recommendation(hardware, self.cpu_only())
                            .map(|(recommended, _)| recommended),
                    });
                    match recommended {
                        Some(Ok(Some(model))) => {
                            theme::card().show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    ui.colored_label(ACCENT, "Recommended for this PC");
                                    ui.label(egui::RichText::new(&model.display_name).strong());
                                });
                                let hardware = hardware
                                    .as_ref()
                                    .expect("recommendation uses detected hardware");
                                ui.label(dim(&format!(
                                    "{} · runs on {}",
                                    translator::file_size(model.download_bytes()),
                                    model.device_label(hardware, self.cpu_only())
                                )));
                                let ready = matches!(
                                    self.model_state(model),
                                    Ok(crate::runtime::ModelState::Downloaded)
                                );
                                let label = if ready {
                                    "Use this model"
                                } else {
                                    "Download a model for this PC"
                                };
                                if available(
                                    ui,
                                    self.busy_reason(),
                                    translator::primary_button(label),
                                )
                                .clicked()
                                {
                                    if ready {
                                        if self.select_managed(model) {
                                            self.advance(step);
                                        }
                                    } else {
                                        self.request_model_download(translator::DownloadRequest {
                                            model,
                                            finish_setup: true,
                                        });
                                    }
                                }
                            });
                        }
                        None => {
                            ui.label(dim("Checking what this PC can run…"));
                        }
                        Some(Ok(None)) => {
                            ui.label(dim("The recommended model needs more memory."));
                        }
                        Some(Err(error)) => {
                            ui.colored_label(ERROR, format!("{error:#}"));
                        }
                    }
                    let service = self
                        .translator
                        .local
                        .as_ref()
                        .and_then(|services| {
                            services.iter().find(|service| !service.models.is_empty())
                        })
                        .cloned();
                    if let Some(service) = service {
                        theme::card().show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new(service.name).strong());
                                ui.label(dim("Detected on this PC"));
                                if self.service_picker(ui, &service) {
                                    self.advance(step);
                                }
                            });
                        });
                    }
                    if self.translator.connecting {
                        self.external_form(ui);
                    } else if ui.button("Connect").clicked() {
                        self.translator.connecting = true;
                    }
                }
                Step::Folders => {
                    ui.heading("Add game folders");
                    ui.label(dim("Add any folders that contain your RPG Maker games."));
                    egui::ScrollArea::vertical()
                        .max_height(360.0)
                        .auto_shrink([false, true])
                        .show(ui, |ui| self.folders(ui));
                }
            }
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                if let Some(previous) = step.previous() {
                    if ui.button("Back").clicked() {
                        self.first_run = Some(previous);
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let next = ui
                        .button(if step.next().is_some() {
                            "Continue"
                        } else {
                            "Finish"
                        })
                        .clicked();
                    if next {
                        self.advance(step);
                    }
                });
            });
        });
    }

    pub(super) fn advance(&mut self, step: Step) {
        if let Some(step) = step.next() {
            self.first_run = Some(step);
        } else if self.set_setting("setup_completed", true.into()) {
            // An all-skipped setup still records that the wizard was dismissed.
            self.first_run = None;
        }
    }
}
