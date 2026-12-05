//! A JavaScript *string-literal* lexer — the safety layer under every rewrite
//! of a game's own code.
//!
//! Script event commands (codes 355/655) are JavaScript that the engine
//! `eval`s, and in real games a large part of what the player reads is typed
//! inside them (`$gameMessage.add('…')`,
//! `BattleManager._logWindow.push('addText', '…')`). Translating such a command
//! means rewriting *one string literal inside a program*, which is only safe if
//! we know exactly where that literal ends.
//!
//! This lexer does that and nothing else. It never parses the language: it
//! reports which byte ranges of a document are string literals (and which are
//! comments, so their apostrophes are never mistaken for one), and it produces
//! a **skeleton** — the document with every literal's content replaced by a
//! single marker. The skeleton is the invariant a rewrite is measured against:
//! two documents that share a skeleton, a literal count and a literal order are
//! the same program with different words in it.
//!
//! Deliberate limits, stated rather than assumed:
//! * Regex literals are *recognised* (so their quotes and backslashes are
//!   skipped) with the classic "was a value just completed?" test. That test is
//!   a heuristic, and it is the only heuristic here.
//! * A document with an unterminated literal or an unclosed block comment lexes
//!   to [`Doc::broken`], which every caller must treat as "do not rewrite".
//! * Template literals containing `${ … }` report [`Lit::substitution`]: their
//!   value is built from live expressions, which is not a translation target.

/// One string literal: the byte range of its **content** (between the quotes),
/// the delimiter it was written with, and the value JavaScript would build.
#[derive(Clone, Debug, PartialEq)]
pub struct Lit {
    pub start: usize,
    pub end: usize,
    pub quote: char,
    pub value: String,
    /// A template literal with at least one `${ … }` hole.
    pub substitution: bool,
}

/// What a document is made of.
#[derive(Clone, Debug)]
pub struct Doc {
    /// Literals in source order.
    pub lits: Vec<Lit>,
    /// The document with every literal's content replaced by `§`.
    pub skeleton: String,
    /// An unterminated literal or comment: nothing in here may be rewritten.
    pub broken: bool,
    non_code: Vec<std::ops::Range<usize>>,
}

pub(crate) struct Token<'a> {
    pub text: &'a str,
    pub start: usize,
    pub end: usize,
    pub literal: Option<usize>,
}

impl Doc {
    /// Whether byte `at` lies outside literals, comments and regex bodies.
    pub(crate) fn is_code_at(&self, at: usize) -> bool {
        let i = self.non_code.partition_point(|span| span.end <= at);
        !self.non_code.get(i).is_some_and(|span| span.contains(&at))
    }

    pub(crate) fn block_comments<'a>(&'a self, source: &'a str) -> impl Iterator<Item = &'a str> {
        self.non_code.iter().filter_map(move |span| {
            let text = &source[span.clone()];
            text.starts_with("/*").then_some(text)
        })
    }

    /// Give small structural analyses code tokens without exposing comments,
    /// regular expression contents or quoted text as executable identifiers.
    pub(crate) fn tokens<'a>(&self, source: &'a str) -> Vec<Token<'a>> {
        let mut out = Vec::new();
        let mut opaque = self.non_code.iter().peekable();
        let mut literals = self.lits.iter().enumerate().peekable();
        let mut start = 0;
        while start < source.len() {
            let mut literal = None;
            let end = if let Some(span) = opaque.next_if(|span| span.start == start) {
                literal = literals
                    .next_if(|(_, lit)| lit.start == start + 1)
                    .map(|(i, _)| i);
                if literal.is_none()
                    && (source[start..].starts_with("//") || source[start..].starts_with("/*"))
                {
                    start = span.end;
                    continue;
                }
                span.end
            } else {
                let tail = &source[start..];
                let ch = tail.chars().next().unwrap();
                if ch.is_whitespace() {
                    start += ch.len_utf8();
                    continue;
                }
                if identifier_byte(ch) {
                    tail.find(|c: char| c.is_whitespace() || !identifier_byte(c))
                        .map_or(source.len(), |n| start + n)
                } else {
                    const OPERATORS: &[&str] = &[
                        "===", "!==", ">>>", "**=", "&&=", "||=", "??=", "<<=", ">>=", "==", "!=",
                        "<=", ">=", "=>", "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "++",
                        "--", "&&", "||", "??", "?.", "**", "<<", ">>",
                    ];
                    start
                        + OPERATORS
                            .iter()
                            .find(|op| tail.starts_with(**op))
                            .map_or(ch.len_utf8(), |op| op.len())
                }
            };
            out.push(Token {
                text: &source[start..end],
                start,
                end,
                literal,
            });
            start = end;
        }
        out
    }

    pub fn lit_at(&self, at: usize) -> Option<&Lit> {
        self.lits.iter().find(|l| l.start <= at && at <= l.end)
    }
}

/// A single ASCII identifier can be a dispatch token even in a text field.
fn identifier_byte(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || matches!(ch, '$' | '_') || !ch.is_ascii()
}

pub(crate) fn ascii_identifier(value: &str) -> bool {
    let mut bytes = value.bytes();
    bytes
        .next()
        .is_some_and(|b| b.is_ascii_alphabetic() || b"_$".contains(&b))
        && bytes.all(|b| b.is_ascii_alphanumeric() || b"_$".contains(&b))
}

/// Plugin editors store executable expressions and function bodies as strings.
/// Use ECMAScript grammar to distinguish them from punctuation in prose.
pub(crate) fn is_plugin_code(value: &str, bare_identifiers: bool) -> bool {
    use boa_ast::{
        visitor::{VisitWith, Visitor},
        Expression,
    };
    use boa_interner::Interner;
    use boa_parser::{Parser, Source};
    use std::ops::ControlFlow;

    struct Code<'a> {
        interner: &'a Interner,
        bare_identifiers: bool,
    }

    impl<'ast> Visitor<'ast> for Code<'_> {
        type BreakTy = ();

        fn visit_expression(&mut self, expr: &'ast Expression) -> ControlFlow<()> {
            match expr {
                Expression::Identifier(id) => {
                    if self.bare_identifiers
                        && self
                            .interner
                            .resolve_expect(id.sym())
                            .utf8()
                            .is_some_and(ascii_identifier)
                    {
                        return ControlFlow::Break(());
                    }
                }
                Expression::Literal(_) => {}
                Expression::Parenthesized(_) => return expr.visit_with(self),
                _ => return ControlFlow::Break(()),
            }
            ControlFlow::Continue(())
        }

        fn visit_declaration(&mut self, _: &'ast boa_ast::Declaration) -> ControlFlow<()> {
            ControlFlow::Break(())
        }

        fn visit_var_declaration(
            &mut self,
            _: &'ast boa_ast::declaration::VarDeclaration,
        ) -> ControlFlow<()> {
            ControlFlow::Break(())
        }
    }

    // Most prose and single unspaced Unicode words contain no JS operators
    // or brackets. Do not send every ordinary string through the parser.
    if !bare_identifiers
        && !value.contains([
            '.', '(', '[', '{', '+', '-', '*', '/', '%', '=', '!', '~', '<', '>', '&', '|', '^',
            '?', ',', '`',
        ])
        && !value.split_whitespace().any(|word| {
            matches!(
                word,
                "in" | "instanceof" | "typeof" | "void" | "delete" | "new"
            )
        })
    {
        return false;
    }
    let mut interner = Interner::default();
    let Ok(body) =
        Parser::new(Source::from_bytes(value)).parse_function_body(&mut interner, false, false)
    else {
        return false;
    };
    body.visit_with(&mut Code {
        interner: &interner,
        bare_identifiers,
    })
    .is_break()
}

/// Lex one JavaScript document.
pub fn lex(src: &str) -> Doc {
    let b = src.as_bytes();
    let mut doc = Doc {
        lits: Vec::new(),
        skeleton: String::with_capacity(src.len()),
        broken: false,
        non_code: Vec::new(),
    };
    let mut i = 0usize;
    let mut copied = 0usize;
    // The last significant byte and identifier, used only to tell `/re/` from
    // `a / b`. Comments and whitespace leave them untouched, which is the
    // point: `x = 2 / 3; // note` divides, `return /x/.test(s)` is a regex.
    let mut prev: Option<u8> = None;
    let mut word: String = String::new();

    while i < b.len() {
        let c = b[i];
        // Comments: copied into the skeleton verbatim, never scanned for quotes.
        let start = i;
        if c == b'/' && i + 1 < b.len() && b[i + 1] == b'/' {
            i += 2;
            while i < b.len() && b[i] != b'\n' {
                i += 1;
            }
            doc.non_code.push(start..i);
            continue;
        }
        if c == b'/' && i + 1 < b.len() && b[i + 1] == b'*' {
            match src[i + 2..].find("*/") {
                Some(k) => i += 2 + k + 2,
                None => {
                    doc.broken = true;
                    i = b.len();
                }
            }
            doc.non_code.push(start..i);
            continue;
        }
        // A regex swallows the apostrophe in e.g. /don't/ — without this the
        // rest of the document would lex as one long string.
        if c == b'/' && regex_expected(prev, &word) {
            if let Some(end) = scan_regex(b, i + 1) {
                i = end + 1;
                while i < b.len() && b[i].is_ascii_alphabetic() {
                    i += 1; // flags
                }
                doc.non_code.push(start..i);
                prev = Some(b')');
                word.clear();
                continue;
            }
        }
        if matches!(c, b'\'' | b'"' | b'`') {
            let quote = c as char;
            match scan_string(b, i + 1, c) {
                Some(end) => {
                    let raw = &src[i + 1..end];
                    let (value, substitution) = decode(raw, quote);
                    if i + 1 > copied {
                        doc.skeleton.push_str(&src[copied..i + 1]);
                    }
                    doc.lits.push(Lit {
                        start: i + 1,
                        end,
                        quote,
                        value,
                        substitution,
                    });
                    doc.skeleton.push('§');
                    copied = end;
                    i = end + 1;
                    doc.non_code.push(start..i);
                    prev = Some(c);
                    word.clear();
                    continue;
                }
                None => doc.broken = true,
            }
        }
        // Track the significant byte / identifier for the regex test.
        if !c.is_ascii_whitespace() {
            prev = Some(c);
            if c == b'_' || c == b'$' || c.is_ascii_alphanumeric() {
                word.push(c as char);
            } else {
                word.clear();
            }
        }
        i += 1;
    }
    if b.len() > copied {
        doc.skeleton.push_str(&src[copied..]);
    }
    doc
}

/// Was a value just completed? If not, a `/` opens a regex literal.
fn regex_expected(prev: Option<u8>, word: &str) -> bool {
    match prev {
        None => true,
        Some(b')') | Some(b']') | Some(b'}') => false,
        Some(c) if c == b'_' || c == b'$' || c.is_ascii_alphanumeric() => matches!(
            word,
            "return"
                | "typeof"
                | "case"
                | "in"
                | "of"
                | "new"
                | "delete"
                | "void"
                | "instanceof"
                | "do"
                | "else"
                | "yield"
                | "await"
                | "throw"
        ),
        Some(_) => true,
    }
}

/// The byte index of the closing `quote`, starting at the first content byte.
fn scan_string(b: &[u8], from: usize, quote: u8) -> Option<usize> {
    let mut i = from;
    while i < b.len() {
        match b[i] {
            b'\\' if b[i + 1..].starts_with(b"\r\n") => i += 3,
            b'\\' => i += 2,
            c if c == quote => return Some(i),
            // A raw newline cannot appear inside a quoted string; an unclosed
            // quote is always a document we should not touch.
            b'\n' | b'\r' if quote != b'`' => return None,
            b'$' if quote == b'`' && i + 1 < b.len() && b[i + 1] == b'{' => {
                i = skip_template_expr(b, i + 2)?;
            }
            _ => i += 1,
        }
    }
    None
}

/// Skip to the `}` that closes a `${ … }` hole, through nested braces and literals.
fn skip_template_expr(b: &[u8], from: usize) -> Option<usize> {
    let mut i = from;
    let mut depth = 1usize;
    while i < b.len() {
        match b[i] {
            b'\\' => i += 2,
            b'{' => {
                depth += 1;
                i += 1;
            }
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i + 1);
                }
                i += 1;
            }
            q @ (b'\'' | b'"' | b'`') => i = scan_string(b, i + 1, q)? + 1,
            _ => i += 1,
        }
    }
    None
}

/// `/re/` body: skip to the closing slash, honouring `\` and `[…]` classes.
fn scan_regex(b: &[u8], from: usize) -> Option<usize> {
    let mut i = from;
    let mut class = false;
    while i < b.len() {
        match b[i] {
            b'\\' => i += 2,
            b'[' => {
                class = true;
                i += 1;
            }
            b']' if class => {
                class = false;
                i += 1;
            }
            b'\n' => return None,
            b'/' if !class => return Some(i),
            _ => i += 1,
        }
    }
    None
}

/// The value a literal body denotes, JavaScript-faithfully: an unknown escape
/// keeps its character and *loses* its backslash, which is exactly why authors
/// write `\\c[27]` to put the engine's `\c[27]` colour code on screen.
///
/// Returns the value and whether a `${ … }` hole was seen.
pub fn decode(raw: &str, quote: char) -> (String, bool) {
    let mut out = String::with_capacity(raw.len());
    let mut sub = false;
    let mut it = raw.char_indices().peekable();
    while let Some((i, c)) = it.next() {
        if c != '\\' {
            if quote == '`' && c == '$' && raw[i + 1..].starts_with('{') {
                sub = true;
            }
            out.push(c);
            continue;
        }
        match it.next() {
            Some((_, 'n')) => out.push('\n'),
            Some((_, 'r')) => out.push('\r'),
            Some((_, 't')) => out.push('\t'),
            Some((_, 'b')) => out.push('\u{8}'),
            Some((_, 'f')) => out.push('\u{c}'),
            Some((_, 'v')) => out.push('\u{b}'),
            Some((j, '0')) => {
                // A legacy octal escape: keep both digits, decode neither.
                if raw[j + 1..].starts_with(|c: char| c.is_ascii_digit()) {
                    out.push('0');
                } else {
                    out.push('\0');
                }
            }
            Some((j, 'x')) => {
                let hex: String = raw[j + 1..].chars().take(2).collect();
                match u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) {
                    Some(ch) => {
                        out.push(ch);
                        for _ in 0..hex.chars().count().min(2) {
                            it.next();
                        }
                    }
                    None => out.push('x'),
                }
            }
            Some((j, 'u')) => {
                let rest = &raw[j + 1..];
                let (hex, len) = match rest.strip_prefix('{') {
                    Some(r) => {
                        let end = r.find('}').unwrap_or(0);
                        (r[..end].to_string(), end + 2)
                    }
                    None => (rest.chars().take(4).collect::<String>(), 4),
                };
                match u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) {
                    Some(ch) => {
                        out.push(ch);
                        for _ in 0..len {
                            if it.next().is_none() {
                                break;
                            }
                        }
                    }
                    None => out.push('u'),
                }
            }
            // A backslash before a newline is a line continuation: no value.
            Some((_, '\n')) => {}
            Some((_, '\r')) => {
                it.next_if(|&(_, c)| c == '\n');
            }
            Some((_, other)) => out.push(other),
            None => out.push('\\'),
        }
    }
    (out, sub)
}

/// The literal body that denotes `value` when written with `quote`. Escaping is
/// minimal and JS-faithful, so a translated engine code `\c[27]` goes back as
/// `\\c[27]` — byte for byte what the author wrote.
pub fn encode(value: &str, quote: char) -> String {
    let mut out = String::with_capacity(value.len() + 8);
    let mut chars = value.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\u{b}' => out.push_str("\\v"),
            '\0' => out.push_str("\\x00"),
            '\u{2028}' => out.push_str("\\u2028"),
            '\u{2029}' => out.push_str("\\u2029"),
            '$' if quote == '`' && chars.peek() == Some(&'{') => out.push_str("\\$"),
            c if c == quote => {
                out.push('\\');
                out.push(c);
            }
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

/// Replace the content of `lit` in `src` with `value`, re-encoded for its
/// quotes. Offsets of earlier literals are untouched, which is why callers
/// rewrite back to front.
pub fn replace(src: &str, lit: &Lit, value: &str) -> String {
    replace_at(src, lit.quote, lit.start, lit.end, value)
}

/// The same, given the delimiter and the content range directly — which is all
/// a caller that stored a span instead of a `Lit` has.
pub fn replace_at(src: &str, quote: char, start: usize, end: usize, value: &str) -> String {
    let mut out = String::with_capacity(src.len() + value.len());
    out.push_str(&src[..start]);
    out.push_str(&encode(value, quote));
    out.push_str(&src[end..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn values(src: &str) -> Vec<String> {
        lex(src).lits.into_iter().map(|l| l.value).collect()
    }

    #[test]
    fn quotes_and_escapes() {
        assert_eq!(values(r"a = 'イカ';"), vec!["イカ"]);
        assert_eq!(values("a = \"イカ\";"), vec!["イカ"]);
        assert_eq!(values(r"a = 'it\'s';"), vec!["it's"]);
        assert_eq!(values(r"a = 'a\nb';"), vec!["a\nb"]);
        // The engine's colour code: two source backslashes, one real one.
        assert_eq!(values(r"a = '\\c[27]テスト';"), vec!["\\c[27]テスト"]);
        // An unknown escape keeps the character and drops the backslash —
        // which is why the doubled form above is the one that reaches screen.
        assert_eq!(values(r"a = '\c[27]';"), vec!["c[27]"]);
        assert_eq!(values(r"a = 'A\x41é';"), vec!["AAé"]);
        assert_eq!(values("a = `テン\\`プレート`;"), vec!["テン`プレート"]);
    }

    #[test]
    fn comments_are_not_strings() {
        let src = "// don't translate me\nvar x = 'テキスト'; /* \"no\" */";
        let d = lex(src);
        assert_eq!(d.lits.len(), 1);
        assert_eq!(d.lits[0].value, "テキスト");
        assert_eq!(
            d.skeleton,
            "// don't translate me\nvar x = '§'; /* \"no\" */"
        );
    }

    #[test]
    fn regex_versus_division() {
        // The apostrophe inside a regex must not open a string.
        let d = lex("if (/don't/.test(s)) { a = b / c; } x = 'ok';");
        assert_eq!(
            d.lits.iter().map(|l| l.value.as_str()).collect::<Vec<_>>(),
            vec!["ok"]
        );
        assert!(!d.broken);
        assert_eq!(lex("var h = 8 / 2; var s = 'x';").lits.len(), 1);
        assert_eq!(lex("return /'/g;").lits.len(), 0);
        assert_eq!(lex("x.split('/')").lits[0].value, "/");
    }

    #[test]
    fn template_holes_are_skipped_wholesale() {
        // The expression inside `${ … }` is code: the lexer skips it and offers
        // only the literal around it, so nothing in the hole can be rewritten.
        let d = lex("t = `a${ b('内') }c`;");
        assert_eq!(d.lits.len(), 1, "{:?}", d.lits);
        assert!(d.lits[0].substitution);
        assert!(!d.skeleton.contains('内'), "{}", d.skeleton);
        assert!(!d.broken);
        // A template with no hole is an ordinary literal.
        let d = lex("t = `ただの文字`;");
        assert_eq!(d.lits.len(), 1);
        assert!(!d.lits[0].substitution);
        // An unterminated hole is a broken document.
        assert!(lex("t = `a${ b('内') ;").broken);
    }

    #[test]
    fn encoded_text_cannot_start_template_substitutions() {
        use boa_ast::scope::Scope;
        use boa_interner::Interner;
        use boa_parser::{Parser, Source};

        let value = "prefix ${doSomething()} \\${other()} `\u{2028}\u{2029}\0\x37";
        for quote in ['`', '\'', '"'] {
            let body = encode(value, quote);
            assert!(!body.contains(['\u{2028}', '\u{2029}']), "{body}");
            let js = format!("var text = {quote}{body}{quote};");
            let got = lex(&js);
            assert!(!got.broken);
            assert_eq!(got.lits.len(), 1);
            assert!(!got.lits[0].substitution);
            assert_eq!(got.lits[0].value, value);
            let mut interner = Interner::new();
            Parser::new(Source::from_bytes(&js))
                .parse_script(&Scope::default(), &mut interner)
                .unwrap();
        }
    }

    #[test]
    fn broken_documents_are_marked() {
        assert!(lex("x = '閉じない").broken);
        assert!(lex("/* 閉じない").broken);
        assert!(lex("y = 1; z = '改\n行'").broken);
        assert!(!lex("x = 'ok';").broken);
    }

    #[test]
    fn skeleton_survives_translation() {
        // The source spells the colour code `\\c[27]`; the value the engine sees
        // is `\c[27]`, and that is the value a translation is written against.
        let src = "BattleManager._logWindow.push('addText', '\\\\c[27]テストが攻めてきた…！');";
        let before = lex(src);
        assert_eq!(before.lits[1].value, "\\c[27]テストが攻めてきた…！");
        let patched = replace(src, &before.lits[1].clone(), "\\c[27]An enemy attacks…!");
        let after = lex(&patched);
        assert_eq!(after.skeleton, before.skeleton);
        assert_eq!(after.lits.len(), before.lits.len());
        assert_eq!(after.lits[1].value, "\\c[27]An enemy attacks…!");
        assert!(
            patched.contains("'\\\\c[27]An enemy attacks…!'"),
            "{patched}"
        );
    }

    #[test]
    fn encode_decode_round_trips() {
        for v in [
            "ただの文字",
            "\\c[27]色付き",
            "改\n行",
            "抜粋\"と'引用",
            "タブ\t付き",
            "バック\\スラッシュ",
            "`バッククォート`",
        ] {
            for q in ['\'', '"', '`'] {
                let enc = encode(v, q);
                let (back, _) = decode(&enc, q);
                assert_eq!(back, v, "{q} round trip of {v:?} went {enc:?}");
            }
        }
    }

    #[test]
    fn crlf_and_bom_are_ordinary_bytes() {
        let src = "\u{feff}var x = 'テキスト';\r\n";
        let d = lex(src);
        assert_eq!(d.lits.len(), 1);
        assert_eq!(d.lits[0].value, "テキスト");
        assert_eq!(replace(src, &d.lits[0], "EN"), "\u{feff}var x = 'EN';\r\n");
    }

    #[test]
    fn escaped_windows_line_endings_continue_js_literals() {
        use boa_ast::scope::Scope;
        use boa_interner::Interner;
        use boa_parser::{Parser, Source};

        for newline in ["\r\n", "\r"] {
            let source = format!("var label = 'First \\{newline}word';");
            let doc = lex(&source);
            assert!(!doc.broken);
            assert_eq!(doc.lits[0].value, "First word");
            let rewritten = replace(&source, &doc.lits[0], "Second word");
            assert_eq!(lex(&rewritten).skeleton, doc.skeleton);
            for script in [source, rewritten] {
                Parser::new(Source::from_bytes(&script))
                    .parse_script(&Scope::default(), &mut Interner::new())
                    .unwrap();
            }
            assert!(lex(&format!("var label = 'First{newline}word';")).broken);
        }
    }
}
