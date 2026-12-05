//! Native controls for the editor list and line detail.

use egui::{Color32, RichText};

use super::{Draft, Editor, Leave};
use crate::gui::editor::{
    chips::DraftText,
    model::{Filter, LineStatus, Row},
};
use crate::gui::{self, available, i18n, theme::*, App};

const ROW_HEIGHT: f32 = 44.0;
const SECONDARY: Color32 = Color32::from_rgb(28, 32, 37);
const DIM: Color32 = Color32::from_rgb(111, 119, 130);
const ACTIVE: Color32 = Color32::from_rgb(36, 42, 49);

impl Editor {
    pub(in crate::gui) fn draw(&mut self, ui: &mut egui::Ui, app: &mut App) -> bool {
        let ctx = ui.ctx().clone();
        #[cfg(any(debug_assertions, test))]
        let capturing = app.screenshot.is_some();
        #[cfg(not(any(debug_assertions, test)))]
        let capturing = false;
        let close_request = !capturing && ctx.input(|input| input.viewport().close_requested());
        if close_request && (self.busy() || self.draft.as_ref().is_some_and(Draft::dirty)) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.request_leave(Leave::Close);
        }

        egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(16, 10))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = egui::vec2(8.0, 10.0);
                self.heading(ui);
                if let Some(error) = &self.error {
                    ui.colored_label(ERROR, error);
                }
                if self.model.is_none() {
                    if self.loading.is_some() {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label(i18n::tr("editor-loading"));
                        });
                    }
                    return;
                }

                self.filters(ui);
                self.update_filter(ui.ctx());
                let width = ui.available_width();
                let height = ui.available_height();
                let detail_width = (width * 0.36).clamp(360.0, 440.0);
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

        self.finish_leave(&ctx)
    }

    fn heading(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if ui.add(button(i18n::tr("editor-header-back"))).clicked() {
                self.request_leave(Leave::Back);
            }
            ui.label(
                RichText::new(i18n::tr("editor-header-title"))
                    .size(19.0)
                    .color(INK)
                    .strong(),
            );
        });
    }

    fn filters(&mut self, ui: &mut egui::Ui) {
        let counts = self
            .filtered
            .as_ref()
            .map_or([0; 3], |result| result.counts);
        ui.horizontal(|ui| {
            egui::Frame::new()
                .fill(PANEL)
                .corner_radius(8)
                .stroke(egui::Stroke::new(1.0_f32, BORDER))
                .inner_margin(egui::Margin::symmetric(9, 0))
                .show(ui, |ui| {
                    ui.label(gui::dim("⌕"));
                    ui.add_sized(
                        [280.0, TOUCH - 2.0],
                        egui::TextEdit::singleline(&mut self.query.search)
                            .frame(false)
                            .hint_text(i18n::tr("editor-search-hint")),
                    );
                });
            for ((filter, count), i) in Filter::GUI_VALUES.into_iter().zip(counts).zip(0..) {
                ui.push_id(i, |ui| {
                    let text = filter.chip_label(count);
                    let selected = self.query.status == filter;
                    let pill =
                        egui::Button::new(RichText::new(&text).size(13.5).color(if selected {
                            ACCENT
                        } else {
                            INK
                        }))
                        .fill(if selected { ACTIVE } else { PANEL })
                        .stroke(egui::Stroke::new(
                            1.0_f32,
                            if selected { ACCENT } else { BORDER },
                        ))
                        .corner_radius(8)
                        .min_size(egui::vec2(36.0, TOUCH));
                    if ui.add(pill).clicked() {
                        self.query.status = filter;
                    }
                });
            }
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
            let where_width = measure_where_width(ui, &model.rows, indices, width);
            let (header, _) = ui.allocate_exact_size(egui::vec2(width, 32.0), egui::Sense::hover());
            let cols = columns(header, where_width);
            for (i, key) in [
                (1, "editor-column-where"),
                (2, "editor-column-original"),
                (3, "editor-column-translation"),
            ] {
                cell(ui, cols[i], &i18n::tr(key), 11.0, DIM);
            }
            line(ui, header);
            egui::ScrollArea::vertical()
                .id_salt(("editor-rows", self.query.status as u8, &self.query.search))
                .auto_shrink([false, false])
                .max_height((height - 64.0).max(0.0))
                .show_rows(ui, ROW_HEIGHT, indices.len(), |ui, range| {
                    for &i in &indices[range] {
                        if list_row(ui, &model.rows[i], width, where_width, Some(i) == selected)
                            .clicked()
                        {
                            pick = Some(i);
                        }
                    }
                });
            ui.separator();
            ui.horizontal(|ui| {
                ui.set_min_height(30.0);
                ui.add_space(12.0);
                let matched = gui::format_count(indices.len());
                let total_count = model.rows.len();
                let total = gui::format_count(total_count);
                let caption = if self.filtering.is_some() {
                    i18n::tr("editor-footer-filtering")
                } else if !self.query.search.trim().is_empty() {
                    i18n::tr_args(
                        "editor-footer-search-matches",
                        &[
                            ("matched", matched.into()),
                            ("total", total_count.into()),
                            ("total_formatted", total.into()),
                        ],
                    )
                } else if indices.len() == total_count {
                    let visible = ((height - 64.0).max(0.0) / ROW_HEIGHT) as usize;
                    i18n::tr_args(
                        "editor-footer-showing",
                        &[
                            (
                                "shown",
                                gui::format_count(visible.min(indices.len())).into(),
                            ),
                            ("total", total_count.into()),
                            ("total_formatted", total.into()),
                        ],
                    )
                } else {
                    i18n::tr_args(
                        "editor-footer-showing",
                        &[
                            ("shown", matched.into()),
                            ("total", total_count.into()),
                            ("total_formatted", total.into()),
                        ],
                    )
                };
                ui.label(gui::dim(&caption));
                if self.saving.is_some() {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add_space(12.0);
                        ui.label(gui::dim(&i18n::tr("editor-footer-saving")));
                    });
                }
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
                ui.centered_and_justified(|ui| {
                    ui.label(gui::dim(&i18n::tr("editor-detail-no-matches")))
                });
            });
            return;
        };
        self.ensure_draft();
        let mut action = None;
        let job_running = self.working();
        let saving = self.saving.is_some();
        let retry = self.improving.as_ref().filter(|(i, _, _)| *i == index);
        let model = self.model.as_ref().expect("selected row has a model");
        let row = &model.rows[index];
        panel().inner_margin(14).show(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt(("editor-detail", index))
                .max_height((height - 30.0).max(0.0))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 9.0;
                    section(ui, &i18n::tr("editor-detail-original"));
                    text_box(SECONDARY, BORDER).show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        DraftText::view(ui, &row.boundaries, &row.original, &row.original);
                    });
                    section(ui, &i18n::tr("editor-detail-translation"));
                    let draft = self.draft.as_mut().expect("selected row has a draft");
                    let border = if draft.dirty() { ACCENT } else { BORDER };
                    text_box(BACKGROUND, border).show(ui, |ui| {
                        ui.set_min_size(egui::vec2(ui.available_width(), 52.0));
                        if draft
                            .text
                            .edit(ui, &row.boundaries, &row.original, &mut draft.focused)
                        {
                            self.save_error = None;
                        }
                    });
                    let current_text = draft.text.text();
                    let dirty = draft.dirty();
                    let codes_ok = row.boundaries.raw_ok(&row.original, &current_text);
                    ui.label(gui::dim(&row.translation_source_label()));

                    let saving_reason = saving.then(|| i18n::tr("editor-disabled-saving"));
                    let editing_reason = saving_reason.or_else(|| {
                        retry
                            .is_some()
                            .then(|| i18n::tr("editor-disabled-improving"))
                    });
                    let save_reason = editing_reason
                        .clone()
                        .or_else(|| (!dirty).then(|| i18n::tr("editor-disabled-no-changes")))
                        .or_else(|| {
                            current_text
                                .trim()
                                .is_empty()
                                .then(|| i18n::tr("editor-save-empty"))
                        })
                        .or_else(|| (!codes_ok).then(|| i18n::tr("editor-save-codes-mismatch")));
                    let improve_reason = editing_reason
                        .or_else(|| job_running.then(|| i18n::tr("editor-disabled-editor-busy")))
                        .or_else(|| app.busy_reason().map(str::to_owned));

                    ui.horizontal_wrapped(|ui| {
                        if available(
                            ui,
                            save_reason.as_deref(),
                            primary(i18n::tr("editor-action-save")),
                        )
                        .clicked()
                        {
                            action = Some(Action::Save);
                        }
                        if available(
                            ui,
                            improve_reason.as_deref(),
                            button(i18n::tr("editor-action-improve")),
                        )
                        .clicked()
                        {
                            action = Some(Action::Improve);
                        }
                        if dirty && !codes_ok {
                            ui.colored_label(ERROR, i18n::tr("editor-save-codes-mismatch"));
                        } else if let Some(err) = &self.save_error {
                            ui.colored_label(ERROR, err);
                        }
                    });

                    if let Some((_, _, name)) = retry {
                        ui.horizontal_wrapped(|ui| {
                            ui.add(egui::Spinner::new().size(12.0).color(ACCENT));
                            ui.label(gui::dim(&i18n::tr_args(
                                "editor-detail-improving",
                                &[("name", name.as_str().into())],
                            )));
                        });
                    }
                    if let Some((_, note)) =
                        self.improve_note.as_ref().filter(|(row, _)| *row == index)
                    {
                        ui.label(gui::dim(note));
                    }
                });
        });
        match action {
            Some(Action::Save) => {
                self.save_draft(ui.ctx());
            }
            Some(Action::Improve) => self.improve(ui.ctx(), app, index),
            None => {}
        }
    }
}

enum Action {
    Save,
    Improve,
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

fn button(text: impl Into<String>) -> egui::Button<'static> {
    egui::Button::new(RichText::new(text).size(13.5))
        .fill(SECONDARY)
        .stroke(egui::Stroke::new(1.0_f32, BORDER))
        .corner_radius(8)
        .min_size(egui::vec2(36.0, TOUCH))
}

fn primary(text: impl Into<String>) -> egui::Button<'static> {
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
    ui.label(RichText::new(text).size(11.0).color(DIM));
}

fn line(ui: &egui::Ui, rect: egui::Rect) {
    ui.painter().hline(
        rect.x_range(),
        rect.bottom(),
        egui::Stroke::new(1.0_f32, POPUP_FILL),
    );
}

fn measure_where_width(ui: &egui::Ui, rows: &[Row], indices: &[usize], total_width: f32) -> f32 {
    let header_w = ui.fonts(|f| {
        f.layout_no_wrap(
            i18n::tr("editor-column-where"),
            egui::FontId::proportional(11.0),
            DIM,
        )
        .size()
        .x
    });
    let mut widest = header_w;
    for &i in indices.iter().take(40) {
        let row = &rows[i];
        let detail_w = ui.fonts(|f| {
            f.layout_no_wrap(row.detail.clone(), egui::FontId::proportional(11.5), DIM)
                .size()
                .x
        });
        widest = widest.max(detail_w);
    }
    let max_where = (total_width * 0.28).clamp(160.0, 260.0);
    (widest + 8.0).clamp(160.0, max_where)
}

fn columns(rect: egui::Rect, where_width: f32) -> [egui::Rect; 4] {
    let text = ((rect.width() - 26.0 - where_width - 54.0) / 2.0).max(20.0);
    let mut x = rect.left() + 12.0;
    [26.0, where_width, text, text].map(|w| {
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

fn list_row(
    ui: &mut egui::Ui,
    row: &Row,
    width: f32,
    where_width: f32,
    selected: bool,
) -> egui::Response {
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
    let [status, loc, original, answer] = columns(rect, where_width);
    let (mark, color, fill) = match row.status() {
        LineStatus::Pending => ("", DIM, ACTIVE),
        LineStatus::Failed => ("!", ERROR, Color32::from_rgb(57, 42, 45)),
        LineStatus::Partly => ("½", WARN, Color32::from_rgb(55, 51, 32)),
        LineStatus::Translated | LineStatus::Kept | LineStatus::Reviewed => {
            ("", OK, Color32::from_rgb(30, 55, 47))
        }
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
    let (displayed, color) = match &row.answer {
        Some(answer) => (
            std::borrow::Cow::Borrowed(answer.t.as_str()),
            if row.status() == LineStatus::Partly {
                ERROR
            } else {
                INK
            },
        ),
        None if row.status() == LineStatus::Failed => (
            std::borrow::Cow::Owned(i18n::tr("editor-row-failed")),
            ERROR,
        ),
        None => (
            std::borrow::Cow::Owned(i18n::tr("editor-row-no-answer")),
            DIM,
        ),
    };
    cell(ui, answer, &displayed, 13.0, color);
    response
}
