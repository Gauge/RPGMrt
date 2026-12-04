use super::*;

type Loaded = Result<(SessionLog, Option<&'static str>), String>;
type Listed = Result<(Vec<crate::activity::SavedSession>, Option<&'static str>), String>;

#[derive(Default)]
pub(in crate::gui) struct History {
    dir: Option<PathBuf>,
    sessions: Vec<crate::activity::SavedSession>,
    listing: Option<mpsc::Receiver<Listed>>,
    refresh: bool,
    list_notice: Option<String>,
    selected: Option<String>,
    loading: Option<mpsc::Receiver<Loaded>>,
    log: Option<SessionLog>,
    load_notice: Option<String>,
    deleting: Option<mpsc::Receiver<Result<(), String>>>,
    pub(in crate::gui) delete_notice: Option<Result<(), String>>,
}

fn background<T: Send + 'static>(
    ctx: &egui::Context,
    run: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> mpsc::Receiver<Result<T, String>> {
    let (tx, rx) = mpsc::channel();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        // Choosing another session can abandon this result.
        let _ = tx.send(run());
        ctx.request_repaint();
    });
    rx
}

fn receive<T>(
    receiver: &mut Option<mpsc::Receiver<Result<T, String>>>,
) -> Option<Result<T, String>> {
    let result = match receiver.as_ref()?.try_recv() {
        Ok(result) => result,
        Err(mpsc::TryRecvError::Empty) => return None,
        Err(mpsc::TryRecvError::Disconnected) => {
            Err("The Activity worker stopped unexpectedly.".into())
        }
    };
    *receiver = None;
    Some(result)
}

impl History {
    pub(super) fn set_dir(&mut self, dir: impl FnOnce() -> PathBuf) {
        self.dir.get_or_insert_with(dir);
    }

    pub(super) fn request_list(&mut self) {
        self.refresh = true;
    }

    pub(super) fn update(&mut self, ctx: &egui::Context) {
        if self.refresh && self.listing.is_none() {
            self.refresh = false;
            if let Some(dir) = self.dir.clone() {
                self.listing = Some(background(ctx, move || {
                    let mut warnings = crate::activity::Warnings::default();
                    crate::activity::Store::new(&dir)
                        .list(&mut warnings)
                        .map(|sessions| (sessions, warnings.message()))
                        .map_err(|error| format!("Could not list saved Activity: {error:#}"))
                }));
            }
        }
        if let Some(result) = receive(&mut self.listing) {
            match result {
                Ok((sessions, warning)) => {
                    self.sessions = sessions;
                    self.list_notice = warning.map(str::to_owned);
                }
                Err(error) => self.list_notice = Some(error),
            }
        }
        if let Some(result) = receive(&mut self.loading) {
            self.finish_load(result);
        }
    }

    fn finish_load(&mut self, result: Loaded) {
        match result {
            Ok((log, warning)) => {
                self.log = Some(log);
                self.load_notice = warning.map(str::to_owned);
            }
            Err(error) => self.load_notice = Some(error),
        }
    }

    #[cfg(test)]
    pub(super) fn wait_for_load(&mut self) {
        let result = self
            .loading
            .take()
            .expect("a saved session load was started")
            .recv()
            .expect("the saved session worker sent a result");
        self.finish_load(result);
        assert!(self.log.is_some(), "{:?}", self.load_notice);
    }

    pub(super) fn picker(&mut self, ui: &mut egui::Ui) -> bool {
        let label = match &self.selected {
            None => "This session".into(),
            Some(id) => self
                .sessions
                .iter()
                .find(|session| &session.id == id)
                .map_or_else(|| id.clone(), crate::activity::SavedSession::label),
        };
        let mut selected = self.selected.clone();
        ui.spacing_mut().interact_size.y = TOUCH;
        egui::ComboBox::from_id_salt("activity_session")
            .width(370.0)
            .truncate()
            .selected_text(label)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut selected, None, "This session");
                for session in &self.sessions {
                    ui.selectable_value(&mut selected, Some(session.id.clone()), session.label())
                        .on_hover_text(session.label());
                }
                if self.listing.is_some() {
                    ui.label("Finding saved sessions…");
                }
            });
        if selected != self.selected {
            self.select(selected, ui.ctx());
            return true;
        }
        false
    }

    pub(super) fn select(&mut self, selected: Option<String>, ctx: &egui::Context) {
        self.selected = selected;
        self.log = None;
        self.loading = None;
        self.load_notice = None;
        if let (Some(id), Some(dir)) = (self.selected.clone(), self.dir.clone()) {
            self.loading = Some(background(ctx, move || {
                let mut events = Vec::new();
                let mut warnings = crate::activity::Warnings::default();
                crate::activity::Store::new(&dir)
                    .read_events(&id, &mut warnings, |event| {
                        events.push(event);
                        Ok(())
                    })
                    .map_err(|error| format!("Could not open saved Activity: {error:#}"))?;
                Ok((
                    Arc::new(ActivityLog::from_events(events)),
                    warnings.message(),
                ))
            }));
        }
    }

    pub(super) fn selected(&self) -> bool {
        self.selected.is_some()
    }

    pub(super) fn log(&self) -> Option<SessionLog> {
        self.log.clone()
    }

    pub(super) fn unavailable(&self) -> Option<&'static str> {
        if self.loading.is_some() {
            Some("Wait for the saved session to load.")
        } else if self.selected() && self.log.is_none() {
            Some("Choose a session that can be opened.")
        } else {
            None
        }
    }

    pub(super) fn show_notice(&self, ui: &mut egui::Ui) {
        let loading = self.loading.is_some().then_some("Loading saved Activity…");
        let notice = loading
            .or(self.load_notice.as_deref())
            .or(self.list_notice.as_deref());
        if let Some(notice) = notice {
            inset(ui, 4, |ui| {
                ui.label(small(notice));
            });
        }
    }

    pub(in crate::gui) fn deleting(&self) -> bool {
        self.deleting.is_some()
    }

    pub(in crate::gui) fn delete(&mut self) {
        self.delete_notice = None;
        match crate::activity::session()
            .ok_or_else(|| anyhow::anyhow!("The Activity session is unavailable."))
            .and_then(|log| log.delete_saved())
        {
            Ok(receiver) => self.deleting = Some(receiver),
            Err(error) => self.delete_notice = Some(Err(format!("{error:#}"))),
        }
    }

    pub(super) fn poll_delete(&mut self, ctx: &egui::Context) -> bool {
        if self.deleting() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        let Some(result) = receive(&mut self.deleting) else {
            return false;
        };
        let deleted = result.is_ok();
        self.delete_notice = Some(result);
        if deleted {
            self.listing = None;
            self.sessions.clear();
            self.list_notice = None;
            self.request_list();
            if self.selected() {
                self.select(None, ctx);
                return true;
            }
        }
        false
    }
}
