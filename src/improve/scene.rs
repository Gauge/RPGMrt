use crate::{
    cache::{location_key, TranslationCache},
    detect::Game,
    engine::mvmz::scenes::{ContextInfo, SceneIndex, Speaker},
    extract::{format_location, Extraction, Seg},
};
use anyhow::Result;
use std::collections::HashMap;

pub(crate) struct Line<'a> {
    pub source: &'a str,
    pub file: &'a str,
    pub path: &'a [Seg],
    pub offset: Option<usize>,
    pub key: String,
    pub command: Option<(usize, usize)>,
    pub speaker: Option<Speaker>,
    pub name: bool,
    pub page: Option<usize>,
}

impl Line<'_> {
    pub fn answer<'a>(&self, cache: &'a TranslationCache) -> Option<&'a str> {
        cache.get_at(self.file, self.path, self.offset, self.source)
    }

    pub fn location(&self) -> crate::activity::Location {
        crate::activity::Location {
            file: self.file.into(),
            path: format_location(self.path, self.command),
            script_offset: self.offset.filter(|_| self.command.is_none()),
        }
    }
}

pub(crate) struct Scene<'a> {
    pub kind: String,
    pub context: ContextInfo,
    pub lines: Vec<Line<'a>>,
}

pub(crate) fn assemble<'a>(game: &Game, ex: &'a Extraction<'_>) -> Result<Vec<Scene<'a>>> {
    let mut lookup = HashMap::new();
    let mut index = SceneIndex::new(game)?;
    let mut scenes = Vec::<Scene>::new();
    let fields = ex
        .locations
        .iter()
        .map(|(file, path, source)| (file, path, None, None, source))
        .chain(ex.script_lits.iter().map(|lit| {
            (
                &lit.relfile,
                &lit.path,
                Some(lit.start),
                lit.command,
                &lit.value,
            )
        }));
    for (file, path, offset, command, source) in fields {
        let group = index.classify(file, path)?;
        let position = *lookup.entry(group.key).or_insert_with(|| {
            let position = scenes.len();
            scenes.push(Scene {
                kind: group.kind,
                context: group.context,
                lines: Vec::new(),
            });
            position
        });
        scenes[position].lines.push(Line {
            file,
            path,
            offset,
            source,
            key: location_key(file, path, offset),
            command,
            speaker: group.speaker,
            name: group.name,
            page: group.page,
        });
    }
    // Literals were appended by the scanner. Put them back at their event's
    // command position using typed path segments so index 10 follows 9.
    for scene in &mut scenes {
        scene.lines.sort_by(|a, b| {
            a.file
                .cmp(b.file)
                .then_with(|| a.path.cmp(b.path))
                .then(a.offset.cmp(&b.offset))
        });
    }
    Ok(scenes)
}
