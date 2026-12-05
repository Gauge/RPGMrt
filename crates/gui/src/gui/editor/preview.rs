//! Synthetic editor scenes for the native screenshot harness.

use std::path::PathBuf;

use super::{
    model::{EditorModel, Filter, Row},
    view::Editor,
};
use crate::{
    cache::{Entry, Pass, Provenance},
    gui::{i18n, App},
    pipeline::editor_outcomes::{Outcome, Status},
};

const TITLE: &str = "Mill of Quiet Water";
const MODEL: &str = "Index-Translate 9B";

pub(in crate::gui) fn stage(app: &mut App, scene: &str) {
    let path = PathBuf::from(TITLE);
    let mut editor = Editor::new(path.clone(), "Japanese".into(), "English".into());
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
    let map3 = i18n::tr_args(
        "editor-place-map-named",
        &[("id", 3usize.into()), ("name", "Old Mill".into())],
    );
    let map5 = i18n::tr_args(
        "editor-place-map-named",
        &[("id", 5usize.into()), ("name", "Riverside".into())],
    );
    let ev4_p1_ayame = i18n::tr_args(
        "editor-detail-event-page-speaker",
        &[
            ("event", 4usize.into()),
            ("page", 1usize.into()),
            ("speaker", "Ayame".into()),
        ],
    );
    let ev4_p2_ayame = i18n::tr_args(
        "editor-detail-event-page-speaker",
        &[
            ("event", 4usize.into()),
            ("page", 2usize.into()),
            ("speaker", "Ayame".into()),
        ],
    );
    let ev7_p1_sign = i18n::tr_args(
        "editor-detail-event-page-speaker",
        &[
            ("event", 7usize.into()),
            ("page", 1usize.into()),
            ("speaker", "Sign".into()),
        ],
    );
    let ev1_p1_kenta = i18n::tr_args(
        "editor-detail-event-page-speaker",
        &[
            ("event", 1usize.into()),
            ("page", 1usize.into()),
            ("speaker", "Kenta".into()),
        ],
    );
    let database = i18n::tr("editor-place-database");
    let plugins = i18n::tr("editor-place-plugins");
    let common_event_9 = i18n::tr_args("editor-place-common-event", &[("id", 9usize.into())]);
    let common_event_2 = i18n::tr_args("editor-place-common-event", &[("id", 2usize.into())]);
    use Pass::{Fast, Imported, Improved, Manual};
    let rows = vec![
        Row::preview(
            (
                &map3,
                &ev4_p1_ayame,
                "data/Map003.json#/events/4/pages/0/list/3/parameters/0",
            ),
            r"よく来たね、\C[2]旅の人\C[0]。",
            answer(r"Welcome, \C[2]traveller\C[0].", Manual, true, false, false),
            None,
        ),
        Row::preview(
            (
                &map3,
                &ev4_p1_ayame,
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
        ),
        Row::preview(
            (
                &map3,
                &ev4_p1_ayame,
                "data/Map003.json#/events/4/pages/0/list/5/parameters/0",
            ),
            r"\N[1]なら直せるかもしれないね。",
            None,
            failed,
        ),
        Row::preview(
            (
                &map3,
                &ev4_p2_ayame,
                "data/Map003.json#/events/4/pages/1/list/6/parameters/0",
            ),
            r"\V[5]枚の板が必要だよ。",
            answer(r"You'll need \V[5] planks.", Improved, false, false, false),
            None,
        ),
        Row::preview(
            (
                &map3,
                &ev7_p1_sign,
                "data/Map003.json#/events/7/pages/0/list/7/parameters/0",
            ),
            "この先、立入禁止",
            answer("Beyond here, 立入禁止", Fast, false, true, false),
            partial,
        ),
        Row::preview(
            (&database, "Items · 12 · name", "data/Items.json#/12/name"),
            "古い歯車",
            answer("Old Cog", Fast, false, false, false),
            None,
        ),
        Row::preview(
            (
                &database,
                "Items · 12 · description",
                "data/Items.json#/12/description",
            ),
            "錆びついているが、まだ使えそうだ。",
            answer("Rusty, but it might still work.", Fast, false, false, false),
            None,
        ),
        Row::preview(
            (&database, "Actors · 2 · name", "data/Actors.json#/2/name"),
            "Ayame",
            answer("Ayame", Fast, false, false, true),
            None,
        ),
        Row::preview(
            (
                &common_event_9,
                "Show Choices",
                "data/CommonEvents.json#/9/list/2/parameters/0/0",
            ),
            "はい / いいえ",
            answer("Yes / No", Imported, false, false, false),
            None,
        ),
        Row::preview(
            (
                &plugins,
                "QuestLog · title",
                "js/plugins.js#/0/parameters/title",
            ),
            "依頼一覧",
            answer("Quest List", Fast, false, false, false),
            None,
        ),
        Row::preview(
            (
                "Script",
                "Common event 2 · command 5",
                "data/CommonEvents.json#/2/list/5/parameters/0@27",
            ),
            "「準備はいい？」",
            answer("\"Ready?\"", Fast, false, false, false),
            None,
        ),
        Row::preview(
            (
                &map5,
                &ev1_p1_kenta,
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
        ),
        Row::preview(
            (
                &map5,
                "Shop list",
                "data/Map005.json#/events/1/pages/0/list/2/parameters/0",
            ),
            "古い歯車",
            answer("Old gear", Fast, false, false, false),
            None,
        ),
        Row::preview(
            (
                &common_event_2,
                "Script command",
                "data/CommonEvents.json#/2/list/6/parameters/0@12",
            ),
            "古い歯車",
            answer("Old gear", Fast, false, false, false),
            None,
        ),
    ];
    let mut model = EditorModel {
        rows,
        game: path,
        source: "Japanese".into(),
        target: "English".into(),
        keep_terms: Vec::new(),
        uses: Default::default(),
    };
    model.index_uses();
    editor.model = Some(model);
    match scene {
        "editor-failed" => {
            editor.query.status = Filter::Failed;
            editor.selected = Some(2);
        }
        "editor-edit" => {
            editor.query.status = Filter::Failed;
            editor.preview_draft(2, r"Maybe \N[1] could fix it.");
        }
        "editor-improve" => {
            editor.query.status = Filter::Partly;
            editor.preview_draft(4, "No entry beyond this point.");
        }
        _ => {
            editor.selected = Some(1);
        }
    }
    app.cfg
        .insert("api_url".into(), "http://127.0.0.1:11434".into());
    app.cfg.insert("model".into(), MODEL.into());
    app.editor = Some(editor);
}
