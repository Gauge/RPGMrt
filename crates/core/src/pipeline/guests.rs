//! Translate keeps the translator for minutes. Between its batches it lends
//! it to a running game, whose player is waiting for a few lines.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

const POLL: Duration = Duration::from_millis(20);

/// Shared by the jobs that use one translator.
#[derive(Default)]
pub struct Guests(Mutex<State>);

#[derive(Default)]
struct State {
    waiting: usize,
    open: bool,
    busy: bool,
    progress: Option<Arc<super::ProgressInner>>,
    finished: Tally,
}

#[derive(Clone, Copy, Default)]
pub(super) struct Tally {
    pub(super) done: usize,
    pub(super) failed: usize,
}

pub(super) struct Progress {
    pub(super) finished: Tally,
    pub(super) active: Option<(super::Sections, usize)>,
}

impl Guests {
    pub(super) fn progress(&self) -> Option<Progress> {
        let (finished, live) = {
            let state = self.0.lock().ok()?;
            (state.finished, state.progress.clone())
        };
        let active = live.and_then(|p| {
            let sections = p.sections.lock().ok()?.clone();
            Some((
                sections,
                p.failed.load(std::sync::atomic::Ordering::Relaxed),
            ))
        });
        Some(Progress { finished, active })
    }

    pub(super) fn completed(&self) -> Tally {
        self.state().finished
    }
    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn waiting(&self) -> bool {
        self.state().waiting > 0
    }

    /// Lets guests in until `close`.
    pub(super) fn open(&self) {
        self.state().open = true;
    }

    /// Lets nobody else in, and waits for the one who is.
    pub(super) fn close(&self) {
        self.state().open = false;
        while self.state().busy {
            std::thread::sleep(POLL);
        }
    }

    /// Lets in everyone who is waiting.
    pub(super) fn serve(&self, cancelled: impl Fn() -> bool) {
        self.open();
        while self.waiting() && !cancelled() {
            std::thread::sleep(POLL);
        }
        self.close();
    }

    pub(crate) fn enter(self: &Arc<Self>) -> Guest {
        self.state().waiting += 1;
        Guest {
            guests: self.clone(),
            served: false,
        }
    }
}

/// Waits, or uses the translator, until it is dropped.
pub(crate) struct Guest {
    guests: Arc<Guests>,
    served: bool,
}

impl Guest {
    pub(crate) fn track(&self, ctl: &super::Ctl) {
        if self.served {
            self.guests.state().progress = Some(ctl.progress.clone());
        }
    }
    /// Whether the translator is this guest's now.
    pub fn served(&mut self) -> bool {
        let mut state = self.guests.state();
        if !self.served && state.open && !state.busy {
            state.busy = true;
            self.served = true;
        }
        self.served
    }
}

impl Drop for Guest {
    fn drop(&mut self) {
        let mut state = self.guests.state();
        state.waiting -= 1;
        if self.served {
            state.busy = false;
            if let Some(held) = state.progress.take() {
                let done = held.sections.lock().ok().and_then(|sections| {
                    sections
                        .progress
                        .iter()
                        .find(|p| p.section == super::Section::OnScreen)
                        .map(|row| row.done)
                });
                if let Some(done) = done {
                    state.finished.done += done;
                    state.finished.failed += held.failed.load(std::sync::atomic::Ordering::Relaxed);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guest_progress_is_current_then_kept_in_the_host_snapshot() {
        use super::super::{Ctl, Section::OnScreen, Sections};

        let guests = Arc::new(Guests::default());
        let host = Ctl {
            guests: Some(guests.clone()),
            ..Ctl::default()
        };
        assert!(host.snapshot().sections.progress.is_empty());
        let ctl = Ctl::default();
        let mut live = Sections::with_sections([OnScreen]);
        live.count(OnScreen).total = 3;
        live.work(OnScreen, None, None);
        *ctl.progress.sections.lock().unwrap() = live;
        let mut guest = guests.enter();
        guests.open();
        assert!(guest.served());
        guest.track(&ctl);
        let active = host.snapshot().sections;
        assert_eq!(active.current.unwrap().section, OnScreen);
        assert_eq!(active.progress[0].total, 3);
        ctl.progress.sections.lock().unwrap().count(OnScreen).done = 3;
        ctl.bump(1, 2, 1);
        drop(guest);
        let snapshot = host.snapshot();
        assert_eq!(snapshot.failed, 1);
        let finished = snapshot.sections;
        assert!(finished.current.is_none());
        assert_eq!(finished.progress[0].done, 3);
        assert_eq!(finished.progress[0].total, 3);
    }

    #[test]
    fn guests_are_served_one_at_a_time_while_the_translator_is_lent() {
        let guests = Arc::new(Guests::default());
        let (mut first, mut second) = (guests.enter(), guests.enter());
        assert!(!first.served(), "not lent yet");
        guests.open();
        assert!(first.served() && !second.served());
        drop(first);
        assert!(second.served());
        let host = guests.clone();
        let closing = std::thread::spawn(move || host.close());
        std::thread::sleep(POLL * 2);
        assert!(!closing.is_finished(), "it waits for the guest");
        drop(second);
        closing.join().unwrap();
        assert!(!guests.enter().served());
    }
}
