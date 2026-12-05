//! Message expansion grammar from ExternMessage's convertMessageCommandCore,
//! convertScript, parseArg and tryReplaceMultiArgs.

use std::{collections::BTreeSet, fmt, ops::Range, sync::LazyLock};

static DIRECTIVE: LazyLock<regex::Regex> =
    LazyLock::new(|| regex::Regex::new(r":[a-zA-Z]+").expect("directive name"));

#[derive(Default)]
pub(super) struct Stats {
    pub offered: usize,
    pub filtered: usize,
    pub logic_rows: usize,
    directives: usize,
    unknown: usize,
    blocks: usize,
    broken: usize,
    pub script_offered: usize,
    pub script_refused: usize,
}

impl fmt::Display for Stats {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} text offered, {} filtered, {} logic rows, {} directives ({} ambiguous), {} script blocks ({} unclosed), {} display literals, {} refused literals",
            self.offered, self.filtered, self.logic_rows, self.directives, self.unknown,
            self.blocks, self.broken, self.script_offered, self.script_refused,
        )
    }
}

#[derive(Clone, Default)]
pub(in crate::engine::mvmz) struct Speaker {
    pub name: Option<String>,
    pub face: Option<(String, u64)>,
}

pub(super) enum Part {
    Text {
        line: usize,
        range: Range<usize>,
        name: bool,
        speaker: Speaker,
        boundary: usize,
    },
    Script {
        first: usize,
        lines: Vec<Range<usize>>,
        speaker: Speaker,
        boundary: usize,
    },
}

impl Part {
    pub(super) fn context(&self) -> (usize, bool, &Speaker, usize) {
        match self {
            Self::Text {
                line,
                name,
                speaker,
                boundary,
                ..
            } => (*line, *name, speaker, *boundary),
            Self::Script {
                first,
                speaker,
                boundary,
                ..
            } => (*first, false, speaker, *boundary),
        }
    }
}

fn lines(text: &str) -> impl Iterator<Item = Range<usize>> + '_ {
    let mut start = 0;
    text.split_inclusive('\n').map(move |line| {
        let end = start + line.trim_end_matches(['\r', '\n']).len();
        let range = start..end;
        start += line.len();
        range
    })
}

// parseArg in ExternMessage retains nested RPG Maker [arguments].
fn argument(text: &str, from: usize) -> Option<Range<usize>> {
    let rest = text.get(from..)?.strip_prefix('[')?;
    let mut depth = 1;
    for (at, ch) in rest.char_indices() {
        match ch {
            '[' => depth += 1,
            ']' => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            return Some(from + 1..from + 1 + at);
        }
    }
    None
}

pub(super) fn logic_arguments(text: &str) -> BTreeSet<String> {
    static TAGS: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r":[a-zA-Z]+|\\[vV]").expect("lookup directive"));
    let mut keys = BTreeSet::new();
    for line in lines(text).map(|range| &text[range]) {
        let mut end = 0;
        for tag in TAGS.find_iter(line) {
            if tag.start() < end {
                continue;
            }
            let Some(span) = argument(line, tag.end()) else {
                continue;
            };
            end = span.end + 1;
            let arg = &line[span];
            // name looks up the speaker first, followed by the face asset.
            // Other directives may also use the mapping for IDs and numbers.
            // :word is documented as a display reference and kept verbatim.
            if tag.as_str() != ":word" {
                keys.extend(arg.split(',').map(|arg| arg.trim().to_owned()));
            }
        }
    }
    keys
}

pub(super) fn parts(
    text: &str,
    names: bool,
    ids: &BTreeSet<String>,
    stats: &mut Stats,
) -> Vec<Part> {
    let mut parts = Vec::new();
    let mut speaker = Speaker::default();
    let mut face_asset = None;
    let mut boundary = 0;
    let mut lines = lines(text).enumerate();
    while let Some((line, range)) = lines.next() {
        let value = &text[range.clone()];
        if matches!(value, ":script" | ":script[immediate]") {
            stats.blocks += 1;
            let mut code = Vec::new();
            let mut closed = false;
            for (_, span) in lines.by_ref() {
                if &text[span.clone()] == ":end" {
                    closed = true;
                    break;
                }
                code.push(span);
            }
            if closed {
                parts.push(Part::Script {
                    first: line + 1,
                    lines: code,
                    speaker: speaker.clone(),
                    boundary,
                });
            } else {
                stats.broken += 1;
            }
            continue;
        }
        let Some(tag) = DIRECTIVE.find(value) else {
            if !value.trim().is_empty() && !ids.contains(value.trim()) {
                parts.push(Part::Text {
                    line,
                    range,
                    name: false,
                    speaker: speaker.clone(),
                    boundary,
                });
            }
            continue;
        };
        stats.directives += 1;
        let speaker_tags = update_speaker(value, ids, &mut speaker, &mut face_asset);
        if speaker_tags
            && (!matches!(tag.as_str(), ":name" | ":face")
                || !value[..tag.start()].trim().is_empty())
        {
            boundary += 1;
        }
        // The runtime permits inline directives, but the tag and surrounding
        // prose can recursively expand IDs first. Refuse mixed lines.
        if !value[..tag.start()].trim().is_empty() {
            stats.unknown += 1;
            continue;
        }
        match tag.as_str() {
            ":name" => {
                boundary += 1;
                let Some(span) = argument(value, tag.end()) else {
                    continue;
                };
                let first = value[span.clone()].split(',').next().unwrap_or_default();
                let name = first.trim();
                if ids.contains(name) {
                    continue;
                }
                if names && crate::rpgmaker::has_letter(&crate::codes::display_text(name)) {
                    let end = span.start
                        + value[span.clone()]
                            .split(',')
                            .next()
                            .unwrap_or_default()
                            .len();
                    parts.push(Part::Text {
                        line,
                        range: range.start + span.start..range.start + end,
                        name: true,
                        speaker: speaker.clone(),
                        boundary,
                    });
                }
            }
            ":face" | ":page" | ":voice" | ":event" | ":fadeout" | ":fadein" | ":bgm"
            | ":fadebgm" | ":savebgm" | ":replaybgm" | ":bgs" | ":fadebgs" | ":se" | ":bgv"
            | ":fadebgv" | ":switch" | ":varNum" | ":varStr" | ":map" | ":bg" | ":evCg"
            | ":wait" | ":flash" | ":anime" | ":window" | ":layout" => boundary += 1,
            ":word" => {}
            _ => stats.unknown += 1,
        }
    }
    parts
}

// ExternMessage processes names before expression indices even when
// directives share a line with prose that the writer refuses to touch.
fn update_speaker(
    text: &str,
    ids: &BTreeSet<String>,
    speaker: &mut Speaker,
    asset: &mut Option<String>,
) -> bool {
    let mut end = 0;
    let mut name = None;
    let mut face = None;
    for tag in DIRECTIVE.find_iter(text) {
        if tag.start() < end {
            continue;
        }
        let range = argument(text, tag.end());
        end = range.as_ref().map_or(tag.end(), |span| span.end + 1);
        match tag.as_str() {
            ":name" => name = Some(range),
            ":face" => face = Some(range),
            _ => {}
        }
    }
    if let Some(name) = &name {
        *speaker = Speaker::default();
        *asset = None;
        if let Some(span) = name {
            let mut args = text[span.clone()].split(',').map(str::trim);
            let name = args.next().unwrap_or_default();
            // A lookup key can expand into several arguments at runtime.
            if !ids.contains(name) {
                speaker.name = (!name.is_empty()).then(|| name.to_owned());
                *asset = args
                    .next()
                    .filter(|arg| !arg.is_empty() && !ids.contains(*arg) && !arg.contains('\\'))
                    .map(str::to_owned);
                speaker.face = asset.as_ref().map(|file| (file.clone(), 0));
            }
        }
    }
    if let Some(face) = &face {
        speaker.face = asset.as_ref().and_then(|asset| {
            let index = text[face.clone()?].trim();
            if ids.contains(index) {
                return None;
            }
            Some((asset.clone(), index.parse().ok()?))
        });
    }
    name.is_some() || face.is_some()
}

pub(super) fn safe_replacement(
    original: &str,
    translated: &str,
    name: bool,
    ids: &BTreeSet<String>,
) -> bool {
    crate::scriptcheck::safe_to_inject(original, translated)
        && !translated.contains(['\r', '\n', '\u{000c}', '\u{2028}', '\u{2029}'])
        && !translated.trim().chars().any(char::is_control)
        && !translated.ends_with('\\')
        && !DIRECTIVE.is_match(translated)
        && (!name || (!translated.contains([',', '<', '>']) && balanced_args(translated)))
        && !ids.contains(translated.trim())
}

fn balanced_args(text: &str) -> bool {
    argument(&format!("[{text}]"), 0).is_some_and(|span| span.end == text.len() + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_face_indices_and_inline_directives_stage_dialogue_without_offering_hidden_names() {
        let text = concat!(
            ":name[Vela,Cast]:face[2]\n",
            "First page.\n",
            "Mixed line :name[,Other]\n",
            ":face[4]\n",
            "Second page.\n",
            ":face[FACE_ID]\n",
            "Dynamic index.\n",
            ":name[LOOKUP]\n",
            "Unknown speaker.\n",
        );
        let ids = BTreeSet::from(["FACE_ID".to_owned(), "LOOKUP".to_owned()]);
        let parts = parts(text, false, &ids, &mut Stats::default());
        let evidence: Vec<_> = parts
            .iter()
            .map(|part| {
                let (line, name, speaker, _) = part.context();
                (
                    line,
                    name,
                    speaker.name.as_deref(),
                    speaker.face.as_ref().map(|(face, i)| (face.as_str(), *i)),
                )
            })
            .collect();
        assert_eq!(
            evidence,
            [
                (1, false, Some("Vela"), Some(("Cast", 2))),
                (4, false, None, Some(("Other", 4))),
                (6, false, None, None),
                (8, false, None, None),
            ]
        );
    }

    #[test]
    fn dialogue_and_scripts_inherit_speaker_across_pages() {
        let text = concat!(
            ":name[Mira,FaceAsset]\r\n",
            "First message.\r\n",
            ":page\r\n",
            ":script[immediate]\r\n",
            "$gameMessage.add('A word from Mira');\r\n",
            ":end\r\n",
            "Second message.\r\n",
            ":name[\\P[1],OtherAsset]\r\n",
            "Third message.\r\n"
        );
        let mut stats = Stats::default();
        let parts = parts(text, true, &BTreeSet::new(), &mut stats);
        let context: Vec<_> = parts
            .iter()
            .map(|part| {
                let (line, name, speaker, boundary) = part.context();
                (line, name, speaker.name.as_deref(), boundary)
            })
            .collect();
        assert_eq!(
            context,
            [
                (0, true, Some("Mira"), 1),
                (1, false, Some("Mira"), 1),
                (4, false, Some("Mira"), 2),
                (6, false, Some("Mira"), 2),
                (8, false, Some(r"\P[1]"), 3)
            ]
        );
        assert_eq!(stats.blocks, 1);
        assert_eq!(stats.directives, 3);
    }
}
