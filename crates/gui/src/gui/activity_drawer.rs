//! The session Activity view. Polling keeps the UI's index in sync with the
//! bounded event window, and only rows near the viewport need text layout.

use super::i18n;
use super::library_panel::{original_title, translated_title};
use super::theme::{INK, MUTED, TOUCH};
use super::{available, format_count, App, Entry};
use crate::activity::{ActivityEvent, ActivityLog, Category, Cursor, Filter, SessionLog};
use egui::text::LayoutJob;
use egui::{pos2, vec2, Color32, FontId, Rect, RichText, Stroke};
use std::collections::{BTreeMap, VecDeque};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc};

mod history;
mod rows;
use history::History;
use rows::{append, draw_row, Anchor, Rows};

const DEFAULT_HEIGHT: f32 = 440.0;
const MIN_HEIGHT: f32 = 184.0;
const MAX_HEIGHT: f32 = 640.0;
const GAME_PAGE_REMAINDER: f32 = 80.0;
const PAGE_SIZE: usize = 512;
const FILL: Color32 = Color32::from_rgb(12, 14, 17);
const RULE: Color32 = Color32::from_rgb(42, 47, 54);
const EDGE: Color32 = Color32::from_rgb(52, 60, 70);
const DIM: Color32 = Color32::from_rgb(128, 137, 148);
const GREEN: Color32 = Color32::from_rgb(74, 222, 128);
const BLUE: Color32 = Color32::from_rgb(96, 165, 250);
const VIOLET: Color32 = Color32::from_rgb(167, 139, 250);
const RED: Color32 = Color32::from_rgb(248, 113, 113);
const YELLOW: Color32 = Color32::from_rgb(250, 204, 21);

const CHIPS: [(Option<Category>, &str, Color32); 6] = [
    (None, "activity-filter-all", INK),
    (
        Some(Category::Translation),
        "activity-filter-translations",
        GREEN,
    ),
    (Some(Category::Ai), "activity-filter-ai-requests", BLUE),
    (Some(Category::Gameplay), "activity-filter-gameplay", VIOLET),
    (Some(Category::Problem), "activity-filter-problems", RED),
    (Some(Category::App), "activity-filter-app", MUTED),
];

fn category_index(category: Category) -> usize {
    match category {
        Category::Translation => 1,
        Category::Ai => 2,
        Category::Gameplay => 3,
        Category::Problem => 4,
        Category::App => 5,
    }
}

#[derive(Default)]
struct ViewFilter {
    category: Option<Category>,
    game: Option<PathBuf>,
    text: String,
}

impl ViewFilter {
    fn matches_text_and_game(&self, event: &CachedEvent, needle: &str) -> bool {
        self.game
            .as_ref()
            .is_none_or(|path| event.game.as_ref().is_some_and(|game| &game.path == path))
            && event.search.contains(needle)
    }

    fn matches_category(&self, event: &CachedEvent) -> bool {
        self.category
            .is_none_or(|kind| kind == event.kind.category())
    }
}

struct CachedEvent {
    event: Arc<ActivityEvent>,
    search: String,
    matches_text_and_game: bool,
}

impl std::ops::Deref for CachedEvent {
    type Target = ActivityEvent;

    fn deref(&self) -> &ActivityEvent {
        &self.event
    }
}

pub(super) struct Drawer {
    open: bool,
    height: f32,
    cursor: Cursor,
    first_id: u64,
    entries: VecDeque<CachedEvent>,
    games: BTreeMap<PathBuf, String>,
    total_problems: u64,
    seen_problems: u64,
    filter: ViewFilter,
    needle: String,
    counts: [usize; CHIPS.len()],
    rows: Rows,
    // None follows the newest rows. A filter change starts a fresh view.
    anchor: Option<Anchor>,
    reset_scroll: bool,
    row_width: f32,
    save_notice: Option<Result<PathBuf, String>>,
    pub(super) history: History,
    indexing_history: bool,
    saving: Option<mpsc::Receiver<Result<PathBuf, String>>>,
}

impl Default for Drawer {
    fn default() -> Self {
        Self {
            open: false,
            height: DEFAULT_HEIGHT,
            cursor: Cursor::default(),
            first_id: 0,
            entries: VecDeque::new(),
            games: BTreeMap::new(),
            total_problems: 0,
            seen_problems: 0,
            filter: ViewFilter::default(),
            needle: String::new(),
            counts: [0; CHIPS.len()],
            rows: Rows::default(),
            anchor: None,
            reset_scroll: false,
            row_width: 0.0,
            save_notice: None,
            history: History::default(),
            indexing_history: false,
            saving: None,
        }
    }
}

impl Drawer {
    pub(super) fn poll(&mut self, log: &ActivityLog, ctx: &egui::Context) {
        if self.history.selected() {
            self.total_problems = log.session_progress(usize::MAX).0;
            return;
        }
        let (total_problems, games) = log.session_progress(self.games.len());
        self.total_problems = total_problems;
        if self.open {
            self.seen_problems = total_problems;
        }
        self.add_games(games);
        self.poll_rows(log, ctx);
    }

    fn add_games(&mut self, games: Vec<crate::activity::GameRef>) {
        self.games
            .extend(games.into_iter().map(|game| (game.path, game.title)));
    }

    fn poll_rows(&mut self, log: &ActivityLog, ctx: &egui::Context) {
        let page = log.poll(self.cursor, PAGE_SIZE);
        self.indexing_history = self.history.selected() && page.events.len() == PAGE_SIZE;
        self.cursor = page.next;
        if page.dropped_total != self.first_id {
            let remove = (page.dropped_total - self.first_id) as usize;
            for _ in 0..remove.min(self.entries.len()) {
                if let Some(entry) = self.entries.pop_front().filter(|e| e.matches_text_and_game) {
                    self.counts[0] -= 1;
                    self.counts[category_index(entry.kind.category())] -= 1;
                }
            }
            self.first_id = page.dropped_total;
            self.rows.pop_before(self.first_id);
        }
        if page.events.len() == PAGE_SIZE {
            ctx.request_repaint();
        }
        for event in page.events {
            let id = self.first_id + self.entries.len() as u64;
            let mut search = event.kind.to_string();
            if let Some(copy) = &event.working_copy {
                write!(
                    search,
                    " · {}",
                    i18n::tr_args(
                        "activity-row-working-copy",
                        &[("path", copy.display().to_string().into())],
                    )
                )
                .expect("writing to a String");
            }
            let search = search.to_lowercase();
            let mut entry = CachedEvent {
                event,
                search,
                matches_text_and_game: false,
            };
            entry.matches_text_and_game = self.filter.matches_text_and_game(&entry, &self.needle);
            if entry.matches_text_and_game {
                self.counts[0] += 1;
                self.counts[category_index(entry.kind.category())] += 1;
                if self.filter.matches_category(&entry) {
                    self.rows.push(id);
                }
            }
            self.entries.push_back(entry);
        }
    }

    fn apply_filters(&mut self) {
        self.needle = self.filter.text.to_lowercase();
        self.counts.fill(0);
        self.rows = Rows::default();
        self.jump_to_latest();
        for (index, entry) in self.entries.iter_mut().enumerate() {
            entry.matches_text_and_game = self.filter.matches_text_and_game(entry, &self.needle);
            if entry.matches_text_and_game {
                self.counts[0] += 1;
                self.counts[category_index(entry.kind.category())] += 1;
                if self.filter.matches_category(entry) {
                    self.rows.push(self.first_id + index as u64);
                }
            }
        }
    }

    fn jump_to_latest(&mut self) {
        self.anchor = None;
        // A new scroll state also discards momentum from a drag or scrollbar.
        self.reset_scroll = true;
    }

    fn unseen(&self) -> u64 {
        self.total_problems - self.seen_problems
    }

    pub(super) fn set_open(&mut self, open: bool) {
        self.open = open;
        if open {
            self.history.request_list();
            if !self.history.selected() {
                self.seen_problems = self.total_problems;
            }
        }
    }

    pub(super) fn top_button(&mut self, ui: &mut egui::Ui) {
        let label = super::i18n::tr("nav-activity-button");
        let unseen = self.unseen();
        let button = egui::Button::new(&label)
            .selected(self.open)
            .min_size(vec2(0.0, TOUCH));
        let response = if unseen == 0 {
            ui.add(button)
        } else {
            // Leave room on the right for the 22px unread badge so it never
            // overlaps the label in longer locales while keeping English at 122px.
            let text_w = ui.fonts(|f| {
                f.layout_no_wrap(
                    label,
                    egui::TextStyle::Button.resolve(ui.style()),
                    super::theme::INK,
                )
                .size()
                .x
            });
            let min_w = (text_w + 58.0).max(122.0);
            ui.add(button.min_size(vec2(min_w, TOUCH)))
        };
        if response.clicked() {
            self.set_open(!self.open);
        }
        if unseen > 0 && !self.open {
            let rect = Rect::from_center_size(
                pos2(response.rect.right() - 13.0, response.rect.center().y),
                vec2(22.0, 18.0),
            );
            ui.painter().rect_filled(rect, 9, RED);
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                if unseen > 99 {
                    "99+".into()
                } else {
                    unseen.to_string()
                },
                FontId::proportional(10.0),
                FILL,
            );
            response.on_hover_text(super::i18n::tr_args(
                "nav-activity-unseen-problems",
                &[
                    ("count", unseen.into()),
                    ("formatted", format_count(unseen).into()),
                ],
            ));
        }
    }

    #[cfg(any(debug_assertions, test))]
    pub(super) fn preview_filter(&mut self, category: Option<Category>, text: &str) {
        self.filter.category = category;
        self.filter.text = text.into();
        self.apply_filters();
    }

    fn draw_overlay(
        &mut self,
        ctx: &egui::Context,
        body: Rect,
        entries: &[Entry],
        log: Option<SessionLog>,
    ) -> usize {
        if !self.open {
            return 0;
        }
        self.poll_activity_deletion(ctx);
        self.history.update(ctx);
        if let Some(log) = self.history.log() {
            self.add_games(log.session_progress(self.games.len()).1);
            self.poll_rows(&log, ctx);
        }
        if let Some(result) = self.saving.as_ref().and_then(|rx| match rx.try_recv() {
            Ok(Ok(path)) => Some(Ok(path)),
            Ok(Err(error)) => Some(Err(i18n::tr_args(
                "activity-save-failed",
                &[("error", error.into())],
            ))),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => {
                Some(Err(i18n::tr("activity-save-worker-exited")))
            }
        }) {
            self.save_notice = Some(result);
            self.saving = None;
        }
        let height = bounded_height(self.height, body.height());
        let rect = Rect::from_min_max(pos2(body.left(), body.bottom() - height), body.max);
        egui::Area::new(egui::Id::new("activity_drawer"))
            .order(egui::Order::Foreground)
            .fixed_pos(rect.min)
            .default_size(rect.size())
            .constrain(false)
            .movable(false)
            .fade_in(false)
            .show(ctx, |ui| {
                ui.set_width(rect.width());
                ui.set_height(rect.height());
                ui.spacing_mut().item_spacing.y = 0.0;
                let shadow = egui::epaint::Shadow {
                    offset: [0, -10],
                    blur: 24,
                    spread: 0,
                    color: Color32::from_black_alpha(140),
                };
                // Keep the shadow over the workbench, clear of the status bar.
                ui.painter()
                    .with_clip_rect(body)
                    .add(shadow.as_shape(rect, 1));
                ui.painter().rect_filled(rect, 0, FILL);
                ui.painter()
                    .hline(rect.x_range(), rect.top(), Stroke::new(1.0_f32, EDGE));
                let handle = ui.interact(
                    rect.with_max_y(rect.top() + 7.0),
                    ui.id().with("resize"),
                    egui::Sense::drag(),
                );
                if handle.hovered() || handle.dragged() {
                    ctx.set_cursor_icon(egui::CursorIcon::ResizeVertical);
                }
                if handle.dragged() {
                    self.height = bounded_height(height - handle.drag_delta().y, body.height());
                    ctx.request_repaint();
                }
                let (actions, switched) = self.header(ui, log.is_some());
                if switched {
                    self.reset_view();
                    if !self.history.selected() {
                        if let Some(log) = &log {
                            self.poll(log, ctx);
                        }
                    }
                }
                let log = if self.history.selected() {
                    self.history.log()
                } else {
                    log
                };
                self.history.show_notice(ui);
                if actions.save {
                    if let Some(ref log) = log {
                        self.save(log, ctx, entries);
                    }
                }
                if let Some(notice) = &self.save_notice {
                    inset(ui, 4, |ui| {
                        match notice {
                            Ok(path) => ui.label(
                                RichText::new(i18n::tr_args(
                                    "activity-save-saved-to",
                                    &[("path", path.display().to_string().into())],
                                ))
                                .color(GREEN),
                            ),
                            Err(error) => ui.label(RichText::new(error).color(RED)),
                        };
                    });
                }
                self.filters(ui, entries);
                if let Some(copy_all) = actions.copy_all {
                    if copy_all {
                        if let Some(log) = log {
                            ctx.copy_text(log.copy_text(&Filter::default()));
                        }
                    } else {
                        ctx.copy_text(self.copy_filtered());
                    }
                }
                if self.first_id > 0 {
                    inset(ui, 4, |ui| {
                        ui.label(small(i18n::tr_args(
                            "activity-dropped-earlier",
                            &[
                                ("count", self.first_id.into()),
                                ("formatted", format_count(self.first_id).into()),
                            ],
                        )));
                    });
                }
                if self.history.unavailable().is_some() {
                    0
                } else {
                    self.show_rows(ui, entries)
                }
            })
            .inner
    }

    pub(super) fn poll_activity_deletion(&mut self, ctx: &egui::Context) {
        if self.history.poll_delete(ctx) {
            self.reset_view();
        }
    }

    fn reset_view(&mut self) {
        self.entries.clear();
        self.games.clear();
        self.rows = Rows::default();
        self.counts.fill(0);
        self.cursor = Cursor::default();
        self.first_id = 0;
        self.filter.game = None;
        self.indexing_history = false;
        self.save_notice = None;
        self.jump_to_latest();
    }

    fn header(&mut self, ui: &mut egui::Ui, live: bool) -> (HeaderActions, bool) {
        let mut actions = HeaderActions::default();
        let mut switched = false;
        inset(ui, 6, |ui| {
            ui.horizontal(|ui| {
                ui.strong(i18n::tr("activity-header-title"));
                switched = self.history.picker(ui);
                let unavailable = self.history.unavailable().or_else(|| {
                    (!self.history.selected() && !live)
                        .then(|| i18n::tr("activity-header-unavailable-no-session"))
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .button("×")
                        .on_hover_text(i18n::tr("activity-header-close-tooltip"))
                        .clicked()
                    {
                        self.set_open(false);
                    }
                    let copy_label = i18n::tr("activity-header-copy");
                    if let Some(reason) = unavailable.as_deref() {
                        available(ui, Some(reason), egui::Button::new(copy_label));
                    } else {
                        ui.menu_button(copy_label, |ui| {
                            for (key, all) in [
                                ("activity-header-copy-filtered", false),
                                ("activity-header-copy-all", true),
                            ] {
                                let reason = (!all && (self.indexing_history || switched))
                                    .then(|| i18n::tr("activity-header-copy-filtered-wait"));
                                if available(
                                    ui,
                                    reason.as_deref(),
                                    egui::Button::new(i18n::tr(key)),
                                )
                                .clicked()
                                {
                                    actions.copy_all = Some(all);
                                    ui.close_menu();
                                }
                            }
                        });
                    }
                    let save_reason = unavailable.or_else(|| {
                        self.saving
                            .is_some()
                            .then(|| i18n::tr("activity-header-save-wait"))
                    });
                    actions.save = available(
                        ui,
                        save_reason.as_deref(),
                        egui::Button::new(if self.saving.is_some() {
                            i18n::tr("activity-header-saving")
                        } else {
                            i18n::tr("activity-header-save")
                        }),
                    )
                    .clicked();
                    if self.anchor.is_some()
                        && ui
                            .button(i18n::tr("activity-header-jump-to-latest"))
                            .clicked()
                    {
                        self.jump_to_latest();
                    }
                });
            });
        });
        rule(ui);
        (actions, switched)
    }

    fn filters(&mut self, ui: &mut egui::Ui, entries: &[Entry]) {
        let mut changed = false;
        inset(ui, 5, |ui| {
            ui.horizontal_wrapped(|ui| {
                for (index, (category, key, color)) in CHIPS.into_iter().enumerate() {
                    let count = format_count(self.counts[index]);
                    let selected = self.filter.category == category;
                    let mut text = LayoutJob::default();
                    if category.is_some() {
                        append(&mut text, "▪  ", color);
                    }
                    append(
                        &mut text,
                        &i18n::tr_args(key, &[("count", count.into())]),
                        if selected { INK } else { MUTED },
                    );
                    let button = egui::Button::new(text)
                        .selected(selected)
                        .min_size(vec2(0.0, TOUCH));
                    if ui.add(button).clicked() && self.filter.category != category {
                        self.filter.category = category;
                        changed = true;
                    }
                }
                let titles = GameTitles {
                    library: entries,
                    seen: &self.games,
                };
                let selected_text = match self.filter.game.as_deref() {
                    None => i18n::tr("activity-filter-game-selected-all"),
                    Some(path) => i18n::tr_args(
                        "activity-filter-game-selected",
                        &[("game", titles.label(path).plain().into())],
                    ),
                };
                let all_label_w = ui.fonts(|f| {
                    f.layout_no_wrap(
                        i18n::tr("activity-filter-game-selected-all"),
                        egui::TextStyle::Button.resolve(ui.style()),
                        super::theme::INK,
                    )
                    .size()
                    .x
                });
                let game_combo_w = (all_label_w + 38.0).clamp(144.0, 240.0);
                let room = ui.available_size_before_wrap().x;
                if room > 252.0 + game_combo_w {
                    ui.add_space(room - (252.0 + game_combo_w));
                }
                ui.allocate_ui_with_layout(
                    vec2(game_combo_w, TOUCH),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        egui::ComboBox::from_id_salt("activity_game")
                            .width(game_combo_w)
                            .truncate()
                            .selected_text(selected_text)
                            .show_ui(ui, |ui| {
                                changed |= ui
                                    .selectable_value(
                                        &mut self.filter.game,
                                        None,
                                        i18n::tr("activity-filter-game-all"),
                                    )
                                    .changed();
                                for path in self.games.keys() {
                                    changed |= ui
                                        .selectable_value(
                                            &mut self.filter.game,
                                            Some(path.clone()),
                                            titles.label(path).plain(),
                                        )
                                        .on_hover_text(path.display().to_string())
                                        .changed();
                                }
                            });
                    },
                );
                changed |= ui
                    .add_sized(
                        vec2(240.0, TOUCH),
                        egui::TextEdit::singleline(&mut self.filter.text)
                            .hint_text(i18n::tr("activity-filter-search-hint")),
                    )
                    .changed();
            });
        });
        if changed {
            self.apply_filters();
        }
        rule(ui);
    }

    fn copy_filtered(&self) -> String {
        let mut text = String::new();
        for entry in &self.entries {
            if entry.matches_text_and_game && self.filter.matches_category(entry) {
                writeln!(text, "{}", entry.event).expect("writing to a String");
            }
        }
        text
    }

    fn show_rows(&mut self, ui: &mut egui::Ui, library: &[Entry]) -> usize {
        if self.rows.is_empty() {
            inset(ui, 10, |ui| {
                ui.label(small(if self.entries.is_empty() {
                    i18n::tr("activity-empty-no-activity")
                } else {
                    i18n::tr("activity-empty-no-matches")
                }));
            });
            return 0;
        }
        ui.visuals_mut().clip_rect_margin = 0.0;
        const SCROLL: &str = "activity_rows";
        if std::mem::take(&mut self.reset_scroll) {
            egui::scroll_area::State::default()
                .store(ui.ctx(), ui.make_persistent_id(egui::Id::new(SCROLL)));
        }
        let area = egui::ScrollArea::vertical()
            .id_salt(SCROLL)
            .auto_shrink([false; 2])
            .min_scrolled_height(0.0)
            .stick_to_bottom(self.anchor.is_none());
        let titles = GameTitles {
            library,
            seen: &self.games,
        };
        let height = ui.available_height();
        let previous = self.anchor.map(|anchor| self.rows.offset(anchor));
        let offset = previous
            .unwrap_or(self.rows.total_height - height)
            .clamp(0.0, (self.rows.total_height - height).max(0.0));
        let out = area
            .vertical_scroll_offset(offset)
            .show_viewport(ui, |ui, viewport| {
                let width = ui.available_width() - 14.0;
                if self.row_width != width {
                    self.row_width = width;
                    self.rows.reset_heights();
                }
                let origin = ui.min_rect().min;
                let old_height = self.rows.total_height;
                let drawn = self
                    .rows
                    .visit(viewport.top().max(0.0), viewport.bottom(), |id, y| {
                        let entry = &self.entries[(id - self.first_id) as usize];
                        let at = pos2(origin.x, origin.y + y);
                        draw_row(ui, at, width, id, &entry.event, &titles)
                    });
                ui.set_min_height(self.rows.total_height);
                ui.set_min_width(width);
                if old_height != self.rows.total_height {
                    ui.ctx().request_repaint();
                }
                drawn
            });
        let latest = (out.content_size.y - out.inner_rect.height()).max(0.0);
        self.anchor = if out.state.offset.y + 0.5 >= latest {
            None
        } else {
            self.rows.anchor_at(out.state.offset.y)
        };
        out.inner
    }

    fn save(&mut self, log: &SessionLog, ctx: &egui::Context, entries: &[Entry]) {
        let log = Arc::clone(log);
        self.save_notice = None;
        let originals = entries
            .iter()
            .filter(|entry| entry.is_game())
            .map(|entry| entry.path.clone())
            .chain(self.games.keys().cloned())
            .collect::<Vec<_>>();
        let (tx, rx) = mpsc::channel();
        self.saving = Some(rx);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = super::platform::activity_export_path(&originals)
                .and_then(|path| {
                    log.save_to_file(&path)?;
                    Ok(path)
                })
                .map_err(|error| format!("{error:#}"));
            // The window can close while an explicitly requested save finishes.
            let _ = tx.send(result);
            ctx.request_repaint();
        });
    }
}

#[derive(Default)]
struct HeaderActions {
    save: bool,
    copy_all: Option<bool>,
}

impl App {
    pub(super) fn draw_activity(&mut self, ctx: &egui::Context, body: Rect) {
        self.activity.history.set_dir(crate::config::app_dir);
        self.activity
            .draw_overlay(ctx, body, &self.entries, crate::activity::session());
    }
}

fn bounded_height(height: f32, body_height: f32) -> f32 {
    let max = (body_height - GAME_PAGE_REMAINDER).clamp(0.0, MAX_HEIGHT);
    height.clamp(MIN_HEIGHT.min(max), max)
}

fn inset(ui: &mut egui::Ui, vertical: i8, contents: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(14, vertical))
        .show(ui, contents);
}

fn rule(ui: &mut egui::Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), egui::Sense::hover());
    ui.painter()
        .hline(rect.x_range(), rect.center().y, Stroke::new(1.0_f32, RULE));
}

fn small(text: impl Into<String>) -> RichText {
    RichText::new(text).size(12.0).color(DIM)
}

struct GameTitles<'a> {
    library: &'a [Entry],
    seen: &'a BTreeMap<PathBuf, String>,
}

struct Title<'a> {
    original: &'a str,
    translated: Option<&'a str>,
}

impl Title<'_> {
    fn plain(&self) -> String {
        match self.translated {
            Some(translated) => format!("{translated} | {}", self.original),
            None => self.original.into(),
        }
    }
}

impl GameTitles<'_> {
    fn label<'a>(&'a self, path: &Path) -> Title<'a> {
        self.library
            .iter()
            .find(|entry| entry.path == path)
            .map_or_else(
                || Title {
                    original: self.seen.get(path).map_or("—", String::as_str),
                    translated: None,
                },
                |entry| Title {
                    original: original_title(entry),
                    translated: translated_title(entry.progress.as_ref()),
                },
            )
    }
}

#[cfg(test)]
mod tests;
