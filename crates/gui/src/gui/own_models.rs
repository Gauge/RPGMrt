//! Self Host → Your models: GGUF files the user added.

use super::theme::{self, ERROR, WARN};
use super::translator::{file_size, primary_button};
use super::*;
use crate::runtime::user_model::{self, AddStep, Recognition, UserModel};
use crate::runtime::{self, Fit, Hardware, LanguagePair};
use egui::{Align, Color32, Layout, RichText};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Self Host keys its pair tests by this name next to the model ID.
pub(super) const SELF_HOST: &str = "self-host";

#[derive(Default)]
pub(super) struct OwnModels {
    pub input: String,
    pub step: Arc<Mutex<String>>,
    pub details: Option<String>,
    listed: Option<(Instant, Result<Vec<UserModel>, String>)>,
}

impl OwnModels {
    pub(super) fn models(&mut self) -> &Result<Vec<UserModel>, String> {
        const REFRESH: Duration = Duration::from_secs(3);
        if self
            .listed
            .as_ref()
            .is_none_or(|(at, _)| at.elapsed() >= REFRESH)
        {
            self.listed = Some((
                Instant::now(),
                user_model::list(&config::app_dir()).map_err(|error| format!("{error:#}")),
            ));
        }
        &self.listed.as_ref().expect("listed just now").1
    }

    pub(super) fn refresh(&mut self) {
        self.listed = None;
    }
}

fn recognition_color(recognition: &Recognition) -> Color32 {
    match recognition {
        Recognition::Tested { .. } => theme::OK,
        Recognition::BasedOn { .. } => WARN,
        Recognition::Untested => ERROR,
    }
}

impl App {
    pub(super) fn your_models(
        &mut self,
        ui: &mut egui::Ui,
        hardware: &Hardware,
        pair: Option<&LanguagePair>,
    ) {
        let adding = self.job == Some(JobKind::AddModel);
        let models = self.translator.own.models().clone();
        let active = self
            .managed_entry()
            .ok()
            .flatten()
            .map(|entry| entry.id.clone());
        theme::card().show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            ui.horizontal(|ui| {
                ui.label(RichText::new("Your models").strong().color(theme::INK));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(dim(
                        "Any GGUF that llama.cpp can run. RPGT checks it on this PC; nothing is sent anywhere.",
                    ));
                });
            });
            ui.horizontal(|ui| {
                let reason = if adding {
                    Some("Wait for the current check to finish.")
                } else {
                    self.busy_reason().or_else(|| {
                        self.busy()
                            .then_some("Wait for the current operation to finish.")
                    })
                };
                let empty = self.translator.own.input.trim().is_empty();
                let reason = reason.or_else(|| empty.then_some("Enter the path to a .gguf file first."));
                let mut add = available(ui, reason, primary_button("＋ Add GGUF file")).clicked();
                let response = entry_field(
                    ui,
                    &mut self.translator.own.input,
                    "Path to a .gguf file, e.g. ~/Models/my-model.Q4_K_M.gguf",
                    420.0,
                );
                add |= reason.is_none()
                    && response.lost_focus()
                    && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if add {
                    self.start_add_model();
                }
            });
            if adding {
                let step = self
                    .translator
                    .own
                    .step
                    .try_lock()
                    .map(|step| step.clone())
                    .unwrap_or_default();
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(&step);
                    if ui.button("Cancel").clicked() {
                        if let Some(cancel) = &self.cancel {
                            cancel();
                        }
                    }
                });
                ui.ctx().request_repaint_after(Duration::from_millis(200));
            }
            if let Some((error, JobKind::AddModel)) = &self.error {
                ui.colored_label(ERROR, format!("✕ {error}"));
            }
            let models = match &models {
                Ok(models) => models,
                Err(error) => {
                    ui.colored_label(ERROR, error);
                    return;
                }
            };
            if models.is_empty() {
                return;
            }
            let mut remove = None;
            let mut test = None;
            for model in models {
                ui.separator();
                let entry = match runtime::catalogue_model(&model.id) {
                    Ok(entry) => entry,
                    Err(error) => {
                        ui.colored_label(ERROR, format!("{error:#}"));
                        continue;
                    }
                };
                let fit = entry.match_hardware(hardware, self.cpu_only());
                let state = self.model_state(entry);
                let selected = active.as_deref() == Some(model.id.as_str());
                let (only, unsupported) = pair_restriction(entry, pair);
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(model.display_name()).strong().color(
                                if unsupported.is_some() {
                                    theme::MUTED
                                } else {
                                    theme::INK
                                },
                            ));
                            if fit.fit != Fit::Recommended {
                                let color = if fit.fit == Fit::WontFit { ERROR } else { WARN };
                                ui.colored_label(color, "!").on_hover_text(&fit.reason);
                            }
                            ui.colored_label(
                                recognition_color(&model.recognition),
                                model.recognition.label(),
                            )
                            .on_hover_text(model.recognition.explanation());
                            if let Some(only) = &only {
                                let color = if unsupported.is_some() { WARN } else { theme::MUTED };
                                ui.colored_label(color, only);
                            }
                        });
                        ui.label(dim(&format!(
                            "{} · {}",
                            model.path.display(),
                            file_size(model.bytes)
                        )));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let busy = self.busy_reason().or_else(|| {
                            self.busy()
                                .then_some("Wait for the current operation to finish.")
                        });
                        available_ui(ui, busy, |ui| {
                            ui.menu_button("⋯", |ui| {
                                let reason = test_reason(pair, fit.fit, unsupported.as_deref());
                                let label = pair.map_or_else(
                                    || "Test on a language pair".to_owned(),
                                    |pair| format!("Test on {pair}"),
                                );
                                if available(ui, reason, egui::Button::new(label)).clicked() {
                                    test = pair.map(|pair| (model.id.clone(), pair.clone()));
                                    ui.close_menu();
                                }
                                if ui.button("Details").clicked() {
                                    self.translator.own.details =
                                        if self.translator.own.details.as_ref() == Some(&model.id)
                                        {
                                            None
                                        } else {
                                            Some(model.id.clone())
                                        };
                                    ui.close_menu();
                                }
                                if ui
                                    .button("Remove from list")
                                    .on_hover_text("The file itself stays on disk.")
                                    .clicked()
                                {
                                    remove = Some((model.id.clone(), selected));
                                    ui.close_menu();
                                }
                            });
                        });
                        match state {
                            Ok(runtime::ModelState::Downloaded) if selected => {
                                ui.colored_label(theme::OK, "✓ in use");
                            }
                            Ok(runtime::ModelState::Downloaded) => {
                                let reason = unsupported
                                    .clone()
                                    .or_else(|| self.model_fit_reason(entry, hardware))
                                    .or_else(|| self.switch_reason().map(str::to_owned));
                                if available(ui, reason.as_deref(), egui::Button::new("Use"))
                                    .clicked()
                                {
                                    self.select_managed(entry);
                                }
                            }
                            Ok(_) => {
                                ui.colored_label(ERROR, "file missing or changed").on_hover_text(
                                    "The file was moved, deleted or changed after it was added. Add it again.",
                                );
                            }
                            Err(error) => {
                                ui.colored_label(ERROR, "File error")
                                    .on_hover_text(format!("{error:#}"));
                            }
                        }
                        if let Some(stats) = pair.and_then(|pair| {
                            self.translator.pair_result(SELF_HOST, &model.id, pair)
                        }) {
                            ui.label(dim(&format!(
                                "{} · {:.0}/min",
                                stats.rating(),
                                stats.lines_per_minute
                            )))
                            .on_hover_text(stats.rating_detail());
                        }
                    });
                });
                if self.translator.own.details.as_ref() == Some(&model.id) {
                    details(ui, model, &entry.prompt_profile);
                }
            }
            if let Some((id, selected)) = remove {
                if selected {
                    self.reset_managed_session();
                }
                if let Err(error) = user_model::remove(&config::app_dir(), &id) {
                    self.settings_error = Some(format!("Could not remove model: {error:#}"));
                }
                self.translator.own.refresh();
            }
            if let Some((id, pair)) = test {
                self.start_managed_pair_test(id, pair);
            }
        });
    }

    pub(super) fn start_add_model(&mut self) {
        // Checked before the session is reset: another game may be using it.
        if self.busy() {
            return;
        }
        let Some(hardware) = self.translator.hardware.clone() else {
            return;
        };
        let path = std::path::PathBuf::from(self.translator.own.input.trim());
        let cpu_only = self.cpu_only();
        let step = self.translator.own.step.clone();
        let set = move |text: String| {
            #[allow(
                clippy::disallowed_methods,
                reason = "The model load worker publishes its progress"
            )]
            if let Ok(mut step) = step.lock() {
                *step = text;
            }
        };
        set("Reading GGUF metadata…".into());
        // The load check needs the managed server's lock.
        self.reset_managed_session();
        self.spawn(JobKind::AddModel, move |_, ctl, log| {
            let model = user_model::add(
                &config::app_dir(),
                &path,
                &hardware,
                cpu_only,
                &mut |progress| {
                    let text = match progress {
                        AddStep::Reading => "Reading GGUF metadata…".to_owned(),
                        AddStep::Hashing { done, total } => format!(
                            "Computing SHA-256 · {} of {}",
                            file_size(done),
                            file_size(total)
                        ),
                        AddStep::Loading { device } => {
                            format!("Loading on {device}… up to 90 seconds")
                        }
                        AddStep::LoadingOnCpu { reason } => {
                            log(&format!("The GPU could not load the model: {reason}"));
                            "The GPU could not load it. Trying the CPU…".to_owned()
                        }
                    };
                    set(text);
                    if ctl.cancelled() {
                        std::ops::ControlFlow::Break(())
                    } else {
                        std::ops::ControlFlow::Continue(())
                    }
                },
            )
            .map_err(|error| format!("{error:#}"))?;
            Ok(format!(
                "Added {} ({}), loaded on {}",
                model.display_name(),
                model.recognition.label(),
                model.loaded_on
            ))
        });
    }

    fn start_managed_pair_test(&mut self, id: String, pair: LanguagePair) {
        let Some(hardware) = self.translator.hardware.clone() else {
            return;
        };
        let session = self.translator.session.clone();
        let cpu_only = self.cpu_only();
        let key = (SELF_HOST.to_owned(), id.clone(), pair.clone());
        let (send, receive) = channel();
        self.translator.pending_pair = Some(receive);
        self.spawn(JobKind::Probe, move |_, ctl, log| {
            let model = session
                .ensure_cancellable(
                    &config::app_dir(),
                    &id,
                    &hardware,
                    cpu_only,
                    &ctl.cancellation(),
                    |_| {
                        if ctl.cancelled() {
                            std::ops::ControlFlow::Break(())
                        } else {
                            std::ops::ControlFlow::Continue(())
                        }
                    },
                )
                .map_err(|error| format!("{error:#}"))?;
            let stats = runtime::test_managed_pair(&model, &pair, &ctl, log)
                .map_err(|error| format!("{error:#}"))?;
            send.send((key, stats))
                .map_err(|_| "The pair test view was closed".to_owned())?;
            Ok(format!(
                "{} · {pair} · {} · {}",
                model.activity_identity().0,
                stats.rating(),
                stats.summary()
            ))
        });
    }
}

fn details(ui: &mut egui::Ui, model: &UserModel, profile: &str) {
    let info = &model.gguf;
    let rows = [
        ("File", model.path.display().to_string()),
        (
            "Architecture",
            format!(
                "{} · {:.2} billion parameters · {}",
                info.architecture,
                info.parameters as f64 / 1e9,
                file_size(model.bytes)
            ),
        ),
        (
            "Tokenizer",
            info.tokenizer.as_ref().map_or_else(
                || "not described in the file".to_owned(),
                |tokenizer| {
                    format!(
                        "{}{} · {} tokens",
                        tokenizer.model,
                        tokenizer
                            .pre
                            .as_ref()
                            .map_or_else(String::new, |pre| format!(" / {pre}")),
                        format_count(tokenizer.tokens as usize)
                    )
                },
            ),
        ),
        (
            "Chat template",
            format!(
                "{} · thinking switch: {}",
                if info.chat_template {
                    "from the file"
                } else {
                    "none in the file"
                },
                match info.thinking {
                    runtime::ThinkingSwitch::Template =>
                        "enable_thinking (RPGT turns thinking off)",
                    runtime::ThinkingSwitch::Tags => "reasoning tags (RPGT sets a zero budget)",
                    runtime::ThinkingSwitch::None => "none found",
                }
            ),
        ),
        (
            "Loaded on",
            match &model.cpu_fallback {
                Some(reason) => {
                    format!("{} (the GPU could not load it: {reason})", model.loaded_on)
                }
                None => model.loaded_on.clone(),
            },
        ),
        ("Prompt profile", profile.to_owned()),
        ("SHA-256", model.sha256.clone()),
    ];
    theme::card().fill(theme::PANEL).show(ui, |ui| {
        egui::Grid::new(("own-model-details", &model.id))
            .num_columns(2)
            .spacing([14.0, 4.0])
            .show(ui, |ui| {
                for (label, value) in rows {
                    ui.label(dim(label));
                    ui.label(value);
                    ui.end_row();
                }
            });
        ui.label(
            RichText::new(model.recognition.explanation())
                .color(recognition_color(&model.recognition)),
        );
    });
}

/// A file recognised as a pair-specific model keeps its pairs: the label
/// ("Translates only Japanese → English") and, when `pair` is not one of
/// them, the reason Use and Test are disabled.
fn pair_restriction(
    entry: &runtime::CatalogueEntry,
    pair: Option<&LanguagePair>,
) -> (Option<String>, Option<String>) {
    let profile = runtime::prompt_profile(&entry.prompt_profile).ok();
    let only = profile.and_then(|profile| profile.only_label());
    let unsupported = pair
        .zip(profile)
        .filter(|(pair, profile)| !pair.supported_by(profile))
        .and(only.clone());
    (only, unsupported)
}

fn test_reason<'a>(
    pair: Option<&LanguagePair>,
    fit: Fit,
    unsupported: Option<&'a str>,
) -> Option<&'a str> {
    if pair.is_none() {
        Some("Choose a language pair above first.")
    } else if fit == Fit::WontFit {
        Some("This PC can't run this model.")
    } else {
        unsupported
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_home::TestHome;

    #[test]
    fn a_pair_specific_file_disables_use_and_test_for_other_pairs() {
        // A user file recognised as PLaMo uses PLaMo's entry and profile.
        let plamo = runtime::catalogue_model("plamo-3-translate-0-8b").unwrap();
        let french = LanguagePair::new("japanese", "french").unwrap();
        let english = LanguagePair::new("japanese", "english").unwrap();
        let (only, unsupported) = pair_restriction(plamo, Some(&french));
        assert_eq!(only.as_deref(), Some("Translates only Japanese → English"));
        assert_eq!(unsupported, only);
        assert_eq!(
            test_reason(Some(&french), Fit::Recommended, unsupported.as_deref()),
            Some("Translates only Japanese → English")
        );
        let (only, unsupported) = pair_restriction(plamo, Some(&english));
        assert!(only.is_some() && unsupported.is_none());
        assert_eq!(test_reason(Some(&english), Fit::Recommended, None), None);
        let any = runtime::catalogue_model("index-translate-2b").unwrap();
        assert_eq!(pair_restriction(any, Some(&french)), (None, None));
    }
    use std::process::Command;

    const CHILD: &str = "gui::own_models::tests::your_models_child";

    #[test]
    fn self_host_lists_added_models_with_their_recognition() {
        let home = TestHome::new();
        let output = Command::new(std::env::current_exe().unwrap())
            .args(["--ignored", "--exact", CHILD, "--nocapture"])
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
    fn your_models_child() {
        let home = config::app_dir();
        let file = home.join("My-Translator-3B.gguf");
        std::fs::write(
            &file,
            crate::test_gguf::synthetic("llama", "My-Translator-3B", &["a"], "", &[&[8, 8]]),
        )
        .unwrap();
        let hardware = Hardware::preview("desktop");
        let model = user_model::add_with(
            &home,
            &file,
            &hardware,
            false,
            &mut |_| std::ops::ControlFlow::Continue(()),
            &mut |_, _, _| Ok(()),
        )
        .unwrap();
        let ctx = egui::Context::default();
        let mut app = App::default();
        app.translator.hardware = Some(hardware.into());
        app.translator.own.details = Some(model.id.clone());
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 800.0),
            )),
            ..Default::default()
        };
        let pair = LanguagePair::new("japanese", "english").unwrap();
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                app.your_models(ui, &Hardware::preview("desktop"), Some(&pair))
            });
        });
        let labels: Vec<_> = out
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Text(text) => Some(text.galley.text().to_owned()),
                _ => None,
            })
            .collect();
        for expected in [
            "Your models",
            "My-Translator-3B",
            "not tested by RPGT",
            "Use",
            "generic-untested",
        ] {
            assert!(
                labels.iter().any(|label| label.contains(expected)),
                "{expected} missing from {labels:?}"
            );
        }
    }
}
