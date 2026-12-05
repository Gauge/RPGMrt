use super::theme::{self, ACCENT, MUTED, WARN};
use crate::activity::format_count;
use crate::pipeline::{Section, SectionProgress, Sections};
use egui::{Color32, Id, RichText, Ui};
use std::collections::BTreeMap;

const PAUSED: Color32 = Color32::from_rgb(0x5b, 0x64, 0x70);
const TRACK: Color32 = Color32::from_rgb(0x32, 0x3a, 0x43);
const MIN_WIDTH: f32 = 84.0;
const GAP: f32 = 3.0;

fn name(section: Section) -> &'static str {
    match section {
        Section::Menus => "Menus",
        Section::Story => "Story",
        Section::Other => "Other",
        Section::OnScreen => "On screen",
        Section::Area => "This area",
    }
}

pub(super) fn headline(
    sections: &Sections,
    auto_fix: bool,
    stopped: bool,
    fallback: &str,
) -> String {
    let current = sections.current.as_ref();
    let label = if stopped {
        "Auto fix stopped"
    } else if auto_fix {
        "Auto fix"
    } else {
        match current.map(|work| work.section) {
            Some(Section::Menus) => "Translating menus",
            Some(Section::Story) => "Translating story",
            Some(Section::Other) => "Translating other text",
            Some(Section::OnScreen | Section::Area) => "Translating what's on screen",
            None => fallback,
        }
    };
    if let Some(place) = current.and_then(|work| work.place.as_deref()) {
        format!("{label} · {place}")
    } else {
        label.to_owned()
    }
}

fn widths(rows: &[&SectionProgress], available: f32) -> Vec<f32> {
    let usable = available - GAP * rows.len().saturating_sub(1) as f32;
    let extra = (usable - MIN_WIDTH * rows.len() as f32).max(0.0);
    let total = rows
        .iter()
        .map(|row| row.total.max(1))
        .sum::<usize>()
        .max(1) as f32;
    rows.iter()
        .map(|row| MIN_WIDTH + extra * row.total.max(1) as f32 / total)
        .collect()
}

fn fill(row: &SectionProgress, previous: f32) -> f32 {
    if row.total == 0 {
        return 0.0;
    }
    (row.done.min(row.total) as f32 / row.total as f32).max(previous)
}

pub(super) struct Card<'a> {
    pub id: Id,
    pub headline: &'a str,
    pub sections: &'a Sections,
    pub stopped: bool,
    pub failed: usize,
    pub tooltip: &'a str,
}

impl Card<'_> {
    pub fn draw(self, ui: &mut Ui) {
        ui.add_space(10.0);
        theme::card().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            let work = self.sections.current.as_ref();
            let ready = work.and_then(|work| {
                let seconds = work.time_left?.as_secs_f64();
                (seconds > 0.0 && !self.stopped).then(|| {
                    format!(
                        "{} ready in about {} min",
                        name(work.section),
                        format_count((seconds / 60.0).ceil() as usize)
                    )
                })
            });
            if let Some(ready) = ready {
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(RichText::new(ready).color(MUTED));
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            ui.add(
                                egui::Label::new(RichText::new(self.headline).strong()).truncate(),
                            );
                        });
                    });
                });
            } else {
                ui.strong(self.headline);
            }
            ui.add_space(6.0);

            let auto_fix = self
                .sections
                .progress
                .iter()
                .any(|row| row.section == Section::Area);
            let rows: Vec<_> = self
                .sections
                .progress
                .iter()
                .filter(|row| row.total > 0 || auto_fix)
                .collect();
            let held_id = self.id.with("section fills");
            let mut held: BTreeMap<Section, f32> = ui
                .data_mut(|data| data.get_temp(held_id))
                .unwrap_or_default();
            let available = ui.available_width();
            let per_row = (((available + GAP) / (MIN_WIDTH + GAP)).floor() as usize).max(1);
            for chunk in rows.chunks(per_row) {
                let sizes = widths(chunk, available);
                let response =
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Min), |ui| {
                        ui.spacing_mut().item_spacing.x = GAP;
                        for (i, (&row, width)) in chunk.iter().zip(sizes).enumerate() {
                            ui.allocate_ui_with_layout(
                                egui::vec2(width, 48.0),
                                egui::Layout::top_down(egui::Align::Min),
                                |ui| {
                                    ui.spacing_mut().item_spacing.y = 2.0;
                                    let (track, _) = ui.allocate_exact_size(
                                        egui::vec2(width, 12.0),
                                        egui::Sense::hover(),
                                    );
                                    let round = egui::CornerRadius {
                                        nw: if i == 0 { 6 } else { 0 },
                                        sw: if i == 0 { 6 } else { 0 },
                                        ne: if i + 1 == chunk.len() { 6 } else { 0 },
                                        se: if i + 1 == chunk.len() { 6 } else { 0 },
                                    };
                                    ui.painter().rect_filled(track, round, TRACK);
                                    let frac = fill(
                                        row,
                                        held.get(&row.section).copied().unwrap_or_default(),
                                    );
                                    held.insert(row.section, frac);
                                    let color = if self.stopped {
                                        PAUSED
                                    } else if row.section == Section::OnScreen {
                                        WARN
                                    } else {
                                        ACCENT
                                    };
                                    if frac > 0.0 {
                                        let mut filled = track;
                                        filled.max.x = filled.min.x + filled.width() * frac;
                                        ui.painter()
                                            .with_clip_rect(filled)
                                            .rect_filled(track, round, color);
                                    }
                                    let active =
                                        work.is_some_and(|work| work.section == row.section);
                                    let text_color = if active {
                                        ui.visuals().text_color()
                                    } else {
                                        MUTED
                                    };
                                    ui.label(
                                        RichText::new(name(row.section))
                                            .color(text_color)
                                            .size(12.5),
                                    );
                                    let detail = if row.done >= row.total {
                                        "Ready".into()
                                    } else {
                                        format!(
                                            "{} / {}",
                                            format_count(row.done),
                                            format_count(row.total)
                                        )
                                    };
                                    ui.label(RichText::new(detail).color(text_color).size(12.5));
                                },
                            );
                        }
                    });
                if !self.tooltip.is_empty() {
                    response.response.on_hover_text(self.tooltip);
                }
            }
            ui.data_mut(|data| data.insert_temp(held_id, held));
            if self.failed > 0 {
                ui.label(
                    RichText::new(format!("{} failed", format_count(self.failed))).color(WARN),
                );
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_section_and_more_lines_preserve_the_completed_fill() {
        let mut story = SectionProgress {
            section: Section::Story,
            done: 8,
            total: 10,
        };
        let before = fill(&story, 0.0);
        story.total = 20;
        let live = SectionProgress {
            section: Section::OnScreen,
            done: 0,
            total: 2,
        };
        assert_eq!(fill(&story, before), before);
        let rows = widths(&[&live, &story], 195.0);
        assert!(rows.iter().all(|width| *width >= MIN_WIDTH));
        assert!((rows.iter().sum::<f32>() + GAP - 195.0).abs() < 0.01);
    }
}
