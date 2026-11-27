use crate::codes::{code_scan_issue, raw_codes_ok, tag_tokens, TagKind};
use anyhow::{ensure, Result};
use std::collections::HashMap;

#[derive(Debug)]
pub(crate) struct Tag<'a> {
    pub(crate) markup: String,
    pub(crate) raw: &'a str,
    pub(crate) kind: TagKind,
}

/// One tagged line and the information needed to restore its format byte for byte.
#[derive(Debug)]
pub struct TaggedLine<'a> {
    original: &'a str,
    pub(crate) tags: Vec<Tag<'a>>,
    head: &'a str,
    tail: &'a str,
    pub text: String,
}

impl<'a> TaggedLine<'a> {
    pub fn new(original: &'a str) -> Result<Self> {
        ensure!(
            code_scan_issue(original).is_none(),
            "control-code input exceeds limit"
        );
        let mut tokens = tag_tokens(original);
        let mut start = 0;
        let mut end = original.len();
        let leading = tokens
            .iter()
            .take_while(|token| {
                if token.kind == TagKind::Timing
                    && original[start..token.span.start].trim().is_empty()
                {
                    start = token.span.end;
                    true
                } else {
                    false
                }
            })
            .count();
        let trailing = tokens[leading..]
            .iter()
            .rev()
            .take_while(|token| {
                if token.kind == TagKind::Timing && original[token.span.end..end].trim().is_empty()
                {
                    end = token.span.start;
                    true
                } else {
                    false
                }
            })
            .count();
        tokens.truncate(tokens.len() - trailing);
        let tokens = &tokens[leading..];

        // Accept pairs only when their intervals can be nested. A state
        // assignment without a matching reset stays an ordered atomic code.
        let mut pairs = vec![None; tokens.len()];
        let mut color = None;
        let mut sizes = Vec::new();
        for (index, token) in tokens.iter().enumerate() {
            let opening = match token.kind {
                TagKind::Color => {
                    color = Some(index);
                    None
                }
                TagKind::ColorReset => color.take(),
                TagKind::SizeUp => {
                    sizes.push(index);
                    None
                }
                TagKind::SizeDown => sizes.pop(),
                _ => None,
            };
            if let Some(open) = opening {
                pairs[open] = Some(index);
                pairs[index] = Some(open);
            }
        }

        // Independent engine states can cross. Preserve the first closing
        // pair and keep the crossing assignment as two ordered atomic codes.
        let mut opened = Vec::new();
        for index in 0..pairs.len() {
            let Some(partner) = pairs[index] else {
                continue;
            };
            if index < partner {
                opened.push(index);
                continue;
            }
            while let Some(open) = opened.pop() {
                if open == partner {
                    break;
                }
                let close = pairs[open].take().expect("open pair has a close");
                pairs[close] = None;
            }
        }

        let mut tags: Vec<Tag<'_>> = Vec::with_capacity(tokens.len());
        let mut occurrences = HashMap::<&str, usize>::new();
        let mut text = String::with_capacity(original.len());
        let mut pos = start;
        for (index, token) in tokens.iter().enumerate() {
            text.push_str(&original[pos..token.span.start]);
            let raw = &original[token.span.clone()];
            let markup = match pairs[index] {
                Some(open) if open < index => format!("</{}", &tags[open].markup[1..]),
                partner => {
                    let base = token.name.as_str();
                    let count = occurrences.entry(base).or_default();
                    *count += 1;
                    let name = if *count == 1 {
                        base.to_string()
                    } else {
                        format!("{base}-{count}")
                    };
                    if partner.is_some() {
                        format!("<{name}>")
                    } else {
                        format!("<{name}/>")
                    }
                }
            };
            text.push_str(&markup);
            tags.push(Tag {
                markup,
                raw,
                kind: token.kind,
            });
            pos = token.span.end;
        }
        text.push_str(&original[pos..end]);
        Ok(Self {
            original,
            tags,
            head: &original[..start],
            tail: &original[end..],
            text,
        })
    }

    /// Reject missing, repeated and unexpected markup and changes to engine state.
    pub fn restore(&self, reply: &str) -> Option<String> {
        let mut fixed = self
            .tags
            .iter()
            .enumerate()
            .filter(|(_, tag)| tag.kind != TagKind::Movable);
        let indexes: HashMap<_, _> = self
            .tags
            .iter()
            .enumerate()
            .map(|(index, tag)| (tag.markup.as_str(), index))
            .collect();
        let mut seen = vec![false; self.tags.len()];
        let mut out = self.head.to_string();
        let mut remaining = reply;
        while let Some(index) = remaining.find(['<', '>']) {
            let (text, rest) = remaining.split_at(index);
            let end = rest.find('>')?;
            let markup = &rest[..=end];
            let id = *indexes.get(markup)?;
            let tag = &self.tags[id];
            if std::mem::replace(&mut seen[id], true)
                || (tag.kind != TagKind::Movable && fixed.next()?.0 != id)
            {
                return None;
            }
            out.push_str(text);
            out.push_str(tag.raw);
            remaining = &rest[end + 1..];
        }
        out.push_str(remaining);
        out.push_str(self.tail);
        (seen.into_iter().all(|value| value) && raw_codes_ok(self.original, &out)).then_some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_pairs_movable_arguments_and_edge_timing() {
        let line = TaggedLine::new(r" \.\>\C[2]Go, \N[1] %1\C[0]\<   \! ").unwrap();
        assert_eq!(line.text, "<c2>Go, <n1/> <p1/></c2>");
        assert_eq!(line.restore(&line.text).as_deref(), Some(line.original));
        assert_eq!(
            line.restore("<p1/><c2>Ve, <n1/></c2>").as_deref(),
            Some(r" \.\>%1\C[2]Ve, \N[1]\C[0]\<   \! ")
        );
        for invalid in [
            "<c2>Go</c2>",
            "</c2><c2><p1/><n1/>",
            "<c2><n1/><n1/></c2>",
            "<c2><n1/><p1/></c2><extra/>",
        ] {
            assert!(line.restore(invalid).is_none());
        }
    }

    #[test]
    fn nested_sizes_and_crossing_color_state_round_trip() {
        for source in [
            r"\{A\{B\}C\}",
            r"\{A\C[1]B\}C\C[0]",
            r"\C[1]A\C[2]B\C[0]",
            r"if(s[1]) A < B > C §",
            r"\. \!",
        ] {
            let line = TaggedLine::new(source).unwrap();
            assert_eq!(line.restore(&line.text).as_deref(), Some(source));
        }
    }
}
