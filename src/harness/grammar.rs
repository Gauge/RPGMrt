use super::TaggedLine;
use crate::{
    codes::TagKind,
    scriptcheck::{char_script, primary_scripts},
};
use anyhow::{ensure, Result};
use std::{
    collections::HashMap,
    fmt::Write,
    sync::{Arc, Mutex, OnceLock},
};

/// Pick source-only primary scripts for the experimental exclusion.
pub fn source_exclusion(source: &str, target: &str) -> Vec<&'static str> {
    let (Some(source), Some(target)) = (primary_scripts(source), primary_scripts(target)) else {
        return Vec::new();
    };
    source
        .iter()
        .copied()
        .filter(|script| !target.contains(script))
        .collect()
}

/// Generate one GBNF rule for every reachable combination of fixed tag
/// position and pending movable tags. Free text cannot introduce angle brackets.
pub fn grammar(line: &TaggedLine<'_>, excluded_scripts: &[&str]) -> Result<String> {
    let (moving, fixed): (Vec<_>, Vec<_>) = line
        .tags
        .iter()
        .partition(|tag| tag.kind == TagKind::Movable);
    let states = 1usize
        .checked_shl(moving.len().try_into().unwrap_or(u32::MAX))
        .filter(|states| states.saturating_mul(fixed.len() + 1) <= 8192);
    let Some(states) = states else {
        anyhow::bail!("too many control-code combinations for a per-line grammar");
    };
    let choices = fixed
        .iter()
        .take_while(|tag| tag.kind == TagKind::Choice)
        .count();
    let mut output = "root ::= ".to_string();
    for tag in &fixed[..choices] {
        write!(output, "ws \"{}\" ", tag.markup)?;
    }
    writeln!(output, "s-{choices}-{}", states - 1)?;
    if choices != 0 {
        writeln!(output, r"ws ::= [ \t\r\n]*")?;
    }
    let excluded = excluded_ranges(excluded_scripts);
    writeln!(output, r"text ::= [^\x00<>{}]*", excluded)?;
    // Repeated state references consume a tag first, so they cannot recurse
    // without taking input. Only the terminal state accepts plain text alone.
    for position in choices..=fixed.len() {
        for mask in 0..states {
            write!(output, "s-{position}-{mask} ::= text")?;
            if position == fixed.len() && mask == 0 {
                writeln!(output)?;
                continue;
            }
            write!(output, " (")?;
            let mut alternatives = Vec::new();
            if let Some(tag) = fixed.get(position) {
                alternatives.push(format!("\"{}\" s-{}-{mask}", tag.markup, position + 1));
            }
            for (i, tag) in moving.iter().enumerate() {
                if mask & (1 << i) != 0 {
                    alternatives.push(format!(
                        "\"{}\" s-{position}-{}",
                        tag.markup,
                        mask ^ (1 << i)
                    ));
                }
            }
            ensure!(
                !alternatives.is_empty(),
                "nonterminal grammar state has no continuation"
            );
            writeln!(output, "{})", alternatives.join(" | "))?;
        }
    }
    Ok(output)
}

fn excluded_ranges(scripts: &[&str]) -> Arc<str> {
    type CachedRanges = Mutex<HashMap<Vec<String>, Arc<str>>>;
    static CACHE: OnceLock<CachedRanges> = OnceLock::new();
    if scripts.is_empty() {
        return "".into();
    }
    let mut cache = CACHE
        .get_or_init(Default::default)
        .lock()
        .expect("script ranges lock");
    let key = scripts.iter().map(|s| (*s).to_owned()).collect();
    cache
        .entry(key)
        .or_insert_with(|| {
            let mut ranges = String::new();
            let mut begin = None;
            // U+110000 is a sentinel to flush the final range.
            for point in 0..=0x110000 {
                if char::from_u32(point)
                    .and_then(char_script)
                    .is_some_and(|s| scripts.contains(&s))
                {
                    begin.get_or_insert(point);
                } else if let Some(first) = begin.take() {
                    write!(ranges, "\\U{first:08X}").expect("writing to String");
                    if point - 1 > first {
                        write!(ranges, "-\\U{:08X}", point - 1).expect("writing to String");
                    }
                }
            }
            ranges.into()
        })
        .clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grammar_has_only_valid_fixed_transitions_and_movable_subsets() {
        let line = TaggedLine::new(r"if(s[1]) \C[1]%1\N[1]\C[0]").unwrap();
        let rules = grammar(&line, &[]).unwrap();
        assert!(rules.contains(r#"root ::= ws "<choice/>" s-1-3"#));
        assert!(rules.contains(r#"s-1-3 ::= text ("<c1>" s-2-3 | "<p1/>" s-1-2 | "<n1/>" s-1-1)"#));
        assert!(rules.contains(r#"s-2-0 ::= text ("</c1>" s-3-0)"#));
        assert!(rules.contains("s-3-0 ::= text\n"));
    }

    #[test]
    fn exclusion_uses_source_only_primary_scripts() {
        assert!(source_exclusion("English", "Spanish").is_empty());
        assert_eq!(source_exclusion("English", "Japanese"), ["Latin"]);
        assert_eq!(
            source_exclusion("Japanese", "Chinese"),
            ["Hiragana", "Katakana"]
        );
        let line = TaggedLine::new("안녕하세요").unwrap();
        let rules = grammar(&line, &source_exclusion("ko", "en")).unwrap();
        assert!(rules.contains(r"\U0000AC00-\U0000D7A3"));
    }
}
