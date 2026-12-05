//! Language, script and formatting checks for generated or cached dialogue.

use crate::codes::{display_text, EscapeBoundaries};
use crate::lang::canonical_lang_key;
use ferrous_opencc::{config::BuiltinConfig, OpenCC};
use lingua::{Language, LanguageDetector, LanguageDetectorBuilder};
use std::sync::OnceLock;
use unicode_normalization::UnicodeNormalization;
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
    writing(&["korean"], &["Hangul", "Han", "Latin"], 1),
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

// Japanese forms that OpenCC can leave behind in Chinese translations.
const SHINJITAI: &str =
    "駅広桜気剣竜読売黒払戻図沢辺発実変戦単楽関観転鉄円込働薬験経険絵続撃獣闘覚錬訳仏枠";

fn source_runs(
    text: &str,
    src: &str,
    tgt: &str,
    source: &Writing,
    target: &Writing,
) -> Vec<String> {
    let japanese_to_chinese = src == "japanese" && chinese(tgt);
    let korean_han = tgt == "korean" && source.scripts.contains(&"Han");
    let glosses = if korean_han && text.contains(['(', '（']) {
        static GLOSSES: std::sync::LazyLock<regex::Regex> =
            std::sync::LazyLock::new(|| regex::Regex::new(r"\(\p{Han}+\)|（\p{Han}+）").unwrap());
        let glosses: Vec<_> = GLOSSES.find_iter(text).map(|m| m.range()).collect();
        let hangul = text
            .chars()
            .filter(|ch| char_script(*ch) == Some("Hangul"))
            .count();
        let outside_han = text
            .char_indices()
            .filter(|(i, ch)| {
                char_script(*ch) == Some("Han") && !glosses.iter().any(|range| range.contains(i))
            })
            .count();
        if hangul > outside_han {
            glosses
        } else {
            Vec::new()
        }
    } else {
        Vec::new()
    };
    let mut runs = Vec::new();
    let mut current = String::new();
    for (index, ch) in text.char_indices() {
        if char_script(ch).is_some_and(|script| {
            (source.scripts.contains(&script) && !target.scripts.contains(&script))
                || (korean_han
                    && script == "Han"
                    && !glosses.iter().any(|range| range.contains(&index)))
                || (japanese_to_chinese && SHINJITAI.contains(ch))
        }) {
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
    let source = canonical_lang_key(source_lang);
    let target = canonical_lang_key(target_lang);
    match (writing_for_key(&source), writing_for_key(&target)) {
        (Some(src), Some(tgt)) => source_runs(&display_text(text), &source, &target, src, tgt),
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
    identify_for_target(text, "")
}

fn identify_for_target(text: &str, target: &str) -> Option<Language> {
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
    let detected = identify_evidence(&evidence);
    // Restore capitalized nouns and the initial word as positive German
    // evidence. A foreign-language verdict still needs ordinary prose.
    if target == "german" && identify_evidence(&text.to_lowercase()) == Some(Language::German) {
        return Some(Language::German);
    }
    if target == "vietnamese" && detected.is_none() {
        let words = display_words(text);
        let marked = words
            .iter()
            .filter(|word| {
                word.nfc()
                    .flat_map(char::to_lowercase)
                    .any(|ch| "ăđơưạảấầẩẫậắằẳẵặếềểễệỉịốồổỗộớờởỡợọỏụủứừửữựỳỵỷỹ".contains(ch))
            })
            .count();
        if words.len() <= 3 && marked * 2 > words.len() {
            return Some(Language::Vietnamese);
        }
    }
    detected
}

fn identify_evidence(text: &str) -> Option<Language> {
    static DETECTOR: OnceLock<LanguageDetector> = OnceLock::new();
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
    benchmark_language_id_for_target(text, "")
}

#[doc(hidden)]
pub fn benchmark_language_id_for_target(text: &str, target: &str) -> Option<&'static str> {
    let detected = identify_for_target(&display_text(text), &canonical_lang_key(target))?;
    MODELS
        .iter()
        .find(|(_, lang, _)| *lang == detected)
        .map(|(key, _, _)| *key)
}

fn chinese(key: &str) -> bool {
    matches!(
        key,
        "chinese" | "chinese-simplified" | "chinese-traditional"
    )
}

const VARIANTS: &[(&str, BuiltinConfig, &str)] = &[
    // OpenCC TSCharacters/STCharacters also list identity among valid
    // alternatives for these characters, even when it is not the first choice.
    ("chinese-simplified", BuiltinConfig::T2s, "乾剋夥徵於薹麽"),
    // TWVariants maps 牀 back to 床, which is valid Traditional Chinese.
    (
        "chinese-traditional",
        BuiltinConfig::S2t,
        "㐹万丑丰于云亘仆价伙余佣党准几凶划占厂厘台叶吁吃后咨咸唇夸尸岩岳帘干广床征愿托挂据斗朴杠杰极柜涂涌淀游熏皂确种筑胜腊腌膻苹范荐虫蚝蜡蝎跖辟适郁采里",
    ),
];

#[doc(hidden)]
pub fn variant_completeness(text: &str, target: &str) -> Option<&'static str> {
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

/// Whether the text is clearly in `target` already.
pub(crate) fn written_in(text: &str, target: &str) -> bool {
    let target = canonical_lang_key(target);
    let text = display_text(text);
    let found = identify_for_target(&text, &target);
    found.is_some()
        && found == models_for_key(&target)
        && (!VARIANTS.iter().any(|(key, _, _)| *key == target)
            || variant_completeness(&text, &target) == Some("complete"))
}

/// Whether the text can be in `source`, and not in `target` already.
pub(crate) fn may_be_source(text: &str, source: &str, target: &str) -> bool {
    has_script_of(text, source) && !written_in(text, target)
}

pub(crate) fn has_script_of(text: &str, language: &str) -> bool {
    primary_scripts(language).is_none_or(|scripts| contains_script(text, scripts))
}

/// Local detection over a sample of lines without filtering out a target
/// language: statistical language ID first, then exclusive-script fallback.
pub(crate) fn detect_source_from_sample(lines: &[String]) -> Option<String> {
    detect_source_locally(lines).or_else(|| source_by_script(lines))
}

/// The language to translate from, when only part of the text is known. `lines`
/// are those not `written_in` the target.
pub(crate) fn source_so_far(lines: &[String], target: &str) -> Option<String> {
    detect_source_from_sample(lines)
        .filter(|found| !crate::lang::selection::same_language(found, target))
}

/// The source of text too short for `identify_source`: the language whose own
/// script, which no other listed language uses, is in most of the lines.
pub(crate) fn source_by_script(lines: &[String]) -> Option<String> {
    const FEWEST: usize = 3;
    let writing = SCRIPTS.iter().find(|writing| {
        let own = exclusive_scripts(writing);
        let count = lines.iter().filter(|line| contains_script(line, &own));
        let count = count.count();
        // Other languages outside the list also write in the remaining scripts.
        let known = matches!(writing.names, [name] if models_for_key(name).is_some());
        known && count >= FEWEST && count * 2 > lines.len()
    })?;
    Some(crate::llm::detect_display_name(writing.names[0]))
}

/// The likely language of a short menu, for when nothing else tells. Words that
/// begin with a capital count too, which elsewhere may be names.
pub(crate) fn source_of_menu(lines: &[String], target: &str) -> Option<String> {
    let by_script = || {
        let writing = SCRIPTS.iter().find(|writing| {
            let own = exclusive_scripts(writing);
            let known = matches!(writing.names, [name] if models_for_key(name).is_some());
            let count = lines.iter().filter(|line| contains_script(line, &own));
            let count = count.count();
            let letters = lines.iter().flat_map(|line| line.chars());
            let letters = letters.filter(|ch| char_script(*ch).is_some_and(|s| own.contains(&s)));
            // Several labels, or a sentence.
            known && (count >= 2 || letters.count() >= 15) && count * 3 >= lines.len()
        })?;
        Some(crate::llm::detect_display_name(writing.names[0]))
    };
    let text = lines.join("\n").to_lowercase();
    // The same text twice, as there is too little for two samples.
    by_script()
        .or_else(|| identify_source(&[text.clone(), text]).filter(|_| lines.len() >= 4))
        .filter(|found| !crate::lang::selection::same_language(found, target))
}

fn exclusive_scripts(writing: &Writing) -> Vec<&str> {
    writing
        .primary()
        .iter()
        .copied()
        .filter(|script| {
            SCRIPTS
                .iter()
                .filter(|other| other.scripts.contains(script))
                .count()
                == 1
        })
        .collect()
}

/// A product title and separate on-screen text can corroborate a script
/// unique to one supported language. Either signal alone is insufficient.
pub(crate) fn source_from_title(title: &str, lines: &[String], target: &str) -> Option<String> {
    if lines.is_empty() || lines.len() > 4 {
        return None;
    }
    fn scripts(text: &str) -> impl Iterator<Item = &'static str> + '_ {
        text.chars().filter_map(char_script)
    }
    let target = canonical_lang_key(target);
    for writing in SCRIPTS {
        let [name] = writing.names else { continue };
        if *name == target || models_for_key(name).is_none() {
            continue;
        }
        let own = exclusive_scripts(writing);
        let count_own = |text| scripts(text).filter(|script| own.contains(script)).count();
        if count_own(title) < 4 || scripts(title).any(|script| !writing.scripts.contains(&script)) {
            continue;
        }
        if !lines.iter().all(|line| {
            scripts(line).any(|script| writing.primary().contains(&script))
                && scripts(line).all(|script| writing.scripts.contains(&script))
        }) {
            continue;
        }
        if lines
            .iter()
            .any(|line| line.trim() != title && count_own(line) >= 3)
        {
            return Some(crate::llm::detect_display_name(name));
        }
    }
    None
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
    let identify = |span: &str| identify_for_target(span, &target);
    let src_model = models_for_key(&source);
    let tgt_model = models_for_key(&target);
    let letter_script = text.chars().filter_map(char_script);
    let distinct_target = letter_script
        .clone()
        .any(|sc| !src.scripts.contains(&sc) && tgt.scripts.contains(&sc));
    let residue = !source_runs(text, &source, &target, src, tgt).is_empty();
    let language = identify(text).or_else(|| {
        (source == "english"
            && target != "japanese"
            && initial_caps(&display_words(text))
            && !text.chars().any(char::is_lowercase))
        .then(|| identify_evidence(&text.to_lowercase()))
        .flatten()
    });
    let has_target = contains_script(text, tgt.primary());

    if residue && !has_target {
        return "untranslated";
    }
    if residue
        && source == "japanese"
        && chinese(&target)
        && !text
            .chars()
            .any(|ch| char_script(ch) == Some("Han") && !SHINJITAI.contains(ch))
    {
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
    let variant = variant_completeness(text, &target);
    if let Some(result @ ("partial" | "untranslated")) = variant {
        return result;
    }
    if src.scripts.contains(&"Han")
        && tgt.primary().contains(&"Han")
        && contains_script(text, &["Han"])
        && text.chars().filter_map(char_script).all(|sc| sc == "Han")
    {
        return variant.unwrap_or("unknown");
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
    if variant == Some("complete")
        || distinct_target
        || (src.scripts.iter().any(|s| !tgt.scripts.contains(s)) && has_target)
    {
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
        .filter(|name| {
            !leftover_source(name, source, target).is_empty()
                || matches!(
                    variant_completeness(name, &canonical_lang_key(target)),
                    Some("partial" | "untranslated")
                )
        })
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
/// in the source. Segmented scripts also require boundaries in the answer.
/// Keep the original spelling and codes in the stored answer.
#[doc(hidden)]
pub fn without_kept_names(source: &str, answer: &str, names: &[&str]) -> String {
    if names.is_empty() {
        return answer.to_owned();
    }
    let source = display_text(source);
    let folded_source = source.to_lowercase();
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
                && !matches!(
                    edge.script(),
                    Script::Han | Script::Hiragana | Script::Katakana | Script::Thai
                )
        })
    };
    for name in names {
        if !folded_source.contains(&name.to_lowercase()) {
            continue;
        }
        let Ok(pattern) = regex::RegexBuilder::new(&regex::escape(name))
            .case_insensitive(true)
            .build()
        else {
            continue;
        };
        let mut remaining = pattern.find_iter(&source).count();
        for found in pattern.find_iter(&answer) {
            let start = found.start();
            let end = found.end();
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

// Standalone English RPG labels and the target languages that share their spelling.
const ENGLISH_RPG_LABELS: &[(&str, &[&str])] = &[
    ("attack", &[]),
    ("back", &[]),
    ("bonus", &["french", "german", "indonesian", "spanish"]),
    ("buy", &[]),
    ("cancel", &[]),
    ("continue", &[]),
    ("defend", &[]),
    ("equip", &[]),
    ("exit", &[]),
    ("extra", &["french", "german", "portuguese", "spanish"]),
    ("item", &["indonesian", "portuguese"]),
    ("items", &[]),
    ("load", &[]),
    ("menu", &["french", "indonesian", "portuguese"]),
    ("name", &["german"]),
    ("new game", &[]),
    ("no", &["spanish"]),
    (
        "normal",
        &["french", "german", "indonesian", "portuguese", "spanish"],
    ),
    ("options", &["french"]),
    ("quit", &[]),
    ("save", &[]),
    ("sell", &[]),
    ("settings", &[]),
    ("skill", &[]),
    ("skills", &[]),
    ("start", &["german"]),
    ("status", &["german", "indonesian", "portuguese", "spanish"]),
    (
        "tutorial",
        &["german", "indonesian", "portuguese", "spanish"],
    ),
    ("use", &["portuguese", "spanish"]),
    ("yes", &[]),
];

/// Whether an exact unchanged answer is appropriate without a human override.
pub fn can_keep_unchanged(text: &str, source: &str, target: &str, kept: &[&str]) -> bool {
    let displayed = display_text(text);
    if copied_caps(&displayed, &displayed, source, target, kept) {
        return false;
    }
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
    let scoped = positive_copy_check(source, target);
    let english = scoped && canonical_lang_key(source) == "english";
    let target_key = canonical_lang_key(target);
    let words = display_words(&visible);
    if english {
        if words.len() <= 2 {
            let label = visible
                .trim_matches(|ch: char| !ch.is_alphanumeric())
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            if let Some((_, shared)) = ENGLISH_RPG_LABELS
                .iter()
                .find(|(term, _)| label.eq_ignore_ascii_case(term))
            {
                return shared.contains(&target_key.as_str());
            }
        }
        if english_ui_token(&visible, latin_script(target)) {
            return true;
        }
        if !contains_script(&visible, primary_scripts(target).unwrap_or_default()) {
            return false;
        }
    }
    // A short repeated sound is plausible, but length alone would exempt
    // ordinary words and short commands. Require one standalone sound.
    let sound = letters.len() <= 6
        && words.len() == 1
        && !visible.chars().any(char::is_numeric)
        && repeated_sound(&letters);
    if sound {
        return true;
    }
    let verdict = completeness(&visible, source, target);
    if english && words.len() >= 2 {
        let detected = identify_evidence(&visible.to_lowercase());
        let positive_target = detected == models_for_key(&target_key);
        return !matches!(verdict, "partial" | "untranslated")
            && detected != Some(Language::English)
            && (verdict == "complete" || positive_target);
    }
    if scoped {
        !matches!(verdict, "partial" | "untranslated")
    } else {
        verdict == "complete"
    }
}

fn repeated_sound(letters: &[char]) -> bool {
    letters.len() >= 2
        && letters
            .iter()
            .all(|&ch| char_script(ch) == char_script(letters[0]))
        && ((1..=3).any(|unit| {
            letters.len() >= 2 * unit
                && letters.len().is_multiple_of(unit)
                && letters
                    .chunks_exact(unit)
                    .all(|chunk| chunk == &letters[..unit])
        }) || (letters.len() >= 4
            && letters[letters.len() - 3..]
                .windows(2)
                .all(|p| p[0] == p[1])))
}

/// Compact indicators such as HP 100, Lv. 12 and B2F can be retained.
fn english_ui_token(text: &str, latin_target: bool) -> bool {
    let words: Vec<_> = text.split_whitespace().collect();
    let has_number = text.bytes().any(|ch| ch.is_ascii_digit());
    !words.is_empty()
        && words.len() <= 3
        && words.iter().all(|word| {
            let word = word.trim_end_matches(['.', ':', '!', '?']);
            if word.is_empty() {
                return false;
            }
            if word.bytes().all(|ch| ch.is_ascii_digit()) {
                return true;
            }
            if word.bytes().any(|ch| ch.is_ascii_digit()) {
                return word.len() <= 8
                    && word.bytes().all(|ch| ch.is_ascii_alphanumeric())
                    && (!latin_target
                        || word
                            .split(|ch: char| ch.is_ascii_digit())
                            .all(|part| part.len() <= 3));
            }
            (has_number && word.eq_ignore_ascii_case("lv"))
                || (word.len() <= 3 && word.bytes().all(|ch| ch.is_ascii_uppercase()))
        })
}

/// A decoded JSON string can itself contain the array's separator. Keep this
/// distinct from parsing the array so it cannot affect row alignment.
fn json_separator_tail(answer: &str) -> Option<&str> {
    answer
        .trim_start()
        .strip_prefix('"')?
        .trim_start_matches([' ', '\t'])
        .strip_prefix(',')
        .map(str::trim_start)
}

fn visible_length(text: &str) -> usize {
    text.nfc()
        .filter(|ch| !ch.is_whitespace() && !unicode_normalization::char::is_combining_mark(*ch))
        .count()
}

fn collapsed_answer(
    source: &str,
    answer: &str,
    src: &str,
    tgt: &str,
    kept: &[&str],
    speaker: Option<&str>,
) -> bool {
    let compact_source = match primary_scripts(src) {
        Some(["Han", "Hiragana", "Katakana"]) => true,
        Some(["Latin"]) => false,
        _ => return false,
    };
    let ratio = match primary_scripts(tgt) {
        Some(["Latin"] | ["Cyrillic"]) => {
            if compact_source {
                55
            } else {
                35
            }
        }
        Some(["Thai"]) => {
            if compact_source {
                55
            } else {
                30
            }
        }
        // A single character can carry a whole word in these scripts.
        _ => return false,
    };
    let source_len = visible_length(source);
    let answer_len = visible_length(answer);
    let minimum = if compact_source { 8 } else { 15 };
    if source_len < minimum
        || answer_len * 100 >= ratio * source_len
        || source
            .chars()
            .filter(|ch| ch.is_alphabetic())
            .take(4)
            .count()
            < 4
        || (!answer.chars().any(char::is_alphabetic) && answer.chars().any(char::is_numeric))
        || without_kept_names(source, source, kept).trim().is_empty()
    {
        return false;
    }
    // The measured ratio alone also catches ordinary concise translations.
    // Require a bare character, punctuation, or a known name without dialogue.
    let bare = answer.trim_matches(|ch: char| !ch.is_alphanumeric());
    let mut source_words = source.split_whitespace();
    let standalone = source_words
        .next()
        .filter(|_| source_words.next().is_none());
    if standalone.is_some_and(|word| {
        let letters: Vec<_> = word.chars().filter(|ch| ch.is_alphabetic()).collect();
        repeated_sound(&letters) || (!compact_source && word.chars().all(char::is_alphabetic))
    }) || (bare.is_empty()
        && answer
            .trim()
            .chars()
            .all(|ch| matches!(ch, '.' | '…' | '⋯')))
    {
        return false;
    }
    let source_label = source
        .split_once([':', '：'])
        .map(|(label, _)| label.trim());
    answer_len == 1
        || bare.is_empty()
        || source_label.is_some_and(|name| name.eq_ignore_ascii_case(bare))
        || speaker.is_some_and(|name| name.trim().eq_ignore_ascii_case(bare))
        || (!kept.is_empty()
            && display_text(&without_kept_names(source, bare, kept))
                .trim()
                .is_empty())
}

fn copied_caps(source: &str, answer: &str, src: &str, tgt: &str, kept: &[&str]) -> bool {
    if canonical_lang_key(src) != "english"
        || canonical_lang_key(tgt) == "english"
        || !latin_script(tgt)
        || !source
            .as_bytes()
            .windows(4)
            .any(|run| run.iter().all(u8::is_ascii_uppercase))
    {
        return false;
    }
    let answer_text = without_kept_names(source, answer, kept);
    let source = without_kept_names(source, source, kept);
    static TOKENS: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| regex::Regex::new(r"[\p{L}\p{M}]+|\p{N}+").unwrap());
    let tokens = |text: &str| {
        TOKENS
            .find_iter(text)
            .map(|word| word.as_str().to_owned())
            .collect::<Vec<_>>()
    };
    let words = tokens(&source);
    let answer = tokens(&answer_text);
    // A stat word joined to a number could previously pass as an indicator.
    // A translated skill name can still leave its English stat label behind.
    // "Cost" is also the Romanian word.
    let stat_labels: &[&str] = if canonical_lang_key(tgt) == "romanian" {
        &["DAMAGE", "HEALTH"]
    } else {
        &["COST", "DAMAGE", "HEALTH"]
    };
    let has_label = |text: &str, word: &str| {
        text.match_indices(word).any(|(start, _)| {
            !text[..start].ends_with(char::is_alphanumeric)
                && text[start + word.len()..].trim_start().starts_with(':')
        })
    };
    let copied_stat = words.iter().any(|word| {
        stat_labels.contains(&word.as_str())
            && answer.iter().any(|term| word.eq_ignore_ascii_case(term))
    });
    let has_number = |words: &[String]| words.iter().any(|word| word.chars().all(char::is_numeric));
    let copied_heading = || {
        let answer = answer_text.to_ascii_uppercase();
        stat_labels
            .iter()
            .any(|word| has_label(&source, word) && has_label(&answer, word))
    };
    if copied_stat && ((has_number(&words) && has_number(&answer)) || copied_heading()) {
        return true;
    }
    if words.len() != answer.len()
        || !words
            .iter()
            .zip(&answer)
            .all(|(a, b)| a.eq_ignore_ascii_case(b))
    {
        return false;
    }
    let target = canonical_lang_key(tgt);
    let long_caps = |word: &str| word.len() >= 4 && word.bytes().all(|ch| ch.is_ascii_uppercase());
    copied_stat
        || words.iter().any(|word| {
            long_caps(word)
                && ENGLISH_RPG_LABELS.iter().any(|(label, shared)| {
                    word.eq_ignore_ascii_case(label) && !shared.contains(&target.as_str())
                })
        })
        || (words.iter().any(|word| long_caps(word))
            && identify_evidence(&words.join(" ").to_lowercase()) == Some(Language::English))
}

/// High-confidence faults in an already decoded model answer.
#[doc(hidden)]
pub fn answer_defect(
    original: &str,
    answer: &str,
    source_lang: &str,
    target_lang: &str,
    kept: &[&str],
    speaker: Option<&str>,
) -> Option<&'static str> {
    let original = display_text(original);
    let answer = display_text(answer);
    if json_separator_tail(&answer).is_some() && json_separator_tail(&original).is_none() {
        Some("answer starts with a JSON separator")
    } else if collapsed_answer(&original, &answer, source_lang, target_lang, kept, speaker) {
        Some("answer is too short to translate the line")
    } else if copied_caps(&original, &answer, source_lang, target_lang, kept) {
        Some("answer copied an untranslated English label")
    } else {
        None
    }
}

pub(crate) fn repair_json_separator<'a>(
    source: &str,
    answer: &'a str,
    source_lang: &str,
    target_lang: &str,
    kept: &[&str],
) -> Option<&'a str> {
    let tail = json_separator_tail(answer)?;
    let source = display_text(source);
    let visible = display_text(tail);
    (!source.contains(['"', ','])
        && !visible.contains('"')
        && visible
            .chars()
            .filter(|ch| ch.is_alphabetic())
            .take(4)
            .count()
            == 4
        && visible_length(&visible) * 100 >= 55 * visible_length(&source)
        && completeness(tail, source_lang, target_lang) == "complete"
        && answer_defect(&source, tail, source_lang, target_lang, kept, None).is_none())
    .then_some(tail)
}

fn positive_copy_check(source: &str, target: &str) -> bool {
    let target = canonical_lang_key(target);
    matches!(canonical_lang_key(source).as_str(), "japanese" | "english")
        && !matches!(target.as_str(), "english" | "japanese")
        && models_for_key(&target).is_some()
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
    translation_ok_with_speaker(original, translated, source_lang, target_lang, kept, None)
}

pub(crate) fn translation_ok_with_speaker(
    original: &str,
    translated: &str,
    source_lang: &str,
    target_lang: &str,
    kept: &[&str],
    speaker: Option<&str>,
) -> bool {
    safe_to_inject(original, translated)
        && answer_defect(
            original,
            translated,
            source_lang,
            target_lang,
            kept,
            speaker,
        )
        .is_none()
        && if original == translated && positive_copy_check(source_lang, target_lang) {
            can_keep_unchanged(original, source_lang, target_lang, kept)
        } else {
            !matches!(
                completeness(
                    &without_kept_names(original, translated, kept),
                    source_lang,
                    target_lang
                ),
                "partial" | "untranslated"
            )
        }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_translations_need_evidence_of_collapse() {
        let source = "地下室の扉を開けてください。";
        for answer in ["X", "¿", "［"] {
            assert!(!translation_ok(source, answer, "ja", "en"), "{answer}");
        }
        assert!(answer_defect(source, "Mira", "ja", "en", &[], Some("Mira")).is_some());
        assert!(!translation_ok(
            "Mira: Open the northern gate.",
            "Mira",
            "en",
            "fr"
        ));
        assert!(translation_ok("A", "B", "en", "fr"));
        assert!(translation_ok("はい。", "O", "ja", "fr"));
        assert!(translation_ok("……", "…", "ja", "en"));
        assert!(translation_ok("ドンドンドンドン！", "Bang!", "ja", "en"));
        assert!(translation_ok("ドンドンドンドン！", "!", "ja", "en"));
        assert!(translation_ok("Mariposadelvalle", "M", "es", "en"));
        assert!(translation_ok("１２３４５６７８９", "42", "ja", "en"));
        assert!(translation_ok("Mira", "Mira", "en", "fr"));
        for (target, one_word) in [("ja", "門"), ("zh-hans", "门"), ("ko", "문")] {
            assert!(
                answer_defect("Open the northern gate.", one_word, "en", target, &[], None)
                    .is_none()
            );
        }
    }

    #[test]
    fn json_separator_repair_needs_a_complete_answer_and_an_unambiguous_source() {
        let source = "地下室の扉を開けてください。";
        let answer = "\" , Please open the cellar door.";
        assert_eq!(
            repair_json_separator(source, answer, "ja", "en", &[]),
            Some("Please open the cellar door.")
        );
        for source in [
            "地下室の扉を開けてください。,",
            "地下室の\"扉\"を開けてください。",
        ] {
            assert!(repair_json_separator(source, answer, "ja", "en", &[]).is_none());
        }
        assert!(repair_json_separator(source, "\",No", "ja", "en", &[]).is_none());
        assert!(
            repair_json_separator(source, "\",地下室の扉を開けてください。", "ja", "en", &[])
                .is_none()
        );
    }

    #[test]
    fn copied_caps_are_distinct_from_indicators_names_and_shared_labels() {
        for answer in [
            "SKILL COST: HP 5",
            "Skill cost HP 5",
            "Compétence COST : HP 5",
        ] {
            assert!(!translation_ok("SKILL COST: HP 5", answer, "en", "fr"));
        }
        assert!(!can_keep_unchanged("COST5", "en", "fr", &[]));
        assert!(!translation_ok(
            r"Skill COST: SP \V[2]",
            r"Compétence COST : SP \V[2]",
            "en",
            "fr",
        ));
        assert!(!can_keep_unchanged("DAMAGE 50", "en", "fr", &[]));
        assert!(translation_ok("COST: 5", "Cost: 5", "en", "Romanian"));
        for text in ["HP 100", "SP: 5", "Lv. 12", "B2F", "OPTIONS"] {
            assert!(translation_ok(text, text, "en", "fr"), "{text}");
        }
        assert!(translation_ok_with_names(
            "SKILL COST: HP 5",
            "SKILL COST: HP 5",
            "en",
            "fr",
            &["SKILL COST"]
        ));
    }

    #[test]
    fn copied_rpg_labels_require_a_shared_target_spelling() {
        for target in [
            "de", "fr", "es", "pt", "id", "vi", "ru", "ko", "zh-hans", "zh-hant", "th",
        ] {
            for text in [
                "Defend", "Items", "Equip", "Skill", "Skills", "Save", "Load", "Continue", "Quit",
                "Settings", "Back", "YES", "Cancel", "BUY", "Sell", "Exit",
            ] {
                assert!(
                    !can_keep_unchanged(text, "en", target, &[]),
                    "{target}: {text}"
                );
            }
        }
        assert!(!can_keep_unchanged("Status", "en", "fr", &[]));
        assert!(!can_keep_unchanged("Menu", "en", "de", &[]));
        assert!(!can_keep_unchanged("NO", "en", "de", &[]));
        assert!(can_keep_unchanged("NO", "en", "es", &[]));
        assert!(can_keep_unchanged("Defend", "en", "de", &["Defend"]));
    }

    #[test]
    fn short_english_commands_are_not_kept_as_translations() {
        let mut missed = Vec::new();
        for target in [
            "de", "fr", "es", "pt", "vi", "id", "ru", "ko", "zh-hans", "zh-hant", "th",
        ] {
            for text in [
                "Quit game",
                "Load game",
                "Wait here.",
                "Follow me!",
                "New Game",
                "Save Your Game",
                "Open The Northern Gate",
            ] {
                if can_keep_unchanged(text, "en", target, &[]) {
                    missed.push((target, text));
                }
            }
        }
        for target in ["ru", "ko", "zh-hans", "zh-hant", "th"] {
            for text in ["Attack", "Menu", "OPEN"] {
                if can_keep_unchanged(text, "en", target, &[]) {
                    missed.push((target, text));
                }
            }
            for text in ["OK", "HP 100", "Lv. 12", "B2F"] {
                assert!(
                    can_keep_unchanged(text, "en", target, &[]),
                    "{target}: {text}"
                );
            }
            assert!(can_keep_unchanged(
                "Silverwood Gate",
                "en",
                target,
                &["Silverwood Gate"]
            ));
        }
        assert!(can_keep_unchanged("Options", "en", "fr", &[]));
        assert!(can_keep_unchanged("Start", "en", "de", &[]));
        assert!(
            missed.is_empty(),
            "{} copied commands accepted: {missed:?}",
            missed.len()
        );
    }

    #[test]
    fn legitimate_answers_survive_product_checks() {
        let fixtures: Vec<serde_json::Value> =
            serde_json::from_str(include_str!("../../../bench/legitimate-answers-v1.json"))
                .unwrap();
        let mut rejected = Vec::new();
        let mut count = 0;
        for row in fixtures {
            let src = row["source"].as_str().unwrap();
            let keep: Vec<_> = row["keep"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(serde_json::Value::as_str)
                .collect();
            for tgt in row["targets"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(serde_json::Value::as_str)
            {
                let mut check = |source, answer| {
                    count += 1;
                    if !translation_ok_with_names(source, answer, src, tgt, &keep)
                        || (source == answer && !can_keep_unchanged(source, src, tgt, &keep))
                    {
                        rejected.push(format!("{src}→{tgt}: {answer}"));
                    }
                };
                if let Some(rows) = row["unchanged"].as_array() {
                    for text in rows.iter().filter_map(serde_json::Value::as_str) {
                        check(text, text);
                    }
                } else {
                    check(
                        row["text"].as_str().unwrap(),
                        row["answer"].as_str().unwrap(),
                    );
                }
            }
        }
        assert!(
            rejected.is_empty(),
            "{} of {count} product false flags: {rejected:?}",
            rejected.len()
        );
    }

    #[test]
    fn mixed_chinese_and_vietnamese_keep_source_evidence() {
        assert_eq!(
            completeness("请打开 the northern gate.", "en", "zh-hans"),
            "partial"
        );
        assert_eq!(
            completeness(
                "Please open the northern gate and wait here, Đ.",
                "en",
                "vi"
            ),
            "untranslated"
        );
        assert_eq!(
            completeness(
                "Please open the northern gate and wait here, ở.",
                "en",
                "vi"
            ),
            "untranslated"
        );
    }

    #[test]
    fn names_in_unsegmented_text_and_case_variants_are_removed() {
        for (source, answer, name, remaining) in [
            ("黒川さん", "黒川在等。", "黒川", " 在等。"),
            ("ひかりさん", "ひかりです", "ひかり", " です"),
            ("カイさん", "カイです", "カイ", " です"),
            ("มะลิมา", "มะลิรอ", "มะลิ", " รอ"),
            ("Míra waits", "MÍRA vient", "Míra", "  vient"),
        ] {
            assert_eq!(without_kept_names(source, answer, &[name]), remaining);
        }
    }

    #[test]
    fn japanese_only_forms_are_recognized() {
        for ch in "薬験経険絵続撃獣闘覚錬訳仏枠".chars() {
            assert_eq!(
                leftover_source(&ch.to_string(), "ja", "zh-hans"),
                [ch.to_string()]
            );
        }
    }

    #[test]
    fn chinese_variants_accept_shared_text_and_reject_mixed_script() {
        assert_eq!(
            completeness("请打开图书馆。", "English", "zh-hans"),
            "complete"
        );
        assert_eq!(
            completeness("請打開圖書館。", "English", "zh-hans"),
            "untranslated"
        );
        assert_eq!(
            completeness("请打開圖書館。", "English", "zh-hans"),
            "partial"
        );
        assert_eq!(
            completeness("请打开图书馆。", "English", "zh-hant"),
            "untranslated"
        );
        assert!(translation_ok(
            "Go this way.",
            "向北走。",
            "English",
            "zh-hant"
        ));
    }

    #[test]
    fn japanese_only_han_requires_translation_except_kept_names() {
        for target in ["zh-hans", "zh-hant"] {
            assert_eq!(completeness("駅", "Japanese", target), "untranslated");
            assert_eq!(completeness("打開図書館。", "Japanese", target), "partial");
            assert!(translation_ok_with_names(
                "黒川さんは待っている。",
                "黒川在等。",
                "Japanese",
                target,
                &["黒川"],
            ));
        }
    }

    #[test]
    fn only_hangul_is_primary_in_korean() {
        assert_eq!(primary_scripts("Korean"), Some(["Hangul"].as_slice()));
        assert_eq!(completeness("図書館", "ja", "ko"), "untranslated");
        assert_eq!(completeness("図書館에 가자.", "ja", "ko"), "partial");
        assert!(leftover_source("図書館에 가자.", "en", "ko").is_empty());
        assert!(translation_ok_with_names(
            "北条さんが来る。",
            "北条가 옵니다.",
            "Japanese",
            "Korean",
            &["北条"],
        ));
    }

    #[test]
    fn german_mid_sentence_nouns_and_vietnamese_diacritics_supply_evidence() {
        assert_eq!(
            benchmark_language_id_for_target("Zum Bahnhof Ausgang", "German"),
            Some("german")
        );
        assert_eq!(
            benchmark_language_id_for_target("Đóng", "Vietnamese"),
            Some("vietnamese")
        );
        assert_eq!(
            benchmark_language_id_for_target("Mo\u{031b}\u{0309}", "Vietnamese"),
            Some("vietnamese")
        );
        assert_eq!(benchmark_language_id_for_target("Café", "Vietnamese"), None);
    }

    #[test]
    fn copied_prose_requires_positive_source_evidence() {
        assert!(!translation_ok(
            "Save your game",
            "SAVE YOUR GAME",
            "English",
            "German"
        ));
        assert!(translation_ok(
            "入口通行",
            "入口通行",
            "Japanese",
            "zh-hans"
        ));
        assert!(!can_keep_unchanged(
            "Please close the northern gate.",
            "en",
            "de",
            &[]
        ));
        assert!(!can_keep_unchanged(
            "橋を渡ってください。",
            "ja",
            "zh-hans",
            &[]
        ));
        assert!(translation_ok(
            "Save your game",
            "Spiel speichern",
            "English",
            "German"
        ));
    }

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
