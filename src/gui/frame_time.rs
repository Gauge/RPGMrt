//! How long each frame of the window takes, for the debug log.
//!
//! The window only answers input between frames, so a slow frame is a window
//! that does not respond. With `RPGMRT_DEBUG` set, the frame times of each
//! stretch go to the debug log as p50, p99 and max, and a frame slower than
//! [`SLOW`] is logged on its own.

use std::time::{Duration, Instant};

/// How often the summary is written.
const EVERY: Duration = Duration::from_secs(30);
/// A frame this slow is logged as it happens.
const SLOW: Duration = Duration::from_millis(250);

pub(super) struct FrameTimes {
    enabled: bool,
    since: Instant,
    frames: Vec<Duration>,
}

impl Default for FrameTimes {
    fn default() -> Self {
        Self {
            enabled: std::env::var_os("RPGMRT_DEBUG").is_some(),
            since: Instant::now(),
            frames: Vec::new(),
        }
    }
}

/// p50, p99 and max of some frame times, in milliseconds.
pub(super) fn percentiles(frames: &mut [Duration]) -> Option<(f64, f64, f64)> {
    if frames.is_empty() {
        return None;
    }
    frames.sort_unstable();
    let at = |q: f64| {
        let index = ((frames.len() - 1) as f64 * q).round() as usize;
        frames[index].as_secs_f64() * 1000.0
    };
    Some((at(0.5), at(0.99), at(1.0)))
}

impl FrameTimes {
    pub(super) fn record(&mut self, took: Duration) {
        if !self.enabled {
            return;
        }
        if took >= SLOW {
            crate::telemetry::log_debug(&format!(
                "ui: slow frame {:.0} ms",
                took.as_secs_f64() * 1000.0
            ));
        }
        self.frames.push(took);
        if self.since.elapsed() < EVERY {
            return;
        }
        if let Some((p50, p99, max)) = percentiles(&mut self.frames) {
            crate::telemetry::log_debug(&format!(
                "ui: {} frames in {:.0} s · p50 {p50:.1} ms · p99 {p99:.1} ms · max {max:.1} ms",
                self.frames.len(),
                self.since.elapsed().as_secs_f64()
            ));
        }
        self.frames.clear();
        self.since = Instant::now();
    }
}
