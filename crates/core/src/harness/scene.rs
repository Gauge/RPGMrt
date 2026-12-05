use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Clone, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
pub struct ScenePosition {
    pub scene: String,
    pub command: usize,
    pub operands: Vec<usize>,
}

/// Group lines by event page or common event using their original JSON
/// pointers, including pointers from v1 corpora without scene metadata.
pub fn scene_position(location: &str) -> Option<ScenePosition> {
    let (file, path) = location.split_once('#')?;
    let path: Vec<_> = path.strip_prefix('/')?.split('/').collect();
    let list = match path.as_slice() {
        ["events", _, "pages", _, "list", ..] => 4,
        [_, "list", ..] if file.starts_with("CommonEvents.") => 1,
        [_, "pages", _, "list", ..] if file.starts_with("Troops.") => 3,
        _ => return None,
    };
    Some(ScenePosition {
        scene: format!("{file}#/{}", path[..=list].join("/")),
        command: path.get(list + 1)?.parse().ok()?,
        operands: path[list + 2..]
            .iter()
            .filter_map(|part| part.parse().ok())
            .collect(),
    })
}

/// Collect independent scenes, retaining the order in which each first
/// appears, and sort the lines by their original command order.
pub fn assemble_scenes(positions: &[Option<ScenePosition>]) -> Vec<Vec<usize>> {
    let mut indexes = HashMap::new();
    let mut scenes: Vec<Vec<usize>> = Vec::new();
    for (index, position) in positions.iter().enumerate() {
        let slot = position.as_ref().map_or(scenes.len(), |position| {
            *indexes
                .entry(position.scene.as_str())
                .or_insert(scenes.len())
        });
        if slot == scenes.len() {
            scenes.push(Vec::new());
        }
        scenes[slot].push(index);
    }
    for scene in &mut scenes {
        scene.sort_by_key(|index| &positions[*index]);
    }
    scenes
}

/// Most specific matching terms first, with repeated rows removed. The
/// speaker can contribute a hit even when the name is absent from the line.
pub fn glossary_hits<'a>(
    source: &str,
    speaker: Option<&str>,
    glossary: &'a [(String, String)],
) -> Vec<(&'a str, &'a str)> {
    let mut hits: Vec<_> = glossary
        .iter()
        .filter(|(term, _)| !term.is_empty() && (source.contains(term) || speaker == Some(term)))
        .map(|(term, translation)| (term.as_str(), translation.as_str()))
        .collect();
    hits.sort_unstable_by_key(|(term, translation)| {
        (std::cmp::Reverse(term.len()), *term, *translation)
    });
    hits.dedup();
    hits
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_event_pages_and_orders_commands_numerically() {
        let positions = [
            "Map001.json#/events/1/pages/0/list/10/parameters/0",
            "Map001.json#/events/1/pages/1/list/1/parameters/0",
            "Map001.json#/events/1/pages/0/list/2/parameters/0",
            "CommonEvents.json#/1/list/2/parameters/0",
            "Items.json#/1/name",
            "CommonEvents.json#/1/list/1/parameters/0",
        ]
        .map(scene_position);
        assert_eq!(
            assemble_scenes(&positions),
            [vec![2, 0], vec![1], vec![5, 3], vec![4]]
        );
    }

    #[test]
    fn glossary_selects_only_literal_hits_and_the_speaker() {
        let glossary = [
            ("Blue Gate".to_string(), "Puerta Azul".to_string()),
            ("Mira".into(), "Mira".into()),
            ("Ash".into(), "Ceniza".into()),
        ];
        assert_eq!(
            glossary_hits("Go to the Blue Gate", Some("Mira"), &glossary),
            [("Blue Gate", "Puerta Azul"), ("Mira", "Mira"),]
        );
    }
}
