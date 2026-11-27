//! `rpgmrt diagnose --compare A B`: fixed, still there and new issues,
//! matched by mechanism fingerprint and location.

use super::issues::Issue;
use super::runlog;
use anyhow::Result;
use std::collections::BTreeMap;

#[derive(Debug, Default)]
pub(crate) struct Comparison<'a> {
    pub fixed: Vec<&'a Issue>,
    pub still: Vec<(&'a Issue, &'a Issue)>,
    pub new: Vec<&'a Issue>,
}

impl Comparison<'_> {
    pub(crate) fn unchanged(&self) -> bool {
        self.fixed.is_empty() && self.new.is_empty()
    }
}

/// Match issues of run A and run B. Several issues with one key match in
/// order, so a key seen twice in A and once in B leaves one fixed.
pub(crate) fn compare<'a>(before: &'a [Issue], after: &'a [Issue]) -> Comparison<'a> {
    let key = |issue: &Issue| (issue.fingerprint.clone(), issue.location.clone());
    let mut pending: BTreeMap<_, Vec<&Issue>> = BTreeMap::new();
    for issue in after {
        pending.entry(key(issue)).or_default().push(issue);
    }
    for list in pending.values_mut() {
        list.reverse();
    }
    let mut result = Comparison::default();
    for issue in before {
        match pending.get_mut(&key(issue)).and_then(Vec::pop) {
            Some(other) => result.still.push((issue, other)),
            None => result.fixed.push(issue),
        }
    }
    let mut new: Vec<&Issue> = pending.into_values().flatten().collect();
    new.sort_by(|a, b| a.id.cmp(&b.id));
    result.new = new;
    result
}

pub(crate) fn render(comparison: &Comparison, a: &str, b: &str) -> String {
    let line = |issue: &Issue| {
        format!(
            "  {} · {} · {} · {} · {}\n",
            issue.id,
            issue.kind,
            issue.fingerprint,
            if issue.location.is_empty() {
                "—"
            } else {
                &issue.location
            },
            issue.fix_route.component
        )
    };
    let mut out = format!("Compare {a} → {b}\n");
    if comparison.unchanged() {
        out.push_str(&format!(
            "No change: {} issue(s) still there, none fixed, none new.\n",
            comparison.still.len()
        ));
        return out;
    }
    out.push_str(&format!("Fixed: {}\n", comparison.fixed.len()));
    comparison
        .fixed
        .iter()
        .for_each(|issue| out.push_str(&line(issue)));
    out.push_str(&format!("Still there: {}\n", comparison.still.len()));
    out.push_str(&format!("New: {}\n", comparison.new.len()));
    comparison
        .new
        .iter()
        .for_each(|issue| out.push_str(&line(issue)));
    out
}

pub(crate) fn cli(a: &str, b: &str) -> Result<()> {
    let before = runlog::load_issues(&runlog::find_run(a)?)?;
    let after = runlog::load_issues(&runlog::find_run(b)?)?;
    print!("{}", render(&compare(&before, &after), a, b));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagnostics::issues::{FixRoute, Repro, SeenAt, Source, Text};

    fn issue(id: &str, fingerprint: &str, location: &str) -> Issue {
        Issue {
            id: id.into(),
            kind: "untranslated".into(),
            severity: "medium".into(),
            seen: SeenAt::default(),
            source: Source::default(),
            text: Text::default(),
            fingerprint: fingerprint.into(),
            mechanism: serde_json::json!({}),
            location: location.into(),
            fix_route: FixRoute {
                component: "extractor rule".into(),
                test: "t".into(),
            },
            repro: Repro::default(),
            count: 1,
            first_seen: None,
        }
    }

    #[test]
    fn compare_matches_by_fingerprint_and_location() {
        let a = vec![
            issue("a-0001", "f1", "map 1"),
            issue("a-0002", "f1", "map 2"),
            issue("a-0003", "f2", "map 1"),
            issue("a-0004", "f2", "map 1"),
        ];
        let same = compare(&a, &a);
        assert!(same.unchanged());
        assert_eq!(same.still.len(), 4);
        assert!(render(&same, "a", "a").contains("No change"));
        let b = vec![
            issue("b-0001", "f1", "map 1"),
            issue("b-0002", "f2", "map 1"),
            issue("b-0003", "f3", "map 9"),
        ];
        let result = compare(&a, &b);
        let ids = |list: &[&Issue]| list.iter().map(|i| i.id.clone()).collect::<Vec<_>>();
        assert_eq!(ids(&result.fixed), ["a-0002", "a-0004"]);
        assert_eq!(ids(&result.new), ["b-0003"]);
        assert_eq!(result.still.len(), 2);
        let text = render(&result, "a", "b");
        assert!(
            text.contains("Fixed: 2") && text.contains("New: 1"),
            "{text}"
        );
        // The same fingerprint at another place is not the same issue.
        let moved = vec![issue("c-0001", "f1", "map 3")];
        let result = compare(&a[..1], &moved);
        assert_eq!((result.fixed.len(), result.new.len()), (1, 1));
    }
}
