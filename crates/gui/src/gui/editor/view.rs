use std::{
    collections::HashMap,
    sync::mpsc::{self, Receiver, TryRecvError},
    time::{Duration, Instant},
};

mod characters;
mod render;

use super::{
    chips::DraftText,
    model::{manual, EditTarget, EditorModel, Filtered, Query},
};
use crate::{
    cache::{EditSnapshot, Entry, Pass, Provenance},
    codes::EscapeBoundaries,
    gui::{self, App},
    improve, pipeline,
};
use render::Checks;

const DEBOUNCE: Duration = Duration::from_millis(400);

type Task<T> = Receiver<Result<T, String>>;

fn task<T: Send + 'static>(
    ctx: &egui::Context,
    work: impl FnOnce() -> anyhow::Result<T> + Send + 'static,
) -> Task<T> {
    let (tx, rx) = mpsc::channel();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        // The receiver can go away when the editor closes while loading.
        let _ = tx.send(work().map_err(|error| format!("{error:#}")));
        ctx.request_repaint();
    });
    rx
}

fn poll<T>(receiver: &Task<T>) -> Option<Result<T, String>> {
    match receiver.try_recv() {
        Ok(result) => Some(result),
        Err(TryRecvError::Empty) => None,
        Err(TryRecvError::Disconnected) => {
            Some(Err("The editor worker stopped unexpectedly.".into()))
        }
    }
}

pub(in crate::gui) struct Editor {
    path: std::path::PathBuf,
    title: String,
    source: String,
    target: String,
    loading: Option<Task<EditorModel>>,
    pub(super) model: Option<EditorModel>,
    pub(super) query: Query,
    rendered_query: Query,
    filtered: Option<Filtered>,
    filtering: Option<Filtered>,
    pub(super) selected: Option<usize>,
    pub(super) draft: Option<Draft>,
    pub(super) choose_scope: Option<Scope>,
    scopes: HashMap<usize, bool>,
    undo: UndoHistory,
    saving: Option<Task<Change>>,
    improving: Option<(usize, Task<improve::ResultLine>, String)>,
    suggested: Option<(usize, improve::Suggestion)>,
    improve_note: Option<(usize, String)>,
    error: Option<String>,
    /// The last save failed and nothing has been typed since. Other errors,
    /// such as Improve's, never hold back a draft.
    save_failed: bool,
    characters: characters::Characters,
    leave: Option<Leave>,
    reselect: bool,
}

pub(super) struct Draft {
    pub(super) text: DraftText,
    last_saved: String,
    changed: Instant,
    focused: bool,
    checked: Option<(String, Checks)>,
    pub(super) pin_in_filter: bool,
}

impl Draft {
    pub(super) fn new(boundaries: &EscapeBoundaries, source: &str, text: &str) -> Self {
        Self {
            text: DraftText::new(boundaries, source, text),
            last_saved: text.into(),
            changed: Instant::now(),
            focused: true,
            checked: None,
            pin_in_filter: false,
        }
    }

    fn dirty(&self) -> bool {
        self.text.text() != self.last_saved
    }
}

#[derive(Default)]
pub(in crate::gui) struct UndoHistory(HashMap<String, Vec<Change>>);

#[derive(Clone)]
struct Change {
    index: usize,
    local: bool,
    before: EditSnapshot,
    after: EditSnapshot,
    undo: bool,
}

#[derive(Clone, Copy)]
pub(super) enum Scope {
    Edit,
    Keep,
}

#[derive(Clone, Copy)]
enum Leave {
    Back,
    Select(usize),
    Close,
}

impl Editor {
    pub(in crate::gui) fn start(
        ctx: &egui::Context,
        entry: &gui::Entry,
        source: String,
        target: String,
        cfg: crate::config::Settings,
        positions: Option<std::sync::Arc<super::Sources>>,
        undo: UndoHistory,
    ) -> Self {
        let mut editor = Self::new(entry.path.clone(), entry.name.clone(), source, target);
        editor.undo = undo;
        let (path, source, target) = (
            editor.path.clone(),
            editor.source.clone(),
            editor.target.clone(),
        );
        editor.loading = Some(task(ctx, move || {
            let game = crate::detect::Game::detect(
                path.to_str()
                    .ok_or_else(|| anyhow::anyhow!("Invalid game path"))?,
            )?;
            match positions {
                Some(positions) => EditorModel::from_scan(&game, source, target, &positions),
                None => EditorModel::open(&game, &cfg, source, target),
            }
        }));
        editor
    }

    pub(super) fn new(
        path: std::path::PathBuf,
        title: String,
        source: String,
        target: String,
    ) -> Self {
        Self {
            path,
            title,
            source,
            target,
            loading: None,
            model: None,
            query: Query::default(),
            rendered_query: Query::default(),
            filtered: None,
            filtering: None,
            selected: None,
            draft: None,
            choose_scope: None,
            scopes: HashMap::new(),
            undo: UndoHistory::default(),
            saving: None,
            improving: None,
            suggested: None,
            improve_note: None,
            error: None,
            save_failed: false,
            characters: Default::default(),
            leave: None,
            reselect: true,
        }
    }

    #[cfg(all(debug_assertions, not(test)))]
    pub(super) fn preview_suggestion(&mut self, index: usize, model: &str) {
        self.suggested = Some((
            index,
            improve::Suggestion {
                entry: Entry::new(
                    "No entry beyond this point.",
                    Provenance::new(Pass::Improved, Some(model), false),
                ),
                reason: "The sign’s Japanese means “keep out”.".into(),
            },
        ));
    }

    #[cfg(all(debug_assertions, not(test)))]
    pub(super) fn preview_edit(&mut self, index: usize, text: &str) {
        self.query.status = super::model::Filter::Failed;
        self.rendered_query = self.query.clone();
        let row = &self.model.as_ref().unwrap().rows[index];
        let mut draft = Draft::new(&row.boundaries, &row.original, text);
        draft.pin_in_filter = true;
        self.draft = Some(draft);
        self.undo
            .0
            .entry(row.location_hash.clone())
            .or_default()
            .push(Change {
                index,
                local: false,
                before: EditSnapshot::default(),
                after: row.snapshot.clone(),
                undo: false,
            });
    }

    pub(in crate::gui) fn close(self) -> (gui::PairKey, UndoHistory) {
        (
            gui::PairKey::new(self.path, &self.source, &self.target),
            self.undo,
        )
    }

    pub(in crate::gui) fn working(&self) -> bool {
        self.improving.is_some()
    }

    fn busy(&self) -> bool {
        self.saving.is_some() || self.working()
    }

    fn update_filter(&mut self, ctx: &egui::Context) {
        if self.query != self.rendered_query
            || (self.filtering.is_none() && self.filtered.is_none())
        {
            let query_changed = self.query != self.rendered_query;
            self.reselect |= query_changed;
            if query_changed {
                if let Some(draft) = &mut self.draft {
                    draft.pin_in_filter = false;
                }
            }
            self.rendered_query = self.query.clone();
            self.filtering = Some(Filtered::new(&self.query));
        }
        let Some(result) = self.filtering.as_mut() else {
            return;
        };
        let model = self.model.as_ref().expect("filter has a model");
        let start = Instant::now();
        loop {
            if result.step(model, &self.query, 512) {
                if self.draft.as_ref().is_some_and(|draft| draft.pin_in_filter) {
                    if let Some(index) = self.selected {
                        if let Err(at) = result.rows.binary_search(&index) {
                            result.rows.insert(at, index);
                        }
                    }
                }
                self.filtered = self.filtering.take();
                if self.reselect && self.draft.is_none() && !self.busy() {
                    let indices = &self.filtered.as_ref().expect("filter finished").rows;
                    if self
                        .selected
                        .is_none_or(|i| indices.binary_search(&i).is_err())
                    {
                        self.selected = indices.first().copied();
                    }
                    self.reselect = false;
                }
                break;
            }
            if start.elapsed() > Duration::from_millis(2) {
                ctx.request_repaint();
                break;
            }
        }
    }

    fn request_leave(&mut self, to: Leave) {
        self.leave = Some(to);
    }

    fn finish_leave(&mut self, ctx: &egui::Context) -> bool {
        let Some(to) = self.leave else {
            return false;
        };
        if self.saving.is_some() || (self.working() && !matches!(to, Leave::Select(_))) {
            return false;
        }
        if self.draft.as_ref().is_some_and(Draft::dirty) {
            if !self.save_failed && self.save_draft(ctx, false, true) {
                return false;
            }
            let discard = egui::Modal::new(egui::Id::new("editor-discard")).show(ctx, |ui| {
                ui.heading("Discard unsaved edits?");
                ui.label("The latest changes to this line could not be saved.");
                ui.horizontal(|ui| {
                    if ui.button("Continue editing").clicked() {
                        self.leave = None;
                    }
                    ui.button("Discard changes").clicked()
                })
                .inner
            });
            if !discard.inner {
                if discard.should_close() {
                    self.leave = None;
                }
                return false;
            }
        }
        self.leave = None;
        self.choose_scope = None;
        if self.draft.take().is_some() {
            self.filtering = Some(Filtered::new(&self.query));
        }
        match to {
            Leave::Back => true,
            Leave::Select(i) => {
                self.selected = Some(i);
                false
            }
            Leave::Close => {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                false
            }
        }
    }

    fn save_draft(&mut self, ctx: &egui::Context, reviewed: bool, force: bool) -> bool {
        let (Some(index), Some(draft), Some(model)) = (self.selected, &self.draft, &self.model)
        else {
            return false;
        };
        if !draft.dirty() && !reviewed {
            return false;
        }
        if !force && draft.changed.elapsed() < DEBOUNCE {
            ctx.request_repaint_after(DEBOUNCE.saturating_sub(draft.changed.elapsed()));
            return false;
        }
        let text = draft.text.text();
        let row = &model.rows[index];
        let original = row.original.clone();
        let boundaries = row.boundaries.clone();
        if text.trim().is_empty() || !boundaries.raw_ok(&original, &text) {
            return false;
        }
        let local = self.scopes.get(&index).copied().unwrap_or(false);
        self.save(ctx, index, local, move |target| {
            manual(
                &boundaries,
                &original,
                &text,
                reviewed,
                (&target.source, &target.target),
            )
        });
        true
    }

    fn save(
        &mut self,
        ctx: &egui::Context,
        index: usize,
        local: bool,
        entry: impl FnOnce(&EditTarget) -> anyhow::Result<Entry> + Send + 'static,
    ) {
        let model = self.model.as_ref().expect("selected row has a model");
        let before = model.rows[index].snapshot.clone();
        let target = model.target(index);
        self.error = None;
        self.save_failed = false;
        self.saving = Some(task(ctx, move || {
            let mut after = before.clone();
            after.replace(&target.source_hash, local, entry(&target)?);
            target.write(&before, &after, local)?;
            Ok(Change {
                index,
                local,
                before,
                after,
                undo: false,
            })
        }));
    }

    fn undo(&mut self, ctx: &egui::Context, index: usize) {
        // Typing that isn't saved yet is the latest change: undo only that.
        if self.draft.as_ref().is_some_and(Draft::dirty) {
            self.draft = None;
            self.error = None;
            self.save_failed = false;
            self.filtering = Some(Filtered::new(&self.query));
            return;
        }
        let model = self.model.as_ref().expect("Undo has a model");
        let selected = &model.rows[index];
        let Some(change) = self
            .undo
            .0
            .get(&selected.location_hash)
            .and_then(|changes| changes.last())
            .cloned()
        else {
            return;
        };
        let target = model.target(index);
        // Undo must compare the answer produced by the action, even if the user
        // has since changed another occurrence of that shared entry.
        let before = change.after;
        let after = change.before;
        let local = change.local;
        if selected.snapshot != before {
            self.error = Some("The answer changed again. Undo the newer change first.".into());
            return;
        }
        self.draft = None;
        self.error = None;
        self.saving = Some(task(ctx, move || {
            target.write(&before, &after, local)?;
            Ok(Change {
                index,
                local,
                before,
                after,
                undo: true,
            })
        }));
    }

    pub(in crate::gui) fn pump(&mut self, ctx: &egui::Context) {
        if let Some(result) = self.loading.as_ref().and_then(poll) {
            self.loading = None;
            match result {
                Ok(model) => {
                    self.title.clone_from(&model.title);
                    self.model = Some(model);
                }
                Err(error) => self.error = Some(error),
            }
        }
        if let Some(result) = self.saving.as_ref().and_then(poll) {
            self.saving = None;
            self.updated(result);
        }
        if let Some((index, result)) = self
            .improving
            .as_ref()
            .and_then(|(index, reply, _)| poll(reply).map(|result| (*index, result)))
        {
            self.improving = None;
            match result {
                Ok(result) => self.receive_suggestion(index, result),
                Err(error) => self.error = Some(error),
            }
        }
        if !self.busy() && !self.save_failed {
            // Saving on its own must not take an error off the screen.
            let error = self.error.take();
            self.save_draft(ctx, false, self.leave.is_some());
            self.error = error;
        }
    }

    fn updated(&mut self, result: Result<Change, String>) {
        let change = match result {
            Ok(change) => change,
            Err(error) => {
                self.error = Some(error);
                self.save_failed = true;
                return;
            }
        };
        let model = self.model.as_mut().expect("saved row has a model");
        model.apply(change.index, &change.after, change.local);
        let row = &model.rows[change.index];
        if self.selected == Some(change.index) {
            if let (Some(draft), Some(answer)) = (&mut self.draft, &row.answer) {
                draft.last_saved.clone_from(&answer.t);
                if answer.meta.reviewed && !draft.dirty() {
                    self.draft = None;
                }
            }
        }
        let history = self.undo.0.entry(row.location_hash.clone()).or_default();
        if change.undo {
            history.pop();
        } else {
            history.push(change);
        }
        self.filtering = Some(Filtered::new(&self.query));
    }

    fn edit_or_keep(&mut self, ctx: &egui::Context, index: usize, scope: Scope) {
        let model = self.model.as_ref().expect("selected row has a model");
        let row = &model.rows[index];
        // An answer saved only here, such as an accepted suggestion, hides the
        // shared one, so it is the answer to change.
        if row
            .snapshot
            .local
            .as_ref()
            .is_some_and(|local| local.source == row.source_hash)
        {
            self.apply_scope(ctx, index, scope, true);
        } else if let Some(&local) = self.scopes.get(&index) {
            self.apply_scope(ctx, index, scope, local);
        } else if model.uses[&row.source_hash].len() > 1 {
            self.choose_scope = Some(scope);
        } else {
            self.apply_scope(ctx, index, scope, false);
        }
    }

    fn apply_scope(&mut self, ctx: &egui::Context, index: usize, scope: Scope, local: bool) {
        self.scopes.insert(index, local);
        self.choose_scope = None;
        match scope {
            Scope::Edit => {
                let row = &self.model.as_ref().expect("selected row has a model").rows[index];
                let mut draft = Draft::new(
                    &row.boundaries,
                    &row.original,
                    row.answer.as_ref().map_or("", |answer| &answer.t),
                );
                draft.pin_in_filter = self
                    .filtered
                    .as_ref()
                    .is_some_and(|result| result.rows.binary_search(&index).is_ok());
                self.draft = Some(draft);
            }
            Scope::Keep => {
                self.save(ctx, index, local, move |target| {
                    anyhow::ensure!(
                        crate::codes::raw_codes_ok(&target.original, &target.original),
                        "Codes in the original could not be validated."
                    );
                    let mut provenance = Provenance::new(Pass::Manual, None, false);
                    provenance.kept = true;
                    Ok(Entry::new(&target.original, provenance))
                });
            }
        }
    }

    fn review(&mut self, ctx: &egui::Context, index: usize) {
        if self.draft.is_some() {
            self.save_draft(ctx, true, true);
            return;
        }
        let row = &self.model.as_ref().expect("selected row has a model").rows[index];
        let Some(mut answer) = row.answer.clone() else {
            return;
        };
        if !row.boundaries.raw_ok(&row.original, &answer.t) {
            return;
        }
        answer.meta.reviewed = true;
        answer.meta.time = Some(chrono::Utc::now().to_rfc3339());
        let local = row
            .snapshot
            .local
            .as_ref()
            .is_some_and(|local| local.source == row.source_hash);
        self.save(ctx, index, local, |_| Ok(answer));
    }

    fn improve(&mut self, ctx: &egui::Context, app: &App, index: usize) {
        let model = self.model.as_ref().expect("selected row has a model");
        let target = model.target(index);
        let cfg = app.cfg_form();
        let session = app.translator.session.clone();
        let hardware = app.translator.hardware.clone();
        let turn = app.translate_turn.clone();
        let name = app.translator_name();
        self.error = None;
        self.suggested = None;
        self.improve_note = None;
        let receiver = task(ctx, move || {
            #[allow(
                clippy::disallowed_methods,
                reason = "The Improve worker holds the translator turn"
            )]
            let _turn = turn.lock().unwrap_or_else(|error| error.into_inner());
            let game = crate::detect::Game::detect(&target.game.to_string_lossy())?;
            let hardware =
                hardware.unwrap_or_else(|| std::sync::Arc::new(crate::runtime::Hardware::detect()));
            let request = improve::Request {
                selector: target.location_hash,
                window: None,
            };
            improve::run(
                &game,
                &cfg,
                (&target.source, &target.target),
                improve::Input::Locations(&[request]),
                improve::Use::Suggest,
                Some((&session, &hardware)),
                &mut |_| (),
                &pipeline::Ctl::silent(),
                |_| (),
            )?
            .pop()
            .ok_or_else(|| anyhow::anyhow!("Improve did not return this line"))
        });
        self.improving = Some((index, receiver, name));
    }

    fn receive_suggestion(&mut self, index: usize, result: improve::ResultLine) {
        let row = &self.model.as_ref().expect("Improve row has a model").rows[index];
        if result.snapshot() != &row.snapshot {
            self.error =
                Some("This line changed. Reopen the editor to see its current translation.".into());
            return;
        }
        match result.outcome {
            improve::Outcome::Suggestion(suggestion) => self.suggested = Some((index, suggestion)),
            improve::Outcome::Kept(reason) => self.improve_note = Some((index, reason)),
            improve::Outcome::Failed(reason) => self.error = Some(reason),
        }
    }

    fn accept_suggestion(&mut self, ctx: &egui::Context, index: usize) {
        let Some((_, suggestion)) = self.suggested.take().filter(|(row, _)| *row == index) else {
            return;
        };
        let model = self.model.as_ref().expect("Improve row has a model");
        let row = &model.rows[index];
        let mut entry = suggestion.entry;
        // Explicit acceptance can replace a protected answer at this location.
        // Retain its precedence over a protected shared answer.
        entry.meta.reviewed = row
            .answer
            .as_ref()
            .is_some_and(|answer| answer.meta.reviewed || answer.meta.pass == Pass::Manual);
        self.save(ctx, index, true, move |_| Ok(entry));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::{fs, process::Command};

    #[test]
    fn editor_changes_cache_only_after_use_suggestion() {
        let home = crate::test_home::TestHome::new();
        let output = Command::new(std::env::current_exe().unwrap())
            .args([
                "--ignored",
                "--exact",
                "gui::editor::view::tests::editor_suggestion_child",
                "--nocapture",
            ])
            .env("RPGMRT_HOME", home.path())
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
    }

    #[test]
    #[ignore = "runs as a child with an isolated app home"]
    fn editor_suggestion_child() {
        use crate::gui::test_server::{Reply, Script};
        let mut script = Script::default();
        script.chat(Reply::chat(r#"["uno","dos","tres","cuatro"]"#));
        script.chat(Reply::chat(r#"{"a":"ok"}"#));
        script.chat(Reply::chat("Please open the cellar door."));
        script.chat(Reply::chat("Open the basement door, please."));
        script.chat(Reply::chat(r#"{"best":1,"reason":"This fits the scene."}"#));
        let server = script.start();
        let home = crate::config::app_dir();
        let path = home.join("synthetic");
        fs::create_dir_all(path.join("data")).unwrap();
        fs::create_dir(path.join("js")).unwrap();
        fs::write(path.join("js/rmmz_core.js"), "// synthetic engine").unwrap();
        let original = "地下室の扉を開けてください。";
        let on_screen = "入口で待っていてください。";
        fs::write(
            path.join("data/Map001.json"),
            json!({"events":[null,{"pages":[{"list":[{"code":401,"parameters":[original]},{"code":401,"parameters":[on_screen]}]}]}]})
                .to_string(),
        )
        .unwrap();
        let game = crate::detect::Game::detect(path.to_str().unwrap()).unwrap();
        let mut cfg = crate::config::defaults();
        cfg.insert("api_url".into(), server.url().into());
        cfg.insert("model".into(), crate::gui::test_server::MODEL.into());
        // The translator writes the candidates and judges them.
        cfg.insert(
            "connections".into(),
            json!([{"id":"t","name":"Test","address":server.url(),"model":crate::gui::test_server::MODEL}]),
        );
        cfg.insert("active_connection".into(), "t".into());
        let mut editor = Editor::new(
            game.path.clone(),
            "Synthetic".into(),
            "Japanese".into(),
            "English".into(),
        );
        editor.model =
            Some(EditorModel::open(&game, &cfg, "Japanese".into(), "English".into()).unwrap());
        editor.selected = Some(0);
        let request = improve::Request {
            selector: editor.model.as_ref().unwrap().rows[0].location_hash.clone(),
            window: None,
        };
        let mut results = improve::run(
            &game,
            &cfg,
            ("Japanese", "English"),
            improve::Input::Locations(&[request]),
            improve::Use::Suggest,
            None,
            &mut |_| {},
            &pipeline::Ctl::silent(),
            |_| {},
        )
        .unwrap();
        editor.receive_suggestion(0, results.pop().unwrap());
        assert!(editor.suggested.is_some());
        let read = || EditorModel::open(&game, &cfg, "Japanese".into(), "English".into()).unwrap();
        assert!(read().rows[0].answer.is_none());
        assert!(editor.model.as_ref().unwrap().rows[0].answer.is_none());
        let ctx = egui::Context::default();
        editor.accept_suggestion(&ctx, 0);
        let start = Instant::now();
        while editor.saving.is_some() && start.elapsed() < Duration::from_secs(3) {
            std::thread::sleep(Duration::from_millis(10));
            editor.pump(&ctx);
        }
        assert!(editor.saving.is_none(), "saving did not finish");
        assert!(editor.error.is_none(), "{:?}", editor.error);
        let answer = read().rows[0].answer.clone().unwrap();
        assert_eq!(answer.t, "Please open the cellar door.");
        assert_eq!(answer.meta.pass, Pass::Improved);

        server.finish();

        let save = |editor: &mut Editor, text: &str| {
            let row = &editor.model.as_ref().unwrap().rows[0];
            editor.draft.as_mut().unwrap().text =
                DraftText::new(&row.boundaries, &row.original, text);
            editor.request_leave(Leave::Select(0));
            editor.pump(&ctx);
            let start = Instant::now();
            while editor.saving.is_some() && start.elapsed() < Duration::from_secs(3) {
                std::thread::sleep(Duration::from_millis(10));
                editor.pump(&ctx);
            }
            editor.leave = None;
        };
        // A line edited by hand, then replaced by a suggestion. Editing it again
        // changes the accepted answer, not the shared one it hides.
        editor.edit_or_keep(&ctx, 0, Scope::Edit);
        save(&mut editor, "Open the cellar.");
        editor.draft = None;
        editor.suggested = Some((
            0,
            improve::Suggestion {
                entry: Entry::new(
                    "Open the basement.",
                    Provenance::new(Pass::Improved, None, false),
                ),
                reason: String::new(),
            },
        ));
        editor.accept_suggestion(&ctx, 0);
        let start = Instant::now();
        while editor.saving.is_some() && start.elapsed() < Duration::from_secs(3) {
            std::thread::sleep(Duration::from_millis(10));
            editor.pump(&ctx);
        }
        editor.scopes.insert(0, false);
        editor.edit_or_keep(&ctx, 0, Scope::Edit);
        save(&mut editor, "Open the cellar, please.");
        assert_eq!(
            read().rows[0].answer.as_ref().unwrap().t,
            "Open the cellar, please."
        );
        assert!(!editor.draft.as_ref().unwrap().dirty());

        // Improve failing on another line keeps neither the draft unsaved nor
        // its own error off the screen.
        editor.error = Some("Improve failed".into());
        save(&mut editor, "Open the cellar door now.");
        assert_eq!(
            read().rows[0].answer.as_ref().unwrap().t,
            "Open the cellar door now."
        );
        assert_eq!(editor.error.as_deref(), Some("Improve failed"));

        // Undo takes back typing that isn't saved yet, and nothing before it.
        let row = &editor.model.as_ref().unwrap().rows[0];
        editor.draft.as_mut().unwrap().text =
            DraftText::new(&row.boundaries, &row.original, "Open the");
        editor.undo(&ctx, 0);
        assert!(editor.draft.is_none() && editor.saving.is_none());
        assert_eq!(
            read().rows[0].answer.as_ref().unwrap().t,
            "Open the cellar door now."
        );
    }
}
