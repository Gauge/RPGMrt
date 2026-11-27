//! Language, script and formatting checks for generated or cached dialogue.

use crate::codes::{display_text, EscapeBoundaries};
use crate::lang::canonical_lang_key;
use ferrous_opencc::{config::BuiltinConfig, OpenCC};
use lingua::{Language, LanguageDetector, LanguageDetectorBuilder};
use std::sync::OnceLock;
use unicode_script::{Script, UnicodeScript};

/// Script names come from Unicode Script, which excludes common marks such
/// as U+30FC (the kana sound mark shared by Hiragana and Katakana).
pub fn char_script(ch: char) -> Option<&'static str> {
    if !ch.is_alphabetic() {
        return None;
    }
    match ch.script() {
        Script::Common | Script::Inherited | Script::Unknown => None,
        script => Some(script.full_name()),
    }
}

// Latin also occurs alongside the primary scripts as names and acronyms.
struct Writing {
    names: &'static [&'static str],
    scripts: &'static [&'static str],
    primary_count: usize,
}

impl Writing {
    fn primary(&self) -> &[&str] {
        &self.scripts[..self.primary_count]
    }
}

const fn writing(
    names: &'static [&'static str],
    scripts: &'static [&'static str],
    primary_count: usize,
) -> Writing {
    Writing {
        names,
        scripts,
        primary_count,
    }
}

const SCRIPTS: &[Writing] = &[
    writing(&["japanese"], &["Han", "Hiragana", "Katakana", "Latin"], 3),
    writing(
        &["chinese", "chinese-simplified", "chinese-traditional"],
        &["Han", "Latin"],
        1,
    ),
    writing(&["korean"], &["Hangul", "Han", "Latin"], 2),
    writing(
        &[
            "english",
            "french",
            "german",
            "spanish",
            "italian",
            "portuguese",
            "dutch",
            "polish",
            "czech",
            "swedish",
            "turkish",
            "vietnamese",
            "indonesian",
            "romanian",
            "hungarian",
            "finnish",
            "danish",
            "norwegian",
        ],
        &["Latin"],
        1,
    ),
    writing(
        &[
            "russian",
            "ukrainian",
            "bulgarian",
            "serbian",
            "macedonian",
            "belarusian",
        ],
        &["Cyrillic", "Latin"],
        1,
    ),
    writing(&["greek"], &["Greek", "Latin"], 1),
    writing(&["arabic"], &["Arabic", "Latin"], 1),
    writing(&["hebrew"], &["Hebrew", "Latin"], 1),
    writing(&["thai"], &["Thai", "Latin"], 1),
    writing(&["hindi"], &["Devanagari", "Latin"], 1),
    writing(&["armenian"], &["Armenian", "Latin"], 1),
    writing(&["georgian"], &["Georgian", "Latin"], 1),
];

// The third column allows identification of unsegmented prose without a
// whitespace-delimited word count.
const MODELS: &[(&str, Language, bool)] = &[
    ("japanese", Language::Japanese, true),
    ("chinese", Language::Chinese, true),
    ("chinese-simplified", Language::Chinese, true),
    ("chinese-traditional", Language::Chinese, true),
    ("korean", Language::Korean, false),
    ("english", Language::English, false),
    ("spanish", Language::Spanish, false),
    ("portuguese", Language::Portuguese, false),
    ("french", Language::French, false),
    ("german", Language::German, false),
    ("russian", Language::Russian, false),
    ("vietnamese", Language::Vietnamese, false),
    ("indonesian", Language::Indonesian, false),
    ("thai", Language::Thai, true),
];

fn writing_for_key(key: &str) -> Option<&'static Writing> {
    SCRIPTS.iter().find(|writing| writing.names.contains(&key))
}

/// Primary writing systems used for a language.
pub fn primary_scripts(name: &str) -> Option<&'static [&'static str]> {
    writing_for_key(&canonical_lang_key(name)).map(Writing::primary)
}

/// Whether a language writes its own text in Latin script and nothing else.
///
/// A word of plain ASCII is a dispatch token in a game whose text is written
/// in another script, and a menu or option label in a Latin-script one, so a
/// caller that may treat ASCII words as display text asks this first. A name
/// the table does not know answers false: an unknown language is not evidence
/// of Latin script, and the safer reading keeps the identifier rule.
pub fn latin_script(name: &str) -> bool {
    primary_scripts(name).is_some_and(|scripts| scripts == ["Latin"])
}

pub fn lang_scripts(name: &str) -> Option<&'static [&'static str]> {
    writing_for_key(&canonical_lang_key(name)).map(|writing| writing.scripts)
}

fn source_runs(text: &str, src: &[&str], tgt: &[&str]) -> Vec<String> {
    let mut runs = Vec::new();
    let mut current = String::new();
    for ch in text.chars() {
        if char_script(ch).is_some_and(|script| src.contains(&script) && !tgt.contains(&script)) {
            current.push(ch);
        } else if !current.is_empty() {
            runs.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        runs.push(current);
    }
    runs
}

/// Source-only script runs, for diagnostics and for ranking partial answers.
pub fn leftover_source(text: &str, source_lang: &str, target_lang: &str) -> Vec<String> {
    match (lang_scripts(source_lang), lang_scripts(target_lang)) {
        (Some(src), Some(tgt)) => source_runs(&display_text(text), src, tgt),
        _ => Vec::new(),
    }
}

pub fn leftover_count(text: &str, source_lang: &str, target_lang: &str) -> usize {
    leftover_source(text, source_lang, target_lang)
        .iter()
        .map(|r| r.chars().count())
        .sum()
}

fn models_for_key(key: &str) -> Option<Language> {
    MODELS
        .iter()
        .find(|(name, _, _)| *name == key)
        .map(|(_, lang, _)| *lang)
}

fn identify(text: &str) -> Option<Language> {
    static DETECTOR: OnceLock<LanguageDetector> = OnceLock::new();
    // Names and titles are commonly retained across languages. Initial
    // capitals are weak evidence even when a model knows the name's origin.
    let evidence = text
        .split_whitespace()
        .filter(|word| {
            word.chars()
                .find(|ch| ch.is_alphabetic())
                .is_some_and(|ch| !ch.is_uppercase())
        })
        .collect::<Vec<_>>()
        .join(" ");
    let text = evidence.as_str();
    let letters = text.chars().filter(|c| c.is_alphabetic()).count();
    if letters < 4 {
        return None;
    }
    let words = text
        .split_whitespace()
        .filter(|w| w.chars().any(char::is_alphabetic))
        .count();
    // Avoid forcing a language verdict on a name or other isolated word.
    if words == 1
        && !text.chars().filter_map(char_script).any(|script| {
            MODELS.iter().any(|(key, _, unsegmented)| {
                *unsegmented && writing_for_key(key).is_some_and(|w| w.primary().contains(&script))
            })
        })
    {
        return None;
    }
    DETECTOR
        .get_or_init(|| {
            let languages: Vec<_> = MODELS.iter().map(|(_, lang, _)| *lang).collect();
            LanguageDetectorBuilder::from_languages(&languages)
                .with_minimum_relative_distance(0.15)
                .build()
        })
        .detect_language_of(text)
}

/// Reuse the language ledger's abstention rules for private reference checks.
#[doc(hidden)]
pub fn benchmark_language_id(text: &str) -> Option<&'static str> {
    let detected = identify(&display_text(text))?;
    MODELS
        .iter()
        .find(|(_, lang, _)| *lang == detected)
        .map(|(key, _, _)| *key)
}

const VARIANTS: &[(&str, BuiltinConfig, &str)] = &[
    // OpenCC TSCharacters/STCharacters also list identity among valid
    // alternatives for these characters, even when it is not the first choice.
    ("chinese-simplified", BuiltinConfig::T2s, "乾剋夥徵於薹麽"),
    // TWVariants maps 牀 back to 床, which is valid Traditional Chinese.
    ("chinese-traditional", BuiltinConfig::S2t,
        "㐹万丑丰于云亘仆价伙余佣党准几凶划占厂厘台叶吁吃后咨咸唇夸尸岩岳帘干广床征愿托挂据斗朴杠杰极柜涂涌淀游熏皂确种筑胜腊腌膻苹范荐虫蚝蜡蝎跖辟适郁采里"),
];

fn variant_completeness(text: &str, target: &str) -> Option<&'static str> {
    static CONVERTERS: OnceLock<Vec<(&'static str, OpenCC, &'static str)>> = OnceLock::new();
    if !VARIANTS.iter().any(|(key, _, _)| *key == target)
        || !text.chars().any(|ch| ch.script() == Script::Han)
    {
        return None;
    }
    let converters = CONVERTERS.get_or_init(|| {
        VARIANTS
            .iter()
            .map(|(key, config, shared)| {
                (
                    *key,
                    OpenCC::from_config(*config).expect("built-in OpenCC dictionary"),
                    *shared,
                )
            })
            .collect()
    });
    let changes = |converter: &OpenCC, shared: &str| {
        text.chars()
            .filter(|ch| ch.script() == Script::Han && !shared.contains(*ch))
            .any(|ch| {
                let mut bytes = [0; 4];
                let symbol: &str = ch.encode_utf8(&mut bytes);
                converter.convert(symbol) != symbol
            })
    };
    let to_target = converters
        .iter()
        .any(|(key, converter, shared)| *key == target && changes(converter, shared));
    let to_other = converters
        .iter()
        .any(|(key, converter, shared)| *key != target && changes(converter, shared));
    match (to_target, to_other) {
        (true, true) => Some("partial"),
        (true, false) => Some("untranslated"),
        (false, true) => Some("complete"),
        (false, false) => None,
    }
}

/// Pick a bounded set across the full extraction, including late-game maps.
pub(crate) fn source_sample(strings: &[String]) -> Vec<String> {
    let count = strings.len().min(120);
    (0..count)
        .map(|i| {
            display_text(&strings[i * strings.len() / count])
                .chars()
                .take(120)
                .collect()
        })
        .collect()
}

/// Local detection over a game's lines, as Translate runs it.
#[doc(hidden)]
pub fn detect_source_locally(lines: &[String]) -> Option<String> {
    identify_source(&source_sample(lines))
}

/// Require two independent parts of the sample to agree. Short fragments and
/// mixed scripts often supply too little evidence to assign a game a language.
pub(crate) fn identify_source(sample: &[String]) -> Option<String> {
    let parts = [0, 1].map(|offset| {
        sample
            .iter()
            .skip(offset)
            .step_by(2)
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join(" ")
    });
    // Turkish is a listed language without a lingua model, so lingua would
    // name its nearest Latin neighbour (for Turkish, Spanish). Its own letters and
    // words decide instead; letters without the words abstain, leaving the
    // verdict to the model.
    match parts.each_ref().map(|part| turkish_evidence(part)) {
        [Some(true), Some(true)] => return Some(crate::llm::detect_display_name("turkish")),
        [None, None] => {}
        _ => return None,
    }
    let detected = parts.each_ref().map(|part| {
        if part.chars().filter(|c| c.is_alphabetic()).take(20).count() < 20 {
            return None;
        }
        identify(part)
    });
    let lang = detected[0].filter(|_| detected[0] == detected[1])?;
    let key = if lang == Language::Chinese {
        let evidence = parts.join(" ");
        let mut variants = VARIANTS.iter().filter_map(|(key, _, _)| {
            (variant_completeness(&evidence, key) == Some("complete")).then_some(*key)
        });
        let variant = variants.next()?;
        if variants.next().is_some() {
            return None;
        }
        variant
    } else {
        MODELS.iter().find(|(_, model, _)| *model == lang)?.0
    };
    Some(crate::llm::detect_display_name(key))
}

/// Words common in Turkish and absent from the other Latin-script languages
/// lingua knows here.
const TURKISH_WORDS: &[&str] = &[
    "bir", "ve", "bu", "için", "çok", "daha", "gibi", "değil", "yok", "var", "ben", "sen", "biz",
    "siz", "şey", "neden", "nasıl", "şimdi", "burada", "olarak", "kadar", "sonra", "evet", "hayır",
    "mi", "mı", "mu", "mü", "bunu", "şu", "çünkü", "hiç", "artık",
];

/// `Some(true)`: Turkish letters and words. `Some(false)`: Turkish-only
/// letters at a rate no name explains, without the words. `None`: neither.
fn turkish_evidence(text: &str) -> Option<bool> {
    let words: Vec<String> = text
        .split(|ch: char| !ch.is_alphabetic())
        .filter(|word| word.chars().next().is_some_and(|ch| !ch.is_uppercase()))
        .map(str::to_owned)
        .collect();
    let letters: usize = words.iter().map(|word| word.chars().count()).sum();
    let special = words
        .iter()
        .flat_map(|word| word.chars())
        .filter(|ch| matches!(ch, 'ı' | 'ş' | 'ğ'))
        .count();
    if special < 3 || special * 100 < letters {
        return None;
    }
    let hits = words
        .iter()
        .filter(|word| TURKISH_WORDS.contains(&word.as_str()))
        .count();
    Some(hits >= 2)
}

fn contains_script(text: &str, scripts: &[&str]) -> bool {
    text.chars()
        .filter_map(char_script)
        .any(|sc| scripts.contains(&sc))
}

/// Assess whole lines and sentence-sized segments. Source-only script runs
/// also catch embedded untranslated fragments when sentence boundaries are
/// missing. Shared writing and inconclusive language IDs stay unknown.
pub fn completeness(text: &str, source_lang: &str, target_lang: &str) -> &'static str {
    let source = canonical_lang_key(source_lang);
    let target = canonical_lang_key(target_lang);
    if source == target {
        return "unknown";
    }
    let (Some(src), Some(tgt)) = (writing_for_key(&source), writing_for_key(&target)) else {
        return "unknown";
    };
    let text = display_text(text);
    let text = text.trim();
    let src_model = models_for_key(&source);
    let tgt_model = models_for_key(&target);
    let letter_script = text.chars().filter_map(char_script);
    let distinct_target = letter_script
        .clone()
        .any(|sc| !src.scripts.contains(&sc) && tgt.scripts.contains(&sc));
    let residue = !source_runs(text, src.scripts, tgt.scripts).is_empty();
    let language = identify(text);
    let has_target = contains_script(text, tgt.primary());

    if residue && !has_target {
        return "untranslated";
    }
    let shared_primary = tgt.primary().iter().any(|sc| src.primary().contains(sc));
    if residue && shared_primary && !distinct_target && language.is_some() && language == src_model
    {
        return "untranslated";
    }
    if residue {
        return "partial";
    }
    if let Some(result) = variant_completeness(text, &target) {
        return result;
    }
    if src.primary().contains(&"Han")
        && tgt.primary().contains(&"Han")
        && contains_script(text, &["Han"])
        && text.chars().filter_map(char_script).all(|sc| sc == "Han")
    {
        return "unknown";
    }
    if src_model.is_some() && tgt_model.is_some() && src_model != tgt_model {
        // Quoted prose supplies its own language evidence. Classifying the
        // whole line can hide a short source-language quotation in otherwise
        // fluent target text, especially when the languages share a script.
        const QUOTES: &[(char, char)] = &[
            ('「', '」'),
            ('『', '』'),
            ('“', '”'),
            ('‘', '’'),
            ('«', '»'),
            ('‹', '›'),
            ('„', '“'),
            ('"', '"'),
        ];
        for (open, close) in QUOTES {
            let mut remainder = text;
            while let Some((before, rest)) = remainder.split_once(*open) {
                let Some((inside, after)) = rest.split_once(*close) else {
                    break;
                };
                if identify(inside) == src_model
                    && (language == tgt_model
                        || distinct_target
                        || identify(&format!("{before} {after}")) == tgt_model)
                {
                    return "partial";
                }
                remainder = after;
            }
        }
        // A sentence in each language is mixed even when the whole-line
        // classification prefers the longer sentence.
        let mut source_segment = false;
        let mut target_segment = false;
        let mut segments = text.split_terminator(['.', '!', '?', '。', '！', '？', '\n']);
        if let Some(first) = segments.next() {
            if segments.clone().any(|seg| !seg.trim().is_empty()) {
                for segment in std::iter::once(first).chain(segments) {
                    if let Some(seg_lang) = identify(segment) {
                        source_segment |= Some(seg_lang) == src_model;
                        target_segment |= Some(seg_lang) == tgt_model;
                    }
                }
            }
        }
        if source_segment && (target_segment || distinct_target) {
            return "partial";
        }
        // A language using a different primary script can appear mid-sentence
        // without punctuation, even if both languages sometimes use that script.
        if has_target
            && !shared_primary
            && contains_script(text, src.primary())
            && text
                .split(|ch| char_script(ch).is_some_and(|sc| !src.primary().contains(&sc)))
                .any(|span| identify(span) == src_model)
        {
            return "partial";
        }
        if source_segment || language == src_model {
            return if distinct_target {
                "partial"
            } else {
                "untranslated"
            };
        }
        if language.is_some() && language == tgt_model {
            return "complete";
        }
    }
    if distinct_target || (src.scripts.iter().any(|s| !tgt.scripts.contains(s)) && has_target) {
        return "complete";
    }
    "unknown"
}

/// Benchmarks can mark a source-script name as intentionally retained.
/// Treat it like the game's glossary when measuring leftover source text.
pub fn benchmark_completeness(
    source_text: &str,
    answer: &str,
    source: &str,
    target: &str,
    kept_names: &[String],
) -> &'static str {
    let kept: Vec<_> = kept_names
        .iter()
        .filter(|name| !leftover_source(name, source, target).is_empty())
        .map(String::as_str)
        .collect();
    if kept.is_empty() {
        completeness(answer, source, target)
    } else {
        completeness(
            &without_kept_names(source_text, answer, &kept),
            source,
            target,
        )
    }
}

/// A display measurement must abstain before script evidence turns short
/// labels or names into failures. Cached answers are checked by the caller.
pub(crate) fn observed_completeness(text: &str, source: &str, target: &str) -> &'static str {
    let visible = display_text(text);
    let words = display_words(&visible);
    let letters = visible.chars().filter(|ch| ch.is_alphabetic()).count();
    let unsegmented = has_unsegmented_script(&visible);
    if letters < 4 || (!unsegmented && words.len() < 2) {
        return "unknown";
    }
    if !unsegmented && initial_caps(&words) {
        return if lowercased_source(&visible, source, target) {
            "untranslated"
        } else {
            "unknown"
        };
    }
    completeness(text, source, target)
}

fn display_words(text: &str) -> Vec<&str> {
    text.split_whitespace()
        .filter(|word| word.chars().any(char::is_alphabetic))
        .collect()
}

fn has_unsegmented_script(text: &str) -> bool {
    text.chars().filter_map(char_script).any(|script| {
        MODELS.iter().any(|(key, _, unsegmented)| {
            *unsegmented
                && writing_for_key(key).is_some_and(|writing| writing.primary().contains(&script))
        })
    })
}

fn initial_caps(words: &[&str]) -> bool {
    words.iter().all(|word| {
        word.chars()
            .find(|ch| ch.is_alphabetic())
            .is_some_and(char::is_uppercase)
    })
}

#[cfg(test)]
#[test]
fn capitalised_prose_requires_source_evidence_and_stays_distinct_from_names() {
    assert_eq!(
        observed_completeness(
            "WIR WERDEN MORGEN WIEDER NACH HAUSE GEHEN",
            "German",
            "English"
        ),
        "untranslated"
    );
    assert!(capitalised_source(
        "Öffentliche Bibliothek",
        "German",
        "English"
    ));
    assert_eq!(
        observed_completeness("Mira", "German", "English"),
        "unknown"
    );
    assert_eq!(
        observed_completeness("SAVE YOUR GAME BEFORE LEAVING", "German", "English"),
        "unknown"
    );
}

/// Additional evidence from a capitalised multiword display label. The
/// detector sees lowercase, while the original remains the translation key.
pub(crate) fn capitalised_source(text: &str, source: &str, target: &str) -> bool {
    let visible = display_text(text);
    let words = display_words(&visible);
    words.len() >= 2
        && initial_caps(&words)
        && visible.chars().filter(|ch| ch.is_alphabetic()).count() >= 4
        && !has_unsegmented_script(&visible)
        && lowercased_source(&visible, source, target)
}

fn lowercased_source(text: &str, source: &str, target: &str) -> bool {
    let source = canonical_lang_key(source);
    source != canonical_lang_key(target)
        && models_for_key(&source)
            .is_some_and(|model| identify(&text.to_lowercase()) == Some(model))
}

/// Checks for writing a decoded answer into a working copy.
pub fn safe_to_inject(original: &str, translated: &str) -> bool {
    EscapeBoundaries::default().safe(original, translated)
}

/// Omit explicitly retained names from language evidence. A term must occur
/// in the source, and its answer occurrence needs a word, script or quote
/// boundary. Keep the original spelling and codes in the stored answer.
pub(crate) fn without_kept_names(source: &str, answer: &str, names: &[&str]) -> String {
    if names.is_empty() {
        return answer.to_owned();
    }
    let source = display_text(source);
    let answer = display_text(answer);
    let mut ranges = Vec::<std::ops::Range<usize>>::new();
    let mut names: Vec<_> = names
        .iter()
        .copied()
        .filter(|name| !name.is_empty())
        .collect();
    names.sort_unstable_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
    names.dedup();
    let word_neighbor = |neighbor: Option<char>, edge: Option<char>| {
        neighbor.zip(edge).is_some_and(|(neighbor, edge)| {
            (neighbor.is_alphanumeric() || neighbor == '_')
                && (edge.is_alphanumeric() || edge == '_')
                && char_script(neighbor) == char_script(edge)
        })
    };
    for name in names {
        let mut remaining = source.match_indices(name).count();
        for (start, _) in answer.match_indices(name) {
            let end = start + name.len();
            if remaining == 0 {
                break;
            }
            if word_neighbor(answer[..start].chars().next_back(), name.chars().next())
                || word_neighbor(answer[end..].chars().next(), name.chars().next_back())
                || ranges
                    .iter()
                    .any(|range| range.start < end && start < range.end)
            {
                continue;
            }
            ranges.push(start..end);
            remaining -= 1;
        }
    }
    let mut evidence = answer;
    ranges.sort_unstable_by_key(|range| std::cmp::Reverse(range.start));
    for range in ranges {
        evidence.replace_range(range, " ");
    }
    evidence
}

/// Whether an exact unchanged answer is appropriate without a human override.
pub fn can_keep_unchanged(text: &str, source: &str, target: &str, kept: &[&str]) -> bool {
    let visible = without_kept_names(text, text, kept);
    let visible = display_text(&visible);
    let letters: Vec<_> = visible
        .chars()
        .filter(|c| c.is_alphabetic())
        .take(7)
        .collect();
    if letters.is_empty() {
        return true;
    }
    // A short repeated sound is plausible, but length alone would exempt
    // ordinary words and short commands. Require one standalone sound.
    let sound = (2..=6).contains(&letters.len())
        && letters
            .iter()
            .all(|&ch| char_script(ch) == char_script(letters[0]))
        && visible
            .split_whitespace()
            .filter(|word| word.chars().any(char::is_alphabetic))
            .count()
            == 1
        && !visible.chars().any(char::is_numeric)
        && ((1..=3).any(|unit| {
            letters.len() >= 2 * unit
                && letters.len().is_multiple_of(unit)
                && letters
                    .chunks_exact(unit)
                    .all(|chunk| chunk == &letters[..unit])
        }) || (letters.len() >= 4
            && letters[letters.len() - 3..]
                .windows(2)
                .all(|p| p[0] == p[1])));
    sound || completeness(&visible, source, target) == "complete"
}

/// Structural safety and language completion for a new model answer.
pub fn translation_ok(
    original: &str,
    translated: &str,
    source_lang: &str,
    target_lang: &str,
) -> bool {
    translation_ok_with_names(original, translated, source_lang, target_lang, &[])
}

pub(crate) fn translation_ok_with_names(
    original: &str,
    translated: &str,
    source_lang: &str,
    target_lang: &str,
    kept: &[&str],
) -> bool {
    safe_to_inject(original, translated)
        && !matches!(
            completeness(
                &without_kept_names(original, translated, kept),
                source_lang,
                target_lang
            ),
            "partial" | "untranslated"
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scripts_and_leftovers() {
        assert_eq!(char_script('あ'), Some("Hiragana"));
        assert_eq!(char_script('・'), None);
        assert_eq!(char_script('ー'), None);
        assert_eq!(char_script('\u{a640}'), Some("Cyrillic"));
        assert_eq!(char_script('\u{08a0}'), Some("Arabic"));
        assert_eq!(char_script('\u{5de0}'), Some("Han"));
        assert_eq!(char_script('\u{8a00}'), Some("Han"));
        assert!(lang_scripts("日本語").unwrap().contains(&"Katakana"));
        assert_eq!(
            leftover_source("The \\c[10]赤色\\c[0] button", "Japanese", "English"),
            vec!["赤色".to_string()]
        );
        assert_eq!(leftover_count("Button \\C[3]", "Japanese", "English"), 0);
        assert!(leftover_source("maison", "French", "English").is_empty());
    }

    #[test]
    fn latin_script_languages() {
        for name in [
            "English",
            "en",
            "French",
            "German",
            "Spanish",
            "Portuguese",
            "Italian",
            "Turkish",
            "Polish",
            "Czech",
            "Swedish",
            "Dutch",
            "Vietnamese",
            "Indonesian",
            "español",
            "Portuguese (Brazil)",
        ] {
            assert!(latin_script(name), "{name}");
        }
        for name in [
            "Japanese",
            "日本語",
            "Chinese",
            "Chinese (Traditional)",
            "Korean",
            "한국어",
            "Russian",
            "Ukrainian",
            "Greek",
            "Arabic",
            "Hebrew",
            "Thai",
            "Hindi",
            "Klingon",
            "",
        ] {
            assert!(!latin_script(name), "{name}");
        }
    }

    #[test]
    fn completeness_states() {
        assert_eq!(
            completeness("This village is dangerous.", "Japanese", "English"),
            "complete"
        );
        assert_eq!(
            completeness("この村は危険", "Japanese", "English"),
            "untranslated"
        );
        assert_eq!(
            completeness("The この村 button", "Japanese", "English"),
            "partial"
        );
        assert_eq!(completeness("bonjour", "French", "English"), "unknown");
    }

    #[test]
    fn benchmark_does_not_count_an_annotated_name_as_untranslated_prose() {
        let source = "灯子は橋を渡った。";
        let name = ["灯子".into()];
        let answer = "灯子 crossed the bridge.";
        assert_eq!(completeness(answer, "ja", "en"), "partial");
        assert_eq!(
            benchmark_completeness(source, answer, "ja", "en", &name),
            "complete"
        );
        assert_eq!(
            benchmark_completeness(source, "灯子 crossed the 橋.", "ja", "en", &name),
            "partial"
        );
        assert_eq!(
            benchmark_completeness("橋を渡った。", answer, "ja", "en", &name),
            "partial"
        );
        assert_eq!(
            benchmark_completeness("Inventario", "Inventory", "es", "en", &[]),
            "unknown"
        );
        assert_eq!(
            benchmark_completeness("42", "42", "es", "en", &[]),
            "unknown"
        );
    }

    #[test]
    fn taiwanese_shared_glyph_does_not_make_traditional_prose_mixed() {
        assert_eq!(completeness("她在床邊等著。", "en", "zh-Hant"), "complete");
        assert_eq!(
            completeness("她在床边等着。", "en", "zh-Hant"),
            "untranslated"
        );
        assert_eq!(completeness("她在床邊看见花。", "en", "zh-Hant"), "partial");
    }

    #[test]
    fn short_commands_are_not_kept_as_sound_effects() {
        let can_keep = |text| can_keep_unchanged(text, "Japanese", "English", &[]);
        assert!(can_keep("ドンドン！"));
        assert!(can_keep(r"\C[0]123…"));
        assert!(!can_keep("行け！"));
        assert!(!can_keep("行け行け！"));
    }

    #[test]
    fn explicitly_retained_names_are_excluded_from_language_evidence() {
        let source = "灯子はこの本を見つけた。";
        let answer = "The keeper found the book with 『灯子』.";
        assert!(!translation_ok(source, answer, "ja", "en"));
        assert!(translation_ok_with_names(
            source,
            answer,
            "ja",
            "en",
            &["灯子"]
        ));
        assert!(!translation_ok_with_names(
            source,
            "The keeper found 『古い本』 with 『灯子』.",
            "ja",
            "en",
            &["灯子"]
        ));
        assert!(!translation_ok_with_names(
            source,
            "The keeper found the book with 『灯子』 and 『灯子』.",
            "ja",
            "en",
            &["灯子"]
        ));
        assert!(!translation_ok_with_names(
            "扉が開いた。",
            answer,
            "ja",
            "en",
            &["灯子"]
        ));
    }

    #[test]
    fn a_quoted_source_phrase_is_partial_even_in_a_fluent_answer() {
        assert_eq!(
            completeness("The keeper read 『古いカード』 aloud.", "ja", "en"),
            "partial"
        );
        assert_eq!(
            completeness(
                "The keeper read 『la porte reste fermée』 and wrote down what the sign said.",
                "fr",
                "en"
            ),
            "partial"
        );
        assert_eq!(
            completeness("The keeper read 『Ada』 aloud.", "fr", "en"),
            "complete"
        );
    }

    #[test]
    fn translation_ok_matrix() {
        assert!(translation_ok("あ\\C[1]", "A\\C[1]", "ja", "English"));
        assert!(!translation_ok("あ\\C[1]", "A", "ja", "English"));
        assert!(!translation_ok(
            "あ\\C[1]",
            "A\\C[1]\\C[2]",
            "ja",
            "English"
        ));
        assert!(!translation_ok("あ", "あ", "ja", "English"));
        assert!(!translation_ok(
            "あ",
            "Absolutely! Here's the translation for the Japanese string you wanted me to translate",
            "ja",
            "English"
        ));
    }
}
