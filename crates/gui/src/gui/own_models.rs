//! Self Host → Your models: GGUF files the user added.

use super::theme::{self, ERROR, WARN};
use super::translator::{file_size, primary_button, rating_label};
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

fn format_user_model_error(error: &anyhow::Error) -> String {
    if let Some(err) = error
        .chain()
        .find_map(|cause| cause.downcast_ref::<user_model::UserModelError>())
    {
        return match err {
            user_model::UserModelError::Missing { path } => i18n::tr_args(
                "translator-own-error-missing",
                &[("path", path.display().to_string().into())],
            ),
            user_model::UserModelError::Changed { path } => i18n::tr_args(
                "translator-own-error-changed",
                &[("path", path.display().to_string().into())],
            ),
            user_model::UserModelError::NotFound { id } => i18n::tr_args(
                "translator-own-error-not-found",
                &[("id", id.as_str().into())],
            ),
            user_model::UserModelError::Removed { id } => i18n::tr_args(
                "translator-own-error-removed",
                &[("id", id.as_str().into())],
            ),
            user_model::UserModelError::NotAFile { path } => i18n::tr_args(
                "translator-own-error-not-a-file",
                &[("path", path.display().to_string().into())],
            ),
            user_model::UserModelError::ContextTooSmall { context, minimum } => i18n::tr_args(
                "translator-own-error-context-too-small",
                &[
                    ("count", (*context).into()),
                    ("context", context.to_string().into()),
                    ("minimum", minimum.to_string().into()),
                ],
            ),
            user_model::UserModelError::Cancelled => i18n::tr("translator-own-error-cancelled"),
        };
    }
    format!("{error:#}")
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

fn recognition_label(recognition: &Recognition) -> String {
    match recognition {
        Recognition::Tested { .. } => i18n::tr("translator-own-recognition-tested"),
        Recognition::BasedOn { model } => {
            let name = runtime::catalogue_model(model)
                .ok()
                .map_or(model.as_str(), |base| base.display_name.as_str());
            i18n::tr_args(
                "translator-own-recognition-based-on",
                &[("model", name.into())],
            )
        }
        Recognition::Untested => i18n::tr("translator-own-recognition-untested"),
    }
}

fn recognition_explanation(recognition: &Recognition) -> String {
    let base = match recognition {
        Recognition::Tested { model } | Recognition::BasedOn { model } => {
            runtime::catalogue_model(model).ok()
        }
        Recognition::Untested => None,
    };
    match (recognition, base) {
        (Recognition::Tested { .. }, Some(base)) => i18n::tr_args(
            "translator-own-recognition-tested-detail",
            &[("model", base.display_name.as_str().into())],
        ),
        (Recognition::BasedOn { .. }, Some(base)) => i18n::tr_args(
            "translator-own-recognition-based-on-detail",
            &[("model", base.display_name.as_str().into())],
        ),
        _ => i18n::tr("translator-own-recognition-untested-detail"),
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
            ui.label(
                RichText::new(i18n::tr("translator-own-heading"))
                    .strong()
                    .color(theme::INK),
            );
            ui.horizontal(|ui| {
                let picker = self.picker_available();
                let reason = if adding {
                    Some(i18n::tr("translator-own-busy-checking"))
                } else if self.picking_gguf {
                    Some(i18n::tr("translator-own-busy-dialog"))
                } else {
                    self.busy_reason().map(str::to_owned).or_else(|| {
                        self.busy()
                            .then(|| i18n::tr("translator-own-busy-operation"))
                    })
                };
                let add_label = i18n::tr("translator-own-add-button");
                if picker {
                    if available(ui, reason.as_deref(), primary_button(&add_label)).clicked() {
                        self.picking_gguf = true;
                        let tx = self.tx.clone();
                        let ctx = ui.ctx().clone();
                        std::thread::spawn(move || {
                            let picked = picker::pick_gguf_file();
                            let _ = tx.send(Msg::GgufPicked(picked));
                            ctx.request_repaint();
                        });
                    }
                } else {
                    let empty = self.translator.own.input.trim().is_empty();
                    let reason = reason
                        .or_else(|| empty.then(|| i18n::tr("translator-own-add-empty-reason")));
                    let mut add =
                        available(ui, reason.as_deref(), primary_button(&add_label)).clicked();
                    let hint = i18n::tr("translator-own-add-hint");
                    let hint_w = ui.fonts(|f| {
                        f.layout_no_wrap(
                            hint.clone(),
                            egui::TextStyle::Body.resolve(ui.style()),
                            theme::INK,
                        )
                        .size()
                        .x
                    });
                    let field_w = (hint_w + 24.0).clamp(420.0, ui.available_width().max(420.0));
                    let response = entry_field(ui, &mut self.translator.own.input, &hint, field_w);
                    add |= reason.is_none()
                        && response.lost_focus()
                        && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if add {
                        self.start_add_model();
                    }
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
                    if ui.button(i18n::tr("translator-common-cancel")).clicked() {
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
                                recognition_label(&model.recognition),
                            )
                            .on_hover_text(recognition_explanation(&model.recognition));
                            if let Some(only) = &only {
                                let color = if unsupported.is_some() {
                                    WARN
                                } else {
                                    theme::MUTED
                                };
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
                        let busy = self.busy_reason().map(str::to_owned).or_else(|| {
                            self.busy()
                                .then(|| i18n::tr("translator-own-busy-operation"))
                        });
                        available_ui(ui, busy.as_deref(), |ui| {
                            ui.menu_button("⋯", |ui| {
                                let reason = test_reason(pair, fit.fit, unsupported.as_deref());
                                let label = pair.map_or_else(
                                    || i18n::tr("translator-own-test-generic"),
                                    |pair| {
                                        i18n::tr_args(
                                            "translator-own-test-pair",
                                            &[("pair", pair.to_string().into())],
                                        )
                                    },
                                );
                                if available(ui, reason.as_deref(), egui::Button::new(label))
                                    .clicked()
                                {
                                    test = pair.map(|pair| (model.id.clone(), pair.clone()));
                                    ui.close_menu();
                                }
                                if ui
                                    .button(i18n::tr("translator-own-details-button"))
                                    .clicked()
                                {
                                    self.translator.own.details = if self
                                        .translator
                                        .own
                                        .details
                                        .as_ref()
                                        == Some(&model.id)
                                    {
                                        None
                                    } else {
                                        Some(model.id.clone())
                                    };
                                    ui.close_menu();
                                }
                                if ui
                                    .button(i18n::tr("translator-own-remove-button"))
                                    .on_hover_text(i18n::tr("translator-own-remove-tooltip"))
                                    .clicked()
                                {
                                    remove = Some((model.id.clone(), selected));
                                    ui.close_menu();
                                }
                            });
                        });
                        match state {
                            Ok(runtime::ModelState::Downloaded) if selected => {
                                ui.colored_label(theme::OK, i18n::tr("translator-common-in-use"));
                            }
                            Ok(runtime::ModelState::Downloaded) => {
                                let reason = unsupported
                                    .clone()
                                    .or_else(|| self.model_fit_reason(entry, hardware))
                                    .or_else(|| self.switch_reason().map(str::to_owned));
                                if available(
                                    ui,
                                    reason.as_deref(),
                                    egui::Button::new(i18n::tr("translator-common-use")),
                                )
                                .clicked()
                                {
                                    self.select_managed(entry);
                                }
                            }
                            Ok(_) => {
                                ui.colored_label(ERROR, i18n::tr("translator-own-file-missing"))
                                    .on_hover_text(i18n::tr("translator-own-file-missing-tooltip"));
                            }
                            Err(error) => {
                                ui.colored_label(ERROR, i18n::tr("translator-common-file-error"))
                                    .on_hover_text(format!("{error:#}"));
                            }
                        }
                        if let Some(stats) = pair.and_then(|pair| {
                            self.translator.pair_result(SELF_HOST, &model.id, pair)
                        }) {
                            let speed = i18n::format_count(stats.lines_per_minute.round() as u64);
                            ui.label(dim(&i18n::tr_args(
                                "translator-own-pair-stats",
                                &[
                                    ("rating", rating_label(stats.rating()).into()),
                                    ("speed", speed.into()),
                                ],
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
                    self.settings_error = Some(i18n::tr_args(
                        "translator-common-remove-failed",
                        &[("error", format_user_model_error(&error).into())],
                    ));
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
        set(i18n::tr("translator-own-step-reading"));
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
                        AddStep::Reading => i18n::tr("translator-own-step-reading"),
                        AddStep::Hashing { done, total } => i18n::tr_args(
                            "translator-own-step-hashing",
                            &[
                                ("done", file_size(done).into()),
                                ("total", file_size(total).into()),
                            ],
                        ),
                        AddStep::Loading { device } => i18n::tr_args(
                            "translator-own-step-loading",
                            &[("device", device.to_string().into())],
                        ),
                        AddStep::LoadingOnCpu { reason } => {
                            log(&format!("The GPU could not load the model: {reason}"));
                            i18n::tr("translator-own-step-loading-cpu")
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
            .map_err(|error| format_user_model_error(&error))?;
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
                .map_err(|error| format_user_model_error(&error))?;
            let stats = runtime::test_managed_pair(&model, &pair, &ctl, log)
                .map_err(|error| format_user_model_error(&error))?;
            send.send((key, stats))
                .map_err(|_| i18n::tr("translator-pair-test-closed"))?;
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
    let template_key = match (info.chat_template, info.thinking) {
        (true, runtime::ThinkingSwitch::Template) => "translator-own-detail-template-file-template",
        (true, runtime::ThinkingSwitch::Tags) => "translator-own-detail-template-file-tags",
        (true, runtime::ThinkingSwitch::None) => "translator-own-detail-template-file-none",
        (false, runtime::ThinkingSwitch::Template) => {
            "translator-own-detail-template-none-template"
        }
        (false, runtime::ThinkingSwitch::Tags) => "translator-own-detail-template-none-tags",
        (false, runtime::ThinkingSwitch::None) => "translator-own-detail-template-none-none",
    };
    let rows = [
        (
            i18n::tr("translator-own-detail-file"),
            model.path.display().to_string(),
        ),
        (
            i18n::tr("translator-own-detail-architecture"),
            i18n::tr_args(
                "translator-own-detail-architecture-value",
                &[
                    ("arch", info.architecture.as_str().into()),
                    (
                        "params",
                        i18n::format_decimal(info.parameters as f64 / 1e9, 2).into(),
                    ),
                    ("size", file_size(model.bytes).into()),
                ],
            ),
        ),
        (
            i18n::tr("translator-own-detail-tokenizer"),
            info.tokenizer.as_ref().map_or_else(
                || i18n::tr("translator-own-detail-tokenizer-missing"),
                |tokenizer| {
                    let model_name = match &tokenizer.pre {
                        Some(pre) => format!("{} / {pre}", tokenizer.model),
                        None => tokenizer.model.clone(),
                    };
                    i18n::tr_args(
                        "translator-own-detail-tokenizer-value",
                        &[
                            ("count", (tokenizer.tokens as usize).into()),
                            ("model", model_name.into()),
                            ("tokens", format_count(tokenizer.tokens as usize).into()),
                        ],
                    )
                },
            ),
        ),
        (
            i18n::tr("translator-own-detail-chat-template"),
            i18n::tr(template_key),
        ),
        (
            i18n::tr("translator-own-detail-loaded-on"),
            match &model.cpu_fallback {
                Some(reason) => i18n::tr_args(
                    "translator-own-detail-loaded-on-fallback",
                    &[
                        ("device", model.loaded_on.as_str().into()),
                        ("reason", reason.as_str().into()),
                    ],
                ),
                None => model.loaded_on.clone(),
            },
        ),
        (
            i18n::tr("translator-own-detail-prompt-profile"),
            profile.to_owned(),
        ),
        (
            i18n::tr("translator-own-detail-sha256"),
            model.sha256.clone(),
        ),
    ];
    theme::card().fill(theme::PANEL).show(ui, |ui| {
        egui::Grid::new(("own-model-details", &model.id))
            .num_columns(2)
            .spacing([14.0, 4.0])
            .show(ui, |ui| {
                for (label, value) in rows {
                    ui.label(dim(&label));
                    ui.label(value);
                    ui.end_row();
                }
            });
        ui.label(
            RichText::new(recognition_explanation(&model.recognition))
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
    let only = profile.and_then(|profile| {
        (!profile.directions.is_empty()).then(|| {
            i18n::tr_args(
                "translator-pair-only",
                &[("pairs", profile.pairs_label().into())],
            )
        })
    });
    let unsupported = pair
        .zip(profile)
        .filter(|(pair, profile)| !pair.supported_by(profile))
        .and(only.clone());
    (only, unsupported)
}

fn test_reason(pair: Option<&LanguagePair>, fit: Fit, unsupported: Option<&str>) -> Option<String> {
    if pair.is_none() {
        Some(i18n::tr("translator-own-test-no-pair"))
    } else if fit == Fit::WontFit {
        Some(i18n::tr("translator-own-test-wont-fit"))
    } else {
        unsupported.map(str::to_owned)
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
            test_reason(Some(&french), Fit::Recommended, unsupported.as_deref()).as_deref(),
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
