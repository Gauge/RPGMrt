//! Dialogue inside command-heavy TextAssets. Detect the script shape before
//! interpreting square brackets, since ordinary prose can contain them too.

use std::collections::HashMap;

const COMMAND_BYTES: usize = 512;

#[derive(Clone, Copy)]
struct Command<'a> {
    name: &'a str,
    end: usize,
    has_arguments: bool,
    has_assignments: bool,
}

impl Command<'_> {
    fn line_break(self) -> bool {
        ["r", "br", "newline", "linebreak"]
            .iter()
            .any(|name| self.name.eq_ignore_ascii_case(name))
            && !self.has_arguments
    }

    fn click_wait(self) -> bool {
        ["l", "pause", "wait", "click"]
            .iter()
            .any(|name| self.name.eq_ignore_ascii_case(name))
            && !self.has_arguments
    }
}

enum Piece<'a> {
    Text(&'a str),
    Control(Command<'a>),
}

fn identifier(bytes: &[u8], at: &mut usize) -> bool {
    if !bytes.get(*at).is_some_and(u8::is_ascii_alphabetic) {
        return false;
    }
    while bytes
        .get(*at)
        .is_some_and(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
    {
        *at += 1;
    }
    true
}

fn whitespace(bytes: &[u8], at: &mut usize) {
    while matches!(bytes.get(*at), Some(b' ' | b'\t')) {
        *at += 1;
    }
}

fn value(bytes: &[u8], at: &mut usize) -> Option<()> {
    if let quote @ (b'\'' | b'"') = *bytes.get(*at)? {
        *at += 1;
        loop {
            match *bytes.get(*at)? {
                c if c == quote => {
                    *at += 1;
                    return Some(());
                }
                b'\\' => *at += 2,
                _ => *at += 1,
            }
        }
    }
    let start = *at;
    while bytes
        .get(*at)
        .is_some_and(|c| !c.is_ascii_whitespace() && !matches!(c, b'[' | b']'))
    {
        *at += 1;
    }
    (*at > start).then_some(())
}

fn command(text: &str) -> Option<Command<'_>> {
    let bytes = &text.as_bytes()[..text.len().min(COMMAND_BYTES)];
    let mut at = 1;
    if !identifier(bytes, &mut at) {
        return None;
    }
    let name = &text[1..at];
    let mut has_arguments = false;
    let mut has_assignments = false;
    loop {
        if bytes.get(at) == Some(&b']') {
            return Some(Command {
                name,
                end: at + 1,
                has_arguments,
                has_assignments,
            });
        }
        if !matches!(bytes.get(at), Some(b' ' | b'\t')) {
            return None;
        }
        whitespace(bytes, &mut at);
        if bytes.get(at) == Some(&b']') {
            continue;
        }
        let mut key_end = at;
        if identifier(bytes, &mut key_end) {
            whitespace(bytes, &mut key_end);
            if bytes.get(key_end) == Some(&b'=') {
                at = key_end + 1;
                whitespace(bytes, &mut at);
                has_assignments = true;
            }
        }
        value(bytes, &mut at)?;
        has_arguments = true;
    }
}

fn pieces(line: &str) -> impl Iterator<Item = Piece<'_>> {
    let mut rest = line;
    std::iter::from_fn(move || {
        if rest.is_empty() {
            return None;
        }
        let next = rest
            .match_indices('[')
            .find_map(|(at, _)| command(&rest[at..]).map(|tag| (at, tag)));
        match next {
            Some((0, tag)) => {
                rest = &rest[tag.end..];
                Some(Piece::Control(tag))
            }
            Some((at, _)) => {
                let text = &rest[..at];
                rest = &rest[at..];
                Some(Piece::Text(text))
            }
            None => Some(Piece::Text(std::mem::take(&mut rest))),
        }
    })
}

fn ignored(line: &str) -> bool {
    line.is_empty() || line.starts_with([';', '*', '#', '@']) || line.starts_with("//")
}

fn is_script(text: &str) -> bool {
    let mut directive_rows = 0;
    let mut tagged_rows = 0;
    let mut tails = HashMap::new();
    for line in text.lines().map(str::trim).filter(|line| !ignored(line)) {
        let mut prose = false;
        let mut controls = 0;
        let mut has_assignments = false;
        let mut tail_bytes = 0;
        let mut tail_controls = 0;
        let mut wait = false;
        let mut wait_and_break = false;
        for piece in pieces(line) {
            match piece {
                Piece::Text(text) => {
                    prose |= text.chars().any(char::is_alphabetic);
                    tail_bytes = 0;
                    tail_controls = 0;
                    wait = false;
                    wait_and_break = false;
                }
                Piece::Control(tag) => {
                    controls += 1;
                    has_assignments |= tag.has_assignments;
                    tail_bytes += tag.end;
                    tail_controls += 1;
                    wait_and_break = wait && tag.line_break();
                    wait = tag.click_wait();
                }
            }
        }
        if !prose {
            directive_rows += usize::from(has_assignments);
        } else if controls > 0 {
            // Even a one-line script can carry a click wait and a line break.
            if wait_and_break {
                return true;
            }
            tagged_rows += 1;
            if tail_controls >= 2 {
                let count = tails.entry(&line[line.len() - tail_bytes..]).or_insert(0);
                *count += 1;
                if *count == 3 {
                    return true;
                }
            }
        }
        if directive_rows >= 3 || directive_rows >= 1 && tagged_rows >= 3 {
            return true;
        }
    }
    false
}

fn display_span(text: &str) -> bool {
    if ignored(text) {
        return false;
    }
    // Skip filenames and malformed directives in a recognized script.
    let unfinished_command = text
        .as_bytes()
        .windows(2)
        .any(|pair| pair[0] == b'[' && pair[1].is_ascii_alphabetic());
    let file = text.rsplit_once('.').is_some_and(|(stem, ext)| {
        !stem.is_empty()
            && (1..=8).contains(&ext.len())
            && ext.bytes().all(|c| c.is_ascii_alphanumeric())
            && ext.bytes().any(|c| c.is_ascii_alphabetic())
    });
    !file && !unfinished_command
}

/// Strip commands only after recognizing a script. An explicit break can
/// join adjacent spans. Other commands and empty rows end the current span.
pub(super) fn collect(text: &str, mut emit: impl FnMut(usize, &str)) -> bool {
    if !is_script(text) {
        return false;
    }
    let mut output = String::new();
    let mut start = 0;
    let mut line_break = false;
    let mut code = false;
    let flush = |out: &mut String, start, emit: &mut dyn FnMut(usize, &str)| {
        if !out.is_empty() {
            emit(start, out);
            out.clear();
        }
    };
    for (index, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.eq_ignore_ascii_case("[endscript]") {
            code = false;
            continue;
        }
        if line.eq_ignore_ascii_case("[iscript]") {
            code = true;
        }
        if code || ignored(line) {
            flush(&mut output, start, &mut emit);
            line_break = false;
            continue;
        }
        let mut parts = pieces(line).peekable();
        if !line_break && !matches!(parts.peek(), Some(Piece::Control(tag)) if tag.line_break()) {
            flush(&mut output, start, &mut emit);
        }
        for piece in parts {
            match piece {
                Piece::Control(tag) if tag.line_break() => {
                    line_break = !output.is_empty();
                }
                Piece::Control(_) => {
                    flush(&mut output, start, &mut emit);
                    line_break = false;
                }
                Piece::Text(text) => {
                    let text = text.trim();
                    if !display_span(text) || text.len() > super::MAX_LINE_BYTES {
                        flush(&mut output, start, &mut emit);
                        line_break = false;
                        continue;
                    }
                    if output.len() + text.len() + usize::from(line_break) > super::MAX_LINE_BYTES {
                        flush(&mut output, start, &mut emit);
                        line_break = false;
                    }
                    if output.is_empty() {
                        start = index + 1;
                    }
                    if line_break {
                        output.push('\n');
                    }
                    output.push_str(text);
                    line_break = false;
                }
            }
        }
    }
    flush(&mut output, start, &mut emit);
    true
}
