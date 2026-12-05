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

fn receive_raw<T>(
    receiver: &mut Option<mpsc::Receiver<Result<T, String>>>,
) -> Option<Result<T, Option<String>>> {
    let result = match receiver.as_ref()?.try_recv() {
        Ok(Ok(value)) => Ok(value),
        Ok(Err(error)) => Err(Some(error)),
        Err(mpsc::TryRecvError::Empty) => return None,
        Err(mpsc::TryRecvError::Disconnected) => Err(None),
    };
    *receiver = None;
    Some(result)
}

fn receive<T>(
    receiver: &mut Option<mpsc::Receiver<Result<T, String>>>,
) -> Option<Result<T, String>> {
    receive_raw(receiver).map(|result| {
        result.map_err(|err| err.unwrap_or_else(|| i18n::tr("activity-history-worker-stopped")))
    })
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
                        .map_err(|error| format!("{error:#}"))
                }));
            }
        }
        if let Some(result) = receive_raw(&mut self.listing) {
            match result {
                Ok((sessions, warning)) => {
                    self.sessions = sessions;
                    self.list_notice = warning.map(translate_warning);
                }
                Err(Some(error)) => {
                    self.list_notice = Some(i18n::tr_args(
                        "activity-history-list-failed",
                        &[("error", error.into())],
                    ));
                }
                Err(None) => {
                    self.list_notice = Some(i18n::tr("activity-history-worker-stopped"));
                }
            }
        }
        if let Some(result) = receive_raw(&mut self.loading) {
            self.finish_load(result);
        }
    }

    fn finish_load(&mut self, result: Result<(SessionLog, Option<&'static str>), Option<String>>) {
        match result {
            Ok((log, warning)) => {
                self.log = Some(log);
                self.load_notice = warning.map(translate_warning);
            }
            Err(Some(error)) => {
                self.load_notice = Some(i18n::tr_args(
                    "activity-history-open-failed",
                    &[("error", error.into())],
                ));
            }
            Err(None) => {
                self.load_notice = Some(i18n::tr("activity-history-worker-stopped"));
            }
        }
    }

    #[cfg(test)]
    pub(super) fn wait_for_load(&mut self) {
        let result = self
            .loading
            .take()
            .expect("a saved session load was started")
            .recv()
            .expect("the saved session worker sent a result")
            .map_err(Some);
        self.finish_load(result);
        assert!(self.log.is_some(), "{:?}", self.load_notice);
    }

    pub(super) fn picker(&mut self, ui: &mut egui::Ui) -> bool {
        let this_session = i18n::tr("activity-history-this-session");
        let label = match &self.selected {
            None => this_session.clone(),
            Some(id) => self
                .sessions
                .iter()
                .find(|session| &session.id == id)
                .map_or_else(|| id.clone(), session_label),
        };
        let mut selected = self.selected.clone();
        ui.spacing_mut().interact_size.y = TOUCH;
        egui::ComboBox::from_id_salt("activity_session")
            .width(370.0)
            .truncate()
            .selected_text(label)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut selected, None, this_session);
                for session in &self.sessions {
                    let text = session_label(session);
                    ui.selectable_value(&mut selected, Some(session.id.clone()), text.clone())
                        .on_hover_text(text);
                }
                if self.listing.is_some() {
                    ui.label(i18n::tr("activity-history-finding"));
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
                    .map_err(|error| format!("{error:#}"))?;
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

    pub(super) fn unavailable(&self) -> Option<String> {
        if self.loading.is_some() {
            Some(i18n::tr("activity-history-wait-load"))
        } else if self.selected() && self.log.is_none() {
            Some(i18n::tr("activity-history-choose-openable"))
        } else {
            None
        }
    }

    pub(super) fn show_notice(&self, ui: &mut egui::Ui) {
        let loading = self
            .loading
            .is_some()
            .then(|| i18n::tr("activity-history-loading"));
        let notice = loading
            .as_deref()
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
            .ok_or_else(|| anyhow::anyhow!(i18n::tr("activity-history-session-unavailable")))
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

fn translate_warning(message: &'static str) -> String {
    match message {
        "Skipped saved Activity with an unsupported version or damaged records." => {
            i18n::tr("activity-history-warning-both")
        }
        "Skipped saved Activity with an unsupported version." => {
            i18n::tr("activity-history-warning-version")
        }
        "Skipped damaged records in saved Activity." => {
            i18n::tr("activity-history-warning-damaged")
        }
        other => other.to_owned(),
    }
}

fn session_label(session: &crate::activity::SavedSession) -> String {
    let date = chrono::DateTime::from_timestamp_millis(session.started_at)
        .map(|date| {
            date.with_timezone(&chrono::Local)
                .format("%Y-%m-%d %H:%M:%S")
                .to_string()
        })
        .unwrap_or_else(|| session.started_at.to_string());
    let games = session
        .games
        .iter()
        .map(|game| game.title.as_str())
        .collect::<Vec<_>>();
    match (session.clean, games.is_empty()) {
        (true, true) => date,
        (true, false) => format!("{date} · {}", games.join(", ")),
        (false, true) => {
            i18n::tr_args("activity-history-session-unclean", &[("date", date.into())])
        }
        (false, false) => i18n::tr_args(
            "activity-history-session-games-unclean",
            &[("date", date.into()), ("games", games.join(", ").into())],
        ),
    }
}
