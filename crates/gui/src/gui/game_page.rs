use super::library_panel::{original_title, translated_title};
use super::theme::{self, ACCENT, ERROR, TOUCH, WARN};
use super::*;
use std::sync::mpsc;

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
    /// Live queued lines, or the seen list on disk when no session runs.
    pub queued: usize,
}

impl Default for AutoFixView {
    fn default() -> Self {
        Self {
            slot: AutoFixSlot::Idle,
            progress: None,
            queued: 0,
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
    ForgetSeen,
}

/// The ▾ menu beside Translate.
const MENU_ACTIONS: [Action; 1] = [Action::TranslateAgain];

impl Action {
    fn label(self) -> String {
        i18n::tr(match self {
            Self::Play => "game-action-play",
            Self::CloseGame => "game-action-close-game",
            Self::Translate => "game-action-translate",
            Self::Stop => "game-action-stop",
            Self::Continue => "game-action-continue",
            Self::TranslateAgain => "game-action-translate-again",
            Self::ForgetSeen => "game-action-clear-queued",
        })
    }

    fn explanation(self) -> Option<String> {
        let key = match self {
            Self::Translate | Self::Play => return None,
            Self::CloseGame => "game-action-close-game-help",
            Self::Stop => "game-action-stop-help",
            Self::Continue => "game-action-continue-help",
            Self::ForgetSeen => "game-action-clear-queued-help",
            Self::TranslateAgain => "game-action-translate-again-help",
        };
        Some(i18n::tr(key))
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

fn button_slot_width(ui: &egui::Ui, labels: &[String], floor: f32) -> f32 {
    let font = egui::TextStyle::Button.resolve(ui.style());
    let pad = 2.0 * ui.style().spacing.button_padding.x + 6.0;
    let widest = labels
        .iter()
        .map(|label| {
            ui.fonts(|f| {
                f.layout_no_wrap(label.clone(), font.clone(), theme::INK)
                    .size()
                    .x
            })
        })
        .fold(0.0_f32, f32::max);
    (widest + pad).max(floor)
}

fn play_slot_width(ui: &egui::Ui) -> f32 {
    let labels = [
        Action::Play.label(),
        Action::CloseGame.label(),
        i18n::tr("game-launch-starting"),
        i18n::tr("game-launch-preparing"),
        i18n::tr("game-launch-copying"),
        i18n::tr_args(
            "game-launch-copying-percent",
            &[("percent", format_count(100).into())],
        ),
    ];
    button_slot_width(ui, &labels, PLAY_WIDTH)
}

fn split_slot_width(ui: &egui::Ui) -> f32 {
    let labels = [
        Action::Translate.label(),
        Action::Stop.label(),
        Action::Continue.label(),
        i18n::tr("game-action-configure"),
    ];
    button_slot_width(ui, &labels, SPLIT_WIDTH)
}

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
        return i18n::tr("game-launch-starting");
    }
    if snapshot.stage == flow::PREPARING_GAME {
        return i18n::tr("game-launch-preparing");
    }
    if snapshot.total == 0 {
        return i18n::tr("game-launch-copying");
    }
    let percent = (snapshot.done * 100 / snapshot.total).clamp(0, 100);
    i18n::tr_args(
        "game-launch-copying-percent",
        &[("percent", format_count(percent).into())],
    )
}

/// The selected pair's sidecars can grow and live on slow disks. Keep the
/// last complete read while a single worker refreshes it.
pub(super) struct PairDisk {
    read: std::time::Instant,
    pair: PairKey,
    load_time: bool,
    seen: Result<(usize, crate::autofix::seen::Stretch), String>,
    queued: Result<usize, String>,
    recorded: Result<bool, String>,
    file: Option<(PathBuf, bool)>,
}

impl App {
    pub(super) fn invalidate_pair_disk(&mut self) {
        self.pair_disk = None;
        self.pair_read = None;
    }

    fn poll_pair_disk(&mut self) {
        if let Some(read) = &self.pair_read {
            match read.try_recv() {
                Ok(snapshot) => {
                    self.pair_disk = Some(snapshot);
                    self.pair_read = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => self.pair_read = None,
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
    }

    #[allow(
        clippy::disallowed_methods,
        reason = "The selected pair snapshot runs on a worker"
    )]
    fn refresh_pair_disk(&mut self, ui: &egui::Ui, pair: &PairKey) {
        self.poll_pair_disk();
        let load_time = self.load_time_mode();
        if self.auto_fix_io.is_some() || self.pair_read.is_some() {
            return;
        }
        let interval = std::time::Duration::from_millis(500);
        if let Some(snapshot) = self.pair_snapshot(pair, load_time) {
            if let Some(left) = interval.checked_sub(snapshot.read.elapsed()) {
                ui.ctx().request_repaint_after(left);
                return;
            }
        }
        let unique_legacy = crate::library::unique_started_name(&pair.path, self.entries.iter());
        let pair = pair.clone();
        let (tx, rx) = channel();
        let ctx = ui.ctx().clone();
        self.pair_read = Some(rx);
        std::thread::spawn(move || {
            let (mut seen, mut queued, mut recorded, mut file) =
                (Ok(Default::default()), Ok(0), Ok(false), None);
            if pair.path.is_dir() {
                let PairKey {
                    path,
                    source,
                    target,
                } = &pair;
                let error = |error: anyhow::Error| format!("{error:#}");
                // Read the counts first, then the possibly large seen lists.
                queued = observe::queued(path, source, target)
                    .map(|queue| queue.len())
                    .map_err(error);
                recorded = cache::games_seen(source, target)
                    .map(|games| games.matches(path, unique_legacy))
                    .map_err(error);
                if load_time {
                    let place = crate::game_store::GameStore::for_path(path, source, target);
                    let existing = place.existing();
                    let in_copy = existing
                        .as_ref()
                        .is_some_and(|file| file.parent() == Some(place.copy.as_path()));
                    file = Some((
                        existing.unwrap_or_else(|| place.dir.join(&place.name)),
                        in_copy,
                    ));
                }
                seen = crate::autofix::seen::SeenList::peek(path, source, target, load_time)
                    .map_err(error);
            }
            let _ = tx.send(PairDisk {
                read: std::time::Instant::now(),
                pair,
                load_time,
                seen,
                queued,
                recorded,
                file,
            });
            ctx.request_repaint();
        });
    }

    fn pair_snapshot(&self, pair: &PairKey, load_time: bool) -> Option<&PairDisk> {
        self.pair_disk
            .as_ref()
            .filter(|snapshot| snapshot.pair == *pair && snapshot.load_time == load_time)
    }

    #[cfg(test)]
    pub(super) fn await_pair_disk(&mut self) {
        if let Some(read) = self.pair_read.take() {
            self.pair_disk = Some(
                read.recv_timeout(std::time::Duration::from_secs(10))
                    .unwrap(),
            );
        }
    }
}

impl App {
    /// The selected game's launch job, for the Play button to report on.
    pub(super) fn launching(&self) -> Option<pipeline::Snapshot> {
        let path = &self.selected_entry()?.path;
        #[cfg(any(debug_assertions, test))]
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
        #[cfg(any(debug_assertions, test))]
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
            ui.heading(i18n::tr("game-empty-heading"));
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
        if let Some(pair) = &pair {
            self.refresh_pair_disk(ui, pair);
        }
        let recorded_copy = pair
            .as_ref()
            .filter(|_| has_copy && progress.as_ref().is_some_and(|p| p.translated > 0))
            .map_or(Ok(false), |pair| {
                self.pair_snapshot(pair, self.load_time_mode()).map_or_else(
                    || {
                        // The library already has a pair-specific record
                        // while the fresh game-page snapshot is in flight.
                        Ok(entry.started
                            && entry.source.as_deref().is_some_and(|source| {
                                PairKey::new(entry.path.clone(), source, &entry.target) == *pair
                            }))
                    },
                    |disk| disk.recorded.clone(),
                )
            });
        let translated = recorded_copy.as_ref().is_ok_and(|recorded| *recorded);
        if has_copy {
            self.remember_mode(
                &entry,
                &target,
                source
                    .as_deref()
                    .filter(|_| progress.as_ref().is_some_and(|p| p.translated > 0)),
            );
        }
        #[cfg(any(debug_assertions, test))]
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
                i18n::tr_args(
                    "game-error-read-pair",
                    &[("error", format!("{error:#}").into())],
                ),
            );
        }
        self.proton_note(ui, &entry.path);
        if self.il2cpp_off(&entry) {
            ui.add_space(6.0);
            theme::card().show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.colored_label(WARN, "!");
                    ui.label(i18n::tr("game-notice-il2cpp-off"));
                });
            });
        }
        // One unified progress bar card for every state (Translate, Auto fix,
        // switching models, starting, and idle).
        self.draw_progress_card(
            ui,
            &entry,
            progress.as_ref().filter(|p| !p.unscanned),
            pair.as_ref(),
            &auto_fix,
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
            if let Some(progress) = progress.as_ref().filter(|p| !p.unscanned) {
                let input = progress.tokens.input.to_string();
                let output = progress.tokens.output.to_string();
                let label =
                    if let Some(price) = price.filter(|price| price.is_finite() && *price >= 0.0) {
                        let cost = price * (progress.tokens.input + progress.tokens.output) as f64
                            / 1_000_000.0;
                        i18n::tr_args(
                            "game-tokens-estimate-cost",
                            &[
                                ("input", input.into()),
                                ("output", output.into()),
                                ("cost", i18n::format_decimal(cost, 4).into()),
                            ],
                        )
                    } else {
                        i18n::tr_args(
                            "game-tokens-estimate",
                            &[("input", input.into()), ("output", output.into())],
                        )
                    };
                ui.label(dim(&label))
                    .on_hover_text(i18n::tr("game-tokens-estimate-help"));
            } else if entry.engine != crate::engine::EngineKind::Unity {
                ui.label(dim(&i18n::tr("game-tokens-estimating")));
            }
        }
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
            let details_id = ui.id().with(("boot_report_details", &copy));
            let mut show_details = ui
                .ctx()
                .data(|data| data.get_temp::<bool>(details_id))
                .unwrap_or(false);
            card.show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button(i18n::tr("game-banner-details")).clicked() {
                            show_details = !show_details;
                        }
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            if report.has_errors() {
                                let raw = report.summary();
                                let summary = raw
                                    .strip_prefix("The game reported ")
                                    .and_then(|s| s.strip_suffix(" during play."))
                                    .and_then(|s| {
                                        s.strip_suffix(" errors")
                                            .or_else(|| s.strip_suffix(" error"))
                                    })
                                    .and_then(|n| n.parse::<usize>().ok())
                                    .map_or(raw, |errors| {
                                        i18n::tr_args(
                                            "game-boot-errors",
                                            &[
                                                ("count", errors.into()),
                                                ("formatted", format_count(errors).into()),
                                            ],
                                        )
                                    });
                                ui.add(
                                    egui::Label::new(egui::RichText::new(summary).color(ERROR))
                                        .wrap(),
                                );
                            } else {
                                ui.add(egui::Label::new(i18n::tr("game-boot-warnings")).wrap());
                            }
                        });
                    });
                });
                if show_details {
                    for problem in &report.problems {
                        ui.add(egui::Label::new(mono(problem)).wrap());
                    }
                    for entry in &report.notices {
                        ui.add(egui::Label::new(mono(&entry.notice.to_string())).wrap());
                    }
                }
            });
            ui.ctx()
                .data_mut(|data| data.insert_temp(details_id, show_details));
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
                unscanned: scan.unscanned,
                tokens: scan.tokens.clone(),
                sections: scan.sections.clone(),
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

    /// Resolve the `(source, target)` shown in the pickers for `entry`:
    /// remembered per-game choice, else in-session choice, else detected
    /// source / Language setting. Empty source means "Choose…" (never Auto).
    pub(super) fn resolved_pair(&self, entry: &Entry) -> (String, String) {
        let saved = cache::game_key(&entry.path)
            .ok()
            .and_then(|key| self.cfg.game(&key));
        let in_session = self.pairs.get(&entry.path);
        let source = saved
            .and_then(|g| g.source_language.as_deref())
            .filter(|s| !s.trim().is_empty() && !s.eq_ignore_ascii_case("auto"))
            .map(display_language)
            .or_else(|| {
                in_session
                    .map(|(s, _)| s.as_str())
                    .filter(|s| !s.trim().is_empty() && !s.eq_ignore_ascii_case("auto"))
                    .map(str::to_owned)
            })
            .or_else(|| {
                entry
                    .source
                    .as_deref()
                    .filter(|s| !s.trim().is_empty() && !s.eq_ignore_ascii_case("auto"))
                    .map(display_language)
            })
            .unwrap_or_default();
        let target = saved
            .and_then(|g| g.target_language.as_deref())
            .filter(|t| !t.trim().is_empty())
            .map(str::to_owned)
            .or_else(|| {
                in_session
                    .map(|(_, t)| t.as_str())
                    .filter(|t| !t.trim().is_empty())
                    .map(str::to_owned)
            })
            .unwrap_or_else(|| flow::target_language(&self.cfg));
        (source, target)
    }

    /// Persist a player's per-game source and/or target language choice.
    pub(super) fn save_game_pair(
        &mut self,
        game: &Path,
        source: Option<String>,
        target: Option<String>,
    ) {
        if source.is_none() && target.is_none() {
            return;
        }
        let Ok(key) = cache::game_key(game) else {
            return;
        };
        let entry = self
            .cfg
            .playing
            .games
            .get_or_insert_default()
            .entry(key.clone())
            .or_default();
        if let Some(src) = &source {
            entry.source_language = Some(src.clone());
        }
        if let Some(tgt) = &target {
            entry.target_language = Some(tgt.clone());
        }
        #[allow(
            clippy::disallowed_methods,
            reason = "Per-game language choice is persisted on a worker thread"
        )]
        std::thread::spawn(move || {
            let _ = config::update_game(&key, |settings| {
                if let Some(src) = &source {
                    settings.source_language = Some(src.clone());
                }
                if let Some(tgt) = &target {
                    settings.target_language = Some(tgt.clone());
                }
            });
        });
    }

    pub(super) fn has_usable_model(&self) -> bool {
        !self.translator_location().1.is_empty()
            && matches!(self.model_pending(), Ok(None))
            && self.managed_fit_issue().is_none()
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
                .then(|| tr_static("game-wait-close-game"))
        })
    }

    fn header(&mut self, ui: &mut egui::Ui, entry: &Entry, progress: Option<&library::Progress>) {
        ui.horizontal(|ui| {
            let source_label = language_display_for_combo(&self.source);
            let target_label = language_display_for_combo(&self.target);
            let pair_width = (language_combo_width(ui, &source_label)
                + language_combo_width(ui, &target_label)
                + 66.0)
                .max(306.0);
            let title_width = (ui.available_width() - pair_width).max(180.0);
            ui.allocate_ui_with_layout(
                egui::vec2(title_width, 64.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_max_width(title_width);
                    // The translated title is the heading as soon as it is
                    // cached; the original stays visible under it.
                    let translated = translated_title(progress);
                    ui.add(
                        egui::Label::new(title_text(
                            translated.unwrap_or_else(|| original_title(entry)),
                            None,
                            24.0,
                        ))
                        .wrap(),
                    );
                    if translated.is_some() {
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(original_title(entry)).color(theme::MUTED),
                            )
                            .truncate(),
                        );
                    }
                    let maker = if entry.engine == crate::engine::EngineKind::Unity {
                        ""
                    } else {
                        "RPG Maker "
                    };
                    ui.label(dim(&format!("{maker}{} · {}", entry.engine, entry.name)));
                },
            );
            available_ui(ui, self.pair_reason(), |ui| {
                ui.horizontal(|ui| {
                    let before = (self.source.clone(), self.target.clone());
                    language_combo(ui, "game_source", &mut self.source);
                    ui.label("→");
                    language_combo(ui, "game_target", &mut self.target);
                    if before != (self.source.clone(), self.target.clone()) {
                        let changed_source = (self.source != before.0).then(|| self.source.clone());
                        let changed_target = (self.target != before.1).then(|| self.target.clone());
                        self.pairs.insert(
                            entry.path.clone(),
                            (self.source.clone(), self.target.clone()),
                        );
                        self.save_game_pair(&entry.path, changed_source, changed_target);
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
        let play_first = self.needs_play_first(entry);
        // Auto fix uses the Translate slot as Translate does: Stop while it
        // works, Continue (filled) while lines wait.
        let preparing = self.preparing().is_some();
        let (translate_action, translate_filled, play_filled) = match auto_fix.slot {
            _ if preparing => (Action::Stop, false, state.filled == Filled::Play),
            _ if translating => (
                state.translate,
                state.filled == Filled::Translate,
                state.filled == Filled::Play,
            ),
            AutoFixSlot::Working => (Action::Stop, false, state.filled == Filled::Play),
            AutoFixSlot::Stopped => (Action::Continue, true, playing),
            AutoFixSlot::Idle if play_first => (state.translate, false, true),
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
            let configure = !self.has_usable_model();
            let play_width = play_slot_width(ui);
            let split_width = split_slot_width(ui);
            for (action, filled) in [
                (state.play, play_filled),
                (translate_action, translate_filled),
            ] {
                let is_configure = configure && action == Action::Translate;
                let reason = if is_configure {
                    self.game_busy_reason().map(str::to_owned)
                } else {
                    self.action_reason(action, already_in_language)
                };
                // The launching panel is gone: the Play button is what
                // says how far the start has got.
                let label = match (&launching, action) {
                    (Some(snapshot), Action::Play) => launch_label(snapshot),
                    _ if is_configure => i18n::tr("game-action-configure"),
                    _ => action.label(),
                };
                let split = matches!(action, Action::Translate | Action::Stop | Action::Continue);
                let width = if split { split_width } else { play_width };
                let clicked = ui
                    .allocate_ui_with_layout(
                        egui::vec2(width, TOUCH),
                        // Fixed per-locale width for a button whose text changes
                        // state: sized to the widest state label so nothing
                        // truncates and the row does not shift while starting.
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
                            let mut response = available(
                                ui,
                                reason.as_deref(),
                                button.min_size(egui::vec2(width, TOUCH)),
                            );
                            let hover = if is_configure {
                                None
                            } else if preparing && action == Action::Stop {
                                Some(i18n::tr("game-action-stop-preparing-help"))
                            } else {
                                action.explanation()
                            };
                            if let Some(hover) = hover {
                                response = response.on_hover_text(hover);
                            }
                            response.clicked()
                        },
                    )
                    .inner;
                if clicked {
                    if is_configure {
                        self.tab = Tab::Translator;
                        self.refresh_models();
                    } else {
                        self.perform(action);
                    }
                }
                if split {
                    self.translate_menu(ui, filled, already_in_language, forget);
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
        let finished = self.auto_fix_finished_hint(&entry.path);
        let pair_issue = source.and_then(|source| self.managed_pair_issue(source, target));
        let auto_fix = self.auto_fix_on(entry, translated);
        let status = if let Some(to_copy) = self.switching_to() {
            i18n::tr(if to_copy {
                "game-status-switching-to-copy"
            } else {
                "game-status-switching-to-load-time"
            })
        } else if self.injection_waiting() {
            i18n::tr("game-status-live-pending")
        } else {
            finished
                .as_deref()
                .filter(|_| !translating && !playing)
                .unwrap_or_default()
                .to_owned()
        };
        if already_in_language && !translating {
            let language = crate::llm::detect_display_name(target);
            ui.label(dim(&i18n::tr_args(
                "game-status-already-in-language",
                &[("language", language.into())],
            )));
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
            _ if preparing
                || state.filled == Filled::Play
                || (play_first && !auto_fix)
                || finished.is_some()
                || self.switching_to().is_some() =>
            {
                if !status.is_empty() {
                    ui.label(dim(&status));
                }
            }
            (_, Some(reason)) if !translating => {
                ui.colored_label(WARN, reason);
            }
            (Err(error), _) => {
                ui.colored_label(theme::ERROR, format!("{error:#}"));
            }
            _ => {
                if !status.is_empty() {
                    ui.label(dim(&status));
                }
            }
        }
        if !auto_fix {
            if let Some(reason) = self.auto_fix_hardware_reason() {
                ui.label(dim(reason));
            }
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

    #[allow(
        clippy::disallowed_methods,
        reason = "Continue checks one working copy directory without reading its contents"
    )]
    fn action_reason(&self, action: Action, already_in_language: bool) -> Option<String> {
        if matches!(action, Action::Continue | Action::ForgetSeen)
            && (self.auto_fix_io.is_some() || self.auto_fix_end)
        {
            return Some(Self::auto_fix_wait_reason().into());
        }
        if matches!(
            action,
            Action::Play | Action::Translate | Action::TranslateAgain
        ) && self.selected_entry().is_some_and(|e| self.il2cpp_off(e))
        {
            return Some(i18n::tr("game-notice-il2cpp-off"));
        }
        match action {
            Action::Stop if self.preparing().is_some() => None,
            Action::Stop => (!matches!(self.visible_job(), Some(JobKind::Translate))
                && !self
                    .selected_entry()
                    .is_some_and(|entry| self.auto_fix_working(&entry.path)))
            .then(|| i18n::tr("game-wait-start-translation")),
            Action::Continue => {
                let path = &self.selected_entry()?.path;
                if self
                    .auto_fix
                    .as_ref()
                    .is_some_and(|state| state.session.game != *path)
                {
                    return Some(i18n::tr("game-wait-autofix-other-game"));
                }
                if self.editor_working() {
                    return Some(i18n::tr("game-wait-editor"));
                }
                let target = flow::target_language(&self.cfg_form());
                #[cfg(any(debug_assertions, test))]
                let preview = self.screenshot_scene("autofix-later");
                #[cfg(not(any(debug_assertions, test)))]
                let preview = false;
                if self.auto_fix_for(path).is_none()
                    && !preview
                    && !workdir::copy_path_for(path, &target).is_dir()
                {
                    return Some(i18n::tr("game-wait-play-for-copy"));
                }
                self.job.map(|kind| super::job_wait_reason(kind).into())
            }
            Action::ForgetSeen => {
                let path = &self.selected_entry()?.path;
                (self.auto_fix_working(path)
                    || self
                        .auto_fix_for(path)
                        .is_some_and(|session| session.running))
                .then(|| i18n::tr("game-wait-stop-autofix"))
            }
            Action::CloseGame => {
                (!self.playing_this()).then(|| i18n::tr("game-wait-game-not-running"))
            }
            Action::Play => {
                if self.playing_this() {
                    return Some(i18n::tr("game-wait-close-before-start"));
                }
                if self.switching_to().is_some() {
                    return None;
                }
                if let Some(reason) = self
                    .selected_entry()
                    .and_then(|entry| self.proton_reason_text(&entry.path))
                {
                    return Some(reason);
                }
                if self
                    .selected_entry()
                    .is_some_and(|entry| self.launch_jobs.contains_key(&entry.path))
                {
                    return Some(i18n::tr("game-wait-game-start"));
                }
                if self.editor_working() {
                    return Some(i18n::tr("game-wait-editor"));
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
            _ if already_in_language => Some(i18n::tr("game-wait-different-target")),
            _ => self
                .game_busy_reason()
                .map(str::to_owned)
                .or_else(|| self.translation_setup_reason()),
        }
    }

    fn il2cpp_off(&self, entry: &Entry) -> bool {
        entry.il2cpp && self.cfg.playing.unity_il2cpp != Some(true)
    }

    /// A checked game without shipped or seen text still discovers it during play.
    fn needs_play_first(&self, entry: &Entry) -> bool {
        let caps = entry.engine.caps();
        caps.auto_fix
            && !caps.observer
            && self.selected_progress(entry).map_or(entry.il2cpp, |p| {
                p.total == 0 && (entry.il2cpp || !p.unscanned)
            })
    }

    pub(super) fn translation_setup_reason(&self) -> Option<String> {
        self.managed_fit_issue()
            .or_else(|| match self.model_pending() {
                Ok(Some(model)) => Some(i18n::tr_args(
                    "game-wait-download-model",
                    &[("model", model.display_name.as_str().into())],
                )),
                Err(_) => Some(i18n::tr("game-wait-choose-translator")),
                Ok(None) => None,
            })
    }

    fn rebuild_reason(&self) -> Option<&'static str> {
        self.playing_this()
            .then(|| tr_static("game-wait-close-game"))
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
        let hint = if last.couldnt.is_empty() {
            i18n::tr_args(
                "game-autofix-finished",
                &[
                    ("count", lines.into()),
                    ("formatted", format_count(lines).into()),
                ],
            )
        } else {
            let failed = last.couldnt.len();
            i18n::tr_args(
                "game-autofix-finished-with-failed",
                &[
                    ("count", lines.into()),
                    ("formatted", format_count(lines).into()),
                    ("failed", failed.into()),
                    ("failed_formatted", format_count(failed).into()),
                ],
            )
        };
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
            };
        }
        #[cfg(any(debug_assertions, test))]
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
        #[cfg(not(any(debug_assertions, test)))]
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
                    lines_per_minute: None,
                    sections: {
                        use crate::pipeline::Section;
                        let mut sections = crate::pipeline::Sections::standard();
                        let screen = sections.count(Section::OnScreen);
                        screen.done = stretch.done;
                        screen.total = stretch.total.max(stretch.done + left);
                        screen.queued = left;
                        sections
                    },
                }),
            },
            Err(error) => {
                ui.colored_label(
                    WARN,
                    i18n::tr_args(
                        "game-error-read-autofix",
                        &[("error", format!("{error:#}").into())],
                    ),
                );
                AutoFixView::default()
            }
        }
    }

    /// Record the game's mode the first time this version sees its working
    /// copy: a copy an earlier version wrote translations into stays a game
    /// copy, so nothing changes under a player mid-game, and a translated
    /// game keeps its mode when the Settings default changes later. The copy's
    /// data files are read on a thread; nothing else uses the copy meanwhile.
    fn remember_mode(&mut self, entry: &Entry, target: &str, translated_source: Option<&str>) {
        if !entry.engine.caps().load_time
            || crate::game_mode::recorded(&self.cfg, &entry.path).is_some()
            || self.copy_work.contains_key(&entry.path)
            || !self.mode_checked.insert(entry.path.clone())
        {
            return;
        }
        let current = self.game_copy(entry);
        let unique_legacy = crate::library::unique_started_name(&entry.path, self.entries.iter());
        let translated_source = translated_source.map(str::to_owned);
        let (path, target, tx) = (entry.path.clone(), target.to_owned(), self.tx.clone());
        let work = std::thread::spawn(move || {
            let Ok(game) = crate::detect::Game::detect(&path.to_string_lossy()) else {
                return;
            };
            let copy = crate::game_mode::existing_mode(&game, &target).or_else(|| {
                let source = translated_source?;
                cache::games_seen(&source, &target)
                    .is_ok_and(|games| games.matches(&path, unique_legacy))
                    .then_some(current)
            });
            if let Some(copy) = copy {
                let _ = tx.send(Msg::ExistingMode(path, copy));
            }
        });
        self.copy_work.insert(entry.path.clone(), work);
    }

    pub(super) fn save_game_copy(&mut self, game: &Path, copy: bool) -> bool {
        self.save_mode(game, crate::game_mode::copy_choice(copy))
    }

    #[allow(
        clippy::disallowed_methods,
        reason = "The mode switch currently commits its preference before it can change the working copy"
    )]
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
                    .then(|| tr_static("game-mode-draw-time-unavailable"))
            })
            .or_else(|| {
                self.game_copy(entry)
                    .then(|| tr_static("game-mode-draw-time-in-copy"))
            })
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
                let source = flow::effective_source_language(&cfg, None, &game.path)?;
                crate::engine::install_translation_for_play(
                    &game,
                    &copy,
                    &cfg,
                    source.as_deref(),
                    &target,
                )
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
            return Some(tr_static("game-mode-copy-always"));
        }
        if crate::game_mode::GameMode::explicit(&self.cfg)
            .ok()
            .flatten()
            .is_some()
        {
            return Some(tr_static("game-mode-copy-overridden"));
        }
        self.rebuild_reason()
    }

    /// The ⋯ menu toggle. A game with a working copy switches straight away,
    /// except when going back to load-time translation would replace data
    /// files changed outside RPGT: then it asks once.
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
        if !self.load_time_mode() {
            return;
        }
        let in_copy = self
            .pair_snapshot(pair, true)
            .and_then(|disk| disk.file.as_ref())
            .is_some_and(|(_, in_copy)| *in_copy);
        #[cfg(any(debug_assertions, test))]
        let in_copy = in_copy || self.screenshot_scene("mode-read-only");
        if !in_copy {
            return;
        }
        let note = match self.translation_notices.get(&pair.path) {
            Some(notice) if notice != crate::engine::IN_COPY => notice.clone(),
            _ => i18n::tr("game-notice-translation-in-copy"),
        };
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(WARN, "!");
            ui.label(note);
        });
    }

    fn peek_seen(&self, pair: &PairKey) -> Result<(usize, crate::autofix::seen::Stretch), String> {
        self.pair_snapshot(pair, self.load_time_mode())
            .map_or(Ok(Default::default()), |disk| disk.seen.clone())
    }

    /// The ▾ half of the Translate split button.
    fn translate_menu(
        &mut self,
        ui: &mut egui::Ui,
        filled: bool,
        already_in_language: bool,
        forget: bool,
    ) {
        #[cfg(any(debug_assertions, test))]
        let open_split = self.screenshot_scene("split-menu");
        #[cfg(not(any(debug_assertions, test)))]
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
                    if let Some(explanation) = option.explanation() {
                        response = super::widgets::explain_control(response, &explanation);
                    }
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
            .map(|_| tr_static("game-autofix-hardware-reason"))
    }

    /// Whether Auto fix is on for this game: its own remembered choice, or the
    /// default for a game with any translation.
    pub(super) fn auto_fix_on(&self, entry: &Entry, translated: bool) -> bool {
        let caps = entry.engine.caps();
        if !caps.auto_fix {
            return false;
        }
        // Without a scan, playing is how such a game gets translated at all.
        let translated = translated || !caps.observer;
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
        let toggle_label = i18n::tr("game-autofix-toggle");
        if !entry.engine.caps().auto_fix {
            available_ui(ui, Some(tr_static("game-autofix-unsupported")), |ui| {
                toggle(ui, &mut on, &toggle_label);
            });
            return;
        }
        if self.auto_fix_io.is_some() || self.auto_fix_end {
            available_ui(ui, Some(Self::auto_fix_wait_reason()), |ui| {
                toggle(ui, &mut on, &toggle_label);
            });
            return;
        }
        let response = toggle(ui, &mut on, &toggle_label);
        let hover = self
            .auto_fix_hardware_reason()
            .map(str::to_owned)
            .unwrap_or_else(|| i18n::tr("game-autofix-toggle-help"));
        response.on_hover_text(hover);
        if on == before {
            return;
        }
        self.save_auto_fix(entry.path.clone(), on);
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
        #[cfg(any(debug_assertions, test))]
        let open_more = self.screenshot_scene("more-menu")
            || self.screenshot_scene("disabled-copy")
            || self.screenshot_scene("mode-menu")
            || self.screenshot_scene("mode-menu-draw-time")
            || self.screenshot_scene("mode-menu-copy");
        #[cfg(not(any(debug_assertions, test)))]
        let open_more = false;
        popup_menu(ui, egui::Button::new("⋯"), open_more, 295.0, |ui| {
            let open_folder = |path: PathBuf| {
                let tx = self.tx.clone();
                let game = crate::activity::GameRef {
                    path: entry.path.clone(),
                    title: original_title(entry).to_owned(),
                };
                std::thread::spawn(move || {
                    if let Err(error) = reveal_path(&path) {
                        let line = format!("could not open {}: {error}", path.display());
                        crate::activity::problem(
                            Some(&game),
                            crate::activity::Severity::Error,
                            &line,
                            "",
                        );
                        let _ = tx.send(Msg::Line(line));
                    }
                });
            };
            if available(
                ui,
                (!has_copy).then(|| tr_static("game-more-open-copy-disabled")),
                egui::Button::new(i18n::tr("game-more-open-copy")),
            )
            .clicked()
            {
                open_folder(copy.to_owned());
                ui.memory_mut(|memory| memory.close_popup());
            }
            if available(
                ui,
                None,
                egui::Button::new(i18n::tr("game-more-open-original")),
            )
            .clicked()
            {
                open_folder(entry.path.clone());
                ui.memory_mut(|memory| memory.close_popup());
            }
            let editor_source = source;
            if available(
                ui,
                editor_source
                    .is_none()
                    .then(|| tr_static("game-more-choose-source")),
                egui::Button::new(i18n::tr("game-more-edit-translations")),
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
                egui::Button::new(i18n::tr("game-more-rebuild-copy")),
            )
            .clicked()
            {
                self.replace_saves = false;
                self.confirm_rebuild = true;
                ui.memory_mut(|memory| memory.close_popup());
            }
            let clear = match source {
                Some(source) => i18n::tr_args(
                    "game-more-clear-pair",
                    &[
                        ("source", crate::lang::short_label(source).into()),
                        ("target", crate::lang::short_label(target).into()),
                    ],
                ),
                None => i18n::tr("game-more-clear"),
            };
            if available(
                ui,
                source
                    .is_none()
                    .then(|| tr_static("game-more-choose-source"))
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
                .then(|| tr_static("game-wait-switching"));
            let mut on_screen = self.draw_time(entry);
            let reason = self.draw_time_reason(entry).or(switching);
            let response = available_ui(ui, reason, |ui| {
                ui.horizontal(|ui| {
                    ui.checkbox(&mut on_screen, "");
                    ui.vertical(|ui| {
                        ui.set_max_width(250.0);
                        ui.label(egui::RichText::new(i18n::tr("game-more-draw-time")).strong());
                        ui.add(
                            egui::Label::new(dim(&i18n::tr("game-more-draw-time-subtitle"))).wrap(),
                        );
                    });
                });
            });
            response
                .response
                .on_hover_text(i18n::tr("game-mode-draw-time-help"));
            if on_screen != self.draw_time(entry) {
                self.set_draw_time(entry, on_screen, has_copy);
                ui.memory_mut(|memory| memory.close_popup());
            }
            let mut on = self.game_copy(entry);
            let reason = self.game_copy_reason(entry).or_else(|| {
                self.switching
                    .contains_key(&entry.path)
                    .then(|| tr_static("game-wait-switching"))
            });
            let _ = available_ui(ui, reason, |ui| {
                ui.horizontal(|ui| {
                    ui.checkbox(&mut on, "");
                    ui.vertical(|ui| {
                        ui.set_max_width(250.0);
                        ui.label(egui::RichText::new(i18n::tr("game-more-full-copy")).strong());
                        ui.add(
                            egui::Label::new(dim(&i18n::tr("game-more-full-copy-subtitle"))).wrap(),
                        );
                    });
                });
            });
            if on != self.game_copy(entry) {
                self.set_game_copy(entry, on, has_copy);
                ui.memory_mut(|memory| memory.close_popup());
            }
        });
    }

    fn confirmations(&mut self, ctx: &egui::Context, source: Option<&str>, target: &str) {
        if self.confirm_forget {
            egui::Modal::new(egui::Id::new("forget_confirm")).show(ctx, |ui| {
                ui.heading(i18n::tr("game-confirm-forget-title"));
                ui.set_max_width(510.0);
                ui.label(i18n::tr("game-confirm-forget-body"));
                ui.horizontal(|ui| {
                    if ui.button(i18n::tr("game-confirm-cancel")).clicked() {
                        self.confirm_forget = false;
                    }
                    let reason = self.action_reason(Action::ForgetSeen, false);
                    if available(
                        ui,
                        reason.as_deref(),
                        egui::Button::new(
                            egui::RichText::new(i18n::tr("game-confirm-forget-confirm"))
                                .color(ERROR),
                        ),
                    )
                    .clicked()
                    {
                        self.forget_seen_lines();
                    }
                });
            });
        }
        if self.confirm_clear {
            if let Some(source) = source {
                egui::Modal::new(egui::Id::new("clear_confirm")).show(ctx, |ui| {
                    ui.heading(i18n::tr_args(
                        "game-confirm-clear-title",
                        &[
                            ("source", crate::lang::short_label(source).into()),
                            ("target", crate::lang::short_label(target).into()),
                        ],
                    ));
                    ui.set_max_width(510.0);
                    ui.label(i18n::tr("game-confirm-clear-body"));
                    ui.horizontal(|ui| {
                        if ui.button(i18n::tr("game-confirm-cancel")).clicked() {
                            self.confirm_clear = false;
                        }
                        if available(
                            ui,
                            self.busy_reason(),
                            egui::Button::new(
                                egui::RichText::new(i18n::tr("game-confirm-clear-confirm"))
                                    .color(ERROR),
                            ),
                        )
                        .clicked()
                        {
                            self.clear_cache();
                        }
                    });
                });
            }
        }
        if let Some((game, files)) = self.confirm_switch.clone() {
            egui::Modal::new(egui::Id::new("switch_confirm")).show(ctx, |ui| {
                ui.heading(i18n::tr("game-confirm-switch-title"));
                ui.set_max_width(510.0);
                let shown: Vec<_> = files.iter().take(6).map(String::as_str).collect();
                let more = files.len().saturating_sub(shown.len());
                let list = shown.join(", ");
                let changed = if more > 0 {
                    i18n::tr_args(
                        "game-confirm-switch-changed-more",
                        &[
                            ("count", files.len().into()),
                            ("formatted", format_count(files.len()).into()),
                            ("files", list.into()),
                            ("more", format_count(more).into()),
                        ],
                    )
                } else {
                    i18n::tr_args(
                        "game-confirm-switch-changed",
                        &[
                            ("count", files.len().into()),
                            ("formatted", format_count(files.len()).into()),
                            ("files", list.into()),
                        ],
                    )
                };
                ui.add(egui::Label::new(changed).wrap());
                ui.add(
                    egui::Label::new(dim(&i18n::tr_args(
                        "game-confirm-switch-backup",
                        &[("dir", crate::game_mode::BACKUP_DIR.into())],
                    )))
                    .wrap(),
                );
                ui.horizontal(|ui| {
                    if ui.button(i18n::tr("game-confirm-cancel")).clicked() {
                        self.confirm_switch = None;
                    }
                    if available(
                        ui,
                        self.rebuild_reason(),
                        egui::Button::new(i18n::tr("game-confirm-switch-confirm")),
                    )
                    .clicked()
                    {
                        self.confirm_switch = None;
                        self.start_switch(game.clone(), false, true);
                    }
                });
            });
        }
        if self.confirm_rebuild {
            egui::Modal::new(egui::Id::new("rebuild_confirm")).show(ctx, |ui| {
                ui.heading(i18n::tr("game-confirm-rebuild-title"));
                ui.set_max_width(510.0);
                ui.label(i18n::tr("game-confirm-rebuild-body"));
                ui.add_sized(
                    [220.0, TOUCH],
                    egui::Checkbox::new(
                        &mut self.replace_saves,
                        i18n::tr("game-confirm-rebuild-replace-saves"),
                    ),
                );
                ui.horizontal(|ui| {
                    if ui.button(i18n::tr("game-confirm-cancel")).clicked() {
                        self.confirm_rebuild = false;
                    }
                    if available(
                        ui,
                        self.rebuild_reason(),
                        egui::Button::new(i18n::tr("game-confirm-rebuild-confirm")),
                    )
                    .clicked()
                    {
                        self.rebuild_selected();
                    }
                });
            });
        }
    }

    fn coverage_queue(&self, ui: &mut egui::Ui, pair: &PairKey) -> usize {
        #[cfg(any(debug_assertions, test))]
        if self.screenshot_scene("coverage") {
            return 7;
        }
        match self
            .pair_snapshot(pair, self.load_time_mode())
            .map_or(Ok(0), |disk| disk.queued.clone())
        {
            Ok(queued) => queued,
            Err(error) => {
                ui.colored_label(
                    WARN,
                    i18n::tr_args(
                        "game-error-read-coverage",
                        &[("error", format!("{error:#}").into())],
                    ),
                );
                0
            }
        }
    }

    fn base_sections(progress: Option<&library::Progress>) -> crate::pipeline::Sections {
        let mut sections = progress
            .map(|p| p.sections.clone())
            .unwrap_or_else(crate::pipeline::Sections::standard);
        if sections.progress.is_empty() {
            sections = crate::pipeline::Sections::standard();
            if let Some(p) = progress.filter(|p| p.total > 0) {
                let story = sections.count(crate::pipeline::Section::Story);
                story.done = p.translated;
                story.total = p.total;
            }
        }
        sections
    }

    fn merge_auto_fix_sections(
        sections: &mut crate::pipeline::Sections,
        auto: &crate::pipeline::Sections,
    ) {
        for row in &auto.progress {
            let target = sections.count(row.section);
            if row.section == crate::pipeline::Section::OnScreen {
                target.done = target.done.max(row.done);
                target.total = target.total.max(row.total);
            } else {
                target.done = target.done.saturating_add(row.done).min(target.total);
            }
            target.queued = target.queued.max(row.queued);
            target.failed = target.failed.saturating_add(row.failed);
        }
    }

    /// Time left for everything remaining across all sections at the measured
    /// speed, falling back to the section estimate only while no speed is known.
    fn total_eta(
        sections: &crate::pipeline::Sections,
        lines_per_minute: Option<usize>,
    ) -> Option<std::time::Duration> {
        let left: usize = sections
            .progress
            .iter()
            .map(|p| p.total.saturating_sub(p.done + p.failed))
            .sum();
        if let (Some(lpm), true) = (lines_per_minute.filter(|&lpm| lpm > 0), left > 0) {
            Some(std::time::Duration::from_secs_f64(
                left as f64 / (lpm as f64 / 60.0),
            ))
        } else {
            sections.current.as_ref().and_then(|work| work.time_left)
        }
    }

    fn draw_progress_card(
        &self,
        ui: &mut egui::Ui,
        entry: &Entry,
        progress: Option<&library::Progress>,
        pair: Option<&PairKey>,
        auto_fix: &AutoFixView,
    ) {
        let mut sections = Self::base_sections(progress);
        let (headline, speed, stopped) = if self
            .visible_job()
            .is_some_and(|kind| !matches!(kind, JobKind::AutoFix | JobKind::Launch))
        {
            let snapshot = self.snapshot();
            if !snapshot.sections.progress.is_empty() {
                sections = snapshot.sections.clone();
            }
            if let Some(auto) = auto_fix
                .progress
                .as_ref()
                .filter(|_| auto_fix.slot == AutoFixSlot::Working)
            {
                Self::merge_auto_fix_sections(&mut sections, &auto.sections);
            }
            let lpm = self
                .visible_progress()
                .estimate(std::time::Instant::now(), &snapshot)
                .map(|s| s.lines_per_minute);
            let speed = lpm
                .map(|s| i18n::tr_args("game-progress-speed", &[("speed", format_count(s).into())]))
                .unwrap_or_default();
            let eta = Self::total_eta(&sections, lpm);
            let stopped = snapshot.stage.starts_with("Paused");
            let headline = if let Some(model) = snapshot
                .stage
                .strip_prefix("Switching to ")
                .and_then(|s| s.strip_suffix('…'))
            {
                i18n::tr_args(
                    "game-progress-translating-switching",
                    &[("model", model.into())],
                )
            } else if snapshot.stage.starts_with("Switching") {
                i18n::tr_args(
                    "game-progress-translating-stage",
                    &[("stage", snapshot.stage.as_str().into())],
                )
            } else if stopped {
                localize_paused_stage(&snapshot.stage)
            } else if let Some(eta) = eta {
                i18n::tr_args(
                    "game-progress-translating-eta",
                    &[("eta", super::game_sections::format_eta(eta).into())],
                )
            } else {
                i18n::tr("game-progress-translating")
            };
            (headline, speed, stopped)
        } else if let Some(auto) = auto_fix
            .progress
            .as_ref()
            .filter(|_| auto_fix.slot != AutoFixSlot::Idle)
        {
            Self::merge_auto_fix_sections(&mut sections, &auto.sections);
            let lpm = (!auto.stopped).then_some(auto.lines_per_minute).flatten();
            let speed = lpm
                .map(|s| i18n::tr_args("game-progress-speed", &[("speed", format_count(s).into())]))
                .unwrap_or_default();
            let eta = (!auto.stopped)
                .then(|| Self::total_eta(&sections, lpm))
                .flatten();
            let headline = if auto.stopped {
                i18n::tr("game-progress-autofix-stopped")
            } else if let Some(eta) = eta {
                i18n::tr_args(
                    "game-progress-autofix-eta",
                    &[("eta", super::game_sections::format_eta(eta).into())],
                )
            } else {
                i18n::tr("game-progress-autofix")
            };
            (headline, speed, auto.stopped)
        } else if let Some(batch) = self
            .running
            .iter()
            .find(|game| game.path == entry.path)
            .and_then(|game| game.process.live.as_ref())
            .and_then(crate::pipeline::LiveProgress::read)
        {
            Self::merge_auto_fix_sections(&mut sections, &batch.sections);
            if batch.failed > 0 {
                let screen = sections.count(crate::pipeline::Section::OnScreen);
                screen.failed = screen.failed.max(batch.failed);
            }
            (i18n::tr("game-progress-autofix"), String::new(), false)
        } else {
            let queued = auto_fix
                .queued
                .max(pair.map_or(0, |pair| self.coverage_queue(ui, pair)));
            if queued > 0 {
                let screen = sections.count(crate::pipeline::Section::OnScreen);
                screen.queued = screen.queued.max(queued);
                screen.total = screen
                    .total
                    .max(screen.done + screen.queued + screen.failed);
            }
            let pct = progress.map_or(0, library::Progress::percent);
            (
                i18n::tr_args(
                    "game-progress-percent-translated",
                    &[("percent", format_count(pct).into())],
                ),
                String::new(),
                false,
            )
        };

        super::game_sections::Card {
            id: ui.id().with(&entry.path),
            headline: &headline,
            speed: &speed,
            sections: &sections,
            stopped,
        }
        .draw(ui);
    }

    pub(super) fn error_banner(&mut self, ui: &mut egui::Ui, kind: JobKind) {
        ui.add_space(10.0);
        let title_key = match kind {
            JobKind::AutoFix => "game-error-autofix",
            JobKind::Translate | JobKind::Inject => "game-error-translate",
            JobKind::Launch => "game-error-launch",
            JobKind::Rebuild => "game-error-rebuild",
            JobKind::Scan => "game-error-scan",
            JobKind::ClearCache => "game-error-clear-cache",
            JobKind::Probe => "game-error-probe",
            JobKind::Download => "game-error-download",
            JobKind::AddModel => "game-error-add-model",
            JobKind::Switch => "game-error-switch",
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
                        i18n::tr("game-error-source-unsure")
                    } else if let Some(reason) = ambiguous {
                        i18n::tr_args("game-error-launch-reason", &[("reason", reason.into())])
                    } else {
                        i18n::tr(title_key)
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
                        if available(ui, reason, egui::Button::new(i18n::tr("game-banner-retry")))
                            .clicked()
                        {
                            self.retry(kind);
                        }
                        if ui.button(i18n::tr("game-banner-details")).clicked() {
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
                    egui::RichText::new(i18n::tr_args(
                        "game-untranslated-heading",
                        &[
                            ("count", left.len().into()),
                            ("formatted", format_count(left.len()).into()),
                        ],
                    ))
                    .strong(),
                );
                for line in left.iter().take(3) {
                    ui.add(egui::Label::new(mono(line)).truncate());
                }
                if left.len() > 3 {
                    let more = left.len() - 3;
                    ui.label(dim(&i18n::tr_args(
                        "game-untranslated-more",
                        &[
                            ("count", more.into()),
                            ("formatted", format_count(more).into()),
                        ],
                    )));
                }
                ui.horizontal(|ui| {
                    if ui
                        .button(i18n::tr("game-untranslated-translator-settings"))
                        .clicked()
                    {
                        self.tab = Tab::Translator;
                    }
                    let reason = source
                        .is_none()
                        .then(|| tr_static("game-more-choose-source"))
                        .or_else(|| {
                            self.editor
                                .is_some()
                                .then(|| tr_static("game-untranslated-editor-open"))
                        });
                    if available(
                        ui,
                        reason,
                        egui::Button::new(i18n::tr("game-untranslated-open-editor")),
                    )
                    .clicked()
                    {
                        if let Some(source) = source {
                            self.open_editor(ui.ctx(), entry, source, target);
                        }
                    }
                });
            });
    }
}

fn localize_paused_stage(stage: &str) -> String {
    if let Some(rest) = stage.strip_prefix("Paused: ") {
        if let Some((model, tail)) = rest.split_once(" could not translate (") {
            if let Some(error) = tail
                .strip_suffix("). Choose another model in Translator to continue, or press Stop.")
            {
                return i18n::tr_args(
                    "game-progress-paused-switch",
                    &[("model", model.into()), ("error", error.into())],
                );
            }
        }
    }
    stage.to_owned()
}

#[cfg(test)]
mod menu_tests {
    use super::*;

    #[test]
    fn translate_menu_excludes_diagnostics() {
        assert_eq!(
            MENU_ACTIONS.map(Action::label),
            ["Translate everything again"]
        );
    }
}
