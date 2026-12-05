//! Detect punctuation and encoding artifacts that would survive in game text.

use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

const PATTERNS: [&str; 13] = [
    "unmatched ]",
    "unmatched {",
    "unmatched }",
    "} else",
    "{ followed by trailing whitespace",
    "#digits tail",
    "unmatched ]]",
    "U+200B",
    "U+200C",
    "U+200D",
    "U+2060",
    "U+FEFF",
    "U+FFFD",
];

#[derive(Default, Deserialize, Serialize)]
pub(crate) struct AnswerStructure([usize; PATTERNS.len()]);

impl AnswerStructure {
    pub(crate) fn source(text: &str) -> Self {
        Self::scan(text, true)
    }

    fn scan(text: &str, source: bool) -> Self {
        static ELSE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\}\s*else\b").unwrap());
        static NUMBER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"#[0-9]+").unwrap());
        static FACE: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r#"[:;=8xX][-^']?[\]{}]"#).unwrap());

        let mut counts = [0; PATTERNS.len()];
        if !text.contains([
            '{', '}', ']', '#', '\u{200b}', '\u{200c}', '\u{200d}', '\u{2060}', '\u{feff}',
            '\u{fffd}',
        ]) && !(source && text.contains(['］', '】', '〕', '〗']))
        {
            return Self(counts);
        }
        let text = super::display_text(text);
        let mut faces = FACE
            .find_iter(&text)
            .filter_map(|face| {
                let before = text[..face.start()].chars().next_back();
                let after = text[face.end()..].chars().next();
                (before.is_none_or(|c| c.is_whitespace() || "([：\"“".contains(c))
                    && after.is_none_or(|c| c.is_whitespace() || ".,!?;)\"”".contains(c)))
                .then_some(face.end() - 1)
            })
            .peekable();
        let mut brackets = Vec::new();
        for (at, ch) in text.char_indices() {
            let face = faces.next_if_eq(&at).is_some();
            match ch {
                '[' | '［' | '【' | '〔' | '〖' => brackets.push('['),
                '{' if !face => brackets.push('{'),
                ']' | '］' | '】' | '〕' | '〗' => {
                    if brackets.last() == Some(&'[') {
                        brackets.pop();
                    } else if (ch == ']' || source) && !face {
                        counts[0] += 1;
                        if text.as_bytes().get(at.wrapping_sub(1)) == Some(&b']')
                            || text.as_bytes().get(at + 1) == Some(&b']')
                        {
                            counts[6] += 1;
                        }
                    }
                }
                '}' => {
                    if brackets.last() == Some(&'{') {
                        brackets.pop();
                    } else if !face {
                        counts[2] += 1;
                    }
                }
                '\u{200b}' => counts[7] += 1,
                '\u{200c}' => counts[8] += 1,
                '\u{200d}' => counts[9] += 1,
                '\u{2060}' => counts[10] += 1,
                '\u{feff}' => counts[11] += 1,
                '\u{fffd}' => counts[12] += 1,
                _ => {}
            }
        }
        counts[1] = brackets.into_iter().filter(|c| *c == '{').count();
        if text.contains('}') {
            counts[3] = ELSE.find_iter(&text).count();
        }
        counts[4] = if source {
            counts[1]
        } else {
            usize::from(
                counts[1] > 0
                    && text.trim_end().ends_with('{')
                    && text.ends_with(char::is_whitespace),
            )
        };
        if text.contains('#') {
            counts[5] = if source {
                // An authored numbered label can move to the end in translation.
                NUMBER.find_iter(&text).count()
            } else {
                text.lines()
                    .filter(|line| {
                        NUMBER
                            .find_iter(line)
                            .last()
                            .is_some_and(|m| line[m.end()..].trim().is_empty())
                    })
                    .count()
            };
        }
        Self(counts)
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.iter().all(|count| *count == 0)
    }

    fn added<'a>(&'a self, source: &'a Self) -> impl Iterator<Item = &'static str> + 'a {
        self.0
            .iter()
            .zip(&source.0)
            .zip(PATTERNS)
            .filter_map(|((after, before), pattern)| (after > before).then_some(pattern))
    }

    pub(crate) fn rejects(&self, answer: &str) -> bool {
        Self::scan(answer, false).added(self).next().is_some()
    }
}

/// Names the structural artifacts introduced by an answer. The labels can be
/// aggregated without keeping source or answer text.
pub fn structural_garbage(source: &str, answer: &str) -> Vec<&'static str> {
    let answer = AnswerStructure::scan(answer, false);
    if answer.is_empty() {
        Vec::new()
    } else {
        answer.added(&AnswerStructure::source(source)).collect()
    }
}

pub(crate) fn has_structural_garbage(source: &str, answer: &str) -> bool {
    let answer = AnswerStructure::scan(answer, false);
    !answer.is_empty()
        && answer
            .added(&AnswerStructure::source(source))
            .next()
            .is_some()
}

#[cfg(test)]
mod tests {
    use super::structural_garbage;
    use crate::scriptcheck::safe_to_inject;

    #[test]
    fn rejects_artifacts_introduced_in_the_middle_or_at_the_end() {
        for (answer, pattern) in [
            ("The door is sealed.]\u{200b}", "U+200B"),
            ("The lights went out.]]} else: {", "} else"),
            ("The sign disappeared.]  #1", "#digits tail"),
            ("Check the hinges.]}\u{fffd}{\u{fffd}", "U+FFFD"),
            ("White stone.]", "unmatched ]"),
            ("Check } the hinges.", "unmatched }"),
            ("Check { the hinges.", "unmatched {"),
            ("Open it. { ", "{ followed by trailing whitespace"),
            ("Open it.]]", "unmatched ]]"),
            ("Open\u{200c} it.", "U+200C"),
            ("Open\u{200d} it.", "U+200D"),
            ("Open\u{2060} it.", "U+2060"),
            ("Open\u{feff} it.", "U+FEFF"),
        ] {
            assert!(
                structural_garbage("扉を開けて。", answer).contains(&pattern),
                "{answer}"
            );
            assert!(!safe_to_inject("扉を開けて。", answer), "{answer}");
        }
    }

    #[test]
    fn allows_balanced_or_authored_punctuation_emoticons_and_control_codes() {
        for (source, answer) in [
            ("【鍵】を入手。", "[Key] acquired."),
            ("[[鍵]]を入手。", "[[Key]] acquired."),
            ("鍵を入手。", "Got the key. :] :-} :-{ ^_^"),
            ("鍵を入手。", "Found the key {inside the vault}."),
            ("サンプル]表示", "Sample] displayed"),
            ("命令: } else: {", "Command: } else: {"),
            ("番号 #42 を受け取る。", "Item #42"),
            ("後半の表示】", "End of label]"),
            ("絵文字 👩‍👩‍👧", "Emoji 👩‍👩‍👧"),
            (r"\C[3]鍵\C[0]\{を入手。\}", r"\C[3]Key\C[0]\{ acquired.\}"),
            ("§1§鍵を入手。", "§1§Found the key."),
        ] {
            assert_eq!(
                structural_garbage(source, answer),
                Vec::<&str>::new(),
                "{answer}"
            );
            assert!(safe_to_inject(source, answer), "{answer}");
        }
        assert!(structural_garbage("テスト]", "Check]]").contains(&"unmatched ]"));
        assert!(structural_garbage("テスト\u{200b}", "Check\u{200c}").contains(&"U+200C"));
    }
}
