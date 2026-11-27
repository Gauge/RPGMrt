//! Native controls for the editor list and line detail.

use egui::{Color32, RichText};
use std::time::Instant;

use super::{Draft, Editor, Leave, Scope, DEBOUNCE};
use crate::gui::editor::{
    chips::DraftText,
    model::{pass_label, Filter, LineStatus, Row, Where},
};
use crate::{
    cache::Pass,
    gui::{self, available, available_ui, theme::*, App, JobKind},
    scriptcheck::completeness,
};

const ROW_HEIGHT: f32 = 44.0;
const SECONDARY: Color32 = Color32::from_rgb(28, 32, 37);
const DIM: Color32 = Color32::from_rgb(111, 119, 130);
const ACTIVE: Color32 = Color32::from_rgb(36, 42, 49);

impl Editor {
    pub(in crate::gui) fn draw(&mut self, ui: &mut egui::Ui, app: &mut App) -> bool {
        let ctx = ui.ctx().clone();
        let close_request = ctx.input(|input| input.viewport().close_requested());
        if close_request && (self.busy() || self.draft.as_ref().is_some_and(Draft::dirty)) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.request_leave(Leave::Close);
        }

        egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(16, 10))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = egui::vec2(8.0, 10.0);
                self.heading(ui, app);
                if let Some(error) = &self.error {
                    ui.colored_label(ERROR, error);
                } else if let Some((error, JobKind::ExportPack)) = &app.error {
                    ui.colored_label(ERROR, error);
                }
                if self.model.is_none() {
                    if self.loading.is_some() {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label("Loading extracted lines…");
                        });
                    }
                    return;
                }

                self.filters(ui);
                self.update_filter(ui.ctx());
                let width = ui.available_width();
                let height = ui.available_height();
                let detail_width = (width * 0.43).clamp(430.0, 470.0);
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    for (pane_width, is_list) in
                        [(width - detail_width - 12.0, true), (detail_width, false)]
                    {
                        ui.allocate_ui_with_layout(
                            egui::vec2(pane_width, height),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| {
                                ui.set_width(pane_width);
                                if is_list {
                                    self.list(ui, height);
                                } else {
                                    self.detail(ui, app, height);
                                }
                            },
                        );
                    }
                });
            });

        if let Some(entry) = app
            .selected_entry()
            .filter(|entry| entry.path == self.path)
            .cloned()
        {
            app.pack_confirmation(&ctx, &entry, Some(&self.source), &self.target);
        }

        let character_edits_saved =
            self.draw_characters(&ctx, close_request || self.leave.is_some());
        if !character_edits_saved {
            if close_request {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            }
            self.leave = None;
            return false;
        }
        self.finish_leave(&ctx)
    }

    fn heading(&mut self, ui: &mut egui::Ui, app: &mut App) {
        ui.horizontal(|ui| {
            if icon_button(ui, "Game page", Icon::Back, None).clicked() {
                self.request_leave(Leave::Back);
            }
            ui.label(RichText::new(&self.title).size(19.0).color(INK).strong());
            ui.label(
                RichText::new(format!(
                    "{} → {} · edit translations",
                    gui::display_language(&self.source),
                    gui::display_language(&self.target),
                ))
                .color(MUTED),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let reason = self
                    .model
                    .is_none()
                    .then_some("Wait for the editor to load.")
                    .or_else(|| {
                        self.draft
                            .as_ref()
                            .is_some_and(Draft::dirty)
                            .then_some("Save your edit before exporting.")
                    })
                    .or_else(|| self.busy().then_some("Wait for the editor to finish."))
                    .or_else(|| app.busy_reason());
                if icon_button(ui, "Export translation pack", Icon::Export, reason).clicked() {
                    app.open_pack_dialog(JobKind::ExportPack);
                }
                self.characters_button(ui, &app.cfg_form());
            });
        });
    }

    fn filters(&mut self, ui: &mut egui::Ui) {
        let counts = self
            .filtered
            .as_ref()
            .map_or([0; 5], |result| result.counts);
        ui.horizontal(|ui| {
            egui::Frame::new()
                .fill(PANEL)
                .corner_radius(8)
                .stroke(egui::Stroke::new(1.0_f32, BORDER))
                .inner_margin(egui::Margin::symmetric(9, 0))
                .show(ui, |ui| {
                    ui.label(gui::dim("⌕"));
                    ui.add_sized(
                        [262.0, TOUCH - 2.0],
                        egui::TextEdit::singleline(&mut self.query.search)
                            .frame(false)
                            .hint_text("Search original or translation"),
                    );
                });
            for ((filter, count), i) in Filter::VALUES.into_iter().zip(counts).zip(0..) {
                ui.push_id(i, |ui| {
                    let text = format!("{}  {}", filter.label(), gui::format_count(count));
                    let selected = self.query.status == filter;
                    if ui
                        .add(button(&text).fill(if selected { ACTIVE } else { PANEL }))
                        .clicked()
                    {
                        self.query.status = filter;
                    }
                });
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let pass = self.query.pass.map_or("Any", pass_label);
                egui::ComboBox::from_id_salt("editor-pass")
                    .selected_text(format!("Pass: {pass}"))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.query.pass, None, "Any");
                        for pass in [Pass::Fast, Pass::Improved, Pass::Manual, Pass::Imported] {
                            ui.selectable_value(&mut self.query.pass, Some(pass), pass_label(pass));
                        }
                    });
                let where_label = self.query.where_kind.label();
                egui::ComboBox::from_id_salt("editor-where")
                    .selected_text(format!("Where: {where_label}"))
                    .show_ui(ui, |ui| {
                        for kind in Where::VALUES {
                            ui.selectable_value(&mut self.query.where_kind, kind, kind.label());
                        }
                    });
            });
        });
    }

    fn list(&mut self, ui: &mut egui::Ui, height: f32) {
        let Some(model) = self.model.as_ref() else {
            return;
        };
        let indices = self
            .filtered
            .as_ref()
            .map_or(&[][..], |result| result.rows.as_slice());
        let selected = self.selected;
        let mut pick = None;
        panel().show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let width = ui.available_width();
            let (header, _) = ui.allocate_exact_size(egui::vec2(width, 32.0), egui::Sense::hover());
            let cols = columns(header);
            for (i, caption) in [
                (1, "WHERE"),
                (2, "ORIGINAL"),
                (3, "TRANSLATION"),
                (4, "PASS"),
            ] {
                cell(ui, cols[i], caption, 11.0, DIM);
            }
            line(ui, header);
            egui::ScrollArea::vertical()
                .id_salt(("editor-rows", self.query.status as u8, &self.query.search))
                .auto_shrink([false, false])
                .max_height((height - 64.0).max(0.0))
                .show_rows(ui, ROW_HEIGHT, indices.len(), |ui, range| {
                    for &i in &indices[range] {
                        if list_row(ui, &model.rows[i], width, Some(i) == selected).clicked() {
                            pick = Some(i);
                        }
                    }
                });
            ui.separator();
            ui.horizontal(|ui| {
                ui.set_min_height(30.0);
                ui.add_space(12.0);
                let matched = gui::format_count(indices.len());
                let total = gui::format_count(model.rows.len());
                let caption = if self.filtering.is_some() {
                    "Filtering…".into()
                } else if !self.query.search.trim().is_empty() {
                    format!("{matched} of {total} lines match")
                } else if indices.len() == model.rows.len() {
                    let visible = ((height - 64.0).max(0.0) / ROW_HEIGHT) as usize;
                    format!(
                        "Showing {} of {total} lines",
                        gui::format_count(visible.min(indices.len()))
                    )
                } else {
                    format!("{matched} of {total} lines")
                };
                ui.label(gui::dim(&caption));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_space(12.0);
                    ui.label(gui::dim(if self.saving.is_some() {
                        "Saving…"
                    } else {
                        "Changes save as you make them"
                    }));
                });
            });
        });
        if let Some(i) = pick.filter(|i| Some(*i) != selected) {
            self.request_leave(Leave::Select(i));
        }
    }

    fn detail(&mut self, ui: &mut egui::Ui, app: &App, height: f32) {
        let Some(index) = self.selected else {
            panel().show(ui, |ui| {
                ui.set_min_size(ui.available_size());
                ui.centered_and_justified(|ui| ui.label(gui::dim("No lines match the filters.")));
            });
            return;
        };
        let mut action = None;
        let job_running = self.working();
        let model = self.model.as_ref().expect("selected row has a model");
        let row = &model.rows[index];
        let location = panel().inner_margin(14).show(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt(("editor-detail", index))
                .max_height((height - 30.0).max(0.0))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 9.0;
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.label(RichText::new(format!("{} · {}", row.place, row.detail)).size(12.5).color(MUTED));
                        ui.label(gui::mono(&row.location).color(DIM));
                    });
                    section(ui, &format!("Original · {}", gui::display_language(&self.source)));
                    text_box(SECONDARY, BORDER).show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        DraftText::view(ui, &row.boundaries, &row.original, &row.original);
                    });
                    section(ui, &format!("Translation · {}", gui::display_language(&self.target)));
                    let saving = self.saving.is_some();
                    let retry = self.improving.as_ref().filter(|(i, _, _)| *i == index);
                    let has_undo = self.undo.0.get(&row.location_hash).is_some_and(|changes| !changes.is_empty());
                    let answer_text = row.answer.as_ref().map_or("", |answer| &answer.t);
                    let mut review_reason = Some("Enter a translation first.");
                    match &mut self.draft {
                        Some(draft) => {
                            text_box(BACKGROUND, ACCENT).show(ui, |ui| {
                                ui.set_min_size(egui::vec2(ui.available_width(), 44.0));
                                if draft.text.edit(ui, &row.boundaries, &row.original, &mut draft.focused) {
                                    draft.changed = Instant::now();
                                    self.error = None;
                                    ui.ctx().request_repaint_after(DEBOUNCE);
                                }
                            });
                            let text = draft.text.text();
                            if draft.checked.as_ref().is_none_or(|(old, _)| old != &text) {
                                draft.checked = Some((text.clone(), Checks::new(ui, row, &text, &self.source, &self.target)));
                            }
                            let (_, checks) = draft.checked.as_ref().expect("live checks");
                            checks.show(ui, row, &self.source, &self.target);
                            review_reason = if text.trim().is_empty() {
                                Some("Enter a translation first.")
                            } else {
                                (!checks.codes).then_some("Restore the original control codes.")
                            };
                        }
                        None => {
                            text_box(BACKGROUND, BORDER).show(ui, |ui| {
                                ui.set_min_size(egui::vec2(ui.available_width(), 44.0));
                                if answer_text.is_empty() {
                                    ui.label(RichText::new("No answer yet. Type a translation, or press Improve.")
                                        .color(DIM).italics());
                                } else {
                                    DraftText::view(ui, &row.boundaries, &row.original, answer_text);
                                }
                            });
                            if let Some(reason) = row.failure_reason() {
                                let (mark, color) = if row.status() == LineStatus::Partly {
                                    ("½", WARN)
                                } else {
                                    ("!", ERROR)
                                };
                                ui.label(RichText::new(format!("{mark} {reason}")).size(12.5).color(color));
                            } else if !answer_text.is_empty() {
                                let checks = Checks::new(ui, row, answer_text, &self.source, &self.target);
                                checks.show(ui, row, &self.source, &self.target);
                                review_reason = if row.status() == LineStatus::Reviewed {
                                    Some("This line is already reviewed. Edit it to review again.")
                                } else {
                                    (!checks.codes).then_some("Edit the translation to restore the original control codes.")
                                };
                            }
                        }
                    }
                    if let Some((_, _, name)) = retry {
                        ui.horizontal_wrapped(|ui| {
                            ui.add(egui::Spinner::new().size(12.0).color(ACCENT));
                            ui.label(gui::dim(&format!("Checking this line with {name}…")));
                        });
                    }
                    let suggestion = self.suggested.as_ref()
                        .filter(|(row, _)| *row == index && self.draft.is_none())
                        .map(|(_, suggestion)| suggestion);
                    if let Some(suggestion) = suggestion {
                        if suggestion.entry.meta.judge.is_some() {
                            ui.colored_label(OK, "✓ Reviewed with the scene, the speaker and the game’s names");
                            ui.colored_label(OK, "✓ Wrote a new translation");
                            ui.colored_label(OK, "✓ Final check: the new one reads better");
                        }
                        text_box(egui::Color32::from_rgb(24, 44, 46), ACCENT.gamma_multiply(0.5)).show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.colored_label(ACCENT, "Suggested");
                            DraftText::view(ui, &row.boundaries, &row.original, &suggestion.entry.t);
                            ui.label(gui::dim(&format!("Why: {}", suggestion.reason)));
                        });
                    }
                    if let Some((_, note)) = self.improve_note.as_ref().filter(|(row, _)| *row == index) {
                        ui.label(gui::dim(note));
                    }
                    ui.horizontal_wrapped(|ui| {
                        let needs_answer = answer_text.is_empty()
                            || matches!(row.status(), LineStatus::Failed | LineStatus::Partly);
                        let saving_reason = saving.then_some("Wait for the current edit to save.");
                        let editing_reason = saving_reason.or_else(|| retry.is_some().then_some("Wait for Improve to finish."));
                        if self.draft.is_some() {
                            let reason = review_reason.or(saving_reason)
                                .or_else(|| job_running.then_some("Wait for the editor to finish."));
                            if available(ui, reason, primary("✓ Mark reviewed")).clicked() {
                                action = Some(Action::Review);
                            }
                            if available(ui, (!has_undo).then_some("Nothing to undo.").or(saving_reason), button("↺ Undo")).clicked() {
                                action = Some(Action::Undo);
                            }
                            return;
                        }
                        let retry_reason = editing_reason
                            .or_else(|| job_running.then_some("Wait for the editor to finish."))
                            .or_else(|| app.busy_reason());
                        if suggestion.is_some() {
                            if available(ui, editing_reason, primary("✓ Use suggestion")).clicked() {
                                action = Some(Action::AcceptSuggestion);
                            }
                            if available(ui, editing_reason, button("Keep current")).clicked() {
                                action = Some(Action::KeepCurrent);
                            }
                            if icon_button(ui, "Edit", Icon::Edit, editing_reason).clicked() {
                                action = Some(Action::Scope(Scope::Edit));
                            }
                            return;
                        }
                        available_ui(ui, editing_reason, |ui| {
                            if needs_answer {
                                let retry_button = if retry.is_some() { button("✦ Improve") } else { primary("✦ Improve") };
                                if available(ui, retry_reason, retry_button).clicked() {
                                    action = Some(Action::Improve);
                                }
                            } else if available(ui, review_reason, primary("✓ Mark reviewed")).clicked() {
                                action = Some(Action::Review);
                            }
                            let edit = icon_button(ui, "Edit", Icon::Edit, None);
                            if edit.clicked() {
                                action = Some(Action::Scope(Scope::Edit));
                            }
                            if needs_answer {
                                if ui.add(button("Keep original")).clicked() {
                                    action = Some(Action::Scope(Scope::Keep));
                                }
                            } else {
                                edit.context_menu(|ui| {
                                    if ui.add(button("Keep original")).clicked() {
                                        action = Some(Action::Scope(Scope::Keep));
                                        ui.close_menu();
                                    }
                                });
                                if available(ui, retry_reason, button("✦ Improve")).clicked() {
                                    action = Some(Action::Improve);
                                }
                            }
                        });
                        if has_undo && available(ui, editing_reason, button("↺ Undo")).clicked() {
                            action = Some(Action::Undo);
                        }
                    });

                    let scene = model.scene(index);
                    if row.where_kind == Where::Dialogue || scene.len() > 1 {
                        section(ui, "This scene");
                        for i in scene {
                            let line = &model.rows[i];
                            context_row(ui, &line.original, line.answer.as_ref().map_or("—", |answer| &answer.t), i == index);
                        }
                    }
                    let others = &model.uses[&row.source_hash];
                    if others.len() > 1 {
                        section(ui, "Same text elsewhere");
                        egui::ScrollArea::vertical().max_height(120.0).show_rows(ui, 25.0, others.len(), |ui, range| {
                            for &i in &others[range] {
                                let related = &model.rows[i];
                                if context_row(ui, &related.detail, related.answer.as_ref().map_or("—", |answer| &answer.t), i == index).clicked() {
                                    action = Some(Action::Select(i));
                                }
                            }
                        });
                    }
                    if let Some(answer) = &row.answer {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(gui::dim("Last change"));
                            pass_pill(ui, answer.meta.pass);
                            if answer.meta.escape_spaces > 0 {
                                ui.label(gui::dim(&format!(
                                    "{} added escape separator{}",
                                    answer.meta.escape_spaces,
                                    if answer.meta.escape_spaces == 1 { "" } else { "s" },
                                )))
                                .on_hover_text("Spaces keep following letters from being read as part of a control code.");
                            }
                            if let Some(model) = &answer.meta.model {
                                ui.label(gui::dim(model));
                            }
                            if let Some(time) = &answer.meta.time {
                                let time = chrono::DateTime::parse_from_rfc3339(time)
                                    .map_or_else(|_| time.clone(), |date| date.format("%Y-%m-%d %H:%M UTC").to_string());
                                ui.label(gui::dim(&time));
                            }
                            if answer.meta.reviewed {
                                ui.label(gui::dim("reviewed"));
                            } else if answer.meta.pass == Pass::Manual {
                                ui.label(gui::dim("Not reviewed yet"));
                            }
                        });
                    }
                });
        }).response.rect;
        if let Some(scope) = self.choose_scope {
            self.scope_popup(ui, location, index, scope);
        }
        match action {
            Some(Action::Review) => self.review(ui.ctx(), index),
            Some(Action::Undo) => self.undo(ui.ctx(), index),
            Some(Action::Improve) => self.improve(ui.ctx(), app, index),
            Some(Action::AcceptSuggestion) => self.accept_suggestion(ui.ctx(), index),
            Some(Action::KeepCurrent) => self.suggested = None,
            Some(Action::Scope(scope)) => {
                self.suggested = None;
                self.edit_or_keep(ui.ctx(), index, scope);
            }
            Some(Action::Select(i)) if i != index => self.request_leave(Leave::Select(i)),
            _ => {}
        }
    }

    fn scope_popup(&mut self, ui: &egui::Ui, rect: egui::Rect, selected: usize, scope: Scope) {
        let model = self.model.as_ref().expect("scope prompt has a model");
        let row = &model.rows[selected];
        let places = &model.uses[&row.source_hash];
        let examples: Vec<_> = places
            .iter()
            .take(3)
            .map(|&i| {
                let related = &model.rows[i];
                format!("{} · {}", related.place, related.detail)
            })
            .collect();
        let mut pick = None;
        egui::Area::new(egui::Id::new("editor-scope"))
            .order(egui::Order::Foreground)
            .fixed_pos(rect.left_top() + egui::vec2(14.0, 236.0))
            .show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style()).inner_margin(12).show(ui, |ui| {
                    ui.set_width((rect.width() - 52.0).max(300.0));
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("This line is used in {} places", places.len())).color(INK).strong());
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.add(button("×").frame(false)).clicked() {
                                self.choose_scope = None;
                            }
                        });
                    });
                    ui.label(gui::dim(&examples.join(", ")));
                    if scope_option(ui, "Change it everywhere",
                        "One shared translation for this text in every game with the same language pair.", true)
                    {
                        pick = Some(false);
                    }
                    if scope_option(ui, "Change it only here",
                        "The other places keep the current translation. This game’s override travels in a translation pack.", false)
                    {
                        pick = Some(true);
                    }
                });
            });
        if let Some(local) = pick {
            self.apply_scope(ui.ctx(), selected, scope, local);
        } else if ui.input(|input| input.key_pressed(egui::Key::Escape)) {
            self.choose_scope = None;
        }
    }
}

enum Action {
    Review,
    Undo,
    Improve,
    AcceptSuggestion,
    KeepCurrent,
    Scope(Scope),
    Select(usize),
}

pub(super) struct Checks {
    codes: bool,
    tokens: usize,
    language: &'static str,
    fits: bool,
}

impl Checks {
    fn new(ui: &egui::Ui, row: &Row, text: &str, source: &str, target: &str) -> Self {
        let tokens = row.boundaries.spans(&row.original, &row.original).len();
        let visible = row.boundaries.separated(&row.original, text);
        Self {
            codes: row.boundaries.raw_ok(&row.original, text),
            tokens,
            language: completeness(&visible, source, target),
            fits: estimate_fit(ui, row.where_kind, &visible),
        }
    }

    fn show(&self, ui: &mut egui::Ui, row: &Row, source: &str, target: &str) {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            let codes = if self.codes && self.tokens > 0 {
                format!(
                    "✓ Codes match the original ({} of {})",
                    self.tokens, self.tokens
                )
            } else if self.codes {
                "✓ Codes match the original".into()
            } else {
                "! Codes differ from the original".into()
            };
            ui.label(
                RichText::new(codes)
                    .size(12.5)
                    .color(if self.codes { OK } else { ERROR }),
            );
            let (language, color) = match self.language {
                "complete" => (
                    format!("✓ Written in {}", gui::display_language(target)),
                    OK,
                ),
                "partial" => (
                    format!(
                        "½ Partly translated. {} text remains.",
                        gui::display_language(source)
                    ),
                    WARN,
                ),
                "untranslated" => (
                    format!("! {} text remains.", gui::display_language(source)),
                    ERROR,
                ),
                _ => ("Language check inconclusive".into(), MUTED),
            };
            ui.label(RichText::new(language).size(12.5).color(color));
            let window = if row.where_kind == Where::Dialogue {
                "message window"
            } else {
                "window"
            };
            let (text, color) = if self.fits {
                (format!("✓ Fits the {window} (estimate)"), OK)
            } else {
                (format!("! May overflow the {window} (estimate)"), WARN)
            };
            ui.label(RichText::new(text).size(12.5).color(color));
        });
    }
}

/// Estimate typical width in character cells. RPGMrt's real text-fit
/// measurement runs inside the game, with its fonts and control-code values.
fn estimate_fit(ui: &egui::Ui, kind: Where, text: &str) -> bool {
    let displayed = crate::codes::display_text(text);
    let (cells, lines) = if kind == Where::Dialogue {
        (58, 4)
    } else {
        (42, 3)
    };
    displayed.lines().count() <= lines
        && displayed.lines().all(|line| {
            ui.painter()
                .layout_no_wrap(line.into(), egui::FontId::proportional(14.5), INK)
                .size()
                .x
                <= 7.5 * cells as f32
        })
}

fn panel() -> egui::Frame {
    egui::Frame::new()
        .fill(PANEL)
        .corner_radius(10)
        .stroke(egui::Stroke::new(1.0_f32, BORDER))
}

fn text_box(fill: Color32, border: Color32) -> egui::Frame {
    egui::Frame::new()
        .fill(fill)
        .corner_radius(8)
        .stroke(egui::Stroke::new(1.0_f32, border))
        .inner_margin(egui::Margin::symmetric(12, 10))
}

fn button(text: &str) -> egui::Button<'_> {
    egui::Button::new(RichText::new(text).size(13.5))
        .fill(SECONDARY)
        .stroke(egui::Stroke::new(1.0_f32, BORDER))
        .corner_radius(8)
        .min_size(egui::vec2(36.0, TOUCH))
}

#[derive(Clone, Copy)]
enum Icon {
    Back,
    Export,
    Edit,
}

fn icon_button(ui: &mut egui::Ui, text: &str, icon: Icon, reason: Option<&str>) -> egui::Response {
    let caption = format!("    {text}");
    let button = if matches!(icon, Icon::Back) {
        egui::Button::new(RichText::new(&caption).size(13.0).color(MUTED))
            .frame(false)
            .min_size(egui::vec2(36.0, TOUCH))
    } else {
        button(&caption)
    };
    let response = available(ui, reason, button);
    let c = response.rect.left_center() + egui::vec2(14.0, 0.0);
    let stroke = egui::Stroke::new(1.3_f32, if response.enabled() { MUTED } else { DIM });
    let p = ui.painter();
    let xy = |x, y| c + egui::vec2(x, y);
    match icon {
        Icon::Back => {
            p.line_segment([xy(-4.0, 0.0), xy(4.0, 0.0)], stroke);
            p.line_segment([xy(-4.0, 0.0), xy(-0.5, -3.5)], stroke);
            p.line_segment([xy(-4.0, 0.0), xy(-0.5, 3.5)], stroke);
        }
        Icon::Export => {
            p.line_segment([xy(0.0, -5.0), xy(0.0, 2.0)], stroke);
            p.line_segment([xy(-3.5, -1.5), xy(0.0, -5.0)], stroke);
            p.line_segment([xy(3.5, -1.5), xy(0.0, -5.0)], stroke);
            p.line_segment([xy(-4.0, 4.0), xy(4.0, 4.0)], stroke);
        }
        Icon::Edit => {
            p.line_segment([xy(-4.0, 4.0), xy(3.0, -3.0)], stroke);
            p.line_segment([xy(0.0, -3.0), xy(3.0, 0.0)], stroke);
            p.line_segment([xy(-4.0, 4.0), xy(0.0, 3.0)], stroke);
        }
    }
    response
}

fn primary(text: &str) -> egui::Button<'_> {
    egui::Button::new(
        RichText::new(text)
            .size(13.5)
            .strong()
            .color(Color32::from_rgb(4, 32, 28)),
    )
    .fill(ACCENT)
    .stroke(egui::Stroke::new(1.0_f32, ACCENT))
    .corner_radius(8)
    .min_size(egui::vec2(36.0, TOUCH))
}

fn section(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text.to_uppercase()).size(11.0).color(DIM));
}

fn scope_option(ui: &mut egui::Ui, text: &str, description: &str, active: bool) -> bool {
    let res = egui::Frame::new()
        .fill(if active { ACTIVE } else { POPUP_FILL })
        .stroke(egui::Stroke::new(1.0_f32, BORDER))
        .corner_radius(7)
        .inner_margin(9)
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 3.0;
            ui.label(RichText::new(text).color(INK).strong());
            ui.label(gui::dim(description));
        });
    ui.interact(res.response.rect, ui.id().with(text), egui::Sense::click())
        .clicked()
}

fn line(ui: &egui::Ui, rect: egui::Rect) {
    ui.painter().hline(
        rect.x_range(),
        rect.bottom(),
        egui::Stroke::new(1.0_f32, POPUP_FILL),
    );
}

fn columns(rect: egui::Rect) -> [egui::Rect; 5] {
    let text = ((rect.width() - 26.0 - 150.0 - 64.0 - 64.0) / 2.0).max(20.0);
    let mut x = rect.left() + 12.0;
    [26.0, 150.0, text, text, 64.0].map(|w| {
        let area =
            egui::Rect::from_min_size(egui::pos2(x, rect.top()), egui::vec2(w, rect.height()));
        x += w + 10.0;
        area
    })
}

fn cell(ui: &egui::Ui, rect: egui::Rect, s: &str, size: f32, color: Color32) {
    let mut job = egui::text::LayoutJob::simple_singleline(
        s.replace(['\n', '\r'], " "),
        egui::FontId::proportional(size),
        color,
    );
    job.wrap.max_width = rect.width();
    job.wrap.max_rows = 1;
    let galley = ui.painter().layout_job(job);
    let start = rect.left_center() - egui::vec2(0.0, galley.size().y / 2.0);
    ui.painter()
        .with_clip_rect(rect)
        .galley(start, galley, color);
}

fn list_row(ui: &mut egui::Ui, row: &Row, width: f32, selected: bool) -> egui::Response {
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(width, ROW_HEIGHT), egui::Sense::click());
    if selected || response.hovered() {
        ui.painter().rect_filled(rect, 0, SECONDARY);
    }
    if selected {
        ui.painter().rect_filled(
            egui::Rect::from_min_size(rect.min, egui::vec2(2.0, rect.height())),
            0,
            ACCENT,
        );
    }
    line(ui, rect);
    let [status, loc, original, answer, pass] = columns(rect);
    let (mark, color, fill) = match row.status() {
        LineStatus::Pending => ("", DIM, ACTIVE),
        LineStatus::Failed => ("!", ERROR, Color32::from_rgb(57, 42, 45)),
        LineStatus::Partly => ("½", WARN, Color32::from_rgb(55, 51, 32)),
        LineStatus::Translated => ("", OK, Color32::from_rgb(30, 55, 47)),
        LineStatus::Kept => ("=", MUTED, ACTIVE),
        LineStatus::Reviewed => ("✓", Color32::from_rgb(4, 32, 28), ACCENT),
    };
    let center = status.center() - egui::vec2(2.0, 0.0);
    ui.painter().circle_filled(center, 9.0, fill);
    ui.painter().text(
        center,
        egui::Align2::CENTER_CENTER,
        mark,
        egui::FontId::proportional(11.0),
        color,
    );
    cell(
        ui,
        loc.translate(egui::vec2(0.0, -7.0)),
        &row.place,
        11.5,
        MUTED,
    );
    cell(
        ui,
        loc.translate(egui::vec2(0.0, 7.0)),
        &row.detail,
        11.5,
        DIM,
    );
    cell(ui, original, &row.original, 13.0, MUTED);
    let displayed = row
        .answer
        .as_ref()
        .map_or("No answer yet", |answer| &answer.t);
    let color = if row.status() == LineStatus::Partly {
        ERROR
    } else if row.answer.is_some() {
        INK
    } else {
        DIM
    };
    cell(ui, answer, displayed, 13.0, color);
    if let Some(kind) = row.pass() {
        paint_pass(ui, pass.left_center(), kind);
    }
    response
}

fn pass_pill(ui: &mut egui::Ui, pass: Pass) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(55.0, 20.0), egui::Sense::hover());
    paint_pass(ui, rect.left_center(), pass);
}

fn paint_pass(ui: &egui::Ui, pos: egui::Pos2, pass: Pass) {
    let (color, border) = match pass {
        Pass::Fast => (MUTED, BORDER),
        Pass::Quality | Pass::Improved => (
            Color32::from_rgb(165, 180, 252),
            Color32::from_rgb(59, 63, 107),
        ),
        Pass::Manual => (ACCENT, Color32::from_rgb(31, 92, 85)),
        Pass::Imported => (
            Color32::from_rgb(240, 171, 252),
            Color32::from_rgb(91, 52, 99),
        ),
    };
    let galley = ui.painter().layout_no_wrap(
        pass_label(pass).to_owned(),
        egui::FontId::proportional(11.0),
        color,
    );
    let rect = egui::Rect::from_min_size(
        pos - egui::vec2(0.0, 9.0),
        egui::vec2(galley.size().x + 12.0, 18.0),
    );
    ui.painter().rect_stroke(
        rect,
        5,
        egui::Stroke::new(1.0_f32, border),
        egui::StrokeKind::Inside,
    );
    ui.painter().galley(
        rect.left_center() + egui::vec2(6.0, -galley.size().y / 2.0),
        galley,
        color,
    );
}

fn context_row(ui: &mut egui::Ui, text: &str, answer: &str, active: bool) -> egui::Response {
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 19.0), egui::Sense::click());
    if active || response.hovered() {
        ui.painter().rect_filled(rect, 6, SECONDARY);
    }
    let width = (rect.width() - 22.0) / 2.0;
    for (i, s) in [text, answer].into_iter().enumerate() {
        let col = egui::Rect::from_min_size(
            rect.min + egui::vec2(6.0 + i as f32 * (width + 10.0), 0.0),
            egui::vec2(width, rect.height()),
        );
        cell(ui, col, s, 12.5, if active { INK } else { MUTED });
    }
    response
}
