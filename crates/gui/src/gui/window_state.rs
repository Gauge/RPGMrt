//! The saved window position and size (eframe's `window` entry in
//! `app.ron`). Windows reports a minimized window at (-32000, -32000) with a
//! size of 0×0, and eframe saves that as it is; every later start then opens
//! a window a few pixels wide. The entry is checked before eframe
//! reads it, and a minimized or implausible one is never written.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

/// eframe's key for the window entry.
const KEY: &str = "window";

/// The smallest window the app is laid out for; the viewport's minimum.
pub(super) const MIN_SIZE: egui::Vec2 = egui::vec2(1280.0, 800.0);

/// Windows' position for a minimized window.
const MINIMIZED_POSITION: f32 = -32000.0;

/// The fields of `egui_winit::WindowSettings`, which keeps them private.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Geometry {
    inner_position_pixels: Option<egui::Pos2>,
    outer_position_pixels: Option<egui::Pos2>,
    fullscreen: bool,
    maximized: bool,
    inner_size_points: Option<egui::Vec2>,
}

impl Geometry {
    fn parse(text: &str) -> Option<Self> {
        ron::from_str(text).ok()
    }

    fn text(&self) -> String {
        ron::to_string(self).expect("window geometry serializes")
    }

    /// Whether this is a window that was on screen: a real size, and not
    /// Windows' minimized position.
    fn plausible(&self) -> bool {
        let size_ok = self
            .inner_size_points
            .is_some_and(|size| size.is_finite() && size.x >= 64.0 && size.y >= 64.0);
        let position_ok = [self.inner_position_pixels, self.outer_position_pixels]
            .into_iter()
            .flatten()
            .all(on_a_desktop);
        size_ok && position_ok
    }

    /// The geometry to restore: at least the minimum size, and only a
    /// position that can be on a monitor. eframe moves a position onto the
    /// monitors on Windows; Linux doesn't restore positions at all, so the
    /// window manager places the window on a visible monitor (Wayland
    /// ignores positions anyway). `None` opens the default window.
    fn restorable(mut self, keep_position: bool) -> Option<Self> {
        let size = self.inner_size_points?;
        if !size.is_finite() || size.x < 1.0 || size.y < 1.0 {
            return None;
        }
        self.inner_size_points = Some(size.max(MIN_SIZE));
        let positions = [self.inner_position_pixels, self.outer_position_pixels];
        if !keep_position || !positions.into_iter().flatten().all(on_a_desktop) {
            self.inner_position_pixels = None;
            self.outer_position_pixels = None;
        }
        Some(self)
    }
}

/// A position some monitor arrangement can show; not Windows' minimized
/// position or a number no desktop reaches.
fn on_a_desktop(position: egui::Pos2) -> bool {
    const LIMIT: f32 = 30000.0;
    position.is_finite()
        && position.x > MINIMIZED_POSITION + 1000.0
        && position.y > MINIMIZED_POSITION + 1000.0
        && position.x < LIMIT
        && position.y < LIMIT
}

fn restorable_text(text: &str) -> Option<String> {
    Geometry::parse(text)?
        .restorable(cfg!(windows))
        .map(|geometry| geometry.text())
}

/// Check the saved window in eframe's `app.ron` before eframe reads it.
/// A file that can't be read or parsed is left to eframe.
#[allow(
    clippy::disallowed_methods,
    reason = "Window persistence repair runs before eframe starts"
)]
pub(super) fn sanitize_file(path: &Path) {
    let Ok(text) = std::fs::read_to_string(path) else {
        return;
    };
    let Ok(mut entries) = ron::from_str::<HashMap<String, String>>(&text) else {
        return;
    };
    let Some(saved) = entries.get(KEY) else {
        return;
    };
    let restored = restorable_text(saved);
    if restored.as_ref() == Some(saved) {
        return;
    }
    match restored {
        Some(geometry) => entries.insert(KEY.to_owned(), geometry),
        None => entries.remove(KEY),
    };
    if let Ok(text) = ron::ser::to_string_pretty(&entries, ron::ser::PrettyConfig::default()) {
        if let Err(error) = crate::config::atomic_write(path, text.as_bytes()) {
            eprintln!("Could not reset the saved window size: {error:#}");
        }
    }
}

/// Keeps the last window geometry worth saving, so a save made while the
/// window is minimized writes that instead.
#[derive(Default)]
pub(super) struct Tracker {
    minimized: bool,
    last_good: Option<String>,
}

impl Tracker {
    /// Take the geometry this start restored as the fallback.
    pub(super) fn start(&mut self, storage: Option<&dyn eframe::Storage>) {
        self.last_good = storage
            .and_then(|storage| storage.get_string(KEY))
            .filter(|text| Geometry::parse(text).is_some_and(|geometry| geometry.plausible()));
    }

    pub(super) fn observe(&mut self, ctx: &egui::Context) {
        self.minimized = ctx.input(|input| input.viewport().minimized.unwrap_or(false));
    }

    /// Called after eframe has written the current geometry.
    pub(super) fn save(&mut self, storage: &mut dyn eframe::Storage) {
        let current = storage.get_string(KEY);
        if let Some(text) = self.replacement(current) {
            storage.set_string(KEY, text);
        }
    }

    /// What to write instead of `current`, if anything.
    fn replacement(&mut self, current: Option<String>) -> Option<String> {
        let current = current?;
        let good = !self.minimized
            && Geometry::parse(&current).is_some_and(|geometry| geometry.plausible());
        if good {
            self.last_good = Some(current);
            None
        } else {
            // No good geometry this run or the last: the default next time.
            Some(
                self.last_good
                    .clone()
                    .unwrap_or_else(|| Geometry::default().text()),
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn minimized() -> Geometry {
        Geometry {
            inner_position_pixels: Some(egui::pos2(-32000.0, -32000.0)),
            outer_position_pixels: Some(egui::pos2(-32000.0, -32000.0)),
            inner_size_points: Some(egui::Vec2::ZERO),
            ..Geometry::default()
        }
    }

    fn normal() -> Geometry {
        Geometry {
            inner_position_pixels: Some(egui::pos2(108.0, 131.0)),
            outer_position_pixels: Some(egui::pos2(100.0, 100.0)),
            inner_size_points: Some(egui::vec2(1400.0, 900.0)),
            ..Geometry::default()
        }
    }

    /// A saved file in eframe's own format, with the minimized entry.
    #[test]
    fn a_minimized_save_opens_the_default_window() {
        assert_eq!(minimized().restorable(true), None);
        let dir = std::env::temp_dir().join(format!("rpgt-window-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("app.ron");
        let entries = HashMap::from([
            (KEY.to_owned(), minimized().text()),
            ("egui".to_owned(), "(kept)".to_owned()),
        ]);
        std::fs::write(&path, ron::to_string(&entries).unwrap()).unwrap();
        sanitize_file(&path);
        let entries: HashMap<String, String> =
            ron::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert!(!entries.contains_key(KEY));
        assert_eq!(entries["egui"], "(kept)");
        // A good entry is left as eframe wrote it.
        let entries = HashMap::from([(KEY.to_owned(), restorable_text(&normal().text()).unwrap())]);
        let text = ron::to_string(&entries).unwrap();
        std::fs::write(&path, &text).unwrap();
        sanitize_file(&path);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_small_window_grows_to_the_minimum_and_a_lost_position_is_dropped() {
        let small = Geometry {
            inner_size_points: Some(egui::vec2(64.0, 90.0)),
            ..normal()
        };
        let restored = small.restorable(true).unwrap();
        assert_eq!(restored.inner_size_points, Some(MIN_SIZE));
        assert_eq!(
            restored.outer_position_pixels,
            normal().outer_position_pixels
        );
        let lost = Geometry {
            outer_position_pixels: Some(egui::pos2(-32000.0, 100.0)),
            ..normal()
        };
        let restored = lost.restorable(true).unwrap();
        assert_eq!(restored.inner_size_points, normal().inner_size_points);
        assert_eq!(restored.outer_position_pixels, None);
        assert_eq!(restored.inner_position_pixels, None);
        // Linux: the size is kept, the window manager places the window.
        let restored = normal().restorable(false).unwrap();
        assert_eq!(restored.inner_size_points, normal().inner_size_points);
        assert_eq!(restored.outer_position_pixels, None);
    }

    #[test]
    fn a_minimized_window_is_never_saved() {
        let mut tracker = Tracker::default();
        // Minimized before any good save: the default is written.
        assert_eq!(
            tracker.replacement(Some(minimized().text())),
            Some(Geometry::default().text())
        );
        assert_eq!(tracker.replacement(Some(normal().text())), None);
        assert_eq!(
            tracker.replacement(Some(minimized().text())),
            Some(normal().text())
        );
        // A minimized window isn't saved even when its geometry looks
        // normal, as it may on Linux.
        let moved = Geometry {
            outer_position_pixels: Some(egui::pos2(400.0, 300.0)),
            ..normal()
        };
        tracker.minimized = true;
        assert_eq!(
            tracker.replacement(Some(moved.text())),
            Some(normal().text())
        );
        tracker.minimized = false;
        assert_eq!(tracker.replacement(Some(moved.text())), None);
        assert_eq!(tracker.last_good, Some(moved.text()));
    }
}
