use crate::pipeline::Snapshot;
use std::collections::VecDeque;
use std::time::{Duration, Instant};

const WINDOW: Duration = Duration::from_secs(90);
const MIN_SPAN: Duration = Duration::from_secs(20);
const MIN_BATCHES: usize = 3;

#[derive(Clone, Copy)]
struct Sample {
    time: Instant,
    batches: usize,
    lines: usize,
    processed: usize,
}

#[derive(Default)]
pub(super) struct RunProgress {
    samples: VecDeque<Sample>,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Estimate {
    pub(super) lines_per_minute: usize,
}

/// Translate is asking batches: the data, or the lookahead pass's plugin text.
pub(super) fn is_batch(snapshot: &Snapshot) -> bool {
    (snapshot.stage.starts_with("batch ") || is_lookahead(snapshot)) && snapshot.total > 0
}

/// "Preparing plugin text N / M", which the job line shows as it is.
pub(super) fn is_lookahead(snapshot: &Snapshot) -> bool {
    snapshot.stage.starts_with(crate::pipeline::LOOKAHEAD_STAGE)
}

impl RunProgress {
    pub(super) fn observe(&mut self, now: Instant, snapshot: &Snapshot) {
        if snapshot.stage.starts_with("Switching") {
            return;
        }
        if !is_batch(snapshot) {
            self.samples.clear();
            return;
        }
        if let Some(last) = self.samples.back_mut() {
            if snapshot.done < last.batches {
                self.samples.clear();
            } else if snapshot.done == last.batches {
                // The worker publishes completed batches before the line count.
                last.lines = last.lines.max(snapshot.translated);
                last.processed = last.processed.max(snapshot.processed);
                return;
            }
        }

        self.samples.push_back(Sample {
            time: now,
            batches: snapshot.done,
            lines: snapshot.translated,
            processed: snapshot.processed,
        });
        // Keep the sample immediately before the cutoff so a slow batch still
        // contributes its elapsed time to the window.
        while self
            .samples
            .get(1)
            .is_some_and(|sample| now.duration_since(sample.time) >= WINDOW)
        {
            self.samples.pop_front();
        }
    }

    pub(super) fn estimate(&self, now: Instant, snapshot: &Snapshot) -> Option<Estimate> {
        let first = self.samples.front()?;
        let last = self.samples.back()?;
        let remaining = snapshot.total.checked_sub(last.batches)?;
        let span = now.duration_since(first.time);
        let completed = last.batches.checked_sub(first.batches)?;
        if completed < MIN_BATCHES
            || span < MIN_SPAN
            || now.duration_since(last.time) >= WINDOW
            || remaining == 0
            || !(is_batch(snapshot) || snapshot.stage.starts_with("Switching"))
        {
            return None;
        }

        // Ignore samples with no processed or remaining lines.
        let remaining_lines = snapshot.pending.checked_sub(last.processed)?;
        let processed = last.processed.checked_sub(first.processed)?;
        if processed == 0 || remaining_lines == 0 {
            return None;
        }
        let elapsed_minutes = span.as_secs_f64() / 60.0;
        Some(Estimate {
            lines_per_minute: (last.lines.saturating_sub(first.lines) as f64 / elapsed_minutes)
                .round() as usize,
        })
    }

    /// Seed a steady measured speed for tests and developer screenshot scenes.
    #[cfg(any(test, debug_assertions))]
    pub(super) fn preview(lines_per_minute: usize, batches: usize) -> Self {
        let now = Instant::now();
        let mut samples = VecDeque::new();
        samples.push_back(Sample {
            time: now - Duration::from_secs(60),
            batches: 0,
            lines: 0,
            processed: 0,
        });
        samples.push_back(Sample {
            time: now,
            batches: batches.max(MIN_BATCHES + 1),
            lines: lines_per_minute,
            processed: lines_per_minute,
        });
        Self { samples }
    }
}
