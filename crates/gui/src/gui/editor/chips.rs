use crate::codes::EscapeBoundaries;
use crate::gui::i18n;
use egui::{Color32, RichText};

#[derive(Clone, Debug, PartialEq, Eq)]
enum Part {
    Text(String),
    Code(String),
}

/// Each token is a separate value. The native text fields never receive the
/// token bytes, so cursor movement, selection, paste and IME cannot split it.
pub(super) struct DraftText {
    parts: Vec<Part>,
    moving: Option<usize>,
}

impl DraftText {
    pub(super) fn new(boundaries: &EscapeBoundaries, source: &str, text: &str) -> Self {
        let mut parts = Vec::new();
        let mut end = 0;
        for code in boundaries.spans(source, text) {
            parts.push(Part::Text(text[end..code.start].into()));
            end = code.end;
            parts.push(Part::Code(text[code].into()));
        }
        parts.push(Part::Text(text[end..].into()));
        Self {
            parts,
            moving: None,
        }
    }

    pub(super) fn text(&self) -> String {
        self.parts
            .iter()
            .map(|part| match part {
                Part::Code(text) | Part::Text(text) => text.as_str(),
            })
            .collect()
    }

    fn remove(&mut self, index: usize) -> String {
        let Part::Code(code) = self.parts.remove(index) else {
            unreachable!()
        };
        let Part::Text(after) = self.parts.remove(index) else {
            unreachable!()
        };
        let Part::Text(before) = &mut self.parts[index - 1] else {
            unreachable!()
        };
        before.push_str(&after);
        self.moving = None;
        code
    }

    fn insert(&mut self, index: usize, char_index: usize, code: String) {
        let Part::Text(text) = &mut self.parts[index] else {
            unreachable!()
        };
        let byte = text
            .char_indices()
            .nth(char_index)
            .map_or(text.len(), |(i, _)| i);
        let tail = text.split_off(byte);
        self.parts.insert(index + 1, Part::Text(tail));
        self.parts.insert(index + 1, Part::Code(code));
    }

    fn move_to(&mut self, from: usize, mut index: usize, mut cursor: usize) {
        if index == from + 1 {
            if let Part::Text(text) = &self.parts[from - 1] {
                cursor += text.chars().count();
            }
        }
        if index > from {
            index -= 2;
        }
        let code = self.remove(from);
        self.insert(index, cursor, code);
    }

    pub(super) fn view(ui: &mut egui::Ui, boundaries: &EscapeBoundaries, source: &str, text: &str) {
        let model = Self::new(boundaries, source, text);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            ui.spacing_mut().interact_size.y = 18.0;
            for part in model.parts {
                match part {
                    Part::Code(code) => {
                        ui.add(chip(&code).sense(egui::Sense::hover()));
                    }
                    Part::Text(text) if !text.is_empty() => {
                        ui.label(RichText::new(text).size(14.5));
                    }
                    Part::Text(_) => {}
                }
            }
        });
    }

    pub(super) fn edit(
        &mut self,
        ui: &mut egui::Ui,
        boundaries: &EscapeBoundaries,
        original: &str,
        focused: &mut bool,
    ) -> bool {
        let width = ui.available_width().max(14.0);
        let mut changed = false;
        let mut remove = None;
        let mut move_to = None;
        let mut last_cursor = (0, 0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            let font = egui::FontId::proportional(14.5);
            let initial_focus = *focused;
            let n = self.parts.len();
            for (i, part) in self.parts.iter_mut().enumerate() {
                match part {
                    Part::Text(text) => {
                        let measures =
                            ui.painter()
                                .layout_no_wrap(text.clone(), font.clone(), Color32::WHITE);
                        let desired = if n == 1 {
                            width
                        } else {
                            (measures.size().x + 10.0).clamp(14.0, width)
                        };
                        let mut edit = egui::TextEdit::multiline(text)
                            .font(font.clone())
                            .frame(false)
                            .margin(egui::vec2(0.0, 2.0))
                            .desired_rows(1)
                            .desired_width(desired);
                        if n == 1 {
                            edit = edit.hint_text(i18n::tr("editor-draft-hint"));
                        }
                        let output = edit.id(ui.id().with(i)).show(ui);
                        if initial_focus && i + 1 == n {
                            output.response.request_focus();
                            *focused = false;
                        }
                        let cursor = output
                            .cursor_range
                            .map_or(text.chars().count(), |range| range.primary.ccursor.index);
                        if output.response.has_focus() {
                            last_cursor = (i, cursor);
                        }
                        if output.response.clicked() {
                            if let Some(from) = self.moving {
                                move_to = Some((from, i, cursor));
                            }
                        }
                        changed |= output.response.changed();
                    }
                    Part::Code(code) => {
                        let selected = self.moving == Some(i);
                        let response = ui.add(
                            chip(code)
                                .selected(selected)
                                .min_size(egui::vec2(36.0, 36.0)),
                        );
                        if response.clicked() {
                            self.moving = if selected { None } else { Some(i) };
                            response.request_focus();
                        }
                        if selected
                            && response.has_focus()
                            && ui.input(|input| {
                                input.key_pressed(egui::Key::Delete)
                                    || input.key_pressed(egui::Key::Backspace)
                            })
                        {
                            remove = Some(i);
                        }
                        response
                            .on_hover_text(i18n::tr("editor-chip-tooltip"))
                            .context_menu(|ui| {
                                if ui.button(i18n::tr("editor-chip-remove")).clicked() {
                                    remove = Some(i);
                                    ui.close_menu();
                                }
                            });
                    }
                }
            }
        });
        if let Some(i) = remove {
            self.remove(i);
            changed = true;
        } else if let Some((from, to, cursor)) = move_to {
            self.move_to(from, to, cursor);
            changed = true;
        } else if changed && self.parts.iter().any(|part| {
            matches!(part, Part::Text(text) if !boundaries.spans(original, text).is_empty())
        }) {
            // Pastes and typed codes become chips as soon as they're whole.
            *self = Self::new(boundaries, original, &self.text());
            *focused = true;
        }

        let current = self.text();
        let mut present: Vec<_> = boundaries
            .spans(original, &current)
            .into_iter()
            .map(|span| &current[span])
            .collect();
        let missing: Vec<_> = boundaries
            .spans(original, original)
            .into_iter()
            .map(|span| &original[span])
            .filter(|code| {
                if let Some(i) = present.iter().position(|value| value == code) {
                    present.swap_remove(i);
                    false
                } else {
                    true
                }
            })
            .collect();
        if !missing.is_empty() {
            let mut insert = None;
            ui.menu_button(i18n::tr("editor-chip-insert"), |ui| {
                for code in missing {
                    if ui.button(code).clicked() {
                        insert = Some(code.to_owned());
                        ui.close_menu();
                    }
                }
            });
            if let Some(code) = insert {
                let (i, cursor) = last_cursor;
                let index = i.min(self.parts.len() - 1);
                self.insert(index, cursor, code);
                changed = true;
            }
        }
        changed
    }
}

fn chip(code: &str) -> egui::Button<'_> {
    egui::Button::new(
        RichText::new(code)
            .monospace()
            .size(11.5)
            .color(Color32::from_rgb(126, 231, 217)),
    )
    .fill(Color32::from_rgb(36, 59, 57))
    .stroke(egui::Stroke::new(1.0_f32, Color32::from_rgb(47, 87, 82)))
    .corner_radius(5)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chips_move_and_delete_as_whole_tokens() {
        let original = r"Ask \N[1] for \I[2].";
        let mut draft = DraftText::new(&EscapeBoundaries::default(), original, original);
        draft.move_to(1, 2, 2);
        assert_eq!(draft.text(), r"Ask  f\N[1]or \I[2].");
        assert!(crate::codes::raw_codes_ok(original, &draft.text()));
        assert_eq!(draft.remove(1), r"\N[1]");
        assert_eq!(draft.text(), r"Ask  for \I[2].");
        assert!(!crate::codes::raw_codes_ok(original, &draft.text()));
        draft.insert(0, 0, r"\N[1]".into());
        assert!(crate::codes::raw_codes_ok(original, &draft.text()));
    }
}
