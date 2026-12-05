//! The parts of a line that an answer must repeat unchanged. The plugin makes
//! the same check (`unity/RPGTTranslate/Codes.cs`); keep the two alike.

use std::collections::HashMap;

/// Rich-text tags, and XUnity's number placeholders (`{{A}}` is sent as `ZMCZ`).
pub fn find(text: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut at = 0;
    while at < text.len() {
        let rest = &text[at..];
        match length(rest) {
            Some(length) => {
                found.push(&rest[..length]);
                at += length;
            }
            None => at += rest.chars().next().map_or(1, char::len_utf8),
        }
    }
    found
}

/// Whether a line has more numbers than XUnity can tell apart (32). It would
/// show some of them in the place of others.
pub fn too_many_numbers(text: &str) -> bool {
    let more = |part: &[u8]| matches!(part, [b'Z', b'M', b'c'..=b'|', b'Z']);
    text.as_bytes().windows(4).any(more)
}

fn length(text: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    match bytes {
        [b'Z', b'M', b'C'..=b'b', b'Z', ..] => Some(4),
        [b'{', b'{', b'A'..=b'`', b'}', b'}', ..] => Some(5),
        [b'<', rest @ ..] => {
            let name = rest.strip_prefix(b"/").unwrap_or(rest);
            let first = name.first()?;
            if *first != b'#' && !first.is_ascii_alphabetic() {
                return None;
            }
            let end = text[1..].find(['<', '>'])? + 1;
            (bytes[end] == b'>').then_some(end + 1)
        }
        _ => None,
    }
}

/// Same codes the same number of times, with no tag closed before it opens.
pub(crate) fn intact(wanted: &[String], answer: &str) -> bool {
    let found = find(answer);
    if found.iter().eq(wanted.iter()) {
        return true;
    }
    let sorted = |mut codes: Vec<String>| {
        codes.sort();
        codes
    };
    if sorted(found.iter().map(|code| code.to_string()).collect()) != sorted(wanted.to_vec()) {
        return false;
    }
    let mut open: HashMap<String, i32> = HashMap::new();
    found
        .iter()
        .filter(|code| code.starts_with('<'))
        .all(|tag| {
            let closes = tag.starts_with("</");
            let depth = open.entry(name(tag)).or_default();
            *depth += if closes { -1 } else { 1 };
            *depth >= 0
        })
}

fn name(tag: &str) -> String {
    if tag.starts_with("<#") {
        return "color".into();
    }
    let name = tag.trim_start_matches(['<', '/']);
    name.split(['=', ' ', '/', '>'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agrees_with_the_plugin() {
        let check = |from: &str, to: &str| {
            let codes: Vec<String> = find(from).into_iter().map(str::to_owned).collect();
            intact(&codes, to)
        };
        // The same cases as unity/RPGTTranslate/tests/Program.cs.
        assert!(check("<b>x</b> ZMCZ", "<b>y</b> ZMCZ"));
        assert!(check("ZMCZ a ZMDZ", "ZMDZ b ZMCZ"));
        assert!(!check("x ZM`Z", "x"));
        assert!(check(
            "<color=red>a</color><color=#fff>b</color>",
            "<color=#fff>b</color><color=red>a</color>"
        ));
        assert!(check(
            "<#ff0000>a</color>b<i>c</i>",
            "<i>c</i><#ff0000>a</color>"
        ));
        assert!(!check("<b>x</b>", "x"));
        assert!(!check("x ZMCZ", "x"));
        assert!(!check("x ZMCZ", "x ZMDZ"));
        assert!(!check("x", "<b>x</b>"));
        assert!(!check("<b>x</b>", "</b>x<b>"));
        assert!(!too_many_numbers("ZMCZ ZMbZ"));
        assert!(too_many_numbers("ZMCZ ZMcZ"));
        assert!(find("<注意> 1 < 2 <b <").is_empty());
        assert_eq!(find("{{A}}漢<a <b>"), ["{{A}}", "<b>"]);
    }
}
