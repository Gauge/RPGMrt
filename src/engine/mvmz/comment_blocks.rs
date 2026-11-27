//! Proof of display-only continuation payloads under a recognized MV/MZ
//! comment header. Recognize the reader and renderer together.

use super::plugins_meta::Plugin;
use fancy_regex::{Captures, Regex};
use std::{collections::BTreeSet, sync::OnceLock};

#[derive(Default)]
pub(super) struct Headers {
    literal: BTreeSet<String>,
    bracket_tags: BTreeSet<String>,
}

impl Headers {
    pub(super) fn contains(&self, header: &str) -> bool {
        self.literal.contains(header) || self.bracket_tags.contains(&header.to_ascii_lowercase())
    }
}

struct Code {
    text: String,
    starts: Vec<usize>,
}

impl Code {
    fn from_plugin(plugin: &Plugin) -> Self {
        let mut code = Self {
            text: String::new(),
            starts: Vec::new(),
        };
        for token in plugin.doc.tokens(&plugin.source) {
            if token.literal.is_none() && plugin.doc.is_code_at(token.start) {
                code.starts.push(code.text.len());
            }
            code.text.push_str(token.text);
        }
        code
    }

    fn starts_code(&self, offset: usize) -> bool {
        self.starts.binary_search(&offset).is_ok()
    }

    fn matches<'a>(&'a self, pattern: &'a Regex) -> impl Iterator<Item = Captures<'a>> {
        pattern
            .captures_iter(&self.text)
            .flatten()
            .filter(|hit| self.starts_code(hit.get(0).unwrap().start()))
    }

    fn contains(&self, snippet: &str) -> bool {
        self.text
            .match_indices(snippet)
            .any(|(offset, _)| self.starts_code(offset))
    }

    fn block_end(&self, opening: usize) -> Option<usize> {
        let mut depth = 0;
        for &start in &self.starts[self.starts.partition_point(|&start| start < opening)..] {
            match self.text.as_bytes()[start] {
                b'{' => depth += 1,
                b'}' => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(start);
                    }
                }
                _ => {}
            }
        }
        None
    }
}

fn pattern(rule: &'static OnceLock<Regex>, text: &str) -> &'static Regex {
    rule.get_or_init(|| Regex::new(text).expect("comment block proof grammar"))
}

pub(super) fn display_headers<'a>(
    plugins: impl Iterator<Item = &'a Plugin>,
    sinks: &crate::sinks::Sinks,
) -> Headers {
    static PARSER: OnceLock<Regex> = OnceLock::new();
    static WRAPPER: OnceLock<Regex> = OnceLock::new();
    static DIRECT: OnceLock<Regex> = OnceLock::new();
    let sources: Vec<_> = plugins
        .filter(|p| !p.doc.broken)
        .map(Code::from_plugin)
        .collect();
    let mut headers = Headers::default();
    for source in &sources {
        if !source.text.contains(".code")
            || !source.text.contains("108")
            || !source.text.contains("408")
        {
            continue;
        }
        // One loop resets its flag at every new 108, compares that header
        // literally, and only sends the corresponding 408s to a display sink.
        let direct = pattern(
            &DIRECT,
            concat!(
                r#"if\((?<entry>[\w.]+(?:\[\w+\])?)\.code===?108\)\{"#,
                r#"(?<flag>\w+)=\k<entry>\.parameters\[0\]===?(?<q>["'])(?<header>[\w \[\]<>:-]+)\k<q>;\};?"#,
                r#"elseif\(\k<entry>\.code===?408\)\{if\(\k<flag>\)\{"#,
                r#"(?<new>new)?(?<callee>[\w.$]+)\(\k<entry>\.parameters\[0\](?:,[\w.$]+)*\);?\};?\}"#,
            ),
        );
        for hit in source.matches(direct) {
            let constructor = if hit.name("new").is_some() {
                "new "
            } else {
                ""
            };
            let call = format!(r#"{constructor}{}("display caption");"#, &hit["callee"]);
            if crate::sinks::classify(&call, &crate::jslex::lex(&call), 0, sinks)
                .0
                .is_display()
            {
                headers.literal.insert(hit["header"].to_owned());
            }
        }

        // Some readers parse a bracket tag, store title and body separately
        // and hand those fields to a dedicated renderer. Carry both fields
        // through the renderer's constructor before accepting this shape.
        let reader = pattern(
            &WRAPPER,
            concat!(
                r#"if\((?<entry>[\w.]+\[\w+\])&&\k<entry>\.code===?108\)\{"#,
                r#"(?<flag>\w+)=false;var(?<header>\w+)=\k<entry>\.parameters\[0\];"#,
                r#"if\((?<match>\w+)=\k<header>\.(?<method>\w+)\(\)\)\{"#,
                r#"\k<flag>=\k<match>\[1\]\.toLowerCase\(\)===?(?<q>["'])(?<tag>\w+)\k<q>;\};?\}"#,
                r#"elseif\(\k<entry>&&\k<entry>\.code===?408\)\{if\(\k<flag>\)\{"#,
                r#"if\(this\.(?<title>\w+)\)\{this\.(?<body>\w+)\+=\(\k<entry>\.parameters\[0\]\+(?:" "|' ')\);\}"#,
                r#"else\{this\.\k<title>=\k<entry>\.parameters\[0\];\};?\};?\};?"#,
            ),
        );
        for proof in source.matches(reader) {
            let parser = pattern(
                &PARSER,
                r#"String\.prototype\.(?<method>\w+)=function\(\)\{returnthis\.match\((?<regex>[\w.]+)\);\}"#,
            );
            let bracket_tag_proven = sources.iter().any(|s| {
                s.matches(parser).any(|p| {
                    p["method"] == proof["method"]
                        && s.contains(&format!(r#"{}=/\[([\w_\d]+)\]/;"#, &p["regex"]))
                })
            });
            if bracket_tag_proven
                && !sinks.denies("pixi.text")
                && renders_fields(source, &proof["title"], &proof["body"])
                && proof["tag"]
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
            {
                headers.bracket_tags.insert(format!("[{}]", &proof["tag"]));
            }
        }
    }
    headers
}

fn renders_fields(source: &Code, title: &str, body: &str) -> bool {
    let call = Regex::new(&format!(
        r"new(?<class>\w+)\(this,this\.{title},this\.{body}\)"
    ))
    .expect("captured property identifiers");
    let mut calls = source.matches(&call);
    let Some(hit) = calls.next() else {
        return false;
    };
    if calls.next().is_some() {
        return false;
    }
    let class = &hit["class"];
    if !source.contains(&format!(
        "function{class}(){{this.initialize.apply(this,arguments);}}"
    )) {
        return false;
    }
    let initializer = Regex::new(&format!(
        r"{class}\.prototype\.initialize=function\(\w+,(?<title>\w+),(?<body>\w+)\)\{{"
    ))
    .expect("captured constructor identifier");
    let Some(args) = source.matches(&initializer).next() else {
        return false;
    };
    let opening = args.get(0).unwrap().end() - 1;
    let Some(end) = source.block_end(opening) else {
        return false;
    };
    let init = opening..end;
    [&args["title"], &args["body"]].iter().all(|arg| {
        let assign = Regex::new(&format!(r"this\.(?<field>\w+)={arg};"))
            .expect("captured constructor argument");
        let Some(field) = source
            .matches(&assign)
            .find(|hit| init.contains(&hit.get(0).unwrap().start()))
        else {
            return false;
        };
        let written = format!("this.{}=", &field["field"]);
        let drawn = format!("newPIXI.Text(this.{},", &field["field"]);
        let in_body = |snippet: &str| {
            source
                .text
                .match_indices(snippet)
                .filter(|&(at, _)| init.contains(&at) && source.starts_code(at))
                .count()
        };
        in_body(&written) == 1 && in_body(&drawn) > 0
    })
}

#[cfg(test)]
#[test]
fn bracket_header_requires_an_enabled_parser_and_a_renderer_for_both_fields() {
    let parser = Plugin::fixture(
        r#"var tagPattern = /\[([\w_\d]+)\]/;
        String.prototype.displayMarker = function() { return this.match(tagPattern); };"#,
    );
    let caption = Plugin::fixture(
        r#"function collect(list, i) {
            if (list[i] && list[i].code === 108) {
                active = false;
                var header = list[i].parameters[0];
                if (match = header.displayMarker()) {
                    active = match[1].toLowerCase() === "caption";
                };
            } else if (list[i] && list[i].code === 408) {
                if (active) {
                    if (this.first) { this.rest += (list[i].parameters[0] + " "); }
                    else { this.first = list[i].parameters[0]; };
                };
            };
            return new Plate(this, this.first, this.rest);
        }
        function Plate() { this.initialize.apply(this, arguments); }
        Plate.prototype.initialize = function(host, title, details) {
            this.title = title;
            this.details = details;
            this.top = new PIXI.Text(this.title, {});
            this.body = new PIXI.Text(this.details, {});
        };"#,
    );
    let sinks = crate::sinks::Sinks::default();
    let proven = display_headers([&parser, &caption].into_iter(), &sinks);
    assert!(proven.contains("[Caption]"));
    assert!(!proven.contains("[Other]"));
    assert!(!display_headers([&caption].into_iter(), &sinks).contains("[Caption]"));
    let missing_sink = Plugin::fixture(
        &caption
            .source
            .replace("new PIXI.Text(this.details,", "register(this.details,"),
    );
    assert!(!display_headers([&parser, &missing_sink].into_iter(), &sinks).contains("[Caption]"));
}
