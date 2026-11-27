use std::{sync::Arc, time::Instant};

use egui::{RichText, Ui};

use super::{poll, task, Editor, Task, DEBOUNCE};
use crate::{characters, detect::Game, gui::theme::*};

#[derive(Default)]
pub(super) struct Characters {
    open: bool,
    loading: Option<Task<Vec<characters::Row>>>,
    rows: Vec<CharacterRow>,
    game: Option<Arc<Game>>,
    error: Option<String>,
}

const STANDARD: [&str; 4] = ["unknown", "he", "she", "they"];

struct CharacterRow {
    saved: characters::Row,
    selection: String,
    custom: String,
    note: String,
    save_at: Option<Instant>,
}

impl CharacterRow {
    fn new(saved: characters::Row) -> Self {
        let known = STANDARD.contains(&saved.pronouns.as_str());
        Self {
            selection: if known {
                saved.pronouns.clone()
            } else {
                "custom".into()
            },
            custom: if known {
                String::new()
            } else {
                saved.pronouns.clone()
            },
            note: saved.note.clone(),
            saved,
            save_at: None,
        }
    }

    fn draw(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.set_width(155.0);
                ui.strong(&self.saved.target_name);
                if self.saved.target_name != self.saved.name {
                    ui.label(RichText::new(&self.saved.name).color(MUTED));
                }
            });
            let mut picked = false;
            egui::ComboBox::from_id_salt("pronouns")
                .selected_text(&self.selection)
                .show_ui(ui, |ui| {
                    for value in STANDARD.into_iter().chain(["custom"]) {
                        picked |= ui
                            .selectable_value(&mut self.selection, value.into(), value)
                            .changed();
                    }
                });

            let custom = (self.selection == "custom").then(|| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.custom)
                        .desired_width(84.0)
                        .hint_text("Pronouns"),
                )
            });
            let note = ui.add(
                egui::TextEdit::singleline(&mut self.note)
                    .desired_width(235.0)
                    .hint_text("Note"),
            );
            let deadline = Instant::now();
            if picked
                || note.lost_focus()
                || custom.as_ref().is_some_and(egui::Response::lost_focus)
            {
                self.save_at = Some(deadline);
            } else if note.changed() || custom.as_ref().is_some_and(egui::Response::changed) {
                self.save_at = Some(deadline + DEBOUNCE);
                ui.ctx().request_repaint_after(DEBOUNCE);
            }
        });
        ui.separator();
    }

    fn save(
        &mut self,
        game: &Game,
        pair: (&str, &str),
        now: Instant,
        closing: bool,
    ) -> anyhow::Result<()> {
        if !closing && self.save_at.is_none_or(|time| now < time) {
            return Ok(());
        }
        self.save_at = None;
        let value = if self.selection == "custom" {
            self.custom.trim()
        } else {
            &self.selection
        };
        let pronouns = (!value.is_empty() && value != self.saved.pronouns).then_some(value);
        let note = (self.note != self.saved.note).then_some(self.note.as_str());
        if pronouns.is_some() || note.is_some() {
            characters::set(game, pair, &self.saved.name, pronouns, note)?;
            if let Some(value) = pronouns {
                self.saved.pronouns = value.into();
            }
            self.saved.note.clone_from(&self.note);
        }
        Ok(())
    }
}

impl Editor {
    pub(super) fn characters_button(
        &mut self,
        ui: &mut Ui,
        cfg: &serde_json::Map<String, serde_json::Value>,
    ) {
        if !crate::gui::available(
            ui,
            self.model
                .is_none()
                .then_some("Wait for the editor to load."),
            egui::Button::new("Characters"),
        )
        .clicked()
            || self.characters.open
        {
            return;
        }
        self.characters.open = true;
        let game = self
            .path
            .to_str()
            .ok_or_else(|| anyhow::anyhow!("Invalid game path"))
            .and_then(Game::detect);
        match game {
            Ok(game) => {
                let game = Arc::new(game);
                let (source, target) = (self.source.clone(), self.target.clone());
                let cfg = cfg.clone();
                self.characters.game = Some(game.clone());
                self.characters.loading = Some(task(ui.ctx(), move || {
                    characters::list(&game, &cfg, &source, &target)
                }));
                self.characters.error = None;
            }
            Err(error) => self.characters.error = Some(format!("{error:#}")),
        }
    }

    pub(super) fn draw_characters(&mut self, ctx: &egui::Context, closing_editor: bool) -> bool {
        let state = &mut self.characters;
        if let Some(result) = state.loading.as_ref().and_then(poll) {
            state.loading = None;
            match result {
                Ok(rows) => state.rows = rows.into_iter().map(CharacterRow::new).collect(),
                Err(error) => state.error = Some(error),
            }
        }
        if !state.open {
            return true;
        }
        let mut open = state.open;
        egui::Window::new("Characters")
            .open(&mut open)
            .default_width(700.0)
            .show(ctx, |ui| {
                ui.label(
                    RichText::new("Set pronouns for the characters that matter. Pronoun changes queue their lines for Translate.")
                        .color(MUTED),
                );
                if let Some(error) = &state.error {
                    ui.colored_label(ERROR, error);
                }
                if state.loading.is_some() {
                    ui.spinner();
                    return;
                }
                if state.rows.is_empty() {
                    ui.label("No named characters found.");
                }
                egui::ScrollArea::vertical()
                    .max_height(500.0)
                    .show(ui, |ui| {
                        for row in &mut state.rows {
                            ui.push_id(row.saved.name.clone(), |ui| row.draw(ui));
                        }
                    });
            });
        let mut saved = true;
        if let Some(game) = &state.game {
            let now = Instant::now();
            for row in &mut state.rows {
                if let Err(error) = row.save(
                    game,
                    (&self.source, &self.target),
                    now,
                    !open || closing_editor,
                ) {
                    state.error = Some(format!("Could not save {}: {error:#}", row.saved.name));
                    open = true;
                    saved = false;
                }
            }
        }
        state.open = open;
        saved
    }
}
