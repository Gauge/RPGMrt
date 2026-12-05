use super::theme::{self, ACCENT, MUTED, TOUCH, WARN};
use super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Bucket {
    /// Started for this pair or complete. Only Clear
    /// translations moves a started game out.
    Translated,
    Todo,
    Unsupported,
}

impl Bucket {
    fn of(entry: &Entry) -> Self {
        if !entry.is_game() {
            Self::Unsupported
        } else if entry.in_translated() {
            Self::Translated
        } else {
            Self::Todo
        }
    }
}

impl App {
    pub(super) fn library_counts(&self) -> (usize, usize) {
        let counts = self.entries.iter().filter(|entry| entry.is_game());
        (
            counts.clone().count(),
            counts.filter(|entry| entry.in_translated()).count(),
        )
    }

    pub(super) fn library_panel(
        &mut self,
        ui: &mut egui::Ui,
        entries: &[Entry],
        selected: Option<usize>,
    ) -> (Option<usize>, bool) {
        let mut pick = None;
        let mut refresh = false;
        // Reserve the existing band rather than letting the contents set the
        // resizable panel's width. Otherwise its divider moves on every frame.
        let band = ui.available_rect_before_wrap();
        let gap = ui.spacing().item_spacing.x;
        let button = egui::Rect::from_min_size(
            egui::pos2(band.right() - TOUCH, band.top()),
            egui::vec2(TOUCH, TOUCH),
        );
        ui.painter().text(
            egui::pos2(band.left(), button.center().y),
            egui::Align2::LEFT_CENTER,
            "Library",
            egui::TextStyle::Body.resolve(ui.style()),
            theme::INK,
        );
        if ui
            .put(button, egui::Button::new("＋"))
            .on_hover_text("Manage game folders")
            .clicked()
        {
            self.tab = Tab::Settings;
        }
        ui.advance_cursor_after_rect(egui::Rect::from_min_max(band.min, button.right_bottom()));

        let band = ui.available_rect_before_wrap();
        let button = egui::Rect::from_min_size(
            egui::pos2(band.right() - TOUCH, band.top()),
            egui::vec2(TOUCH, TOUCH),
        );
        ui.put(
            egui::Rect::from_min_max(band.min, egui::pos2(button.left() - gap, button.bottom())),
            egui::TextEdit::singleline(&mut self.filter)
                .desired_width(f32::INFINITY)
                .hint_text("⌕ Search games"),
        );
        if ui
            .put(button, egui::Button::new("⟳"))
            .on_hover_text("Refresh the library")
            .clicked()
        {
            refresh = true;
        }
        ui.advance_cursor_after_rect(egui::Rect::from_min_max(band.min, button.right_bottom()));

        if let Some((done, total)) = self.library_progress {
            let label = if total == 0 {
                "Checking games…".to_owned()
            } else {
                format!("Checking games… {done}/{total}")
            };
            ui.label(egui::RichText::new(label).color(MUTED).small());
        }
        if let Some(error) = &self.library_error {
            ui.colored_label(WARN, "Library refresh failed")
                .on_hover_text(error);
        }

        let needle = self.filter.trim().to_lowercase();
        let mut visible: Vec<_> = entries
            .iter()
            .enumerate()
            .filter(|(_, e)| {
                !e.is_copy
                    && (needle.is_empty()
                        || e.name.to_lowercase().contains(&needle)
                        || e.title.to_lowercase().contains(&needle)
                        || e.progress
                            .as_ref()
                            .and_then(|p| p.title.as_ref())
                            .is_some_and(|title| title.to_lowercase().contains(&needle)))
            })
            .collect();
        // The latest started game first; entries arrive sorted by name, and the
        // stable sort keeps that order for ties and for the other sections.
        visible.sort_by_key(|(_, entry)| {
            (Bucket::of(entry) == Bucket::Translated)
                .then_some(std::cmp::Reverse(entry.last_started))
        });
        let total = |bucket| {
            visible
                .iter()
                .filter(|(_, e)| Bucket::of(e) == bucket)
                .count()
        };
        let done = total(Bucket::Translated);
        let todo = total(Bucket::Todo);
        ui.horizontal_wrapped(|ui| {
            for (group, label, count) in [
                (Group::All, "All", done + todo),
                (Group::Translated, "Translated", done),
                (Group::Todo, "Not translated", todo),
            ] {
                if ui
                    .add(
                        egui::Button::new(format!("{label} {}", format_count(count)))
                            .selected(self.group == group),
                    )
                    .clicked()
                {
                    self.group = group;
                }
            }
        });
        ui.separator();
        egui::ScrollArea::vertical()
            .id_salt("games")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for (bucket, filter, name, color) in [
                    (Bucket::Translated, Group::Translated, "Translated", ACCENT),
                    (Bucket::Todo, Group::Todo, "Not translated", MUTED),
                ] {
                    if self.group != Group::All && self.group != filter {
                        continue;
                    }
                    let count = total(bucket);
                    if count == 0 {
                        continue;
                    }
                    ui.colored_label(
                        color,
                        egui::RichText::new(format!(
                            "{}  {}",
                            name.to_uppercase(),
                            format_count(count)
                        ))
                        .size(12.0)
                        .strong(),
                    );
                    for &(i, entry) in &visible {
                        if Bucket::of(entry) == bucket {
                            row(ui, i, entry, selected, &mut pick);
                        }
                    }
                    ui.add_space(8.0);
                }
                let unsupported = total(Bucket::Unsupported);
                if self.group == Group::All && unsupported > 0 {
                    let header = egui::CollapsingHeader::new(format!(
                        "Not supported · {}",
                        format_count(unsupported)
                    ));
                    #[cfg(all(debug_assertions, not(test)))]
                    let header = if self.screenshot_scene("unsupported")
                        || self.screenshot_scene("library-unsupported")
                        || self.screenshot_scene("japanese")
                        || self.screenshot_scene("chinese")
                        || self.screenshot_scene("cyrillic")
                    {
                        header.id_salt("preview_unsupported").default_open(true)
                    } else {
                        header
                    };
                    header.show(ui, |ui| {
                        for &(_, entry) in &visible {
                            if Bucket::of(entry) == Bucket::Unsupported {
                                if !entry.title.is_empty() && entry.title != entry.name {
                                    ui.strong(&entry.title);
                                    ui.label(&entry.name);
                                } else {
                                    ui.strong(&entry.name);
                                }
                                ui.label(dim(&entry.note));
                            }
                        }
                    });
                }
                if visible.is_empty() {
                    ui.label(if self.filter.is_empty() {
                        "Add a game folder in Settings."
                    } else {
                        "No matching folders."
                    });
                }
            });
        (pick, refresh)
    }
}

pub(super) fn row(
    ui: &mut egui::Ui,
    i: usize,
    entry: &Entry,
    selected: Option<usize>,
    pick: &mut Option<usize>,
) {
    let (rect, hit) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 52.0), egui::Sense::click());
    if selected == Some(i) || hit.hovered() {
        ui.painter().rect_filled(
            rect,
            6,
            if selected == Some(i) {
                theme::SELECTED
            } else {
                theme::SURFACE
            },
        );
    }
    let original = original_title(entry);
    let shown = shown_title(entry);
    let progress = entry.progress.as_ref();
    let complete = progress.is_some_and(library::Progress::complete);
    // A started game that is not finished shows how far it has got.
    let partial = progress.filter(|_| entry.started && !complete);
    let percent = if complete {
        "✓ 100%".to_owned()
    } else if entry.progress.is_none() && entry.status == library::Status::Translated {
        "—".into()
    } else {
        format!(
            "{}%",
            format_count(progress.map_or(0, library::Progress::percent))
        )
    };
    let font = egui::FontId::monospace(12.0);
    let label = ui.painter().text(
        rect.right_center() - egui::vec2(7.0, 0.0),
        egui::Align2::RIGHT_CENTER,
        percent,
        font,
        if complete { ACCENT } else { MUTED },
    );
    let mut right = label.left();
    if let Some(progress) = partial {
        let bar = egui::Rect::from_min_size(
            egui::pos2(label.left() - 46.0, rect.center().y - 2.5),
            egui::vec2(40.0, 5.0),
        );
        ui.painter().rect_filled(bar, 3, theme::BORDER);
        let share = if progress.total == 0 {
            0.0
        } else {
            progress.translated as f32 / progress.total as f32
        };
        let mut fill = bar;
        fill.set_width(bar.width() * share.clamp(0.0, 1.0));
        ui.painter().rect_filled(fill, 3, WARN);
        right = bar.left();
    }
    // The rows are text only: no game icon, so the title starts at the panel's
    // own left padding and every row shares one left edge.
    let text = egui::Rect::from_min_max(
        rect.min + egui::vec2(8.0, 4.0),
        egui::pos2(right.min(rect.max.x - 49.0) - 6.0, rect.max.y - 4.0),
    );
    let painter = ui.painter().with_clip_rect(text.intersect(ui.clip_rect()));
    let mut title = title_text(shown, None, 14.0);
    title.wrap = egui::text::TextWrapping {
        max_width: text.width(),
        max_rows: 1,
        break_anywhere: true,
        ..Default::default()
    };
    let galley = ui.fonts(|fonts| fonts.layout_job(title));
    painter.galley(text.min, galley, theme::INK);
    let detail = format!(
        "{} · {}{} · {} → {}",
        entry.name,
        entry.engine,
        if entry.package_nw {
            " · package.nw"
        } else {
            ""
        },
        entry
            .source
            .as_deref()
            .map_or("Auto".into(), display_language),
        if entry.target.is_empty() {
            "English"
        } else {
            &entry.target
        }
    );
    let line = partial.map_or_else(|| detail.clone(), progress_line);
    let mut metadata = title_text(&line, None, 11.0);
    metadata.sections[0].format.color = MUTED;
    metadata.wrap = egui::text::TextWrapping {
        max_width: text.width(),
        max_rows: 1,
        break_anywhere: true,
        ..Default::default()
    };
    let galley = ui.fonts(|fonts| fonts.layout_job(metadata));
    painter.galley(text.min + egui::vec2(0.0, 22.0), galley, MUTED);
    if hit.clicked() {
        *pick = Some(i);
    }
    hit.on_hover_text(format!("{original}\n{}\n{detail}", entry.path.display()));
}

/// "62% · 3,100 of 5,000 lines" for a started game.
pub(super) fn progress_line(progress: &library::Progress) -> String {
    format!(
        "{}% · {} of {} lines",
        format_count(progress.percent()),
        format_count(progress.translated),
        format_count(progress.total)
    )
}

pub(super) fn original_title(entry: &Entry) -> &str {
    if entry.title.is_empty() {
        &entry.name
    } else {
        &entry.title
    }
}

/// The translated title once it is cached, whatever the game's progress, so
/// it replaces the original until the pair is cleared.
pub(super) fn translated_title(progress: Option<&library::Progress>) -> Option<&str> {
    progress?.title.as_deref()
}

/// What a list row shows: the translated title, else the original.
pub(super) fn shown_title(entry: &Entry) -> &str {
    translated_title(entry.progress.as_ref()).unwrap_or_else(|| original_title(entry))
}
