//! Variable-height indexing and layout for the Activity rows.

use super::{i18n, GameTitles, Title, BLUE, DIM, GREEN, INK, MUTED, RED, VIOLET, YELLOW};
use crate::activity::{ActivityEvent, ActivityKind, Location, TranslationResult};
use egui::text::LayoutJob;
use egui::{pos2, vec2, Color32, FontId, Rect, Stroke};
use std::collections::VecDeque;

const ROW_HEIGHT: f32 = 26.0;
const BLOCK_SIZE: usize = 128;

#[derive(Clone, Copy)]
struct Row {
    id: u64,
    height: f32,
}

#[derive(Default)]
struct Block {
    rows: VecDeque<Row>,
    height: f32,
}

/// The estimated height of an unvisited row is one line. Blocks let the
/// viewport skip hundreds of rows at a time, even as wrapped rows are measured
/// and the retention window rolls forward. Only a block's height changes when
/// one row wraps differently.
#[derive(Default)]
pub(super) struct Rows {
    blocks: VecDeque<Block>,
    pub(super) total_height: f32,
}

impl Rows {
    pub(super) fn is_empty(&self) -> bool {
        self.blocks.is_empty()
    }

    pub(super) fn push(&mut self, id: u64) {
        if self
            .blocks
            .back()
            .is_none_or(|block| block.rows.len() == BLOCK_SIZE)
        {
            self.blocks.push_back(Block::default());
        }
        let block = self.blocks.back_mut().expect("block for new row");
        block.rows.push_back(Row {
            id,
            height: ROW_HEIGHT,
        });
        block.height += ROW_HEIGHT;
        self.total_height += ROW_HEIGHT;
    }

    pub(super) fn pop_before(&mut self, first_id: u64) {
        while let Some(block) = self.blocks.front_mut() {
            while block.rows.front().is_some_and(|row| row.id < first_id) {
                let height = block.rows.pop_front().expect("old row").height;
                block.height -= height;
                self.total_height -= height;
            }
            if !block.rows.is_empty() {
                break;
            }
            self.blocks.pop_front();
        }
    }

    pub(super) fn reset_heights(&mut self) {
        self.total_height = 0.0;
        for block in &mut self.blocks {
            for row in &mut block.rows {
                row.height = ROW_HEIGHT;
            }
            block.height = ROW_HEIGHT * block.rows.len() as f32;
            self.total_height += block.height;
        }
    }

    pub(super) fn offset(&self, anchor: Anchor) -> f32 {
        let mut y = 0.0;
        for block in &self.blocks {
            if block.rows.back().is_some_and(|row| row.id >= anchor.id) {
                for row in &block.rows {
                    if row.id >= anchor.id {
                        return y + if row.id == anchor.id {
                            anchor.inside.min(row.height - 1.0)
                        } else {
                            0.0
                        };
                    }
                    y += row.height;
                }
            } else {
                y += block.height;
            }
        }
        y
    }

    pub(super) fn anchor_at(&self, offset: f32) -> Option<Anchor> {
        let mut inside = offset;
        for block in &self.blocks {
            if inside < block.height {
                for row in &block.rows {
                    if inside < row.height {
                        return Some(Anchor { id: row.id, inside });
                    }
                    inside -= row.height;
                }
            } else {
                inside -= block.height;
            }
        }
        None
    }

    pub(super) fn visit(
        &mut self,
        top: f32,
        bottom: f32,
        mut draw: impl FnMut(u64, f32) -> f32,
    ) -> usize {
        let mut y = 0.0;
        let mut drawn = 0;
        for block in &mut self.blocks {
            if y + block.height <= top {
                y += block.height;
                continue;
            }
            for row in &mut block.rows {
                if y >= bottom {
                    return drawn;
                }
                if y + row.height > top {
                    let height = draw(row.id, y);
                    let change = height - row.height;
                    row.height = height;
                    block.height += change;
                    self.total_height += change;
                    drawn += 1;
                }
                y += row.height;
            }
        }
        drawn
    }
}

/// Keep the reader on the same event as old rows expire or the drawer resizes.
#[derive(Clone, Copy)]
pub(super) struct Anchor {
    pub(super) id: u64,
    pub(super) inside: f32,
}

pub(super) fn draw_row(
    ui: &mut egui::Ui,
    at: egui::Pos2,
    width: f32,
    id: u64,
    event: &ActivityEvent,
    titles: &GameTitles<'_>,
) -> f32 {
    let painter = ui.painter();
    let time = chrono::DateTime::from_timestamp_millis(event.time)
        .map(|time| {
            time.with_timezone(&chrono::Local)
                .format("%H:%M:%S")
                .to_string()
        })
        .unwrap_or_else(|| event.time.to_string());
    let (tag_key, color) = match &event.kind {
        ActivityKind::Translation(line)
            if matches!(
                line.result,
                TranslationResult::KeptUnchanged { .. }
                    | TranslationResult::Partial
                    | TranslationResult::Failed { .. }
                    | TranslationResult::Refused
            ) =>
        {
            ("activity-tag-note", YELLOW)
        }
        ActivityKind::Translation(_) => ("activity-tag-translated", GREEN),
        ActivityKind::Ai(_) => ("activity-tag-ai", BLUE),
        ActivityKind::Gameplay(_) => ("activity-tag-gameplay", VIOLET),
        ActivityKind::Problem(_) => ("activity-tag-problem", RED),
        ActivityKind::App(_) => ("activity-tag-app", MUTED),
    };
    let anchor = at + vec2(14.0, 5.0);
    painter.text(
        anchor,
        egui::Align2::LEFT_TOP,
        time,
        FontId::monospace(11.5),
        DIM,
    );
    let tag = painter.layout_no_wrap(i18n::tr(tag_key), FontId::proportional(11.0), color);
    let tag_at = anchor + vec2(80.0, 0.0);
    painter.rect_filled(
        Rect::from_min_size(tag_at, tag.size() + vec2(12.0, 4.0)),
        5,
        color.gamma_multiply(0.15),
    );
    painter.galley(tag_at + vec2(6.0, 2.0), tag, color);

    let title = event.game.as_ref().map_or(
        Title {
            original: "—",
            translated: None,
        },
        |game| titles.label(&game.path),
    );
    let mut game_text = LayoutJob::default();
    if let Some(translated) = title.translated {
        append(&mut game_text, translated, MUTED);
        append(&mut game_text, " | ", DIM);
    }
    append(
        &mut game_text,
        title.original,
        if title.translated.is_some() {
            DIM
        } else {
            MUTED
        },
    );
    game_text.wrap.max_width = 120.0;
    game_text.wrap.max_rows = 1;
    let max_tag_w = [
        "activity-tag-note",
        "activity-tag-translated",
        "activity-tag-ai",
        "activity-tag-gameplay",
        "activity-tag-problem",
        "activity-tag-app",
    ]
    .into_iter()
    .map(|key| {
        painter
            .layout_no_wrap(i18n::tr(key), FontId::proportional(11.0), color)
            .size()
            .x
    })
    .fold(0.0_f32, f32::max);
    let game_offset = (80.0 + max_tag_w + 12.0 + 12.0).max(186.0);
    let game = painter.layout_job(game_text);
    let game_at = anchor + vec2(game_offset, 0.0);
    let title_rect = Rect::from_min_size(game_at, vec2(120.0, game.size().y));
    painter.galley(game_at, game, MUTED);
    if event.game.is_some() {
        ui.interact(
            title_rect,
            ui.id().with(("activity_game", id)),
            egui::Sense::hover(),
        )
        .on_hover_text(title.plain());
    }

    let left = anchor.x + game_offset + 130.0;
    let mut message = message_text(&event.kind);
    if let Some(copy) = &event.working_copy {
        append(&mut message, " · ", DIM);
        append(
            &mut message,
            &i18n::tr_args(
                "activity-row-working-copy",
                &[("path", copy.display().to_string().into())],
            ),
            DIM,
        );
    }
    let available = (at.x + width - left).max(1.0);
    message.wrap.max_width = available;
    let galley = painter.layout_job(message);
    let height = (galley.size().y + 10.0).ceil().max(ROW_HEIGHT);
    let bottom = at.y + height;
    painter.hline(
        at.x..=at.x + width + 14.0,
        bottom - 0.5,
        Stroke::new(1.0_f32, Color32::from_rgb(25, 29, 34)),
    );

    let rect = Rect::from_min_size(pos2(left, anchor.y), vec2(available, height - 10.0));
    let mut text_ui = ui.new_child(
        egui::UiBuilder::new()
            .id_salt(("activity_event", id))
            .max_rect(rect)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    let msg = text_ui.add(egui::Label::new(galley).selectable(true));
    msg.context_menu(|ui| {
        if ui.button(i18n::tr("activity-row-copy")).clicked() {
            ui.ctx().copy_text(event.to_string());
            ui.close_menu();
        }
    });
    height
}

pub(super) fn append(job: &mut LayoutJob, text: &str, color: Color32) {
    job.append(
        text,
        0.0,
        egui::TextFormat {
            font_id: FontId::proportional(13.0),
            color,
            ..Default::default()
        },
    );
}

fn highlighted(job: &mut LayoutJob, text: &str, color: Color32) {
    let mut start = 0;
    for token in crate::codes::matches(text) {
        append(job, &text[start..token.start()], color);
        append(job, token.as_str(), YELLOW);
        start = token.end();
    }
    append(job, &text[start..], color);
}

fn line_text(job: &mut LayoutJob, source: &str, answer: Option<&str>, location: &Location) {
    highlighted(job, source, MUTED);
    if let Some(answer) = answer {
        append(job, "  →  ", DIM);
        highlighted(job, answer, INK);
    }
    append(job, &format!("  ·  {location}"), DIM);
}

fn message_text(kind: &ActivityKind) -> LayoutJob {
    let mut job = LayoutJob::default();
    match kind {
        ActivityKind::Translation(line) => {
            let before = match &line.result {
                TranslationResult::QualityEdited { before }
                | TranslationResult::Improved { before, .. } => before,
                _ => &line.source,
            };
            line_text(
                &mut job,
                before,
                line.translation.as_deref(),
                &line.location,
            );
            let (result, color) = match &line.result {
                TranslationResult::Accepted => ("✓".into(), GREEN),
                TranslationResult::QualityEdited { .. } => {
                    (i18n::tr("activity-result-quality-edited"), GREEN)
                }
                TranslationResult::Improved { reason, .. } => (
                    i18n::tr_args(
                        "activity-result-improved",
                        &[("reason", reason.as_str().into())],
                    ),
                    GREEN,
                ),
                TranslationResult::FixedOnRetry => {
                    (i18n::tr("activity-result-fixed-on-retry"), GREEN)
                }
                TranslationResult::KeptUnchanged { reason } => (
                    i18n::tr_args(
                        "activity-result-kept-unchanged",
                        &[("reason", reason.as_str().into())],
                    ),
                    YELLOW,
                ),
                TranslationResult::Partial => (i18n::tr("activity-result-partial"), YELLOW),
                TranslationResult::Refused => (i18n::tr("activity-result-refused"), YELLOW),
                TranslationResult::Failed { reason } => (
                    i18n::tr_args(
                        "activity-result-failed",
                        &[("reason", reason.as_str().into())],
                    ),
                    RED,
                ),
            };
            append(&mut job, "  ·  ", DIM);
            append(&mut job, &result, color);
        }
        ActivityKind::Problem(problem) if problem.line.is_some() => {
            if let Some(line) = &problem.line {
                line_text(
                    &mut job,
                    &line.source,
                    line.answer.as_deref(),
                    &line.location,
                );
            }
            append(&mut job, "  ·  ", DIM);
            highlighted(&mut job, &problem.detail, RED);
            if !problem.next.is_empty() {
                append(&mut job, &format!(" · {}", problem.next), DIM);
            }
        }
        ActivityKind::Problem(problem) if problem.next.is_empty() => {
            append(&mut job, &problem.detail, INK);
        }
        _ => append(&mut job, &kind.to_string(), INK),
    }
    job
}
