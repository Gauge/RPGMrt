//! Synthetic versions of the five mockup snapshots for the native harness.

use std::path::PathBuf;

use super::model::Row;
use super::{
    model::{EditorModel, Filter, Where},
    view::{Editor, Scope},
};
use crate::{
    cache::{Entry, Pass, Provenance},
    gui::App,
    pipeline::editor_outcomes::{Outcome, Status},
};

const TITLE: &str = "Mill of Quiet Water";
const MODEL: &str = "Index-Translate 9B";

pub(in crate::gui) fn stage(app: &mut App, scene: &str) {
    let path = PathBuf::from(TITLE);
    let mut editor = Editor::new(
        path.clone(),
        TITLE.into(),
        "Japanese".into(),
        "English".into(),
    );
    let answer = |text, pass, reviewed, partial, kept| {
        let mut meta = Provenance::new(
            pass,
            (pass == Pass::Fast || pass == Pass::Improved).then_some(MODEL),
            reviewed,
        );
        meta.time = None;
        meta.partial = partial;
        meta.kept = kept;
        Some(Entry::new(text, meta))
    };
    let failed = Some(Outcome {
        time: 0,
        status: Status::Failed,
        reason: r"The model dropped the code \N[1] twice.".into(),
    });
    let partial = Some(Outcome {
        time: 0,
        status: Status::Partial,
        reason: "Partly translated: Japanese text remains.".into(),
    });
    use Pass::{Fast, Imported, Improved, Manual};
    use Where::{Database, Dialogue, Plugins, Script};
    let mut rows = vec![
        Row::preview(
            Dialogue,
            (
                "Map 3 · Old Mill",
                "Event 4 · page 1 · Ayame",
                "data/Map003.json#/events/4/pages/0/list/3/parameters/0",
            ),
            r"よく来たね、\C[2]旅の人\C[0]。",
            answer(r"Welcome, \C[2]traveller\C[0].", Manual, true, false, false),
            None,
            Some(1),
        ),
        Row::preview(
            Dialogue,
            (
                "Map 3 · Old Mill",
                "Event 4 · page 1 · Ayame",
                "data/Map003.json#/events/4/pages/0/list/4/parameters/0",
            ),
            "水車はもう何年も止まったままなんだ。",
            answer(
                "The waterwheel has been still for years.",
                Fast,
                false,
                false,
                false,
            ),
            None,
            Some(1),
        ),
        Row::preview(
            Dialogue,
            (
                "Map 3 · Old Mill",
                "Event 4 · page 1 · Ayame",
                "data/Map003.json#/events/4/pages/0/list/5/parameters/0",
            ),
            r"\N[1]なら直せるかもしれないね。",
            None,
            failed,
            Some(1),
        ),
        Row::preview(
            Dialogue,
            (
                "Map 3 · Old Mill",
                "Event 4 · page 2 · Ayame",
                "data/Map003.json#/events/4/pages/1/list/6/parameters/0",
            ),
            r"\V[5]枚の板が必要だよ。",
            answer(r"You'll need \V[5] planks.", Improved, false, false, false),
            None,
            Some(2),
        ),
        Row::preview(
            Dialogue,
            (
                "Map 3 · Old Mill",
                "Event 7 · page 1 · Sign",
                "data/Map003.json#/events/7/pages/0/list/7/parameters/0",
            ),
            "この先、立入禁止",
            answer("Beyond here, 立入禁止", Fast, false, true, false),
            partial,
            Some(3),
        ),
        Row::preview(
            Database,
            ("Database", "Items · 12 · name", "data/Items.json#/12/name"),
            "古い歯車",
            answer("Old Cog", Fast, false, false, false),
            None,
            None,
        ),
        Row::preview(
            Database,
            (
                "Database",
                "Items · 12 · description",
                "data/Items.json#/12/description",
            ),
            "錆びついているが、まだ使えそうだ。",
            answer("Rusty, but it might still work.", Fast, false, false, false),
            None,
            None,
        ),
        Row::preview(
            Database,
            ("Database", "Actors · 2 · name", "data/Actors.json#/2/name"),
            "Ayame",
            answer("Ayame", Fast, false, false, true),
            None,
            None,
        ),
        Row::preview(
            Dialogue,
            (
                "Common event 9",
                "Show Choices",
                "data/CommonEvents.json#/9/list/2/parameters/0/0",
            ),
            "はい / いいえ",
            answer("Yes / No", Imported, false, false, false),
            None,
            Some(1),
        ),
        Row::preview(
            Plugins,
            (
                "Plugins",
                "QuestLog · title",
                "js/plugins.js#/0/parameters/title",
            ),
            "依頼一覧",
            answer("Quest List", Fast, false, false, false),
            None,
            None,
        ),
        Row::preview(
            Script,
            (
                "Script",
                "Common event 2 · command 5",
                "data/CommonEvents.json#/2/list/5/parameters/0@27",
            ),
            "「準備はいい？」",
            answer("\"Ready?\"", Fast, false, false, false),
            None,
            None,
        ),
        Row::preview(
            Dialogue,
            (
                "Map 5 · Riverside",
                "Event 1 · page 1 · Kenta",
                "data/Map005.json#/events/1/pages/0/list/1/parameters/0",
            ),
            "川の向こうに村がある。",
            answer(
                "There's a village across the river.",
                Fast,
                false,
                false,
                false,
            ),
            None,
            Some(1),
        ),
        Row::preview(
            Dialogue,
            (
                "Map 5 · Riverside",
                "Shop list",
                "data/Map005.json#/events/1/pages/0/list/2/parameters/0",
            ),
            "古い歯車",
            answer("Old gear", Fast, false, false, false),
            None,
            Some(1),
        ),
        Row::preview(
            Script,
            (
                "Common event 2",
                "Script command",
                "data/CommonEvents.json#/2/list/6/parameters/0@12",
            ),
            "古い歯車",
            answer("Old gear", Fast, false, false, false),
            None,
            None,
        ),
    ];
    editor.selected = Some(match scene {
        "editor-failed" => {
            editor.query.status = Filter::Failed;
            2
        }
        "editor-edit" => {
            let text = r"Maybe \N[1] could fix it.";
            rows[2] = Row::preview(
                Dialogue,
                (
                    "Map 3 · Old Mill",
                    "Event 4 · page 1 · Ayame",
                    "data/Map003.json#/events/4/pages/0/list/5/parameters/0",
                ),
                r"\N[1]なら直せるかもしれないね。",
                answer(text, Manual, false, false, false),
                None,
                Some(1),
            );
            2
        }
        "editor-places" => {
            editor.query.search = "cog".into();
            editor.choose_scope = Some(Scope::Edit);
            5
        }
        "editor-improve" => {
            editor.preview_suggestion(4, MODEL);
            4
        }
        _ => 1,
    });
    let mut model = EditorModel {
        rows,
        game: path,
        title: TITLE.into(),
        source: "Japanese".into(),
        target: "English".into(),
        keep_terms: Vec::new(),
        uses: Default::default(),
        scenes: Default::default(),
    };
    model.index_uses();
    editor.model = Some(model);
    if scene == "editor-edit" {
        editor.preview_edit(2, r"Maybe \N[1] could fix it.");
    }
    app.cfg
        .insert("api_url".into(), "http://127.0.0.1:11434".into());
    app.cfg.insert("model".into(), MODEL.into());
    app.editor = Some(editor);
}
