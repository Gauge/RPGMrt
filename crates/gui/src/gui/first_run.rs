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
            ui.colored_label(
                ACCENT,
                i18n::tr_args(
                    "first-run-step-progress",
                    &[("step", step.index().into()), ("total", 3usize.into())],
                ),
            );
            ui.separator();
            if let Some(error) = &self.settings_error {
                ui.colored_label(ERROR, error);
            }
            match step {
                Step::Language => {
                    ui.heading(i18n::tr("first-run-step-language-heading"));
                    ui.label(dim(&i18n::tr("first-run-language-note")));
                    let old = self
                        .cfg
                        .translation
                        .target_language
                        .as_deref()
                        .unwrap_or("English")
                        .to_owned();
                    let mut target = old.clone();
                    ui.horizontal(|ui| language_combo(ui, "setup_language", &mut target));
                    self.save_target(&old, target);
                }
                Step::Translator => {
                    ui.heading(i18n::tr("first-run-step-translator-heading"));
                    ui.label(dim(&i18n::tr("first-run-translator-note")));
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
                                    ui.colored_label(
                                        ACCENT,
                                        i18n::tr("first-run-translator-recommended"),
                                    );
                                    ui.label(egui::RichText::new(&model.display_name).strong());
                                });
                                let hardware = hardware
                                    .as_ref()
                                    .expect("recommendation uses detected hardware");
                                ui.label(dim(&i18n::tr_args(
                                    "first-run-translator-model-detail",
                                    &[
                                        (
                                            "size",
                                            translator::file_size(model.download_bytes()).into(),
                                        ),
                                        (
                                            "device",
                                            model.device_label(hardware, self.cpu_only()).into(),
                                        ),
                                    ],
                                )));
                                let ready = matches!(
                                    self.model_state(model),
                                    Ok(crate::runtime::ModelState::Downloaded)
                                );
                                let label = if ready {
                                    i18n::tr("first-run-translator-use-model")
                                } else {
                                    i18n::tr("first-run-translator-download-model")
                                };
                                if available(
                                    ui,
                                    self.busy_reason(),
                                    translator::primary_button(&label),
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
                            ui.label(dim(&i18n::tr("first-run-translator-checking")));
                        }
                        Some(Ok(None)) => {
                            ui.label(dim(&i18n::tr("first-run-translator-low-memory")));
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
                                ui.label(dim(&i18n::tr("first-run-translator-local-service")));
                                if self.service_picker(ui, &service) {
                                    self.advance(step);
                                }
                            });
                        });
                    }
                    if self.translator.connecting {
                        self.external_form(ui);
                    } else if ui
                        .button(i18n::tr("first-run-translator-connect-server"))
                        .clicked()
                    {
                        self.translator.connecting = true;
                    }
                }
                Step::Folders => {
                    ui.heading(i18n::tr("first-run-step-folders-heading"));
                    egui::ScrollArea::vertical()
                        .max_height(360.0)
                        .auto_shrink([false, true])
                        .show(ui, |ui| self.folders(ui));
                }
            }
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                if let Some(previous) = step.previous() {
                    if ui.button(i18n::tr("first-run-action-back")).clicked() {
                        self.first_run = Some(previous);
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let next = ui
                        .button(if step.next().is_some() {
                            i18n::tr("first-run-action-continue")
                        } else {
                            i18n::tr("first-run-action-finish")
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
