use super::i18n::{self, format_count};
use super::theme::{self, ACCENT, ERROR, MUTED, WARN};
use crate::pipeline::{Section, SectionProgress, Sections};
use egui::{Color32, FontId, Id, RichText, Ui};
use std::time::Duration;

const PAUSED: Color32 = Color32::from_rgb(0x5b, 0x64, 0x70);
const TRACK: Color32 = Color32::from_rgb(0x33, 0x39, 0x44);
const MIN_WIDTH: f32 = 104.0;
const GAP: f32 = 4.0;
const TRACK_HEIGHT: f32 = 8.0;
const MIN_MARK: f32 = 3.0;

pub(super) const ORDER: [Section; 4] = [
    Section::OnScreen,
    Section::Menus,
    Section::Story,
    Section::Other,
];

fn name(section: Section) -> String {
    match section {
        Section::OnScreen | Section::Area => i18n::tr("game-sections-screen"),
        Section::Menus => i18n::tr("game-sections-menus"),
        Section::Story => i18n::tr("game-sections-story"),
        Section::Other => i18n::tr("game-sections-other"),
    }
}

/// Format remaining duration for the bar header: "about 6 min" or "about 3 h".
pub(super) fn format_eta(duration: Duration) -> String {
    let mins = (duration.as_secs_f64() / 60.0).ceil().max(1.0) as usize;
    if mins >= 60 {
        let hours = (mins + 30) / 60;
        i18n::tr_args(
            "game-sections-eta-hours",
            &[
                ("count", hours.into()),
                ("formatted", format_count(hours).into()),
            ],
        )
    } else {
        i18n::tr_args(
            "game-sections-eta-minutes",
            &[
                ("count", mins.into()),
                ("formatted", format_count(mins).into()),
            ],
        )
    }
}

/// Compact count used only when the full number does not fit in a section column.
fn short_count(n: usize) -> String {
    if n >= 10_000 {
        i18n::tr_args(
            "game-sections-short-thousands",
            &[(
                "value",
                ((n as f64 / 1000.0).round() as usize).to_string().into(),
            )],
        )
    } else if n >= 1_000 {
        i18n::tr_args(
            "game-sections-short-thousands",
            &[("value", i18n::format_decimal(n as f64 / 1000.0, 1).into())],
        )
    } else {
        format_count(n)
    }
}

/// Ensure all four standard sections (`Screen`, `Menus`, `Story`, `Other`) are
/// present in canonical order.
pub(super) fn canonical_rows(sections: &Sections) -> [SectionProgress; 4] {
    ORDER.map(|sec| {
        sections.get(sec).cloned().unwrap_or(SectionProgress {
            section: sec,
            done: 0,
            total: 0,
            queued: 0,
            failed: 0,
        })
    })
}

fn widths_with_mins(rows: &[SectionProgress], min_widths: &[f32], available: f32) -> Vec<f32> {
    let count = rows.len().max(1) as f32;
    let usable = (available - GAP * (rows.len().saturating_sub(1) as f32)).max(count);
    let clamped: Vec<f32> = min_widths
        .iter()
        .map(|&min_w| min_w.min(usable / count))
        .collect();
    let min_sum: f32 = clamped.iter().sum();
    let extra = (usable - min_sum).max(0.0);
    let total = rows
        .iter()
        .map(|row| row.total.max(1))
        .sum::<usize>()
        .max(1) as f32;
    rows.iter()
        .zip(clamped)
        .map(|(row, min_w)| min_w + extra * row.total.max(1) as f32 / total)
        .collect()
}

#[cfg(test)]
fn widths(rows: &[SectionProgress], available: f32) -> Vec<f32> {
    let mins = vec![MIN_WIDTH; rows.len()];
    widths_with_mins(rows, &mins, available)
}

fn text_width(ui: &Ui, text: &str, size: f32) -> f32 {
    ui.fonts(|fonts| {
        fonts
            .layout_no_wrap(text.to_owned(), FontId::proportional(size), theme::INK)
            .size()
            .x
    })
}

fn format_ratio(ui: &Ui, done: usize, total: usize, max_width: f32) -> String {
    let full = format!("{} / {}", format_count(done), format_count(total));
    if text_width(ui, &full, 12.5) <= max_width {
        full
    } else {
        format!("{} / {}", short_count(done), short_count(total))
    }
}

pub(super) struct Card<'a> {
    pub id: Id,
    pub headline: &'a str,
    pub speed: &'a str,
    pub sections: &'a Sections,
    pub stopped: bool,
}

impl Card<'_> {
    pub fn draw(self, ui: &mut Ui) {
        let _ = self.id;
        ui.add_space(10.0);
        theme::card().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if !self.speed.is_empty() {
                        ui.label(RichText::new(self.speed).color(MUTED));
                    }
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.add(
                            egui::Label::new(RichText::new(self.headline).color(ACCENT).strong())
                                .wrap(),
                        );
                    });
                });
            });
            ui.add_space(7.0);

            let rows = canonical_rows(self.sections);
            let available = ui.available_width();
            let min_widths: Vec<f32> = rows
                .iter()
                .map(|row| MIN_WIDTH.max(text_width(ui, &name(row.section), 12.5) + 8.0))
                .collect();
            let sizes = widths_with_mins(&rows, &min_widths, available);
            let any_extra = rows.iter().any(|r| r.queued > 0 || r.failed > 0);
            let col_height = if any_extra { 64.0 } else { 48.0 };

            ui.with_layout(egui::Layout::left_to_right(egui::Align::Min), |ui| {
                ui.spacing_mut().item_spacing.x = GAP;
                for (row, width) in rows.iter().zip(sizes) {
                    ui.allocate_ui_with_layout(
                        egui::vec2(width, col_height),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            let (track, _) = ui.allocate_exact_size(
                                egui::vec2(width, TRACK_HEIGHT),
                                egui::Sense::hover(),
                            );
                            let round = egui::CornerRadius::same(4);
                            ui.painter().rect_filled(track, round, TRACK);

                            let denom =
                                row.total.max(row.done + row.queued + row.failed).max(1) as f32;
                            let done_color = if self.stopped { PAUSED } else { ACCENT };
                            if row.done > 0 && row.total > 0 {
                                let frac = (row.done.min(row.total) as f32 / denom).clamp(0.0, 1.0);
                                let mut done_rect = track;
                                done_rect.max.x = done_rect.min.x + track.width() * frac;
                                ui.painter()
                                    .with_clip_rect(done_rect)
                                    .rect_filled(track, round, done_color);
                            }

                            let fail_w = if row.failed > 0 {
                                (track.width() * (row.failed as f32 / denom))
                                    .max(MIN_MARK)
                                    .min(track.width())
                            } else {
                                0.0
                            };
                            if fail_w > 0.0 {
                                let mut fail_rect = track;
                                fail_rect.min.x = track.max.x - fail_w;
                                ui.painter()
                                    .with_clip_rect(fail_rect)
                                    .rect_filled(track, round, ERROR);
                            }

                            let queue_w = if row.queued > 0 {
                                (track.width() * (row.queued as f32 / denom))
                                    .max(MIN_MARK)
                                    .min((track.width() - fail_w).max(0.0))
                            } else {
                                0.0
                            };
                            if queue_w > 0.0 {
                                let mut queue_rect = track;
                                queue_rect.max.x = track.max.x - fail_w;
                                queue_rect.min.x = (queue_rect.max.x - queue_w).max(track.min.x);
                                ui.painter()
                                    .with_clip_rect(queue_rect)
                                    .rect_filled(track, round, WARN);
                            }

                            ui.add_space(3.0);
                            ui.label(
                                RichText::new(name(row.section))
                                    .color(theme::INK)
                                    .size(12.5),
                            );
                            let ratio = format_ratio(ui, row.done, row.total, width - 2.0);
                            ui.label(RichText::new(ratio).color(MUTED).size(12.5));

                            if row.queued > 0 || row.failed > 0 {
                                let mut job = egui::text::LayoutJob::default();
                                let font = FontId::proportional(11.5);
                                let full_extra = match (row.queued > 0, row.failed > 0) {
                                    (true, true) => i18n::tr_args(
                                        "game-sections-queued-and-failed",
                                        &[
                                            ("queued", row.queued.into()),
                                            ("queued_formatted", format_count(row.queued).into()),
                                            ("failed", row.failed.into()),
                                            ("failed_formatted", format_count(row.failed).into()),
                                        ],
                                    ),
                                    (true, false) => i18n::tr_args(
                                        "game-sections-queued",
                                        &[
                                            ("count", row.queued.into()),
                                            ("formatted", format_count(row.queued).into()),
                                        ],
                                    ),
                                    (false, true) => i18n::tr_args(
                                        "game-sections-failed",
                                        &[
                                            ("count", row.failed.into()),
                                            ("formatted", format_count(row.failed).into()),
                                        ],
                                    ),
                                    (false, false) => String::new(),
                                };
                                let compact = text_width(ui, &full_extra, 11.5) > width - 2.0;
                                let fmt = |n| {
                                    if compact {
                                        short_count(n)
                                    } else {
                                        format_count(n)
                                    }
                                };
                                if row.queued > 0 {
                                    job.append(
                                        &i18n::tr_args(
                                            "game-sections-queued",
                                            &[
                                                ("count", row.queued.into()),
                                                ("formatted", fmt(row.queued).into()),
                                            ],
                                        ),
                                        0.0,
                                        egui::TextFormat::simple(font.clone(), WARN),
                                    );
                                }
                                if row.queued > 0 && row.failed > 0 {
                                    job.append(
                                        " · ",
                                        0.0,
                                        egui::TextFormat::simple(font.clone(), MUTED),
                                    );
                                }
                                if row.failed > 0 {
                                    job.append(
                                        &i18n::tr_args(
                                            "game-sections-failed",
                                            &[
                                                ("count", row.failed.into()),
                                                ("formatted", fmt(row.failed).into()),
                                            ],
                                        ),
                                        0.0,
                                        egui::TextFormat::simple(font, ERROR),
                                    );
                                }
                                ui.label(job);
                            }
                        },
                    );
                }
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn widths_respect_minimum_and_fill_available_space_under_extremes() {
        let rows = [
            SectionProgress {
                section: Section::OnScreen,
                done: 1,
                total: 3,
                queued: 2,
                failed: 0,
            },
            SectionProgress {
                section: Section::Menus,
                done: 120,
                total: 140,
                queued: 0,
                failed: 0,
            },
            SectionProgress {
                section: Section::Story,
                done: 9_200,
                total: 40_000,
                queued: 40,
                failed: 12,
            },
            SectionProgress {
                section: Section::Other,
                done: 0,
                total: 18_000,
                queued: 0,
                failed: 0,
            },
        ];
        let sizes = widths(&rows, 800.0);
        assert_eq!(sizes.len(), 4);
        assert!(sizes.iter().all(|w| *w >= MIN_WIDTH));
        assert!(sizes[2] > sizes[3] && sizes[3] > sizes[1] && sizes[1] > sizes[0]);
        assert!((sizes.iter().sum::<f32>() + GAP * 3.0 - 800.0).abs() < 0.01);
    }

    #[test]
    fn eta_and_short_counts_format_cleanly() {
        assert_eq!(format_eta(Duration::from_secs(60)), "about 1 min");
        assert_eq!(format_eta(Duration::from_secs(360)), "about 6 min");
        assert_eq!(format_eta(Duration::from_secs(10_800)), "about 3 h");
        assert_eq!(short_count(950), "950");
        assert_eq!(short_count(1_900), "1.9k");
        assert_eq!(short_count(40_000), "40k");
    }
}
