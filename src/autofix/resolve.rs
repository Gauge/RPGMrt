//! Drawn text back to the extracted line it came from.
//!
//! The screen monitor sees text as the game drew it: message codes already
//! resolved (`\N[1]` is the actor's name, `\V[3]` a number), colour and icon
//! codes gone. An extracted line with codes therefore never equals its own
//! sighting. [`Resolver`] turns each such line into a template (its literal
//! text, with a slot where a code produced text) and finds the one extracted
//! line a drawn text fits. Two lines that fit the same text resolve to
//! neither.

use std::collections::HashMap;

/// Codes that draw no text of their own: colour, icon, font size, waits,
/// position and window toggles.
fn formatting(code: &str) -> bool {
    let Some(rest) = code.strip_prefix('\\') else {
        return false;
    };
    let name: String = rest
        .chars()
        .take_while(char::is_ascii_alphabetic)
        .collect::<String>()
        .to_ascii_uppercase();
    if name.is_empty() {
        return matches!(
            rest.chars().next(),
            Some('{' | '}' | '.' | '|' | '!' | '>' | '<' | '^' | '$')
        );
    }
    matches!(
        name.as_str(),
        "C" | "I" | "FS" | "PX" | "PY" | "FB" | "FI" | "OC" | "OW"
    )
}

/// A line with codes, all of which only format it.
pub(crate) fn formatting_only(source: &str) -> bool {
    let mut codes = crate::codes::matches(source).peekable();
    codes.peek().is_some() && codes.all(|code| formatting(code.as_str()))
}

/// A line as drawn: its formatting codes (raw `\C[2]` or converted) gone.
pub(crate) fn shown(text: &str) -> String {
    let raw = text.replace('\u{1b}', "\\");
    let mut out = String::with_capacity(raw.len());
    let mut offset = 0;
    for code in crate::codes::matches(&raw) {
        out.push_str(&raw[offset..code.start()]);
        if code.as_str() == "\\\\" {
            out.push('\\');
        }
        offset = code.end();
    }
    out.push_str(&raw[offset..]);
    out.trim().to_owned()
}

/// The text a reader sees, without spaces: drawn and authored forms differ
/// in where a code left a space.
fn compact(text: &str) -> String {
    text.chars().filter(|ch| !ch.is_whitespace()).collect()
}

/// The literal pieces of a line, split where a code draws text. `None` when
/// the line has no code at all.
fn pieces(source: &str) -> Option<Vec<String>> {
    let mut out = vec![String::new()];
    let mut offset = 0;
    let mut coded = false;
    for token in crate::codes::matches(source) {
        coded = true;
        out.last_mut()
            .expect("one piece")
            .push_str(&source[offset..token.start()]);
        offset = token.end();
        let code = token.as_str();
        if code == "\\\\" {
            out.last_mut().expect("one piece").push('\\');
        } else if !formatting(code) && !(out.len() > 1 && out.last().is_some_and(String::is_empty))
        {
            // A new slot; codes side by side (`\V[1]\G`) share one.
            out.push(String::new());
        }
    }
    out.last_mut()
        .expect("one piece")
        .push_str(&source[offset..]);
    coded.then(|| out.iter().map(|piece| compact(piece)).collect())
}

struct Template {
    /// Literal pieces; a slot sits between each pair.
    pieces: Vec<String>,
    source: String,
}

impl Template {
    fn fits(&self, text: &str) -> bool {
        let (first, rest) = self.pieces.split_first().expect("a template has pieces");
        let Some(mut tail) = text.strip_prefix(first.as_str()) else {
            return false;
        };
        let (last, middle) = rest.split_last().expect("a template has a slot");
        for piece in middle {
            // A slot holds a name or a number: short, at least one character.
            let Some(at) = tail
                .char_indices()
                .skip(1)
                .take(64)
                .map(|(at, _)| at)
                .find(|&at| tail[at..].starts_with(piece.as_str()))
            else {
                return false;
            };
            tail = &tail[at + piece.len()..];
        }
        tail.strip_suffix(last.as_str())
            .is_some_and(|slot| !slot.is_empty() && slot.chars().count() <= 64)
    }
}

/// Finds the extracted line a drawn text came from.
#[derive(Default)]
pub(crate) struct Resolver {
    /// A coded line whose codes draw no text: its visible form.
    visible: HashMap<String, Option<String>>,
    templates: Vec<Template>,
    /// Templates by the first characters of their first piece, or of their
    /// last piece when the line opens with a slot.
    by_prefix: HashMap<String, Vec<usize>>,
    by_suffix: HashMap<String, Vec<usize>>,
}

const KEY_CHARS: usize = 3;

fn head(text: &str) -> String {
    text.chars().take(KEY_CHARS).collect()
}

fn tail(text: &str) -> String {
    let count = text.chars().count();
    text.chars().skip(count.saturating_sub(KEY_CHARS)).collect()
}

impl Resolver {
    pub(crate) fn new<'a>(sources: impl IntoIterator<Item = &'a str>) -> Self {
        let mut resolver = Self::default();
        for source in sources {
            let Some(pieces) = pieces(source) else {
                continue;
            };
            if pieces.len() == 1 {
                let key = pieces.into_iter().next().expect("one piece");
                if key.is_empty() {
                    continue;
                }
                let entry = resolver
                    .visible
                    .entry(key)
                    .or_insert_with(|| Some(source.to_owned()));
                if entry.as_deref() != Some(source) {
                    *entry = None;
                }
                continue;
            }
            let (first, last) = (&pieces[0], &pieces[pieces.len() - 1]);
            // Text made only of slots would fit anything.
            if pieces.iter().all(|piece| piece.chars().count() < 2) {
                continue;
            }
            let id = resolver.templates.len();
            if first.chars().count() >= KEY_CHARS || last.chars().count() < KEY_CHARS {
                resolver.by_prefix.entry(head(first)).or_default().push(id);
            } else {
                resolver.by_suffix.entry(tail(last)).or_default().push(id);
            }
            resolver.templates.push(Template {
                pieces,
                source: source.to_owned(),
            });
        }
        resolver
    }

    /// The one extracted line `drawn` fits, if exactly one does.
    pub(crate) fn source_for(&self, drawn: &str) -> Option<&str> {
        let visible = compact(&crate::codes::display_text(&drawn.replace('\u{1b}', "\\")));
        if visible.is_empty() {
            return None;
        }
        if let Some(found) = self.visible.get(&visible) {
            return found.as_deref();
        }
        let mut found: Option<&str> = None;
        let prefixes = (0..=KEY_CHARS).map(|n| visible.chars().take(n).collect::<String>());
        let count = visible.chars().count();
        let suffixes =
            (1..=KEY_CHARS).map(|n| visible.chars().skip(count.saturating_sub(n)).collect());
        let candidates = prefixes
            .filter_map(|key| self.by_prefix.get(&key))
            .chain(suffixes.filter_map(|key: String| self.by_suffix.get(&key)))
            .flatten();
        for &id in candidates {
            let template = &self.templates[id];
            if !template.fits(&visible) {
                continue;
            }
            match found {
                Some(source) if source != template.source => return None,
                _ => found = Some(&template.source),
            }
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drawn_line_with_its_codes_resolved_finds_its_source() {
        let resolver = Resolver::new([
            r"\N[1]は剣を手に入れた！",
            r"\C[2]宝箱\C[0]を開けた。",
            r"所持金は\V[3]\Gです。",
            "ただの行",
        ]);
        assert_eq!(
            resolver.source_for("ハロルドは剣を手に入れた！"),
            Some(r"\N[1]は剣を手に入れた！")
        );
        assert_eq!(
            resolver.source_for("\u{1b}C[2]宝箱\u{1b}C[0]を開けた。"),
            Some(r"\C[2]宝箱\C[0]を開けた。")
        );
        assert_eq!(
            resolver.source_for("宝箱を開けた。"),
            Some(r"\C[2]宝箱\C[0]を開けた。")
        );
        assert_eq!(
            resolver.source_for("所持金は120Gです。"),
            Some(r"所持金は\V[3]\Gです。")
        );
        // A plain line is matched directly, not through a template.
        assert_eq!(resolver.source_for("ただの行"), None);
        assert_eq!(
            resolver.source_for("は剣を手に入れた！"),
            None,
            "a slot holds text"
        );
        assert_eq!(resolver.source_for("別の文章です"), None);
    }

    #[test]
    fn two_lines_that_fit_the_same_text_resolve_to_neither() {
        let resolver = Resolver::new([r"\N[1]は眠った。", r"\N[2]は眠った。"]);
        assert_eq!(resolver.source_for("マリアは眠った。"), None);
    }
}
