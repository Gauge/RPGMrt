//! XUnity's two text formats. Checked against XUnity.AutoTranslator 5.6.3.1
//! (`Utilities/TextHelper.cs`, `TextTranslationCache.cs`).

/// One line of a translation file, or `None` when the format can't hold it.
/// Lines that can't be written still reach the app through the bridge.
pub(crate) fn translation_line(original: &str, translation: &str) -> Option<String> {
    // XUnity reads these as patterns, and looks for them after unescaping.
    if original.is_empty()
        || translation.is_empty()
        || original.starts_with("r:")
        || original.starts_with("sr:")
    {
        return None;
    }
    let mut line = String::with_capacity(original.len() + translation.len() + 2);
    let (original, translation) = (&placeholders(original), &placeholders(translation));
    escape(&mut line, original);
    // `#set` and the like are commands, with or without spaces before them.
    if line.trim_start().starts_with('#') {
        line = line.replacen('#', "\\u0023", 1);
    }
    line.push('=');
    escape(&mut line, translation);
    Some(line)
}

/// XUnity asks with `ZMCZ` where its files have `{{A}}`.
fn placeholders(text: &str) -> String {
    let mut text = text.to_owned();
    for letter in b'A'..=b'`' {
        if !text.contains("ZM") {
            break;
        }
        let asked = format!("ZM{}Z", char::from(letter + 2));
        text = text.replace(&asked, &format!("{{{{{}}}}}", char::from(letter)));
    }
    text
}

fn escape(to: &mut String, text: &str) {
    for (at, c) in text.char_indices() {
        let rest = &text[at + c.len_utf8()..];
        match c {
            '\\' => to.push_str("\\\\"),
            '=' => to.push_str("\\="),
            '\n' => to.push_str("\\n"),
            '\r' => to.push_str("\\r"),
            // `//` starts a comment, and `%3D` is an old form of `=`.
            '/' if rest.starts_with('/') => to.push_str("\\u002f"),
            '%' if rest.starts_with("3D") => to.push_str("\\u0025"),
            _ => to.push(c),
        }
    }
}

/// Sets values in an INI file and leaves every other line as it is.
pub(crate) fn set_ini(old: &str, values: &[(&str, &str, &str)]) -> String {
    let mut lines: Vec<String> = old.lines().map(str::to_owned).collect();
    for (section, key, value) in values {
        let header = format!("[{section}]");
        // XUnity saves the file with a byte-order mark.
        let start = lines
            .iter()
            .position(|line| line.trim_start_matches('\u{feff}').trim() == header);
        let start = start.unwrap_or_else(|| {
            lines.push(header);
            lines.len() - 1
        });
        let end = lines[start + 1..]
            .iter()
            .position(|line| line.trim_start().starts_with('['))
            .map_or(lines.len(), |length| start + 1 + length);
        let wanted = format!("{key}={value}");
        let found = (start + 1..end).find(|&at| {
            lines[at]
                .split_once('=')
                .is_some_and(|(name, _)| name.trim() == *key)
        });
        match found {
            Some(at) => {
                let same = lines[at]
                    .split_once('=')
                    .is_some_and(|(_, old)| old.trim() == *value);
                if !same {
                    lines[at] = wanted;
                }
            }
            None => lines.insert(start + 1, wanted),
        }
    }
    let ending = if old.contains("\r\n") { "\r\n" } else { "\n" };
    let text: String = lines
        .iter()
        .flat_map(|line| [line.as_str(), ending])
        .collect();
    // An unchanged file keeps its exact bytes, whatever its last line ending.
    if text.lines().eq(old.lines()) {
        old.to_owned()
    } else {
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// XUnity's `ReadTranslationLineAndDecode`, step for step.
    fn decode(line: &str) -> Option<(String, String)> {
        let s: Vec<char> = line.chars().collect();
        let (mut parts, mut now, mut i) = (Vec::new(), String::new(), 0);
        while i < s.len() {
            match s[i] {
                '\\' if i + 1 < s.len() => {
                    i += 1;
                    match s[i] {
                        c @ ('=' | '\\') => now.push(c),
                        'n' => now.push('\n'),
                        'r' => now.push('\r'),
                        'u' => {
                            let code: String = s[i + 1..i + 5].iter().collect();
                            now.push(
                                char::from_u32(u32::from_str_radix(&code, 16).unwrap()).unwrap(),
                            );
                            i += 4;
                        }
                        c => now.extend(['\\', c]),
                    }
                }
                '=' => parts.push(std::mem::take(&mut now)),
                '%' if s[i + 1..].starts_with(&['3', 'D']) => {
                    now.push('=');
                    i += 2;
                }
                '/' if s.get(i + 1) == Some(&'/') => break,
                c => now.push(c),
            }
            i += 1;
        }
        parts.push(now);
        (parts.len() == 2).then(|| (parts.remove(0), parts.remove(0)))
    }

    #[test]
    fn xunity_reads_back_what_was_written() {
        for text in [
            "plain",
            "a=b",
            r"C:\new",
            "two\nlines\r\n",
            "http://x//",
            "///",
            "100%3D",
            "%%3D3D",
            "<#ff0000>a</color>",
            "漢字😀",
            "\\",
            "ends\\\\",
            " #set level 1",
            "#enable x",
            "a/",
            "//",
            "ends/",
        ] {
            let line = translation_line(text, text).unwrap();
            assert!(!line.contains(['\n', '\r']), "{line}");
            assert!(!line.trim().starts_with('#'), "{line}");
            assert_eq!(decode(&line), Some((text.into(), text.into())), "{line}");
        }
        assert_eq!(
            translation_line("ZMCZ: ZMDZ/ZM", "ZMDZ ZMCZ").unwrap(),
            "{{A}}: {{B}}/ZM={{B}} {{A}}"
        );
        assert_eq!(translation_line("ZMbZ", "a").unwrap(), "{{`}}=a");
        for text in ["", "r:a", "sr:a"] {
            assert_eq!(translation_line(text, "x"), None, "{text}");
        }
        assert_eq!(translation_line("x", ""), None);
    }

    #[test]
    fn ini_keeps_other_values_and_settles() {
        let values = [("A", "x", "1"), ("B", "y", "2"), ("A", "z", "")];
        let first = set_ini("", &values);
        assert_eq!(set_ini(&first, &values), first);
        let old = "; note\r\n[A]\r\nx = 9\r\nkeep=1\r\n\r\n[C]\r\nx=5";
        let new = set_ini(old, &values);
        assert_eq!(
            new,
            "; note\r\n[A]\r\nz=\r\nx=1\r\nkeep=1\r\n\r\n[C]\r\nx=5\r\n[B]\r\ny=2\r\n"
        );
        let same = "[A]\r\nx = 1\r\nz=\r\n[B]\r\ny=2";
        assert_eq!(set_ini(same, &values), same);
        let saved = "\u{feff}[A]\r\nx=1\r\nz=\r\n\r\n[B]\r\ny=2\r\n";
        assert_eq!(set_ini(saved, &values), saved);
    }
}
