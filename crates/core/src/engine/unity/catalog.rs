//! Section evidence for shipped text. The snapshot stores local group IDs,
//! so refreshing play evidence needs the seen list and no asset scan.

use super::lines::{display, Coded};
use crate::pipeline::{Section, SectionRank};
use rpgt_unity::assets::{FileLocation, Origin, Report, Source};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

#[derive(Clone, Copy, Serialize, Deserialize)]
pub(super) struct Row(pub(super) Section, [u32; 3]);

#[derive(PartialEq, Eq, Hash)]
enum Group {
    Asset(i64),
    Field(String),
    JsonField(i64, String),
    Column(i64, usize),
}

fn field(path: &str) -> String {
    path.split('/')
        .filter(|part| !part.is_empty() && !part.bytes().all(|b| b.is_ascii_digit()))
        .collect::<Vec<_>>()
        .join("/")
}

fn group(origin: &Origin) -> Group {
    match origin.source {
        Source::ScriptField | Source::Ugui | Source::TextMeshPro => {
            Group::Field(field(&origin.field))
        }
        Source::TextAssetJson => Group::JsonField(origin.object_id, field(&origin.field)),
        Source::TextAssetCsv => {
            let column = origin
                .field
                .rsplit_once(", column ")
                .and_then(|(_, column)| column.parse().ok())
                .unwrap_or(0);
            Group::Column(origin.object_id, column)
        }
        _ => Group::Asset(origin.object_id),
    }
}

pub(super) fn base(source: Source) -> Section {
    match source {
        Source::Ugui
        | Source::TextMeshPro
        | Source::UnityLocalization
        | Source::I2Localization
        | Source::TextAssetLocale => Section::Menus,
        Source::TextAssetScript => Section::Story,
        _ => Section::Other,
    }
}

#[derive(Default)]
struct Shape {
    rows: usize,
    records: usize,
    prose: Prose,
    columns: Option<Box<[[Prose; 8]; 2]>>,
}

#[derive(Default)]
struct Prose {
    sentences: usize,
    longer: usize,
    long: usize,
    lengths: u8,
    prefixes: Option<Box<[u32; 16]>>,
}

impl Prose {
    fn add(&mut self, text: &str, punctuation_min: usize) {
        if text.starts_with(['#', '@', '{', '['])
            || text.split_once('=').is_some_and(|(key, _)| {
                !key.is_empty() && key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
            })
        {
            return;
        }
        self.sentences += usize::from(sentence(text, punctuation_min));
        let mut hash = 0u32;
        let mut letters = 0;
        for c in text.chars().filter(|c| c.is_alphabetic()) {
            if letters < 5 {
                hash = hash.wrapping_mul(31).wrapping_add(u32::from(c));
            }
            letters += 1;
        }
        let identifier =
            text.contains('_') && text.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_');
        if letters < 12 || identifier || text.chars().any(char::is_control) {
            return;
        }
        self.longer += 1;
        self.long += usize::from(letters >= 22);
        self.lengths |= 1
            << match letters {
                12..=15 => 0,
                16..=21 => 1,
                22..=30 => 2,
                31..=45 => 3,
                _ => 4,
            };
        self.prefixes.get_or_insert_with(Box::default)[(hash % 16) as usize] += 1;
    }

    fn dialogue(&self, rows: usize) -> bool {
        // A long, varied collection can carry prose without sentence marks.
        // Reject recurring prefixes and fixed-width records.
        (rows >= 4 && self.sentences * 5 >= rows * 3)
            || (rows >= 12
                && self.longer * 5 >= rows * 3
                && self.long * 4 >= rows
                && self.lengths.count_ones() >= 3
                && self.prefixes.as_deref().is_some_and(|counts| {
                    counts.iter().filter(|&&count| count > 0).count() >= 5
                        && counts
                            .iter()
                            .all(|&count| (count as usize) * 3 <= self.longer)
                }))
    }
}

impl Shape {
    fn add(&mut self, text: &str) {
        let text = text.trim();
        self.rows += 1;
        if text.contains('\t') {
            self.columns(text, '\t', 0);
        } else if text.contains('|') {
            self.columns(text, '|', 1);
        } else {
            self.prose.add(text, 3);
        }
    }

    fn columns(&mut self, text: &str, separator: char, index: usize) {
        self.records += 1;
        let prose = &mut self.columns.get_or_insert_with(Box::default)[index];
        for (cell, shape) in text.split(separator).zip(prose) {
            shape.add(cell.trim(), 8);
        }
    }

    fn dialogue(&self) -> bool {
        (self.records * 5 <= self.rows && self.prose.dialogue(self.rows))
            || (self.rows >= 12
                && self.columns.as_deref().is_some_and(|columns| {
                    columns
                        .iter()
                        .flatten()
                        .any(|prose| prose.dialogue(self.rows))
                }))
    }
}

fn sentence(text: &str, letters: usize) -> bool {
    static ENDING: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r#"[\p{Sentence_Terminal}…][\p{Pe}\p{Pf}"']*\z"#)
            .expect("sentence punctuation pattern")
    });
    ENDING.is_match(text)
        && text
            .chars()
            .filter(|ch| ch.is_alphabetic())
            .take(letters)
            .count()
            == letters
}

pub(super) fn describe(report: &Report) -> Vec<Row> {
    let mut groups = HashMap::<(&FileLocation, Group), u32>::new();
    let mut shapes = vec![Shape::default()]; // zero means no origin
    let mut rows = Vec::with_capacity(report.lines.len());
    for line in &report.lines {
        let mut section = Section::Other;
        let mut ids = [0; 3];
        for (i, origin) in line.origins.iter().take(ids.len()).enumerate() {
            section = section.min(base(origin.source));
            let id = *groups
                .entry((&origin.file, group(origin)))
                .or_insert_with(|| {
                    let id = shapes.len() as u32;
                    shapes.push(Shape::default());
                    id
                });
            if matches!(
                origin.source,
                Source::TextAssetPlain
                    | Source::ScriptField
                    | Source::TextAssetJson
                    | Source::TextAssetCsv
            ) && !ids[..i].contains(&id)
            {
                shapes[id as usize].add(&line.text);
            }
            ids[i] = id;
        }
        rows.push(Row(section, ids));
    }
    let dialogue: Vec<_> = shapes.iter().map(Shape::dialogue).collect();
    for row in &mut rows {
        if row.0 == Section::Other && row.1.iter().any(|&id| dialogue[id as usize]) {
            row.0 = Section::Story;
        }
    }
    rows
}

/// Only a match with one possible origin group teaches us about that group.
/// A persistent exact line can appear in many unrelated assets.
pub(super) fn learn(rows: &[Row], lines: &[String], seen: &[&str]) -> Vec<SectionRank> {
    if rows.len() != lines.len() || seen.len() < 3 {
        return rows.iter().map(|row| SectionRank::base(row.0)).collect();
    }
    let codes = |line: &str| Coded::new(&display(line)).text;
    let seen: HashSet<_> = seen.iter().map(|line| codes(line)).collect();
    let mut matches = HashMap::<String, Option<u32>>::new();
    let mut counts = HashMap::<u32, (usize, usize)>::new();
    let mut observed = HashSet::new();
    for (row, line) in rows.iter().zip(lines) {
        let groups = row
            .1
            .iter()
            .copied()
            .enumerate()
            .filter_map(|(i, id)| (id != 0 && !row.1[..i].contains(&id)).then_some(id));
        let key = codes(line);
        let matched = seen.contains(&key);
        let mut only = None;
        for id in groups {
            counts.entry(id).or_default().0 += 1;
            if matched {
                observed.insert(id);
            }
            only = if only.is_none() { Some(id) } else { Some(0) };
        }
        if matched {
            let only = only.filter(|id| *id != 0);
            matches
                .entry(key)
                .and_modify(|old| {
                    if *old != only {
                        *old = None;
                    }
                })
                .or_insert(only);
        }
    }
    for id in matches.into_values().flatten() {
        counts.entry(id).or_default().1 += 1;
    }
    let enough_play = counts.values().filter(|(_, hits)| *hits >= 3).count() >= 4
        && counts.values().map(|(_, hits)| hits).sum::<usize>() >= 120;
    rows.iter()
        .map(|row| {
            let mut origins = row
                .1
                .iter()
                .filter_map(|id| counts.get(id).map(|tally| (id, tally)))
                .peekable();
            let demote = enough_play
                && origins.peek().is_some()
                && origins
                    .clone()
                    .all(|(id, (size, _))| *size >= 20 && !observed.contains(id));
            let promote = origins.any(|(_, (_, hits))| *hits >= 3);
            match row.0 {
                Section::Other if promote => SectionRank {
                    section: Section::Story,
                    weight: 0,
                },
                Section::Menus | Section::Story if promote => SectionRank {
                    section: row.0,
                    weight: 0,
                },
                Section::Story if demote => SectionRank {
                    section: Section::Other,
                    weight: 2,
                },
                _ => SectionRank::base(row.0),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rpgt_unity::assets::Line;
    use std::sync::Arc;

    #[test]
    fn whole_dialogue_groups_move_ahead_of_data_and_keep_their_labels() {
        let file = Arc::new(FileLocation {
            file: "fixture.assets".into(),
            entry: None,
        });
        let row = |text: &str, id| Line {
            text: text.to_owned(),
            origins: vec![Origin {
                file: file.clone(),
                object_id: id,
                field: String::new(),
                source: Source::TextAssetPlain,
            }],
        };
        let report = Report {
            lines: [
                [
                    "Did you see the gate?",
                    "Je vais ouvrir la porte.",
                    "¿Estás listo para salir?",
                    "門の外で風が吹いています。",
                    "Old Harbor",
                ],
                [
                    "point|North window.",
                    "row|South window.",
                    "place|Far corner.",
                    "index|Look at the arch.",
                    "A very pleasant morning.",
                ],
            ]
            .into_iter()
            .enumerate()
            .flat_map(|(i, group)| group.into_iter().map(move |text| (i, text)))
            .map(|(i, text)| row(text, i as i64))
            .collect(),
            ..Report::default()
        };
        let groups = describe(&report);
        assert!(groups[..5].iter().all(|row| row.0 == Section::Story));
        assert!(groups[5..].iter().all(|row| row.0 == Section::Other));
    }

    #[test]
    fn columnar_dialogue_needs_repeated_prose_in_the_same_column() {
        let mut story = Shape::default();
        let mut data = Shape::default();
        assert!(sentence("Enough words for this test line።", 8));
        for index in 0..20 {
            story.add(&format!(
                "{index}\tPlease wait just outside the window.\t{index}"
            ));
            data.add(&format!("{index}\t{index}\tNorth Window"));
        }
        assert!(story.dialogue());
        assert!(!data.dialogue());
    }

    #[test]
    fn unpunctuated_prose_promotes_its_field_and_column_without_swallowing_other_fields() {
        let dialogue = [
            "ここで少し待っていてほしい",
            "公園の古い時計を修理したら地図に印をつけて",
            "家を出る前に台所に置いた水筒を忘れずに持ってきてね",
            "いつもの帰り道では見えない花が川沿いにたくさん咲いている",
            "でも今朝はずっと雲が厚くて空が見えないよ",
            "夜中に鳥の声が聞こえて何度も窓を開けてしまった",
            "あの本の最後に挟んでおいた手紙を開けないでね",
            "久しぶりに向こうの山へみんなで出かけられそうだ",
            "空き地の奥まで歩いて探したら赤い箱が置いてあった",
            "夕方までに新しい靴を買って家に戻るつもりでいる",
            "海が見える丘まで一緒に登って写真を撮らないか",
            "棚の上から帽子を取ったら犬が散歩の時間だと思って走り出した",
        ];
        let file = Arc::new(FileLocation {
            file: "fixture.assets".into(),
            entry: None,
        });
        for source in [
            Source::ScriptField,
            Source::TextAssetJson,
            Source::TextAssetCsv,
        ] {
            let make = |text: String, index, selected| Line {
                text,
                origins: vec![Origin {
                    file: file.clone(),
                    object_id: 1,
                    field: match source {
                        Source::TextAssetCsv => {
                            format!("row {index}, column {}", if selected { 1 } else { 2 })
                        }
                        _ => format!(
                            "/rows/{index}/{}",
                            if selected { "phrases" } else { "record" }
                        ),
                    },
                    source,
                }],
            };
            let mut lines = Vec::new();
            for (index, line) in dialogue.iter().enumerate() {
                lines.push(make((*line).into(), index, true));
                lines.push(make(
                    format!("northwest_marker_reference_{index}"),
                    index,
                    false,
                ));
            }
            let rows = describe(&Report {
                lines,
                ..Report::default()
            });
            assert!(
                rows.iter().step_by(2).all(|row| row.0 == Section::Story),
                "{source:?}"
            );
            assert!(
                rows.iter()
                    .skip(1)
                    .step_by(2)
                    .all(|row| row.0 == Section::Other),
                "{source:?}"
            );
        }
    }

    #[test]
    fn unique_sightings_promote_and_broad_play_only_demotes_unseen_groups() {
        let rows: Vec<_> = (0..150)
            .map(|i| {
                let id = 1 + (i / 30) as u32;
                Row(
                    if id == 5 {
                        Section::Story
                    } else {
                        Section::Other
                    },
                    [id, 0, 0],
                )
            })
            .collect();
        let lines: Vec<_> = (0..150)
            .map(|i| format!("A line from the game {i}."))
            .collect();
        let seen: Vec<_> = lines.iter().map(String::as_str).collect();
        assert_eq!(learn(&rows, &lines, &seen[..1])[29].section, Section::Other);
        let ranks = learn(&rows, &lines, &seen[..3]);
        assert_eq!(ranks[29].section, Section::Story);
        assert_eq!(ranks[29].weight, 0);
        assert_eq!(ranks[149].section, Section::Story);
        let ranks = learn(&rows, &lines, &seen[..120]);
        assert_eq!(ranks[149].section, Section::Other);
        assert_eq!(ranks.len(), 150);
        let mut ambiguous = rows;
        for row in &mut ambiguous[..3] {
            row.1[1] = 9;
        }
        assert_eq!(
            learn(&ambiguous, &lines, &seen[..3])[29].section,
            Section::Other
        );
    }
}
