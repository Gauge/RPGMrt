//! Lines that are steps of another line, and lines that differ only in
//! their numbers.
//!
//! A window that types its text out, or redraws a growing string inside a
//! fixed frame (brackets, a name tag, a trailing marker), shows the monitor
//! every step. Each step is the step before with characters inserted at one
//! point ([`grown`]); only the last one is worth asking. A counter or a log
//! line drawn from a template shows a new number each time; one answer's
//! numeric row covers the rest of its family ([`number_family`]).

use super::seen::SeenEntry;

/// Whether `new` is `old` with one run of characters inserted at a single
/// point: at the end (typing), at the start, or inside a fixed prefix and
/// suffix.
pub(crate) fn grown(old: &str, new: &str) -> bool {
    if old.trim().is_empty() || new.len() <= old.len() {
        return false;
    }
    let old_len = old.chars().count();
    if new.chars().count() <= old_len {
        return false;
    }
    let prefix = old
        .chars()
        .zip(new.chars())
        .take_while(|(a, b)| a == b)
        .count();
    if prefix == old_len {
        return true;
    }
    let suffix = old
        .chars()
        .rev()
        .zip(new.chars().rev())
        .take(old_len - prefix)
        .take_while(|(a, b)| a == b)
        .count();
    prefix + suffix == old_len
}

/// The most digits a numeric slot holds (the live rows' own limit).
const SLOT_DIGITS: usize = 9;

/// The template of a line drawn with one or two numbers, with each number
/// as a slot: what the line's numeric row keys on. `None` for a line the
/// numeric rows cannot cover (no number, more than two, a very long one, or
/// no text of its own around them).
pub(crate) fn number_family(text: &str) -> Option<String> {
    if text.contains(['\n', '\\']) || text.chars().any(char::is_control) {
        return None;
    }
    let mut family = String::new();
    let mut runs = 0;
    let mut digits = 0;
    for ch in text.chars() {
        if ch.is_ascii_digit() {
            if digits == 0 {
                runs += 1;
                family.push('\u{0}');
            }
            digits += 1;
            if digits > SLOT_DIGITS {
                return None;
            }
        } else {
            digits = 0;
            family.push(ch);
        }
    }
    (matches!(runs, 1 | 2) && family.chars().any(char::is_alphabetic)).then_some(family)
}

/// What [`tidy`] took out of a seen list.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Tidied {
    pub before: usize,
    pub after: usize,
    /// Steps of a longer line in the list.
    pub steps: usize,
    /// Number variants of a line kept in the list.
    pub numbers: usize,
}

/// Take out of a seen list the drawn-only lines that are steps of a longer
/// line in it, and all but the first line of each number family. Lines
/// that map to the game's data are kept. `None` when nothing changed.
pub(crate) fn tidy(entries: &mut Vec<SeenEntry>) -> Option<Tidied> {
    let before = entries.len();
    let mut keep = vec![true; before];
    let mut steps = 0;
    // Longer lines first, so each comparison only looks at longer ones.
    let mut order: Vec<usize> = (0..before).collect();
    order.sort_by_key(|&at| std::cmp::Reverse(entries[at].text.len()));
    for (rank, &at) in order.iter().enumerate() {
        let entry = &entries[at];
        if !entry.runtime_only {
            continue;
        }
        let longer = order[..rank]
            .iter()
            .any(|&other| grown(&entry.text, &entries[other].text));
        if longer {
            keep[at] = false;
            steps += 1;
        }
    }
    let mut families = std::collections::HashSet::new();
    let mut numbers = 0;
    for (at, entry) in entries.iter().enumerate() {
        if !keep[at] || !entry.runtime_only {
            continue;
        }
        if let Some(family) = number_family(&entry.text) {
            if !families.insert(family) {
                keep[at] = false;
                numbers += 1;
            }
        }
    }
    if steps + numbers == 0 {
        return None;
    }
    let mut flags = keep.into_iter();
    entries.retain(|_| flags.next().unwrap_or(true));
    Some(Tidied {
        before,
        after: entries.len(),
        steps,
        numbers,
    })
}
