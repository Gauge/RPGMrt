//! The system check: the first-run popup, the install-guide viewer and the
//! Settings checklist.

use super::theme::{self, ACCENT, ERROR, OK, WARN};
use super::*;
use crate::requirements::{self, Item, Status};

#[derive(Default)]
pub(super) struct SystemCheck {
    pub items: Vec<Item>,
    /// When the check last ran, for the Settings header.
    pub checked: Option<String>,
    /// The popup's items while it is open.
    pub popup: Option<Vec<Item>>,
    /// The popup's Don't show again box.
    pub suppress: bool,
    /// The install-guide section being shown.
    pub guide: Option<String>,
    /// The Visual C++ Redistributable prompt is open; the text is the last
    /// Check again's result while the runtime is still missing.
    pub vc_prompt: Option<Option<String>>,
    /// The one-time "started without Gamescope" notice: shown, then dismissed.
    pub gamescope_notice: Option<bool>,
    /// Whether each game folder needs Proton, cached because the answer reads
    /// the build's files and the game page asks every frame.
    pub proton_needed: std::cell::RefCell<std::collections::HashMap<PathBuf, bool>>,
}

/// Required and missing is red; optional or unknown is amber (mockup).
fn mark(item: &Item) -> (&'static str, egui::Color32) {
    match item.status {
        Status::Ok => ("✓", OK),
        Status::Missing if item.blocking => ("✕", ERROR),
        _ => ("!", WARN),
    }
}

fn guide_label(id: requirements::ItemId) -> String {
    match id {
        requirements::ItemId::Proton => i18n::tr("system-check-guide-proton"),
        requirements::ItemId::Gamescope => i18n::tr("system-check-guide-gamescope"),
        requirements::ItemId::VcRuntime => i18n::tr("system-check-guide-vc-runtime"),
        requirements::ItemId::GpuDriver => i18n::tr("system-check-guide-gpu-driver"),
        requirements::ItemId::DiskSpace => i18n::tr("system-check-guide-disk-space"),
    }
}

fn popup_summary(items: &[Item]) -> Option<String> {
    let missing = || items.iter().filter(|item| item.needs_attention());
    let play = |id| {
        matches!(
            id,
            requirements::ItemId::Proton | requirements::ItemId::Gamescope
        )
    };
    let self_host = |id| {
        matches!(
            id,
            requirements::ItemId::VcRuntime | requirements::ItemId::GpuDriver
        )
    };
    if missing().all(|item| play(item.id)) {
        Some(i18n::tr("system-check-popup-summary-play"))
    } else if missing().all(|item| self_host(item.id)) {
        Some(i18n::tr("system-check-popup-summary-self-host"))
    } else {
        None
    }
}

fn localized_item_title(item: &Item) -> String {
    use requirements::ItemDetail;
    match &item.detail {
        ItemDetail::ProtonInstalled { version } => version.clone(),
        ItemDetail::ProtonMissing => i18n::tr("system-check-item-proton-missing-title"),
        ItemDetail::GamescopeInstalled => "Gamescope".to_owned(),
        ItemDetail::GamescopeMissing => i18n::tr("system-check-item-gamescope-missing-title"),
        ItemDetail::VcRuntimeInstalled => i18n::tr("system-check-item-vc-ok-title"),
        ItemDetail::VcRuntimeMissing => i18n::tr("system-check-item-vc-missing-title"),
        ItemDetail::VcRuntimeUnknown { .. } => i18n::tr("system-check-item-vc-unknown-title"),
        ItemDetail::GpuDriverReady { backend, gpu } => i18n::tr_args(
            "system-check-item-gpu-ok-title",
            &[
                ("backend", backend.as_str().into()),
                ("gpu", gpu.as_str().into()),
            ],
        ),
        ItemDetail::GpuDriverMissing { gpu } => i18n::tr_args(
            "system-check-item-gpu-missing-title",
            &[("gpu", gpu.as_str().into())],
        ),
        ItemDetail::GpuNotFound => i18n::tr("system-check-item-gpu-unknown-title"),
        ItemDetail::DiskSpaceOk { free_gb } => i18n::tr_args(
            "system-check-item-disk-ok-title",
            &[("size", free_gb.as_str().into())],
        ),
        ItemDetail::DiskSpaceLow { free_gb } => i18n::tr_args(
            "system-check-item-disk-missing-title",
            &[("size", free_gb.as_str().into())],
        ),
        ItemDetail::DiskSpaceUnknown { .. } => i18n::tr("system-check-item-disk-unknown-title"),
    }
}

fn localized_item_affects(item: &Item) -> String {
    use requirements::ItemDetail;
    match &item.detail {
        ItemDetail::ProtonInstalled { .. } => i18n::tr("system-check-item-proton-ok-affects"),
        ItemDetail::ProtonMissing => i18n::tr("system-check-item-proton-missing-affects"),
        ItemDetail::GamescopeInstalled => String::new(),
        ItemDetail::GamescopeMissing => i18n::tr("system-check-item-gamescope-missing-affects"),
        ItemDetail::VcRuntimeInstalled => i18n::tr("system-check-item-vc-ok-affects"),
        ItemDetail::VcRuntimeMissing => i18n::tr("system-check-item-vc-missing-affects"),
        ItemDetail::VcRuntimeUnknown { reason } => i18n::tr_args(
            "system-check-item-vc-unknown-affects",
            &[("reason", reason.as_str().into())],
        ),
        ItemDetail::GpuDriverReady { .. } => i18n::tr("system-check-item-gpu-ok-affects"),
        ItemDetail::GpuDriverMissing { .. } => i18n::tr("system-check-item-gpu-missing-affects"),
        ItemDetail::GpuNotFound => i18n::tr("system-check-item-gpu-unknown-affects"),
        ItemDetail::DiskSpaceOk { .. } => i18n::tr("system-check-item-disk-ok-affects"),
        ItemDetail::DiskSpaceLow { .. } => i18n::tr("system-check-item-disk-missing-affects"),
        ItemDetail::DiskSpaceUnknown { .. } => item.affects.clone(),
    }
}

impl App {
    /// Run the check (at startup, and on Check again). The popup opens when
    /// a blocking item needs attention and this set was not dismissed before.
    pub(super) fn run_system_check(&mut self) {
        let hardware = self.translator.hardware.clone();
        let items = requirements::check(&config::app_dir(), hardware.as_deref());
        // Check again after installing Proton lists it in Settings too.
        #[cfg(target_os = "linux")]
        {
            self.protons = runner::find_protons()
                .iter()
                .map(|path| runner::proton_name(path))
                .collect();
            self.system.proton_needed.borrow_mut().clear();
        }
        self.apply_system_check(items);
    }

    pub(super) fn apply_system_check(&mut self, items: Vec<Item>) {
        if let Some(seen) = requirements::remember(&self.cfg, &items, false) {
            self.set_setting(requirements::SEEN_KEY, seen);
        }
        self.system.popup = requirements::popup_items(&self.cfg, &items);
        self.system.checked = Some(clock());
        self.system.items = items;
    }

    /// Whether the last check found `id` missing or unchecked. Before any
    /// check has run nothing counts as missing.
    fn lacks(&self, id: requirements::ItemId) -> bool {
        self.system
            .items
            .iter()
            .any(|item| item.id == id && item.needs_attention())
    }

    /// Whether a Proton is installed; always true off Linux.
    pub(super) fn proton_installed(&self) -> bool {
        !self.lacks(requirements::ItemId::Proton)
    }

    pub(super) fn gamescope_installed(&self) -> bool {
        cfg!(target_os = "linux") && !self.lacks(requirements::ItemId::Gamescope)
    }

    /// The plain reason Play is unavailable for this game, when it is a
    /// Windows build and no Proton is installed.
    pub(super) fn proton_reason(&self, path: &Path) -> Option<&'static str> {
        if self.proton_installed() {
            return None;
        }
        let needed = *self
            .system
            .proton_needed
            .borrow_mut()
            .entry(path.to_path_buf())
            .or_insert_with(|| crate::platform::launches_with_proton(path));
        needed.then_some(requirements::NO_PROTON)
    }

    /// Localized reason Play is unavailable for this game when Proton is missing.
    pub(super) fn proton_reason_text(&self, path: &Path) -> Option<String> {
        self.proton_reason(path)
            .map(|_| i18n::tr("system-check-no-proton"))
    }

    /// The game page's note for a Windows build with no Proton, with the
    /// guide link, so the reason is visible without hovering.
    pub(super) fn proton_note(&mut self, ui: &mut egui::Ui, path: &Path) {
        if self.proton_reason(path).is_none() {
            return;
        }
        ui.add_space(6.0);
        theme::card().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(WARN, "!");
                ui.label(i18n::tr("system-check-no-proton"));
                if ui.link(guide_label(requirements::ItemId::Proton)).clicked() {
                    self.system.guide = Some(requirements::ItemId::Proton.guide().into());
                }
            });
        });
    }

    /// Settings → Proton's note when no Proton is installed.
    pub(super) fn proton_note_line(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(WARN, "!");
            ui.label(i18n::tr("system-check-no-proton"));
            if ui.link(guide_label(requirements::ItemId::Proton)).clicked() {
                self.system.guide = Some(requirements::ItemId::Proton.guide().into());
            }
        });
    }

    /// Launch without Gamescope when it's on but missing, and say so once
    /// per session.
    pub(super) fn gamescope_for_launch(&mut self) -> bool {
        if !self.gamescope || self.gamescope_installed() {
            return self.gamescope;
        }
        if self.system.gamescope_notice.is_none() {
            self.system.gamescope_notice = Some(true);
            self.push_log(requirements::GAMESCOPE_FALLBACK);
        }
        false
    }

    pub(super) fn system_overlays(&mut self, ctx: &egui::Context) {
        if requirements::take_vc_prompt() {
            self.system.vc_prompt = Some(None);
        }
        // The setup wizard comes first on a first start; the Visual C++
        // prompt answers something the user just did, also in the wizard.
        if self.system.vc_prompt.is_some() {
            self.vc_prompt_window(ctx);
        } else if self.first_run.is_none() {
            if self.system.guide.is_some() {
                self.guide_window(ctx);
            } else if self.system.popup.is_some() {
                self.system_popup(ctx);
            }
        }
        if self.system.gamescope_notice == Some(true) {
            egui::Area::new(egui::Id::new("gamescope_notice"))
                .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-18.0, -44.0))
                .show(ctx, |ui| {
                    theme::card().show(ui, |ui| {
                        ui.set_max_width(420.0);
                        ui.horizontal_top(|ui| {
                            ui.colored_label(WARN, "!");
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                                if ui
                                    .small_button("✕")
                                    .on_hover_text(i18n::tr("system-check-action-close"))
                                    .clicked()
                                {
                                    self.system.gamescope_notice = Some(false);
                                }
                                ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                                    ui.add(
                                        egui::Label::new(i18n::tr("system-check-gamescope-notice"))
                                            .wrap(),
                                    );
                                });
                            });
                        });
                    });
                });
        }
    }

    /// Self Host couldn't place the Visual C++ runtime and Windows lacks it.
    fn vc_prompt_window(&mut self, ctx: &egui::Context) {
        let Some(still_missing) = self.system.vc_prompt.clone() else {
            return;
        };
        let modal = egui::Modal::new(egui::Id::new("vc_redist")).show(ctx, |ui| {
            ui.set_width(640.0);
            ui.spacing_mut().item_spacing.y = 10.0;
            ui.label(
                egui::RichText::new(i18n::tr("system-check-vc-redist-needed"))
                    .size(18.0)
                    .strong(),
            );
            ui.label(i18n::tr("system-check-vc-redist-body"));
            self.vc_redist_help(ui);
            if let Some(message) = &still_missing {
                ui.colored_label(WARN, message);
            }
            let mut close = false;
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    close = ui.button(i18n::tr("system-check-action-close")).clicked();
                    let check_again = i18n::tr("system-check-action-check-again");
                    if ui.add(translator::primary_button(&check_again)).clicked() {
                        self.run_system_check();
                        if self.lacks(requirements::ItemId::VcRuntime) {
                            self.system.vc_prompt =
                                Some(Some(i18n::tr("system-check-vc-redist-still-missing")));
                        } else {
                            // Installed: carry on setting up the model.
                            self.system.vc_prompt = None;
                            self.system.popup = None;
                            self.test_active();
                        }
                    }
                });
            });
            close
        });
        if modal.inner || modal.should_close() {
            self.system.vc_prompt = None;
        }
    }

    /// The download link and the offline route, shared by the prompt and the
    /// System check item.
    fn vc_redist_help(&mut self, ui: &mut egui::Ui) {
        ui.add(egui::Label::new(i18n::tr("system-check-vc-redist-offline")).wrap());
        ui.horizontal_wrapped(|ui| {
            if ui
                .button(i18n::tr("system-check-vc-redist-download"))
                .clicked()
            {
                let tx = self.tx.clone();
                std::thread::spawn(move || {
                    let link = Path::new(requirements::VC_REDIST_URL);
                    if let Err(error) = reveal_path(link) {
                        let _ = tx.send(Msg::SettingsProblem(i18n::tr_args(
                            "system-check-open-error",
                            &[
                                ("target", requirements::VC_REDIST_URL.into()),
                                ("error", error.to_string().into()),
                            ],
                        )));
                    }
                });
            }
            ui.add(egui::Label::new(mono(requirements::VC_REDIST_URL)).selectable(true));
        });
    }

    fn system_popup(&mut self, ctx: &egui::Context) {
        let Some(items) = self.system.popup.clone() else {
            return;
        };
        let modal = egui::Modal::new(egui::Id::new("system_check")).show(ctx, |ui| {
            ui.set_width(702.0);
            ui.spacing_mut().item_spacing.y = 10.0;
            ui.heading(i18n::tr("system-check-popup-heading"));
            if let Some(summary) = popup_summary(&items) {
                ui.label(dim(&summary));
            }
            theme::card().show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                for (index, item) in items.iter().enumerate() {
                    if index > 0 {
                        ui.separator();
                    }
                    self.checklist_row(ui, item);
                }
            });
            let mut close = false;
            ui.horizontal(|ui| {
                ui.checkbox(
                    &mut self.system.suppress,
                    i18n::tr("system-check-popup-dont-show"),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let close_label = i18n::tr("system-check-action-close");
                    close = ui.add(translator::primary_button(&close_label)).clicked();
                    if ui
                        .button(i18n::tr("system-check-action-check-again"))
                        .clicked()
                    {
                        self.run_system_check();
                        // Still missing: keep showing this popup with the
                        // fresh list, even though the set was seen before.
                        if self.system.popup.is_none()
                            && !requirements::popup_set(&self.system.items).is_empty()
                        {
                            self.system.popup = Some(
                                self.system
                                    .items
                                    .iter()
                                    .filter(|item| item.needs_attention())
                                    .cloned()
                                    .collect(),
                            );
                        }
                    }
                });
            });
            close
        });
        if modal.inner || modal.should_close() {
            self.dismiss_system_popup();
        }
    }

    pub(super) fn dismiss_system_popup(&mut self) {
        if let Some(seen) = requirements::remember(&self.cfg, &self.system.items, true) {
            self.set_setting(requirements::SEEN_KEY, seen);
        }
        if self.system.suppress {
            self.set_setting(requirements::POPUP_KEY, false.into());
            self.system.suppress = false;
        }
        self.system.popup = None;
    }

    /// One checklist line: mark, what was found, what it affects, the guide.
    fn checklist_row(&mut self, ui: &mut egui::Ui, item: &Item) {
        let (symbol, colour) = mark(item);
        let title = localized_item_title(item);
        let affects = localized_item_affects(item);
        ui.horizontal(|ui| {
            ui.add_sized(
                [18.0, 18.0],
                egui::Label::new(egui::RichText::new(symbol).color(colour).strong()),
            );
            if !item.needs_attention() {
                // Passed items take one line, so the problems stand out.
                ui.label(egui::RichText::new(title).strong());
                if !affects.is_empty() {
                    ui.add(egui::Label::new(dim(&affects)).truncate());
                }
                return;
            }
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.horizontal_wrapped(|ui| {
                    ui.label(egui::RichText::new(title).strong());
                    if item.needs_attention() && ui.link(guide_label(item.id)).clicked() {
                        self.system.guide = Some(item.id.guide().to_owned());
                    }
                });
                ui.add(egui::Label::new(dim(&affects)).wrap());
                if item.id == requirements::ItemId::VcRuntime && item.status == Status::Missing {
                    self.vc_redist_help(ui);
                }
            });
        });
    }

    fn guide_window(&mut self, ctx: &egui::Context) {
        let Some(anchor) = self.system.guide.clone() else {
            return;
        };
        let mut next = None;
        let modal = egui::Modal::new(egui::Id::new("install_guide")).show(ctx, |ui| {
            ui.set_width(760.0);
            let mut close = false;
            ui.horizontal(|ui| {
                ui.colored_label(ACCENT, i18n::tr("system-check-guide-heading"));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    close = ui
                        .button("✕")
                        .on_hover_text(i18n::tr("system-check-action-close"))
                        .clicked();
                    if ui
                        .button(i18n::tr("system-check-guide-open-full"))
                        .clicked()
                    {
                        self.open_full_guide();
                    }
                    if ui
                        .button(i18n::tr("system-check-action-check-again"))
                        .clicked()
                    {
                        self.run_system_check();
                    }
                });
            });
            ui.separator();
            egui::ScrollArea::vertical()
                .max_height(ctx.screen_rect().height() - 180.0)
                .auto_shrink([false, true])
                .show(ui, |ui| match requirements::guide_section(&anchor) {
                    Some(section) => {
                        if let Some(link) = render_markdown(ui, section) {
                            next = Some(link);
                        }
                    }
                    None => {
                        ui.label(i18n::tr("system-check-guide-section-missing"));
                    }
                });
            close
        });
        if let Some(link) = next {
            // A link to a subsection opens the section that holds it.
            self.system.guide = Some(link);
        } else if modal.inner || modal.should_close() {
            self.system.guide = None;
        }
    }

    /// Write the embedded guide into the data folder and open it with the
    /// system viewer.
    #[allow(
        clippy::disallowed_methods,
        reason = "The guide worker stages and opens the file"
    )]
    fn open_full_guide(&mut self) {
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let dir = config::app_dir();
            let path = dir.join("install-guide.md");
            let result = std::fs::create_dir_all(&dir)
                .and_then(|()| std::fs::write(&path, requirements::INSTALL_GUIDE))
                .and_then(|()| reveal_path(&path));
            if let Err(error) = result {
                let _ = tx.send(Msg::SettingsProblem(i18n::tr_args(
                    "system-check-open-error",
                    &[
                        ("target", path.display().to_string().into()),
                        ("error", error.to_string().into()),
                    ],
                )));
            }
        });
    }

    /// Settings → System check.
    pub(super) fn system_check_settings(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if ui
                .button(i18n::tr("system-check-action-check-again"))
                .clicked()
            {
                self.run_system_check();
                // Check again in Settings reports in place; it doesn't pop up.
                self.system.popup = None;
            }
            let mut popup = self.cfg.diagnostics.system_check_popup.unwrap_or(true);
            if ui
                .checkbox(&mut popup, i18n::tr("system-check-settings-notify"))
                .changed()
            {
                self.set_setting(requirements::POPUP_KEY, popup.into());
            }
            if let Some(checked) = &self.system.checked {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(dim(&i18n::tr_args(
                        "system-check-settings-checked",
                        &[("time", checked.as_str().into())],
                    )));
                });
            }
        });
        let items = self.system.items.clone();
        if items.is_empty() {
            ui.label(dim(&i18n::tr("system-check-settings-not-checked")));
        }
        for (index, item) in items.iter().enumerate() {
            if index > 0 {
                ui.separator();
            }
            self.checklist_row(ui, item);
        }
    }
}

/// A small Markdown renderer for the install guide: headings, lists,
/// paragraphs, **bold**, `code` and [links](#anchor). Returns the anchor of
/// a clicked guide link.
fn render_markdown(ui: &mut egui::Ui, text: &str) -> Option<String> {
    // Join wrapped source lines into paragraphs and list items first.
    let mut blocks: Vec<(usize, String)> = Vec::new();
    let mut open = false;
    for line in text.lines() {
        let trimmed = line.trim_start();
        let indent = line.len() - trimmed.len();
        let list = trimmed.starts_with("- ")
            || trimmed
                .split_once(". ")
                .is_some_and(|(n, _)| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
        if trimmed.is_empty() {
            open = false;
        } else if trimmed.starts_with('#') || list || !open {
            blocks.push((indent, trimmed.to_owned()));
            open = !trimmed.starts_with('#');
        } else if let Some((_, block)) = blocks.last_mut() {
            block.push(' ');
            block.push_str(trimmed);
        }
    }
    let mut clicked = None;
    ui.spacing_mut().item_spacing.y = 6.0;
    for (indent, block) in blocks {
        if let Some(heading) = block.strip_prefix("## ") {
            ui.heading(heading);
            continue;
        }
        if let Some(heading) = block.strip_prefix("### ") {
            ui.add_space(6.0);
            ui.label(egui::RichText::new(heading).strong().color(ACCENT));
            continue;
        }
        let (marker, body) = match block.strip_prefix("- ") {
            Some(body) => ("•  ".to_owned(), body.to_owned()),
            None => match block.split_once(". ") {
                Some((n, body)) if !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) => {
                    (format!("{n}.  "), body.to_owned())
                }
                _ => (String::new(), block.clone()),
            },
        };
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.add_space(indent as f32 * 6.0 + if marker.is_empty() { 0.0 } else { 8.0 });
            ui.label(marker);
            if let Some(link) = inline(ui, &body) {
                clicked = Some(link);
            }
        });
    }
    clicked
}

fn inline(ui: &mut egui::Ui, mut text: &str) -> Option<String> {
    let mut clicked = None;
    while !text.is_empty() {
        let next = ["**", "`", "["]
            .iter()
            .filter_map(|token| text.find(token).map(|at| (at, *token)))
            .min();
        let Some((at, token)) = next else {
            ui.label(text);
            break;
        };
        if at > 0 {
            ui.label(&text[..at]);
        }
        let rest = &text[at + token.len()..];
        match token {
            "**" | "`" => {
                let Some(end) = rest.find(token) else {
                    ui.label(&text[at..]);
                    break;
                };
                let body = egui::RichText::new(&rest[..end]);
                ui.label(if token == "`" {
                    body.monospace()
                } else {
                    body.strong()
                });
                text = &rest[end + token.len()..];
            }
            _ => {
                let parsed = rest.find("](").and_then(|close| {
                    let target = &rest[close + 2..];
                    target
                        .find(')')
                        .map(|end| (&rest[..close], &target[..end], &target[end + 1..]))
                });
                let Some((label, target, after)) = parsed else {
                    ui.label("[");
                    text = rest;
                    continue;
                };
                if let Some(anchor) = target.strip_prefix('#') {
                    if ui.link(label).clicked() {
                        clicked = Some(anchor.to_owned());
                    }
                } else {
                    ui.label(format!("{label} ({target})"));
                }
                text = after;
            }
        }
    }
    clicked
}
