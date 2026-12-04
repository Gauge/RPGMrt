use super::library_panel::{original_title, translated_title};
use super::theme::{self, ACCENT, ERROR, MUTED, TOUCH, WARN};
use super::*;
use crate::diagnostics::{self, Stage};

pub(super) const DIAGNOSTIC_WARNING_SETTING: &str = "warn_visible_diagnostics";

pub(super) struct DiagnosticProgress {
    pub stage: Stage,
    pub visible: bool,
    pub stopping: bool,
    pub driver_started: Option<std::time::Instant>,
}

pub(super) struct DiagnosticReport {
    pub result: diagnostics::Finished,
    pub opening: bool,
    pub reveal_error: Option<String>,
}

pub(super) struct DiagnosticWarning {
    request: diagnostics::Request,
    suppress: bool,
    fresh: bool,
}

fn warning_preference(confirmed: bool, suppress: bool) -> Option<bool> {
    (confirmed && suppress).then_some(false)
}

#[derive(Clone)]
struct CoverageReport {
    original: std::path::PathBuf,
    text: String,
    save_path: String,
    save_status: String,
}

fn coverage_report_id() -> egui::Id {
    egui::Id::new("coverage_report")
}

const QUEUED_HELP: &str = "Lines waiting for Auto fix right now, while the game runs. Untranslated text you see goes into the queue and is fixed seconds later.";
const QUEUED_LATER_HELP: &str = "Lines Auto fix still has to do. Continue, or play: they go first.";

/// What the Translate slot does for Auto fix.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum AutoFixSlot {
    /// Nothing to do, or nothing for this game.
    Idle,
    /// Auto fix has lines and is asking for them: the slot is Stop.
    Working,
    /// Stopped with lines left, or lines left from before: the slot is
    /// Continue.
    Stopped,
}

/// Auto fix on the game page: the slot, the card and the Queued tile.
#[derive(Clone, Debug)]
pub(super) struct AutoFixView {
    pub slot: AutoFixSlot,
    pub progress: Option<crate::autofix::Progress>,
    /// The Queued tile: the live queue, or the seen list when no session runs.
    pub queued: usize,
    /// No session is running; the numbers come from the seen list on disk.
    pub from_disk: bool,
}

impl Default for AutoFixView {
    fn default() -> Self {
        Self {
            slot: AutoFixSlot::Idle,
            progress: None,
            queued: 0,
            from_disk: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Action {
    Play,
    CloseGame,
    Translate,
    Stop,
    Continue,
    TranslateAgain,
    Diagnose,
    ForgetSeen,
}

/// The ▾ menu beside Translate.
const MENU_ACTIONS: [Action; 2] = [Action::TranslateAgain, Action::Diagnose];

impl Action {
    fn label(self) -> &'static str {
        match self {
            Self::Play => "▶ Play",
            Self::CloseGame => "■ Close game",
            Self::Translate => "Translate",
            Self::Stop => "Stop",
            Self::Continue => "Continue",
            Self::TranslateAgain => "Translate everything again",
            Self::Diagnose => "Run Diagnostics",
            Self::ForgetSeen => "Forget these lines",
        }
    }

    fn explanation(self, translated: bool, translating: bool) -> &'static str {
        match self {
            Self::Translate => {
                "Translates missing and failed lines, then updates the working copy."
            }
            Self::Play if translating => "Play now — new lines appear as they're translated",
            Self::Play if translated => "Runs the translated working copy.",
            Self::Play => "Runs the game as it is from a working copy.",
            Self::CloseGame => {
                "Closes the game. This session's translations are built into the game afterwards."
            }
            Self::Stop => "Stops after the current batch and keeps completed translations.",
            Self::Continue => {
                "Auto fix picks up the lines it still has to do. Playing does too: they go first."
            }
            Self::ForgetSeen => {
                "Empties the list of lines Auto fix still has to do. Text you see again is queued again."
            }
            Self::TranslateAgain => "Translates every line again and keeps reviewed translations.",
            Self::Diagnose => diagnostics::TOOLTIP,
        }
    }
}

/// Which of the two buttons is filled as the obvious next step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Filled {
    Play,
    Translate,
}

/// The game page's two buttons, **[▶ Play] [Translate ▾]**.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Buttons {
    pub play: Action,
    pub translate: Action,
    pub filled: Filled,
}

pub(super) fn buttons(
    progress: Option<&library::Progress>,
    recorded_copy: bool,
    already_in_language: bool,
    translating: bool,
    playing: bool,
) -> Buttons {
    let started = recorded_copy && progress.is_some_and(|p| p.translated > 0);
    Buttons {
        play: if playing {
            Action::CloseGame
        } else {
            Action::Play
        },
        translate: if translating {
            Action::Stop
        } else {
            Action::Translate
        },
        // While the game runs, Close game stays filled (approved mockup).
        filled: if playing || translating || already_in_language || started {
            Filled::Play
        } else {
            Filled::Translate
        },
    }
}

/// The two buttons' widths. They are fixed because the Play button now carries
/// the launching progress, whose text is longer than "▶ Play" and shorter than
/// "■ Close game": the row must not move while a game starts.
pub(super) const PLAY_WIDTH: f32 = 142.0;
const SPLIT_WIDTH: f32 = 120.0;

/// The tooltip of the ⋯ menu's "Write translations into a game copy".
const GAME_COPY_HELP: &str = "Off: the game is translated as it loads, from the translation file \
     beside Game.exe, using a thin working copy.\nOn: a full working copy with edited data \
     files, like Inject. It runs without RPGMrt's plugin. Switching keeps your translations and \
     saves.";

/// The tooltip of the ⋯ menu's "Translate on screen only".
const DRAW_TIME_HELP: &str = "On: nothing in the game's memory is translated. Messages, choices, \
     names, help text and battle lines are translated as they appear, from the same translation \
     file. Text a plugin builds from pieces may stay untranslated; Auto fix catches it on \
     screen.\nOff: translated as it loads (the default).";

/// The words the Play button says while a launch job runs. The panel
/// that used to report this is gone, so the button names the half of the start
/// the job is in — and the percent only when the pipeline counts something to
/// take a percent from, because a bar that invents one is worse than a label
/// that admits it does not know yet.
///
/// The word has to be short: the button is `PLAY_WIDTH` wide whatever it says,
/// and a label that does not fit loses its end to an ellipsis — which is
/// exactly the digit the user is watching. The test
/// `the_play_button_never_cuts_the_percentage` keeps the longest thing this can
/// return inside the button.
pub(super) fn launch_label(snapshot: &pipeline::Snapshot) -> String {
    if snapshot.stage == flow::STARTING_GAME {
        return "Starting…".into();
    }
    if snapshot.total == 0 {
        return "Copying…".into();
    }
    format!(
        "Copying… {}%",
        (snapshot.done * 100 / snapshot.total).clamp(0, 100)
    )
}

impl App {
    /// The selected game's launch job, for the Play button to report on.
    pub(super) fn launching(&self) -> Option<pipeline::Snapshot> {
        let path = &self.selected_entry()?.path;
        #[cfg(all(debug_assertions, not(test)))]
        if self.screenshot_scene("mode-switching") {
            let ctl = pipeline::Ctl::default();
            ctl.stage(flow::PREPARING_COPY);
            ctl.set_progress(42, 104);
            return Some(ctl.snapshot());
        }
        // A mode switch rebuilds the working copy: the Play button says
        // "Copying… N%" for it as it does when Play builds a copy.
        self.launch_jobs
            .get(path)
            .or_else(|| {
                self.game_jobs
                    .get(path)
                    .filter(|job| job.kind == JobKind::Switch)
            })
            .map(|job| job.ctl.snapshot())
    }

    /// The selected game is switching mode: which way, to a game copy or not.
    fn switching_to(&self) -> Option<bool> {
        let entry = self.selected_entry()?;
        #[cfg(all(debug_assertions, not(test)))]
        if self.screenshot_scene("mode-switching") {
            return Some(true);
        }
        self.switching
            .contains_key(&entry.path)
            .then(|| self.game_copy(entry))
    }
}

impl App {
    pub(super) fn game_tab(&mut self, ui: &mut egui::Ui) {
        let Some(entry) = self.selected_entry().cloned() else {
            ui.heading("Pick a game");
            ui.label(dim("Select a game in the library to translate or play it."));
            return;
        };
        let progress = self.selected_progress(&entry);
        let cfg = self.cfg_form();
        let target = flow::target_language(&cfg);
        let source = self.selected_source(&entry);
        let pair = source
            .as_deref()
            .map(|source| PairKey::new(entry.path.clone(), source, &target));
        let copy = workdir::copy_path_for(&entry.path, &target);
        let has_copy = workdir::has_target_copy(&copy, &entry.path, &target);
        // Shared matches can exist before this game has ever been
        // translated. The pair's game list records translation or injection
        // for this game, including runs stopped after saving some answers.
        let recorded_copy = match source.as_deref() {
            Some(source) if has_copy && progress.as_ref().is_some_and(|p| p.translated > 0) => {
                let folder = entry.path.file_name().map_or_else(
                    || entry.path.to_string_lossy(),
                    |name| name.to_string_lossy(),
                );
                crate::cache::games_seen(source, &target)
                    .map(|games| games.contains(folder.as_ref()))
            }
            _ => Ok(false),
        };
        let translated = recorded_copy.as_ref().is_ok_and(|recorded| *recorded);
        if has_copy {
            self.remember_mode(&entry, &target, translated);
        }
        #[cfg(all(debug_assertions, not(test)))]
        let translated = translated
            || [
                "autofix-translating",
                "autofix-playing",
                "autofix-done",
                "autofix-working",
                "autofix-stopped",
                "autofix-finishing",
                "autofix-later",
                "autofix-together",
                "autofix-finished",
                "mode-menu",
                "mode-menu-draw-time",
                "mode-menu-copy",
                "mode-load-time",
                "mode-draw-time",
                "mode-copy",
                "mode-read-only",
                "mode-switching",
                "mode-switch-confirm",
            ]
            .iter()
            .any(|scene| self.screenshot_scene(scene));
        self.header(ui, &entry, progress.as_ref());
        ui.separator();
        let translating = matches!(self.visible_job(), Some(JobKind::Translate));
        let auto_fix = pair
            .as_ref()
            .map(|pair| self.auto_fix_view(ui, pair))
            .unwrap_or_default();
        self.action_bar(
            ui,
            &entry,
            progress.as_ref(),
            translating,
            &copy,
            has_copy,
            translated,
            source.as_deref(),
            &target,
            &auto_fix,
        );
        if let Some(pair) = &pair {
            self.translation_file_note(ui, pair);
        }
        if let Err(error) = recorded_copy {
            ui.colored_label(
                ERROR,
                format!("Could not read the games translated for this pair. {error:#}"),
            );
        }
        self.proton_note(ui, &entry.path);
        // One card for the job on this game: Translate's (with Auto fix's
        // lines at the front of it), or Auto fix's own.
        if self.visible_job().is_some_and(|kind| {
            !matches!(kind, JobKind::AutoFix | JobKind::Diagnose | JobKind::Launch)
        }) {
            // A launch has no panel of its own: the Play button
            // says "Copying… N%", then "Starting…", then "Close game".
            self.progress_box(ui);
        } else if let Some(progress) = auto_fix
            .progress
            .as_ref()
            .filter(|_| auto_fix.slot != AutoFixSlot::Idle)
        {
            auto_fix_card(ui, progress, auto_fix.from_disk);
        }
        ui.add_space(11.0);
        let auto_fixed = pair
            .as_ref()
            .map(|pair| self.auto_fixed(ui, pair))
            .unwrap_or_default();
        // Queued is what Auto fix still has for this game: the live queue
        // while a session runs, else the seen list kept on disk.
        let queued_help = if auto_fix.from_disk {
            QUEUED_LATER_HELP
        } else {
            QUEUED_HELP
        };
        stats_strip(
            ui,
            progress.as_ref(),
            &auto_fixed,
            auto_fix.queued,
            queued_help,
        );
        if !translating {
            if let Some(left) = pair.as_ref().and_then(|p| self.untranslated.get(p)) {
                let left = left.clone();
                self.untranslated_card(ui, &entry, &left, source.as_deref(), &target);
            }
        }
        let price = config::active_connection(&self.cfg)
            .ok()
            .flatten()
            .and_then(|profile| profile.price_per_million);
        if matches!(
            config::translator(&self.cfg),
            Ok(config::Translator::Endpoint)
        ) && (price.is_some()
            || self.text_leaves_machine() == Some(crate::connections::Privacy::Internet))
        {
            if let Some(progress) = &progress {
                ui.label(dim(&progress.tokens.label(price)))
                    .on_hover_text("Approximate usage for untranslated lines. Context, reasoning and retries can increase the service's bill.");
            } else {
                ui.label(dim("Scanning game text to estimate tokens…"));
            }
        }
        #[cfg(all(debug_assertions, not(test)))]
        if self.screenshot_scene("tooltip") {
            egui::show_tooltip_at(
                ui.ctx(),
                ui.layer_id(),
                ui.id().with("preview_coverage_tooltip"),
                ui.cursor().left_top() + egui::vec2(ui.available_width() * 0.55, -46.0),
                |ui| {
                    ui.label(auto_fixed.help());
                },
            );
        }
        self.diagnostic_card(ui, &entry.path);
        self.diagnostic_confirmation(ui.ctx());
        let queue = pair
            .as_ref()
            .map_or(0, |pair| self.coverage_queue(ui, pair));
        queued_banner(ui, queue);
        self.coverage_report_window(ui);
        if let Some((_, kind)) = &self.error {
            self.error_banner(ui, *kind);
        }
        if let Some(report) = self
            .boot_reports
            .get(&copy)
            .filter(|report| report.has_errors() || !report.notices.is_empty())
        {
            ui.add_space(10.0);
            let mut card = theme::card();
            if report.has_errors() {
                card = card.fill(egui::Color32::from_rgb(53, 29, 34));
            }
            card.show(ui, |ui| {
                if report.has_errors() {
                    ui.colored_label(ERROR, report.summary());
                } else {
                    ui.label("Game popups and warnings");
                }
                egui::CollapsingHeader::new("Details")
                    .id_salt(&copy)
                    .show(ui, |ui| {
                        for problem in &report.problems {
                            ui.add(egui::Label::new(mono(problem)).wrap());
                        }
                        for entry in &report.notices {
                            ui.add(egui::Label::new(mono(&entry.notice.to_string())).wrap());
                        }
                    });
            });
        }
        ui.add_space(12.0);
        theme::card().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            let play = if translated && progress.as_ref().is_some_and(library::Progress::complete) {
                "the translated working copy"
            } else if translated {
                "the working copy with any translations already applied"
            } else {
                "the game as it is, from a working copy"
            };
            let load_time = !self.game_copy(&entry);
            let thin = match workdir::recorded_layout(&copy) {
                Some(layout) if has_copy => layout == workdir::Layout::Thin,
                _ => load_time && !self.cfg.contains_key("working_copy"),
            };
            let play = if load_time && translated && self.draw_time(&entry) {
                format!("{play}, translated on screen only")
            } else if load_time && translated {
                format!("{play}, translated as it loads")
            } else {
                play.to_owned()
            };
            let file = source
                .as_deref()
                .filter(|_| load_time)
                .map(|source| self.translation_file_path(&entry.path, source, &target));
            egui::Grid::new("game_details").num_columns(2).spacing([22.0, 9.0]).show(ui, |ui| {
                ui.label(dim("Play runs"));
                if entry.native_linux {
                    ui.label(format!("{play} (native Linux build)"));
                } else {
                    ui.label(play);
                }
                ui.end_row();
                ui.label(dim("Working copy"));
                let shown = crate::platform::shown_path(&copy);
                ui.horizontal_wrapped(|ui| {
                    ui.add(egui::Label::new(mono(&shown)).wrap()).on_hover_text(&shown);
                    if thin {
                        ui.label(dim("(thin)")).on_hover_text(
                            "Shares the original's files instead of copying them. Saves and \
                             what the game writes are its own.",
                        );
                    }
                });
                ui.end_row();
                ui.label(dim("Original"));
                let shown = crate::platform::shown_path(&entry.path);
                ui.add(egui::Label::new(mono(&shown)).wrap()).on_hover_text(shown);
                ui.end_row();
                if let Some(file) = &file {
                    ui.label(dim("Translation file"));
                    let shown = crate::platform::shown_path(file);
                    ui.add(egui::Label::new(mono(&shown)).wrap()).on_hover_text(
                        if file.starts_with(&copy) {
                            "The game folder can't be written, so the translation file is kept \
                             in the working copy."
                        } else {
                            "The one file RPGMrt writes in the game's own folder. It holds \
                             every translation for this pair; copy it to share them."
                        },
                    );
                    ui.end_row();
                }
            });
            if let Some(progress) = &progress {
                if progress.refused > 0 {
                    ui.label(dim(&format!("{} script literals left unchanged because their role could not be verified.", format_count(progress.refused))));
                }
            }
        });
        if self.watch.as_ref().is_some_and(|w| w.path == entry.path) {
            self.monitor_details(ui);
        }
        self.confirmations(ui.ctx(), source.as_deref(), &target);
    }

    pub(super) fn selected_progress(&self, entry: &Entry) -> Option<library::Progress> {
        if let Some(scan) = self
            .scan
            .as_ref()
            .filter(|scan| self.scan_matches(scan, entry))
        {
            Some(library::Progress {
                total: scan.unique,
                translated: scan.cached,
                title: scan.translated_title.clone(),
                refused: scan.refused,
                tokens: scan.tokens.clone(),
            })
        } else if self.entry_pair_matches(entry) {
            entry.progress.clone()
        } else {
            None
        }
    }

    fn scan_matches(&self, scan: &ScanInfo, entry: &Entry) -> bool {
        scan.path == entry.path
            && crate::lang::canonical_lang_key(&scan.target)
                == crate::lang::canonical_lang_key(&self.target)
            && (self.source.eq_ignore_ascii_case("auto")
                || self.source.is_empty()
                || scan.source.as_deref().is_some_and(|source| {
                    crate::lang::canonical_lang_key(source)
                        == crate::lang::canonical_lang_key(&self.source)
                }))
    }

    fn entry_pair_matches(&self, entry: &Entry) -> bool {
        crate::lang::canonical_lang_key(&entry.target)
            == crate::lang::canonical_lang_key(&self.target)
            && (self.source.eq_ignore_ascii_case("auto")
                || self.source.is_empty()
                || entry.source.as_deref().is_some_and(|source| {
                    crate::lang::canonical_lang_key(source)
                        == crate::lang::canonical_lang_key(&self.source)
                }))
    }

    pub(super) fn selected_source(&self, entry: &Entry) -> Option<String> {
        if !self.source.is_empty() && !self.source.eq_ignore_ascii_case("auto") {
            return Some(crate::lang::lang_normalize(&self.source));
        }
        self.scan
            .as_ref()
            .filter(|scan| self.scan_matches(scan, entry))
            .and_then(|scan| scan.source.clone())
            .or_else(|| entry.source.clone())
    }

    /// Why the selected game's language pair can't change.
    pub(super) fn pair_reason(&self) -> Option<&'static str> {
        self.game_busy_reason().or_else(|| {
            self.playing_this()
                .then_some("Close the game to change the language pair.")
        })
    }

    fn header(&mut self, ui: &mut egui::Ui, entry: &Entry, progress: Option<&library::Progress>) {
        ui.horizontal(|ui| {
            avatar(ui, original_title(entry), 64.0);
            let pair_width = 306.0;
            let title_width = (ui.available_width() - pair_width).max(180.0);
            ui.allocate_ui_with_layout(
                egui::vec2(title_width, 64.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_max_width(title_width);
                    // The translated title is the heading as soon as it is
                    // cached; the original stays visible under it.
                    let translated = translated_title(progress);
                    let heading = ui.add(
                        egui::Label::new(title_text(
                            translated.unwrap_or_else(|| original_title(entry)),
                            None,
                            24.0,
                        ))
                        .wrap(),
                    );
                    if translated.is_some() {
                        heading.on_hover_text(format!("Original title: {}", original_title(entry)));
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(original_title(entry)).color(theme::MUTED),
                            )
                            .truncate(),
                        );
                    }
                    let lines = progress
                        .map(|p| format!(" · {} lines", format_count(p.total)))
                        .unwrap_or_default();
                    ui.label(dim(&format!(
                        "{} · RPG Maker {}{lines}",
                        entry.name, entry.engine
                    )));
                },
            );
            available_ui(ui, self.pair_reason(), |ui| {
                ui.horizontal(|ui| {
                    let before = (self.source.clone(), self.target.clone());
                    language_combo(ui, "game_source", &mut self.source, true);
                    ui.label("→");
                    language_combo(ui, "game_target", &mut self.target, false);
                    if before != (self.source.clone(), self.target.clone()) {
                        self.pairs.insert(
                            entry.path.clone(),
                            (self.source.clone(), self.target.clone()),
                        );
                        self.confirm_clear = false;
                        self.confirm_rebuild = false;
                        self.error = None;
                        self.scan = None;
                        self.scan_selected();
                    }
                });
            });
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn action_bar(
        &mut self,
        ui: &mut egui::Ui,
        entry: &Entry,
        progress: Option<&library::Progress>,
        translating: bool,
        copy: &Path,
        has_copy: bool,
        translated: bool,
        source: Option<&str>,
        target: &str,
        auto_fix: &AutoFixView,
    ) {
        let already_in_language = source.is_some_and(|source| flow::same_language(source, target));
        let playing = self.playing_this();
        let state = buttons(
            progress,
            translated,
            already_in_language,
            translating,
            playing,
        );
        // Auto fix uses the Translate slot as Translate does: Stop while it
        // works, Continue (filled) while lines wait.
        let (translate_action, translate_filled, play_filled) = match auto_fix.slot {
            _ if translating => (
                state.translate,
                state.filled == Filled::Translate,
                state.filled == Filled::Play,
            ),
            AutoFixSlot::Working => (Action::Stop, false, state.filled == Filled::Play),
            AutoFixSlot::Stopped => (Action::Continue, true, playing),
            AutoFixSlot::Idle => (
                state.translate,
                state.filled == Filled::Translate,
                state.filled == Filled::Play,
            ),
        };
        let forget = auto_fix.queued > 0 || auto_fix.slot != AutoFixSlot::Idle;
        ui.horizontal(|ui| {
            // Tight spacing keeps the ▾ flush with Translate; the gaps
            // between the other controls are explicit.
            ui.spacing_mut().item_spacing.x = 1.0;
            let launching = self.launching();
            for (action, filled) in [
                (state.play, play_filled),
                (translate_action, translate_filled),
            ] {
                let reason = self.action_reason(action, already_in_language);
                // The launching panel is gone: the Play button is what
                // says how far the start has got.
                let label = match (&launching, action) {
                    (Some(snapshot), Action::Play) => launch_label(snapshot),
                    _ => action.label().to_owned(),
                };
                let split = matches!(action, Action::Translate | Action::Stop | Action::Continue);
                let width = if split { SPLIT_WIDTH } else { PLAY_WIDTH };
                let clicked = ui
                    .allocate_ui_with_layout(
                        egui::vec2(width, TOUCH),
                        // A fixed-width row for a button whose text changes
                        // length: the label truncates instead of pushing the
                        // rest of the row along.
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            let text = egui::RichText::new(label).strong();
                            let mut button = if filled {
                                egui::Button::new(text.color(theme::BACKGROUND)).fill(ACCENT)
                            } else {
                                egui::Button::new(text)
                            };
                            if split {
                                button = button.corner_radius(egui::CornerRadius {
                                    nw: 7,
                                    sw: 7,
                                    ne: 0,
                                    se: 0,
                                });
                            }
                            available(
                                ui,
                                reason.as_deref(),
                                button.truncate().min_size(egui::vec2(width, TOUCH)),
                            )
                            .on_hover_text(action.explanation(translated, translating))
                            .clicked()
                        },
                    )
                    .inner;
                if clicked {
                    self.perform(action);
                }
                if split {
                    self.translate_menu(ui, filled, already_in_language, translated, forget);
                } else {
                    ui.add_space(13.0);
                }
            }
            ui.add_space(18.0);
            self.auto_fix_toggle(ui, entry, translated);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                self.more_menu(ui, entry, copy, has_copy, source, target);
            });
        });
        let partial = progress.filter(|p| translated && !p.complete());
        let continuation = partial.map(|p| {
            format!(
                "{} % translated · choose Translate to continue",
                p.percent()
            )
        });
        let finished = self.auto_fix_finished_hint(&entry.path);
        let pair_issue = source.and_then(|source| self.managed_pair_issue(source, target));
        let auto_fix = self.auto_fix_on(entry, translated);
        let help = if let Some(to_copy) = self.switching_to() {
            crate::game_mode::switch_hint(to_copy)
        } else if self.injection_waiting() {
            flow::LIVE_PENDING
        } else if let Some(finished) = finished.as_deref().filter(|_| !translating && !playing) {
            finished
        } else if translating && playing {
            "New lines appear as they're translated."
        } else if translating && self.action_reason(Action::Play, false).is_none() {
            "Play now — new lines appear as they're translated"
        } else if translating {
            "Translating."
        } else if let Some(continuation) = &continuation {
            continuation
        } else if playing && auto_fix {
            "Auto fix translates the untranslated text you see, and the rest of that map or menu."
        } else if playing {
            "Turn on Auto fix to translate untranslated text as you see it."
        } else if translated {
            "Play runs the translated working copy."
        } else {
            "Translate does every line in one pass. Play works the whole time."
        };
        if already_in_language && !translating {
            ui.label(dim(&flow::already_in_language(target)));
            return;
        }
        // Auto fix, Improve and Translate again stay offered in every state,
        // so a model that cannot translate this pair is always named.
        let pair_issue = pair_issue.filter(|_| !translating);
        if let Some(issue) = &pair_issue {
            ui.colored_label(WARN, issue);
        }
        match (self.model_pending(), self.managed_fit_issue()) {
            _ if pair_issue.is_some() => {}
            _ if state.filled == Filled::Play
                || finished.is_some()
                || self.switching_to().is_some() =>
            {
                ui.label(dim(help));
            }
            (_, Some(reason)) if !translating => {
                ui.colored_label(WARN, reason);
            }
            (Ok(Some(model)), None) if !translating => {
                ui.horizontal(|ui| {
                    ui.label(dim(&format!(
                        "Download {} to translate.",
                        model.display_name
                    )));
                    let reason = match &self.translator.hardware {
                        Some(hardware) => self.model_fit_reason(model, hardware),
                        None => Some("Wait for hardware detection to finish.".into()),
                    };
                    if available(
                        ui,
                        reason.as_deref().or_else(|| self.busy_reason()),
                        egui::Button::new("Download model"),
                    )
                    .clicked()
                    {
                        self.download_model(model);
                        self.translator.tab = translator::SourceTab::SelfHost;
                        self.tab = Tab::Translator;
                    }
                });
            }
            (Err(error), _) => {
                ui.colored_label(theme::ERROR, format!("{error:#}"));
            }
            _ => {
                ui.label(dim(help));
            }
        }
        if !auto_fix {
            if let Some(reason) = self.auto_fix_hardware_reason() {
                ui.label(dim(reason));
            }
        }
        if let Some(privacy) = self.text_leaves_machine() {
            ui.colored_label(
                WARN,
                format!("Text leaves this machine · {}", privacy.label()),
            );
        }
    }

    #[cfg(test)]
    pub(super) fn perform_for_test(&mut self, action: Action) {
        self.perform(action);
    }

    #[cfg(test)]
    pub(super) fn action_available(&self, action: Action) -> bool {
        self.action_reason(action, false).is_none()
    }

    fn action_reason(&self, action: Action, already_in_language: bool) -> Option<String> {
        match action {
            Action::Diagnose => {
                let entry = self.selected_entry()?;
                diagnostics::disabled_reason(entry.engine)
                    .or_else(|| self.proton_reason(&entry.path))
                    .or_else(|| {
                        self.playing_this()
                            .then_some("Close the game before running diagnostics.")
                    })
                    .or_else(|| self.game_busy_reason())
                    .or_else(|| {
                        (self
                            .game_jobs
                            .values()
                            .filter(|job| job.kind == JobKind::Diagnose)
                            .count()
                            >= 2)
                            .then_some("Wait for one of the other diagnostics to finish.")
                    })
                    .map(str::to_owned)
            }
            Action::Stop => (!matches!(self.visible_job(), Some(JobKind::Translate))
                && !self
                    .selected_entry()
                    .is_some_and(|entry| self.auto_fix_working(&entry.path)))
            .then(|| "Start a translation first.".into()),
            Action::Continue => {
                let path = &self.selected_entry()?.path;
                if self
                    .auto_fix
                    .as_ref()
                    .is_some_and(|state| state.session.game != *path)
                {
                    return Some("Auto fix is working on another game.".into());
                }
                if self.editor_working() {
                    return Some("Wait for the editor to finish.".into());
                }
                let target = flow::target_language(&self.cfg_form());
                #[cfg(all(debug_assertions, not(test)))]
                let preview = self.screenshot_scene("autofix-later");
                #[cfg(not(all(debug_assertions, not(test))))]
                let preview = false;
                if self.auto_fix_for(path).is_none()
                    && !preview
                    && !workdir::copy_path_for(path, &target).is_dir()
                {
                    return Some("Play once to make a working copy first.".into());
                }
                self.job.map(|kind| super::job_wait_reason(kind).into())
            }
            Action::ForgetSeen => {
                let path = &self.selected_entry()?.path;
                self.auto_fix_working(path)
                    .then(|| "Stop Auto fix first.".into())
            }
            Action::CloseGame => (!self.playing_this()).then(|| "The game is not running.".into()),
            Action::Play => {
                if self.playing_this() {
                    return Some("Close the game before starting it again.".into());
                }
                if self.switching_to().is_some() {
                    return None;
                }
                if let Some(reason) = self
                    .selected_entry()
                    .and_then(|entry| self.proton_reason(&entry.path))
                {
                    return Some(reason.into());
                }
                if self
                    .selected_entry()
                    .is_some_and(|entry| self.launch_jobs.contains_key(&entry.path))
                {
                    return Some("Wait for the game to start.".into());
                }
                if self.editor_working() {
                    return Some("Wait for the editor to finish.".into());
                }
                if self.visible_job() == Some(JobKind::Translate) && self.job.is_none() {
                    return None;
                }
                // Auto fix finishing the seen lines never holds the game up.
                if self
                    .visible_job()
                    .is_none_or(|kind| kind == JobKind::AutoFix)
                    && self.job.is_none()
                    && !self.injection_waiting()
                {
                    return None;
                }
                self.game_busy_reason().map(str::to_owned)
            }
            _ if already_in_language => {
                Some("Choose a different target language to translate.".into())
            }
            _ => self
                .game_busy_reason()
                .map(str::to_owned)
                .or_else(|| self.translation_setup_reason()),
        }
    }

    pub(super) fn translation_setup_reason(&self) -> Option<String> {
        self.managed_fit_issue()
            .or_else(|| match self.model_pending() {
                Ok(Some(model)) => Some(format!(
                    "Download {} first in the Translator tab.",
                    model.display_name
                )),
                Err(_) => Some("Choose a translator in the Translator tab first.".into()),
                Ok(None) => None,
            })
    }

    fn rebuild_reason(&self) -> Option<&'static str> {
        self.playing_this()
            .then_some("Close the game first.")
            .or_else(|| self.game_busy_reason())
    }

    fn perform(&mut self, action: Action) {
        if matches!(
            action,
            Action::Play | Action::Translate | Action::TranslateAgain
        ) {
            // The finished line stays until the next Play or Translate.
            if let Some(path) = self.selected_entry().map(|entry| entry.path.clone()) {
                if let Some(last) = self.auto_fix_last.get_mut(&path) {
                    last.finished = false;
                }
            }
        }
        match action {
            Action::Stop => self.stop(),
            Action::Continue => self.continue_auto_fix(),
            Action::ForgetSeen => self.confirm_forget = true,
            Action::Play
                if self.switching_to().is_some()
                    || self
                        .selected_entry()
                        .is_some_and(|entry| self.copy_work.contains_key(&entry.path)) =>
            {
                if let Some(entry) = self.selected_entry() {
                    self.play_after_switch.insert(entry.path.clone());
                }
            }
            Action::Play => self.play_selected(),
            Action::CloseGame => self.close_selected_game(),
            Action::Diagnose => self.request_diagnostics(),
            Action::Translate | Action::TranslateAgain => {
                self.again = action == Action::TranslateAgain;
                self.translate_selected();
            }
        }
    }

    /// "Auto fix finished 61 lines from the last session. Activity lists the
    /// 2 it couldn't do." after a session that finished with the game closed.
    fn auto_fix_finished_hint(&self, path: &Path) -> Option<String> {
        let last = self.auto_fix_last.get(path).filter(|last| last.finished)?;
        let lines = last.fixed + last.couldnt.len();
        let mut hint = format!(
            "Auto fix finished {} lines from the last session.",
            format_count(lines)
        );
        if !last.couldnt.is_empty() {
            hint.push_str(&format!(
                " Activity lists the {} it couldn't do.",
                format_count(last.couldnt.len())
            ));
        }
        Some(hint)
    }

    /// Auto fix for this game and pair: a running session, or the seen list
    /// left on disk.
    pub(super) fn auto_fix_view(&self, ui: &mut egui::Ui, pair: &PairKey) -> AutoFixView {
        let now = std::time::Instant::now();
        if let Some(session) = self.auto_fix_for(&pair.path) {
            let progress = session.progress(now);
            let slot = if !session.has_lines() {
                AutoFixSlot::Idle
            } else if session.stopped {
                AutoFixSlot::Stopped
            } else {
                AutoFixSlot::Working
            };
            // Handed lines a running Translate has answered are done.
            let answered = self
                .handed_done
                .as_ref()
                .filter(|(path, _)| *path == pair.path)
                .map_or(0, |(_, done)| (*done).min(session.queue.handed().len()));
            return AutoFixView {
                slot,
                queued: session.queue.counts().queued - answered,
                progress: Some(progress),
                from_disk: false,
            };
        }
        #[cfg(all(debug_assertions, not(test)))]
        let peeked = if self.screenshot_scene("autofix-later") {
            Ok((
                38,
                crate::autofix::seen::Stretch {
                    done: 23,
                    total: 61,
                },
            ))
        } else {
            self.peek_seen(pair)
        };
        #[cfg(not(all(debug_assertions, not(test))))]
        let peeked = self.peek_seen(pair);
        match peeked {
            Ok((0, _)) => AutoFixView::default(),
            Ok((left, stretch)) => AutoFixView {
                slot: AutoFixSlot::Stopped,
                queued: left,
                progress: Some(crate::autofix::Progress {
                    done: stretch.done,
                    total: stretch.total,
                    fixed: 0,
                    couldnt: 0,
                    left,
                    finishing: true,
                    stopped: true,
                    elapsed: std::time::Duration::ZERO,
                    areas: String::new(),
                }),
                from_disk: true,
            },
            Err(error) => {
                ui.colored_label(
                    WARN,
                    format!("Could not read the lines Auto fix still has: {error:#}"),
                );
                AutoFixView::default()
            }
        }
    }

    /// Where the game's translation file is, or will be: beside the launch
    /// executable, or in the working copy's root when the game folder can't
    /// be written.
    fn translation_file_path(&self, game: &Path, source: &str, target: &str) -> PathBuf {
        let place = crate::engine::mvmz::translation_file::Place::for_display(game, source, target);
        #[cfg(all(debug_assertions, not(test)))]
        if self.screenshot_scene("mode-read-only") {
            return place.copy.join(&place.name);
        }
        place
            .existing()
            .unwrap_or_else(|| place.dir.join(&place.name))
    }

    /// Record the game's mode the first time this version sees its working
    /// copy: a copy an earlier version wrote translations into stays a game
    /// copy, so nothing changes under a player mid-game, and a translated
    /// game keeps its mode when the Settings default changes later. The copy's
    /// data files are read on a thread; nothing else uses the copy meanwhile.
    fn remember_mode(&mut self, entry: &Entry, target: &str, translated: bool) {
        if !entry.engine.caps().load_time
            || crate::game_mode::recorded(&self.cfg, &entry.path).is_some()
            || self.copy_work.contains_key(&entry.path)
            || !self.mode_checked.insert(entry.path.clone())
        {
            return;
        }
        let current = translated.then(|| self.game_copy(entry));
        let (path, target, tx) = (entry.path.clone(), target.to_owned(), self.tx.clone());
        let work = std::thread::spawn(move || {
            let Ok(game) = crate::detect::Game::detect(&path.to_string_lossy()) else {
                return;
            };
            if let Some(copy) = crate::game_mode::existing_mode(&game, &target).or(current) {
                let _ = tx.send(Msg::ExistingMode(path, copy));
            }
        });
        self.copy_work.insert(entry.path.clone(), work);
    }

    pub(super) fn save_game_copy(&mut self, game: &Path, copy: bool) -> bool {
        self.save_mode(game, crate::game_mode::copy_choice(copy))
    }

    pub(super) fn save_mode(&mut self, game: &Path, mode: crate::game_mode::GameMode) -> bool {
        match crate::game_mode::save_mode(game, mode) {
            Ok((key, settings)) => {
                self.cfg
                    .playing
                    .games
                    .get_or_insert_default()
                    .insert(key, settings);
                self.settings_error = None;
                true
            }
            Err(error) => {
                self.report_problem(
                    self.selected_entry(),
                    &format!("could not record how the game is translated: {error:#}"),
                );
                false
            }
        }
    }

    pub(super) fn draw_time(&self, entry: &Entry) -> bool {
        self.selected_mode(entry) == crate::game_mode::GameMode::ScreenOnly
    }

    /// Why the ⋯ menu's "Translate on screen only" can't change.
    pub(super) fn draw_time_reason(&self, entry: &Entry) -> Option<&'static str> {
        self.game_copy_reason(entry)
            .or_else(|| {
                (!entry.engine.caps().screen_only)
                    .then_some("Screen-only translation is unavailable for this engine.")
            })
            .or_else(|| self.game_copy(entry).then_some("Not used in a game copy."))
    }

    /// The ⋯ menu's "Translate on screen only". Between the two thin modes
    /// only the plugin's mode in the working copy's plugin list changes:
    /// nothing is copied or rebuilt, and saves are untouched. The plugin list
    /// is written on a thread.
    pub(super) fn set_draw_time(&mut self, entry: &Entry, on: bool, has_copy: bool) {
        if self.draw_time(entry) == on || self.draw_time_reason(entry).is_some() {
            return;
        }
        let before = self.selected_mode(entry);
        let mode = if on {
            crate::game_mode::GameMode::ScreenOnly
        } else {
            crate::game_mode::GameMode::LoadTime
        };
        if !self.save_mode(&entry.path, mode) || !has_copy {
            return;
        }
        let mut cfg = self.cfg_form();
        cfg.playing.translation_mode = Some(mode);
        let target = flow::target_language(&cfg);
        let path = entry.path.clone();
        let tx = self.tx.clone();
        let work = std::thread::spawn(move || {
            let switched = crate::detect::Game::detect(&path.to_string_lossy()).and_then(|game| {
                let copy = workdir::copy_path_for(&path, &target);
                let source = flow::game_source_language(&cfg, None, &game.path)?;
                let runtime = crate::engine::runtime_for(&game).ok_or_else(|| {
                    anyhow::anyhow!("This engine is always translated in a game copy.")
                })?;
                runtime.install_translation_for_play(&game, &copy, &cfg, source.as_deref(), &target)
            });
            if let Err(error) = switched {
                let _ = tx.send(Msg::ModeKept(path, before, format!("{error:#}")));
            }
        });
        self.copy_work.insert(entry.path.clone(), work);
    }

    /// Why the ⋯ menu's "Write translations into a game copy" can't change.
    fn game_copy_reason(&self, entry: &Entry) -> Option<&'static str> {
        if !entry.engine.caps().load_time {
            return Some("This engine is always translated in a game copy.");
        }
        if crate::engine::mvmz::loadtime::TranslationMode::explicit(&self.cfg)
            .ok()
            .flatten()
            .is_some()
        {
            return Some("translation_mode is set in the settings file for every game.");
        }
        self.rebuild_reason()
    }

    /// The ⋯ menu toggle. A game with a working copy switches straight away,
    /// except when going back to load-time translation would replace data
    /// files changed outside RPGMrt: then it asks once.
    pub(super) fn set_game_copy(&mut self, entry: &Entry, on: bool, has_copy: bool) {
        if self.game_copy(entry) == on || self.game_copy_reason(entry).is_some() {
            return;
        }
        if !has_copy || on {
            self.start_switch(entry.path.clone(), on, has_copy);
            return;
        }
        // Comparing every data file takes a while in a large game.
        let copy = workdir::copy_path_for(&entry.path, &flow::target_language(&self.cfg_form()));
        let path = entry.path.clone();
        let tx = self.tx.clone();
        let work = std::thread::spawn(move || {
            let changes = crate::detect::Game::detect(&path.to_string_lossy())
                .and_then(|game| crate::game_mode::outside_changes(&game, &copy))
                .map(|changes| changes.outside)
                .map_err(|error| format!("{error:#}"));
            let _ = tx.send(Msg::OutsideChanges(path, changes));
        });
        self.copy_work.insert(entry.path.clone(), work);
    }

    /// The data files were compared: switch to load-time translation, or ask
    /// first. Choosing another game meanwhile leaves this one as it was, as it
    /// does for the question.
    pub(super) fn outside_changes(&mut self, path: PathBuf, changes: Result<Vec<String>, String>) {
        // The comparison has sent its answer and is done with the copy.
        self.copy_work.remove(&path);
        let entry = self.entries.iter().find(|entry| entry.path == path);
        match changes {
            Err(error) => {
                self.report_problem(
                    entry,
                    &format!("could not check the working copy's data files: {error}"),
                );
                self.play_after_switch.remove(&path);
            }
            _ if self.selected_entry().is_none_or(|entry| entry.path != path) => {}
            Ok(files) if files.is_empty() => self.start_switch(path, false, true),
            Ok(files) => {
                self.play_after_switch.remove(&path);
                self.confirm_switch = Some((path, files));
            }
        }
    }

    /// Record the new choice (the toggle shows it straight away) and, for a
    /// game with a working copy, switch the copy.
    pub(super) fn start_switch(&mut self, game: PathBuf, on: bool, has_copy: bool) {
        let before = self
            .entries
            .iter()
            .find(|entry| entry.path == game)
            .map(|entry| self.selected_mode(entry))
            .unwrap_or(crate::game_mode::copy_choice(!on));
        if !self.save_game_copy(&game, on) {
            return;
        }
        if has_copy {
            self.switching.insert(game.clone(), before);
            self.switch_selected(game, on);
        }
    }

    /// Load-time mode with the translation file kept in the working copy
    /// (the game folder can't be written): Inject's notice, in one line.
    fn translation_file_note(&self, ui: &mut egui::Ui, pair: &PairKey) {
        if !self.load_time_mode() || !pair.path.is_dir() {
            return;
        }
        let place = crate::engine::mvmz::translation_file::Place::for_path(
            &pair.path,
            &pair.source,
            &pair.target,
        );
        let in_copy = place
            .existing()
            .is_some_and(|file| file.parent() == Some(place.copy.as_path()));
        #[cfg(all(debug_assertions, not(test)))]
        let in_copy = in_copy || self.screenshot_scene("mode-read-only");
        if !in_copy {
            return;
        }
        let note = self.translation_notices.get(&pair.path).map_or(
            crate::engine::mvmz::translation_file::IN_COPY,
            String::as_str,
        );
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(WARN, "!");
            ui.label(note);
        });
    }

    fn peek_seen(&self, pair: &PairKey) -> anyhow::Result<(usize, crate::autofix::seen::Stretch)> {
        // The preview rows of the library are folder names, not folders.
        if !pair.path.is_dir() {
            return Ok((0, Default::default()));
        }
        crate::autofix::seen::SeenList::peek(
            &pair.path,
            &pair.source,
            &pair.target,
            self.load_time_mode(),
        )
    }

    pub(super) fn warn_visible_diagnostics(&self) -> bool {
        self.cfg
            .diagnostics
            .warn_visible_diagnostics
            .unwrap_or(true)
    }

    /// The spoiler warning comes before every visible run while its setting
    /// is on. Windows runs are always visible, so it precedes each of them.
    fn diagnostic_needs_warning(&self, visible: bool) -> bool {
        visible && self.warn_visible_diagnostics()
    }

    pub(super) fn request_diagnostics(&mut self) {
        if self.action_reason(Action::Diagnose, false).is_some() {
            return;
        }
        let Some(entry) = self.selected_entry() else {
            return;
        };
        let source = self.selected_source(entry);
        let target = flow::target_language(&self.cfg_form());
        let translated = source.as_deref().is_some_and(|source| {
            let folder = entry.path.file_name().unwrap_or_default().to_string_lossy();
            crate::cache::games_seen(source, &target)
                .is_ok_and(|games| games.contains(folder.as_ref()))
        });
        let visible = crate::platform::diagnostic::needs_visible();
        let request = diagnostics::Request {
            original: entry.path.clone(),
            source,
            target,
            proton: (!self.proton.is_empty()).then(|| self.proton.clone()),
            translated,
            visible,
            // The user's real translation; marker mode when there is none
            // yet, since real mode would count every drawn line as missed.
            options: diagnostics::RunOptions {
                mode: if translated {
                    diagnostics::Mode::Real
                } else {
                    diagnostics::Mode::Marker
                },
                ..Default::default()
            },
        };
        if self.diagnostic_needs_warning(visible) {
            self.diagnostic_warning = Some(DiagnosticWarning {
                request,
                suppress: false,
                fresh: true,
            });
        } else {
            self.launch_diagnostics(request);
        }
    }

    fn diagnostic_confirmation(&mut self, ctx: &egui::Context) {
        let Some(warning) = self.diagnostic_warning.as_mut() else {
            return;
        };
        let mut confirm = false;
        let mut cancel = false;
        let modal = egui::Modal::new(egui::Id::new("diagnostics_spoiler_warning")).show(ctx, |ui| {
            ui.heading("Spoiler warning");
            ui.set_max_width(450.0);
            ui.label("The game will play itself automatically in a visible window. It may show story content, menus and endings, including spoilers.");
            if cfg!(target_os = "windows") {
                ui.label("The game runs normally, like Play. Some games may play sound.");
            }
            ui.checkbox(&mut warning.suppress, "Don’t show this again");
            ui.horizontal(|ui| {
                let button = ui.button("Cancel");
                if warning.fresh {
                    button.request_focus();
                    warning.fresh = false;
                }
                cancel = button.clicked();
                confirm = ui.button("Run diagnostics").clicked();
            });
        });
        if confirm {
            if let Some(warning) = self.diagnostic_warning.take() {
                if let Some(preference) = warning_preference(confirm, warning.suppress) {
                    self.set_setting(DIAGNOSTIC_WARNING_SETTING, preference.into());
                }
                self.launch_diagnostics(warning.request);
            }
        } else if cancel || modal.should_close() {
            self.diagnostic_warning = None;
        }
    }

    fn diagnostic_card(&mut self, ui: &mut egui::Ui, original: &std::path::Path) {
        if let Some(job) = self.game_jobs.get_mut(original) {
            if let Some(progress) = job.diagnostic.as_mut() {
                ui.add_space(10.0);
                theme::card().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.strong("Running diagnostics");
                        let reason = if progress.stopping {
                            Some("Diagnostics are stopping and will save a partial report.")
                        } else if progress.stage == Stage::Writing {
                            Some("Diagnostics are saving the report.")
                        } else { None };
                        if available(ui, reason, egui::Button::new("Stop")).clicked() {
                            job.ctl.cancel_trigger()();
                            progress.stopping = true;
                        }
                    });
                    if progress.visible {
                        ui.label("The game window belongs to diagnostics. Closing it stops the run and saves a partial report.");
                    }
                    let elapsed = job.started.elapsed().as_secs();
                    let explored = progress.driver_started.map_or(0, |clock| clock.elapsed().as_secs());
                    let remaining = (diagnostics::MINUTES * 60).saturating_sub(explored);
                    let time = |secs| format!("{:02}:{:02}", secs / 60, secs % 60);
                    let phase = if progress.stopping && progress.stage != Stage::Writing {
                        "Stopping".to_owned()
                    } else {
                        progress.stage.label()
                    };
                    ui.label(dim(&format!("{phase} · {} elapsed · {} remaining", time(elapsed), time(remaining))));
                    let fraction = progress.stage.fraction();
                    let bar = egui::ProgressBar::new(fraction.unwrap_or(0.0)).animate(fraction.is_none());
                    ui.add(bar);
                });
                return;
            }
        }
        let mut reveal = None;
        if let Some(report) = self.diagnostic_reports.get_mut(original) {
            ui.add_space(10.0);
            theme::card().show(ui, |ui| {
                if report.result.not_started() {
                    ui.colored_label(ERROR, report.result.headline());
                    if report.result.detail.is_empty() {
                        ui.label("No error output was recorded.");
                    } else {
                        ui.label(dim(
                            "Last error lines from the game (kept on this computer):",
                        ));
                        for line in &report.result.detail {
                            ui.label(mono(line));
                        }
                    }
                } else {
                    ui.strong(report.result.headline());
                    ui.label(report.result.counts());
                    // Reasons can quote game files; they stay on this computer.
                    let mut reasons = report.result.reasons.iter();
                    if let Some(reason) = reasons.next() {
                        ui.colored_label(if report.result.partial { WARN } else { MUTED }, reason);
                    }
                    for line in reasons {
                        ui.label(dim(line));
                    }
                    if let Some(reached) = &report.result.reached {
                        ui.label(dim(reached));
                    }
                }
                if let Some(error) = &report.reveal_error {
                    ui.colored_label(WARN, error);
                    ui.horizontal_wrapped(|ui| {
                        let path = report.result.path.to_string_lossy();
                        ui.label(mono(&path));
                        if ui.button("Copy").clicked() {
                            ui.ctx().copy_text(path.into_owned());
                        }
                    });
                } else if report.opening {
                    ui.label(dim("Opening file manager…"));
                    ui.ctx()
                        .request_repaint_after(std::time::Duration::from_millis(120));
                } else if ui.link("Show report in file manager").clicked() {
                    report.opening = true;
                    reveal = Some(report.result.path.clone());
                }
            });
        }
        if let Some(path) = reveal {
            self.reveal_diagnostic(original.to_path_buf(), path);
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(120));
        }
    }

    /// The ▾ half of the Translate split button.
    fn translate_menu(
        &mut self,
        ui: &mut egui::Ui,
        filled: bool,
        already_in_language: bool,
        translated: bool,
        forget: bool,
    ) {
        #[cfg(all(debug_assertions, not(test)))]
        let open_split = self.screenshot_scene("split-menu");
        #[cfg(not(all(debug_assertions, not(test))))]
        let open_split = false;
        let arrow = egui::RichText::new("▾");
        let menu = if filled {
            egui::Button::new(arrow.color(theme::BACKGROUND)).fill(ACCENT)
        } else {
            egui::Button::new(arrow)
        }
        .min_size(egui::vec2(0.0, TOUCH))
        .corner_radius(egui::CornerRadius {
            nw: 0,
            sw: 0,
            ne: 7,
            se: 7,
        });
        popup_menu(ui, menu, open_split, 280.0, |ui| {
            let forget = forget.then_some(Action::ForgetSeen);
            for option in MENU_ACTIONS.into_iter().chain(forget) {
                let reason = self.action_reason(option, already_in_language);
                let button = egui::Button::new(egui::RichText::new(option.label()))
                    .fill(theme::SURFACE)
                    .min_size(egui::vec2(280.0, TOUCH));
                let mut response = available(ui, reason.as_deref(), button);
                if reason.is_none() {
                    response = super::widgets::explain_control(
                        response,
                        option.explanation(translated, false),
                    );
                }
                if response.clicked() {
                    self.perform(option);
                    ui.memory_mut(|memory| memory.close_popup());
                }
            }
        });
    }

    fn close_selected_game(&mut self) {
        let Some(path) = self.selected_entry().map(|entry| entry.path.clone()) else {
            return;
        };
        if let Some(running) = self.running.iter().find(|game| game.path == path) {
            running.process.stop();
        }
    }

    /// Why Auto fix starts off on this PC (the low hardware tier).
    pub(super) fn auto_fix_hardware_reason(&self) -> Option<&'static str> {
        crate::autofix::hardware_reason(&self.cfg, self.translator.hardware.as_deref())
    }

    /// Whether Auto fix is on for this game: its own remembered choice, or the
    /// default for a game with any translation.
    pub(super) fn auto_fix_on(&self, entry: &Entry, translated: bool) -> bool {
        if !entry.engine.caps().observer {
            return false;
        }
        let key = crate::cache::game_key(&entry.path).unwrap_or_default();
        crate::autofix::enabled_for(
            &self.cfg,
            &key,
            translated,
            self.auto_fix_hardware_reason().is_some(),
        )
    }

    fn auto_fix_toggle(&mut self, ui: &mut egui::Ui, entry: &Entry, translated: bool) {
        let before = self.auto_fix_on(entry, translated);
        let mut on = before;
        if !entry.engine.caps().observer {
            available_ui(ui, Some(observe::UNSUPPORTED), |ui| {
                toggle(ui, &mut on, "Auto fix");
            });
            return;
        }
        let response = toggle(ui, &mut on, "Auto fix");
        let hover = self.auto_fix_hardware_reason().unwrap_or(
            "While you play, translates the untranslated text you see, and the rest of that \
             map or menu, and swaps the answers in live.",
        );
        response.on_hover_text(hover);
        if on == before {
            return;
        }
        let Ok(key) = crate::cache::game_key(&entry.path) else {
            return;
        };
        match config::update_game(&key, |settings| settings.auto_fix = Some(on)) {
            Ok(settings) => {
                self.cfg
                    .playing
                    .games
                    .get_or_insert_default()
                    .insert(key, settings);
                self.settings_error = None;
                self.auto_fix_changed(&entry.path, on);
            }
            Err(error) => self.settings_error = Some(format!("Could not save Auto fix. {error:#}")),
        }
    }

    fn more_menu(
        &mut self,
        ui: &mut egui::Ui,
        entry: &Entry,
        copy: &Path,
        has_copy: bool,
        source: Option<&str>,
        target: &str,
    ) {
        #[cfg(all(debug_assertions, not(test)))]
        let open_more = self.screenshot_scene("more-menu")
            || self.screenshot_scene("disabled-copy")
            || self.screenshot_scene("mode-menu")
            || self.screenshot_scene("mode-menu-draw-time")
            || self.screenshot_scene("mode-menu-copy");
        #[cfg(not(all(debug_assertions, not(test))))]
        let open_more = false;
        popup_menu(ui, egui::Button::new("⋯"), open_more, 295.0, |ui| {
            if let Some(running) = self.running.iter().find(|game| game.path == entry.path) {
                if ui
                    .add(egui::Button::new("Stop game").min_size(egui::vec2(0.0, TOUCH)))
                    .clicked()
                {
                    running.process.stop();
                    ui.memory_mut(|memory| memory.close_popup());
                }
            }
            if available(
                ui,
                (!has_copy).then_some("Translate or play to create a working copy."),
                egui::Button::new("Open working copy"),
            )
            .clicked()
            {
                if let Err(error) = reveal_path(copy) {
                    self.report_problem(
                        self.selected_entry(),
                        &format!("could not open {}: {error}", copy.display()),
                    );
                }
                ui.memory_mut(|memory| memory.close_popup());
            }
            let editor_source = source;
            if available(
                ui,
                editor_source
                    .is_none()
                    .then_some("Choose a source language first."),
                egui::Button::new("Edit translations…"),
            )
            .clicked()
            {
                if let Some(source) = editor_source {
                    self.open_editor(ui.ctx(), entry, source, target);
                }
                ui.memory_mut(|memory| memory.close_popup());
            }
            if available(
                ui,
                self.rebuild_reason(),
                egui::Button::new("Rebuild working copy…"),
            )
            .clicked()
            {
                self.replace_saves = false;
                self.confirm_rebuild = true;
                ui.memory_mut(|memory| memory.close_popup());
            }
            if available(
                ui,
                source
                    .is_none()
                    .then_some("Choose a source language first.")
                    .or_else(|| (!entry.engine.caps().observer).then_some(observe::UNSUPPORTED)),
                egui::Button::new("View coverage report"),
            )
            .clicked()
            {
                let src = source.unwrap_or_default();
                match observe::coverage_report(&entry.path, src, target) {
                    Ok(report) => ui.ctx().data_mut(|data| {
                        data.insert_temp(
                            coverage_report_id(),
                            CoverageReport {
                                original: entry.path.clone(),
                                text: report.unwrap_or_else(|| {
                                    "Active Translation Monitoring has no session for this language pair yet.".into()
                                }),
                                save_path: String::new(),
                                save_status: String::new(),
                            },
                        )
                    }),
                    Err(error) => self.report_problem(
                        Some(entry),
                        &format!("could not read the coverage report: {error:#}"),
                    ),
                }
                ui.memory_mut(|memory| memory.close_popup());
            }
            let clear = match source {
                Some(source) => format!("Clear translations for {source} → {target}…"),
                None => "Clear translations…".into(),
            };
            if available(
                ui,
                source
                    .is_none()
                    .then_some("Choose a source language first.")
                    .or_else(|| self.busy_reason()),
                egui::Button::new(egui::RichText::new(clear).color(ERROR)),
            )
            .clicked()
            {
                self.confirm_clear = true;
                ui.memory_mut(|memory| memory.close_popup());
            }
            ui.separator();
            let switching = self
                .switching
                .contains_key(&entry.path)
                .then_some("Wait for the working copy to finish switching.");
            let mut on_screen = self.draw_time(entry);
            let reason = self.draw_time_reason(entry).or(switching);
            let response = available_ui(ui, reason, |ui| {
                ui.horizontal(|ui| {
                    ui.checkbox(&mut on_screen, "");
                    ui.vertical(|ui| {
                        ui.set_max_width(250.0);
                        ui.label(egui::RichText::new("Translate on screen only").strong());
                        ui.add(
                            egui::Label::new(dim(
                                "Keeps the game's own text in memory and translates it only on \
                                 screen, for games that check their own text.",
                            ))
                            .wrap(),
                        );
                    });
                });
            });
            response.response.on_hover_text(DRAW_TIME_HELP);
            if on_screen != self.draw_time(entry) {
                self.set_draw_time(entry, on_screen, has_copy);
                ui.memory_mut(|memory| memory.close_popup());
            }
            let mut on = self.game_copy(entry);
            let reason = self.game_copy_reason(entry).or_else(|| {
                self.switching
                    .contains_key(&entry.path)
                    .then_some("Wait for the working copy to finish switching.")
            });
            let response = available_ui(ui, reason, |ui| {
                ui.horizontal(|ui| {
                    ui.checkbox(&mut on, "");
                    ui.vertical(|ui| {
                        ui.set_max_width(250.0);
                        ui.label(
                            egui::RichText::new("Write translations into a game copy").strong(),
                        );
                        ui.add(
                            egui::Label::new(dim(
                                "A full copy with the translations written into its files. It runs \
                                 on its own, for games whose loaders load-time translation misses.",
                            ))
                            .wrap(),
                        );
                    });
                });
            });
            let response = response.response.on_hover_text(GAME_COPY_HELP);
            #[cfg(all(debug_assertions, not(test)))]
            if self.screenshot_scene("mode-menu") {
                egui::show_tooltip_at(
                    ui.ctx(),
                    ui.layer_id(),
                    ui.id().with("preview_game_copy_tooltip"),
                    response.rect.left_top() - egui::vec2(310.0, 0.0),
                    |ui| {
                        ui.set_max_width(290.0);
                        ui.label(GAME_COPY_HELP);
                    },
                );
            }
            let _ = &response;
            if on != self.game_copy(entry) {
                self.set_game_copy(entry, on, has_copy);
                ui.memory_mut(|memory| memory.close_popup());
            }
        });
    }

    fn confirmations(&mut self, ctx: &egui::Context, source: Option<&str>, target: &str) {
        if self.confirm_forget {
            egui::Modal::new(egui::Id::new("forget_confirm")).show(ctx, |ui| {
                ui.heading("Forget the lines Auto fix still has to do?");
                ui.set_max_width(510.0);
                ui.label("They leave the seen list and Queued goes to 0. Answers already on screen are kept, and untranslated text you see again is queued again.");
                ui.horizontal(|ui| {
                    if ui.button("Cancel").clicked() {
                        self.confirm_forget = false;
                    }
                    let reason = self.action_reason(Action::ForgetSeen, false);
                    if available(ui, reason.as_deref(), egui::Button::new(egui::RichText::new("Forget these lines").color(ERROR))).clicked() {
                        self.forget_seen_lines();
                    }
                });
            });
        }
        if self.confirm_clear {
            if let Some(source) = source {
                egui::Modal::new(egui::Id::new("clear_confirm")).show(ctx, |ui| {
                    ui.heading(format!("Clear translations for {source} → {target}?"));
                    ui.set_max_width(510.0);
                    ui.label("This affects every game using this language pair. The current translations are kept as a backup.");
                    ui.horizontal(|ui| {
                        if ui.button("Cancel").clicked() {
                            self.confirm_clear = false;
                        }
                        if available(ui, self.busy_reason(), egui::Button::new(egui::RichText::new("Yes, clear it").color(ERROR))).clicked() {
                            self.clear_cache();
                        }
                    });
                });
            }
        }
        if let Some((game, files)) = self.confirm_switch.clone() {
            egui::Modal::new(egui::Id::new("switch_confirm")).show(ctx, |ui| {
                ui.heading("Switch to load-time translation?");
                ui.set_max_width(510.0);
                let shown: Vec<_> = files.iter().take(6).map(String::as_str).collect();
                let more = files.len().saturating_sub(shown.len());
                let mut list = shown.join(", ");
                if more > 0 {
                    list.push_str(&format!(" and {more} more"));
                }
                ui.add(
                    egui::Label::new(format!(
                        "{} data file{} in the working copy {} changed outside RPGMrt: {list}.",
                        files.len(),
                        if files.len() == 1 { "" } else { "s" },
                        if files.len() == 1 { "was" } else { "were" },
                    ))
                    .wrap(),
                );
                ui.add(
                    egui::Label::new(dim(&format!(
                        "Switching puts the original files back. Your changes are backed up in \
                         the working copy under {}/. Translations and saves are kept.",
                        crate::game_mode::BACKUP_DIR
                    )))
                    .wrap(),
                );
                ui.horizontal(|ui| {
                    if ui.button("Cancel").clicked() {
                        self.confirm_switch = None;
                    }
                    if available(ui, self.rebuild_reason(), egui::Button::new("Switch")).clicked() {
                        self.confirm_switch = None;
                        self.start_switch(game.clone(), false, true);
                    }
                });
            });
        }
        if self.confirm_rebuild {
            egui::Modal::new(egui::Id::new("rebuild_confirm")).show(ctx, |ui| {
                ui.heading("Rebuild working copy?");
                ui.set_max_width(510.0);
                ui.label("Copy the original game files again and apply the translations available for this pair.");
                ui.add_sized([220.0, TOUCH], egui::Checkbox::new(&mut self.replace_saves, "Use the original’s saves"));
                ui.label(dim("If selected, the working copy’s saves are backed up before replacing them."));
                ui.horizontal(|ui| {
                    if ui.button("Cancel").clicked() {
                        self.confirm_rebuild = false;
                    }
                    if available(ui, self.rebuild_reason(), egui::Button::new("Rebuild")).clicked() {
                        self.rebuild_selected();
                    }
                });
            });
        }
    }

    /// The "Auto fixed" tile: every line Auto fix has fixed for this game and
    /// pair, and what the session on screen added to it.
    fn auto_fixed(&self, ui: &mut egui::Ui, pair: &PairKey) -> AutoFixed {
        let live = self
            .auto_fix
            .as_ref()
            .filter(|state| state.session.game == pair.path);
        let (session, couldnt) = match live {
            Some(state) => {
                let counts = state.session.queue.counts();
                (counts.fixed, counts.couldnt)
            }
            None => self
                .auto_fix_last
                .get(&pair.path)
                .map_or((0, 0), |last| (last.fixed, last.couldnt.len())),
        };
        let tile = |total| AutoFixed {
            total,
            session,
            couldnt,
        };
        #[cfg(all(debug_assertions, not(test)))]
        if self.screenshot_scene("autofix-playing") || self.screenshot_scene("autofix-done") {
            return tile(132);
        }
        #[cfg(all(debug_assertions, not(test)))]
        if [
            "autofix-working",
            "autofix-stopped",
            "autofix-finishing",
            "autofix-later",
            "autofix-together",
            "autofix-finished",
        ]
        .iter()
        .any(|scene| self.screenshot_scene(scene))
        {
            return tile(132 + session);
        }
        // The preview rows of the library are folder names, not folders.
        if !pair.path.is_dir() {
            return tile(0);
        }
        match cache::autofix_fixed(&pair.source, &pair.target, &pair.path) {
            Ok(total) => tile(total),
            Err(error) => {
                // A count that cannot be read is not a count of none: the tile
                // would claim the game has never been auto fixed.
                ui.colored_label(
                    WARN,
                    format!("Could not read the Auto fixed count: {error:#}"),
                );
                tile(0)
            }
        }
    }

    fn coverage_queue(&self, ui: &mut egui::Ui, pair: &PairKey) -> usize {
        #[cfg(all(debug_assertions, not(test)))]
        if self.screenshot_scene("coverage-report") || self.screenshot_scene("coverage") {
            return 7;
        }
        if !pair.path.is_dir() {
            return 0;
        }
        match observe::queued(&pair.path, &pair.source, &pair.target) {
            Ok(queue) => queue.len(),
            Err(error) => {
                ui.colored_label(
                    WARN,
                    format!("Could not read the coverage queue: {error:#}"),
                );
                0
            }
        }
    }

    fn coverage_report_window(&self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let id = coverage_report_id();
        let report = ctx.data_mut(|data| {
            let report = data.get_temp::<CoverageReport>(id);
            data.remove::<CoverageReport>(id);
            report
        });
        #[cfg(all(debug_assertions, not(test)))]
        let report = report.or_else(|| self.screenshot_scene("coverage-report").then(|| CoverageReport {
                original: self.selected_entry().map(|entry| entry.path.clone()).unwrap_or_default(),
                text: "# RPGMrt coverage report v1\nJapanese → English · 96.6% of on-screen text translated (116 of 120 judged)\n\n[drawn] 扉の向こうで風が吹いています。\n    Window_Notice at 20,16 · 24px".into(),
                save_path: String::new(),
                save_status: String::new(),
            }));
        if let Some(mut report) = report {
            let mut open = true;
            egui::Window::new("Coverage report")
                .id(id)
                .open(&mut open)
                .default_width(580.0)
                .show(&ctx, |ui| {
                    egui::ScrollArea::vertical()
                        .max_height(320.0)
                        .show(ui, |ui| {
                            ui.add(egui::Label::new(&report.text).selectable(true));
                        });
                    if report.text.starts_with("# RPGMrt coverage report") {
                        ui.horizontal(|ui| {
                            ui.label("Save path");
                            ui.text_edit_singleline(&mut report.save_path);
                            if available(
                                ui,
                                report
                                    .save_path
                                    .trim()
                                    .is_empty()
                                    .then_some("Enter a path to save the report."),
                                egui::Button::new("Save to file"),
                            )
                            .clicked()
                            {
                                report.save_status = match observe::save_report(
                                    std::path::Path::new(report.save_path.trim()),
                                    &report.text,
                                    &report.original,
                                ) {
                                    Ok(()) => "Report saved.".into(),
                                    Err(error) => format!("Could not save the report: {error:#}"),
                                };
                            }
                        });
                        if !report.save_status.is_empty() {
                            ui.label(&report.save_status);
                        }
                    }
                });
            if open {
                ctx.data_mut(|data| data.insert_temp(id, report));
            }
        }
    }

    fn progress_box(&self, ui: &mut egui::Ui) {
        ui.add_space(10.0);
        theme::card().show(ui, |ui| {
            let snapshot = self.snapshot();
            ui.horizontal(|ui| {
                ui.strong(self.job_line(&snapshot));
                if self.visible_phase() == JobKind::Translate {
                    let estimate = self
                        .visible_progress()
                        .estimate(std::time::Instant::now(), &snapshot);
                    let timing = estimate.map_or_else(
                        || "— min left · — lines/min".into(),
                        |estimate| {
                            format!(
                                "about {} min left · {} lines/min",
                                format_count(estimate.minutes_left),
                                format_count(estimate.lines_per_minute),
                            )
                        },
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(mono(&timing));
                    });
                }
            });
            if snapshot.total > 0 {
                let frac = snapshot.done as f32 / snapshot.total as f32;
                ui.add(
                    egui::ProgressBar::new(frac.clamp(0.0, 1.0))
                        .show_percentage()
                        .fill(ACCENT),
                );
            } else {
                ui.spinner();
            }
            if self.visible_phase() == JobKind::Translate {
                ui.label(dim(&format!(
                    "{} translated · {} failed{}",
                    format_count(snapshot.translated),
                    format_count(snapshot.failed),
                    if snapshot.parallelism > 0 && super::progress::is_batch(&snapshot) {
                        format!(" · {} at a time", snapshot.parallelism)
                    } else {
                        String::new()
                    }
                )));
            }
        });
    }

    pub(super) fn error_banner(&mut self, ui: &mut egui::Ui, kind: JobKind) {
        ui.add_space(10.0);
        let title = match kind {
            JobKind::AutoFix => "Auto fix could not finish a batch.",
            JobKind::Translate | JobKind::Inject => "Translation could not finish.",
            JobKind::Launch => "The game could not start.",
            JobKind::Diagnose => "Diagnostics could not finish.",
            JobKind::Rebuild => "The working copy could not be rebuilt.",
            JobKind::Scan => "The game could not be scanned.",
            JobKind::ClearCache => "The translations could not be cleared.",
            JobKind::Probe => "The endpoint could not be reached.",
            JobKind::Download => "The model could not be downloaded.",
            JobKind::AddModel => "The model file could not be added.",
            JobKind::Switch => "The working copy could not be switched.",
        };
        theme::card()
            .fill(egui::Color32::from_rgb(53, 29, 34))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let message = self.error.as_ref().map(|(message, _)| message.as_str());
                    let source_unsure =
                        message.is_some_and(|message| message.starts_with(flow::PICK_SOURCE));
                    // Why Play refused to pick a program is the useful part,
                    // so it is on the error line itself.
                    let ambiguous = message
                        .filter(|_| kind == JobKind::Launch)
                        .and_then(crate::platform::ambiguous_reason);
                    let headline = if source_unsure {
                        "Could not detect the source language. Choose it above and try again."
                            .to_owned()
                    } else if let Some(reason) = ambiguous {
                        format!("The game could not start: {reason}.")
                    } else {
                        title.to_owned()
                    };
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        // These need every game's jobs to be done, not only
                        // this game's.
                        let reason = if matches!(
                            kind,
                            JobKind::ClearCache
                                | JobKind::Probe
                                | JobKind::Download
                                | JobKind::AddModel
                        ) {
                            self.busy_reason()
                        } else {
                            self.game_busy_reason()
                        };
                        if available(ui, reason, egui::Button::new("Retry")).clicked() {
                            self.retry(kind);
                        }
                        if ui.button("Details").clicked() {
                            self.error_details = !self.error_details;
                        }
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            ui.add(
                                egui::Label::new(egui::RichText::new(headline).color(ERROR)).wrap(),
                            );
                        });
                    });
                });
                if self.error_details {
                    if let Some((message, _)) = &self.error {
                        ui.label(mono(message));
                    }
                }
            });
    }

    fn monitor_details(&mut self, ui: &mut egui::Ui) {
        let Some(watch) = &self.watch else { return };
        let rows = {
            let ledger = watch
                .session
                .collector
                .ledger
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            ledger
                .recent(14)
                .into_iter()
                .map(|(text, record)| (text.to_owned(), record.last_playtime, record.untranslated))
                .collect::<Vec<_>>()
        };
        egui::CollapsingHeader::new("Screen monitor")
            .default_open(true)
            .show(ui, |ui| {
                if ui.button("Stop watching").clicked() {
                    self.stop_watch();
                }
                for (line, seconds, untranslated) in rows {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(mono(&clock_secs(seconds)));
                        ui.colored_label(if untranslated { ERROR } else { MUTED }, line);
                    });
                }
            });
    }
}

/// What the "Auto fixed" tile says: the lifetime count for this game and pair,
/// and how much of it the session on screen contributed.
#[derive(Clone, Default)]
pub(super) struct AutoFixed {
    pub total: usize,
    pub session: usize,
    /// Lines this session couldn't translate. Activity lists them.
    pub couldnt: usize,
}

impl AutoFixed {
    /// The tile's hover: "This session: 27 fixed, 2 couldn't · Total: 132".
    pub(super) fn help(&self) -> String {
        let mut help = format!(
            "This session: {} fixed, {} couldn't · Total: {}",
            format_count(self.session),
            format_count(self.couldnt),
            format_count(self.total)
        );
        if self.couldnt > 0 {
            help.push_str("\nActivity lists the lines Auto fix couldn't translate.");
        }
        help
    }
}

fn stats_strip(
    ui: &mut egui::Ui,
    progress: Option<&library::Progress>,
    auto_fixed: &AutoFixed,
    queued: usize,
    queued_help: &str,
) {
    let percent = progress.map_or("—".into(), |p| format!("{}%", format_count(p.percent())));
    let left = progress.map_or("—".into(), |p| {
        format_count(p.total.saturating_sub(p.translated))
    });
    let auto_fixed_help = auto_fixed.help();
    let width = (ui.available_width() - 3.0 * ui.spacing().item_spacing.x) / 4.0;
    ui.horizontal(|ui| {
        for (label, value, color, help) in [
            ("Translated", percent, ACCENT, None),
            ("Lines to translate", left, theme::INK, None),
            (
                "Auto fixed",
                format_count(auto_fixed.total),
                if auto_fixed.total > 0 {
                    theme::OK
                } else {
                    theme::INK
                },
                Some(auto_fixed_help.as_str()),
            ),
            (
                "Queued",
                format_count(queued),
                if queued > 0 { WARN } else { theme::INK },
                Some(queued_help),
            ),
        ] {
            let rect = ui
                .allocate_ui_with_layout(
                    egui::vec2(width, 67.0),
                    egui::Layout::top_down_justified(egui::Align::Min),
                    |ui| {
                        theme::card().inner_margin(9).show(ui, |ui| {
                            ui.label(
                                egui::RichText::new(value)
                                    .monospace()
                                    .strong()
                                    .color(color)
                                    .size(22.0),
                            );
                            ui.label(egui::RichText::new(label).color(MUTED).size(11.5));
                        });
                    },
                )
                .response;
            if let Some(help) = help {
                // A hover sense is never hovered here: the page's scroll area
                // is the interactive thing under the pointer, and egui gives
                // the hover to it. The tile answers to a click it ignores so
                // its help can win the hover, the way the library rows do.
                let tile = ui.interact(rect.rect, ui.id().with(label), egui::Sense::click());
                tile.on_hover_text(help);
            }
        }
    });
}

/// The grey of a bar that is not moving.
const PAUSED_BAR: egui::Color32 = egui::Color32::from_rgb(0x5b, 0x64, 0x70);

/// "Auto fix · 0:48 · 12 / 40 lines", or its stopped and finishing forms.
pub(super) fn auto_fix_job_line(progress: &crate::autofix::Progress) -> String {
    let count = if progress.finishing {
        format!(
            "Finishing seen lines {} / {}",
            format_count(progress.done),
            format_count(progress.total)
        )
    } else {
        format!(
            "{} / {} lines",
            format_count(progress.done),
            format_count(progress.total)
        )
    };
    if progress.stopped {
        format!("Auto fix stopped · {count}")
    } else {
        let seconds = progress.elapsed.as_secs();
        format!("Auto fix · {}:{:02} · {count}", seconds / 60, seconds % 60)
    }
}

/// The line under the bar.
pub(super) fn auto_fix_detail(progress: &crate::autofix::Progress, from_disk: bool) -> String {
    if progress.stopped {
        return if progress.finishing || from_disk {
            format!(
                "{} lines left from the last session · Continue, or Play: they go first either way",
                format_count(progress.left)
            )
        } else {
            format!(
                "{} lines left · still collecting what you see",
                format_count(progress.left)
            )
        };
    }
    let mut detail = format!(
        "{} fixed · {} couldn't",
        format_count(progress.fixed),
        format_count(progress.couldnt)
    );
    if progress.finishing {
        detail.push_str(" · answers are written into the working copy");
    } else if !progress.areas.is_empty() {
        detail.push_str(" · ");
        detail.push_str(&progress.areas);
    }
    detail
}

/// Auto fix's progress card: Translate's card with Auto fix's own line.
fn auto_fix_card(ui: &mut egui::Ui, progress: &crate::autofix::Progress, from_disk: bool) {
    ui.add_space(10.0);
    theme::card().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.strong(auto_fix_job_line(progress));
            if let Some(estimate) = progress.estimate() {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(mono(&estimate));
                });
            }
        });
        let frac = if progress.total == 0 {
            0.0
        } else {
            progress.done as f32 / progress.total as f32
        };
        ui.add(
            egui::ProgressBar::new(frac.clamp(0.0, 1.0))
                .show_percentage()
                .fill(if progress.stopped { PAUSED_BAR } else { ACCENT }),
        );
        ui.label(dim(&auto_fix_detail(progress, from_disk)));
    });
}

fn queued_banner(ui: &mut egui::Ui, count: usize) {
    if count > 0 {
        ui.add_space(10.0);
        theme::card()
            .fill(egui::Color32::from_rgb(55, 43, 23))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.colored_label(
                    WARN,
                    format!(
                        "{} {} seen while playing {} queued for the next Translate",
                        format_count(count),
                        if count == 1 { "line" } else { "lines" },
                        if count == 1 { "is" } else { "are" }
                    ),
                );
            });
    }
}

impl App {
    fn open_editor(&mut self, ctx: &egui::Context, entry: &Entry, source: &str, target: &str) {
        let key = PairKey::new(entry.path.clone(), source, target);
        let undo = self.editor_undo.remove(&key).unwrap_or_default();
        self.editor = Some(super::editor::Editor::start(
            ctx,
            entry,
            source.into(),
            target.into(),
            self.cfg_form(),
            self.scan
                .as_ref()
                .filter(|scan| self.scan_matches(scan, entry))
                .and_then(|scan| scan.positions.clone()),
            undo,
        ));
    }

    /// The end-of-Translate report on the lines still untranslated.
    fn untranslated_card(
        &mut self,
        ui: &mut egui::Ui,
        entry: &Entry,
        left: &[String],
        source: Option<&str>,
        target: &str,
    ) {
        ui.add_space(10.0);
        theme::card()
            .stroke(egui::Stroke::new(1.0_f32, WARN.gamma_multiply(0.5)))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.colored_label(
                    WARN,
                    egui::RichText::new(format!(
                        "Translated, {} {} still untranslated",
                        format_count(left.len()),
                        if left.len() == 1 {
                            "line is"
                        } else {
                            "lines are"
                        }
                    ))
                    .strong(),
                );
                ui.label("Switch to a larger model and press Translate to retry them.");
                for line in left.iter().take(3) {
                    ui.add(egui::Label::new(mono(line)).truncate());
                }
                if left.len() > 3 {
                    ui.label(dim(&format!("and {} more", format_count(left.len() - 3))));
                }
                ui.horizontal(|ui| {
                    if ui.button("Open Translator settings").clicked() {
                        self.tab = Tab::Translator;
                    }
                    let reason = source
                        .is_none()
                        .then_some("Choose a source language first.")
                        .or_else(|| {
                            self.editor
                                .is_some()
                                .then_some("The editor is already open.")
                        });
                    if available(ui, reason, egui::Button::new("Open in editor")).clicked() {
                        if let Some(source) = source {
                            self.open_editor(ui.ctx(), entry, source, target);
                        }
                    }
                });
            });
    }
}

#[cfg(test)]
mod diagnostic_tests {
    use super::*;

    fn labels(output: &egui::FullOutput) -> Vec<String> {
        fn collect(shape: &egui::Shape, labels: &mut Vec<String>) {
            match shape {
                egui::Shape::Text(text) => labels.push(text.galley.job.text.clone()),
                egui::Shape::Vec(children) => {
                    for shape in children {
                        collect(shape, labels);
                    }
                }
                _ => {}
            }
        }
        let mut labels = Vec::new();
        for shape in &output.shapes {
            collect(&shape.shape, &mut labels);
        }
        labels
    }

    #[test]
    fn diagnostics_menu_order_and_tooltips() {
        assert_eq!(
            MENU_ACTIONS.map(Action::label),
            ["Translate everything again", "Run Diagnostics"]
        );
        assert_eq!(
            Action::Diagnose.explanation(false, false),
            "Creates a report of crashes or missed text"
        );
        assert_eq!(
            diagnostics::disabled_reason(crate::engine::EngineKind::Vx),
            Some("Diagnostics support RPG Maker MV and MZ games.")
        );
        #[cfg(target_os = "windows")]
        assert_eq!(
            diagnostics::disabled_reason(crate::engine::EngineKind::Mv),
            crate::platform::diagnostic::disabled_reason()
        );
    }

    #[test]
    fn diagnostics_updates_progress_and_shows_file_link_after_success() {
        let mut app = App::default();
        let game = PathBuf::from("Game fixture");
        let (tx, messages) = channel();
        app.game_jobs.insert(
            game.clone(),
            GameJob {
                kind: JobKind::Diagnose,
                ctl: Ctl::default(),
                started: std::time::Instant::now(),
                progress: progress::RunProgress::default(),
                diagnostic: Some(DiagnosticProgress {
                    stage: Stage::Preparing,
                    visible: true,
                    stopping: false,
                    driver_started: None,
                }),
                messages,
            },
        );
        let ctx = egui::Context::default();
        let render = |app: &mut App| {
            labels(&ctx.run(egui::RawInput::default(), |ctx| {
                app.pump(ctx);
                egui::CentralPanel::default().show(ctx, |ui| app.diagnostic_card(ui, &game));
            }))
        };
        assert!(render(&mut app)
            .iter()
            .any(|text| text.starts_with("Preparing the copy")));
        let stage = Stage::Maps { done: 7, total: 24 };
        tx.send(Msg::DiagnosticProgress(stage)).unwrap();
        let drawn = render(&mut app);
        assert!(drawn.iter().any(|text| text.contains("Maps swept 7 of 24")));
        assert!(drawn
            .iter()
            .any(|text| text.contains("Closing it stops the run")));
        assert_eq!(stage.fraction(), Some(7.0 / 24.0));
        assert!(!drawn
            .iter()
            .any(|text| text == "Show report in file manager"));

        tx.send(Msg::DiagnosticFinished(diagnostics::Finished {
            path: "report.json".into(),
            crashes: 0,
            missed: 4,
            overflow: 1,
            partial: false,
            status: "completed".into(),
            detail: Vec::new(),
            reasons: Vec::new(),
            reached: None,
        }))
        .unwrap();
        tx.send(Msg::Done(JobKind::Diagnose, Ok("Report saved".into())))
            .unwrap();
        let drawn = render(&mut app);
        assert!(drawn
            .iter()
            .any(|text| text == "Show report in file manager"));
        assert!(drawn
            .iter()
            .any(|text| text == "Crashes: 0 · Missed text: 4 kinds · Overflow: 1"));

        let (tx, messages) = channel();
        app.game_jobs.insert(
            game.clone(),
            GameJob {
                kind: JobKind::Diagnose,
                ctl: Ctl::default(),
                started: std::time::Instant::now(),
                progress: progress::RunProgress::default(),
                diagnostic: None,
                messages,
            },
        );
        tx.send(Msg::DiagnosticFinished(diagnostics::Finished {
            path: "report.json".into(),
            crashes: 0,
            missed: 0,
            overflow: 0,
            partial: true,
            status: diagnostics::FAILED_TO_START.into(),
            detail: vec!["OSError: [Errno 30] Read-only file system: 'dist.lock'".into()],
            reasons: Vec::new(),
            reached: None,
        }))
        .unwrap();
        tx.send(Msg::Done(JobKind::Diagnose, Ok("Report saved".into())))
            .unwrap();
        let drawn = render(&mut app);
        assert!(drawn
            .iter()
            .any(|text| text == "Diagnostics failed: the game did not start"));
        assert!(drawn
            .iter()
            .any(|text| text.contains("Read-only file system")));
        assert!(!drawn.iter().any(|text| text.starts_with("Crashes: 0")));

        let (tx, messages) = channel();
        app.game_jobs.insert(
            game.clone(),
            GameJob {
                kind: JobKind::Diagnose,
                ctl: Ctl::default(),
                started: std::time::Instant::now(),
                progress: progress::RunProgress::default(),
                diagnostic: None,
                messages,
            },
        );
        tx.send(Msg::DiagnosticFinished(diagnostics::Finished {
            path: "report.json".into(),
            crashes: 0,
            missed: 2,
            overflow: 0,
            partial: true,
            status: "froze".into(),
            detail: Vec::new(),
            reasons: vec!["The game froze on map 3 (event 12); skipped it and continued.".into()],
            reached: Some("Menus done 10 of 10 · Maps swept 75 of 76".into()),
        }))
        .unwrap();
        tx.send(Msg::Done(JobKind::Diagnose, Ok("Report saved".into())))
            .unwrap();
        let drawn = render(&mut app);
        assert!(drawn.iter().any(|text| text == "Partial diagnostic report"));
        assert!(drawn
            .iter()
            .any(|text| text == "The game froze on map 3 (event 12); skipped it and continued."));
        assert!(drawn
            .iter()
            .any(|text| text == "Menus done 10 of 10 · Maps swept 75 of 76"));
    }

    #[test]
    fn spoiler_warning_precedes_visible_runs_and_every_windows_run() {
        let mut app = App::default();
        assert!(app.diagnostic_needs_warning(true));
        assert!(!app.diagnostic_needs_warning(false));
        #[cfg(target_os = "windows")]
        {
            // Windows diagnostics always open a visible window.
            assert!(crate::platform::diagnostic::needs_visible());
            let visible = crate::platform::diagnostic::needs_visible();
            assert!(app.diagnostic_needs_warning(visible));
            // Two runs in a row: the warning is not a one-time notice.
            assert!(app.diagnostic_needs_warning(visible));
        }
        app.cfg
            .insert(DIAGNOSTIC_WARNING_SETTING.into(), false.into());
        assert!(!app.diagnostic_needs_warning(true));
    }

    #[test]
    fn visible_diagnostic_warning_changes_after_confirmation_only() {
        let mut app = App::default();
        let change = |app: &mut App, preference: Option<bool>| {
            if let Some(value) = preference {
                app.cfg
                    .insert(DIAGNOSTIC_WARNING_SETTING.into(), value.into());
            }
        };
        assert!(app.warn_visible_diagnostics());
        change(&mut app, warning_preference(false, true));
        assert!(app.warn_visible_diagnostics());
        change(&mut app, warning_preference(true, false));
        assert!(app.warn_visible_diagnostics());
        change(&mut app, warning_preference(true, true));
        assert!(!app.warn_visible_diagnostics());
        change(&mut app, Some(true));
        assert!(app.warn_visible_diagnostics());
    }
}
