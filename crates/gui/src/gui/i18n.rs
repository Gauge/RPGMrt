//! Interface language bundles, BCP-47 fallback, locale-aware count formatting,
//! and the debug/test `en-XA` pseudo-locale.

use fluent_bundle::concurrent::FluentBundle;
use fluent_bundle::{FluentArgs, FluentResource, FluentValue};
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;
use unic_langid::LanguageIdentifier;

/// One shipped interface locale.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LocaleEntry {
    pub tag: &'static str,
    pub native_name: &'static str,
    pub ftl: &'static str,
}

/// Every shipped interface locale, in picker order. English is the source of
/// truth and fallback; translators add entries here alongside their `.ftl`.
/// A locale's strings: one `.ftl` file per interface area, joined in this order.
/// Every locale has the same set of files as `en`.
macro_rules! locale_ftl {
    ($tag:literal) => {
        concat!(
            include_str!(concat!("../../locales/", $tag, "/rpgt.ftl")),
            "\n",
            include_str!(concat!("../../locales/", $tag, "/shell.ftl")),
            "\n",
            include_str!(concat!("../../locales/", $tag, "/game.ftl")),
            "\n",
            include_str!(concat!("../../locales/", $tag, "/translator.ftl")),
            "\n",
            include_str!(concat!("../../locales/", $tag, "/activity-editor.ftl")),
        )
    };
}

pub const LOCALES: &[LocaleEntry] = &[
    LocaleEntry {
        tag: "en",
        native_name: "English",
        ftl: locale_ftl!("en"),
    },
    LocaleEntry {
        tag: "ja",
        native_name: "日本語",
        ftl: locale_ftl!("ja"),
    },
    LocaleEntry {
        tag: "ko",
        native_name: "한국어",
        ftl: locale_ftl!("ko"),
    },
    LocaleEntry {
        tag: "zh-Hans",
        native_name: "简体中文",
        ftl: locale_ftl!("zh-Hans"),
    },
    LocaleEntry {
        tag: "zh-Hant",
        native_name: "繁體中文",
        ftl: locale_ftl!("zh-Hant"),
    },
    LocaleEntry {
        tag: "es",
        native_name: "Español",
        ftl: locale_ftl!("es"),
    },
    LocaleEntry {
        tag: "pt-BR",
        native_name: "Português (Brasil)",
        ftl: locale_ftl!("pt-BR"),
    },
    LocaleEntry {
        tag: "fr",
        native_name: "Français",
        ftl: locale_ftl!("fr"),
    },
    LocaleEntry {
        tag: "de",
        native_name: "Deutsch",
        ftl: locale_ftl!("de"),
    },
    LocaleEntry {
        tag: "ru",
        native_name: "Русский",
        ftl: locale_ftl!("ru"),
    },
];

#[cfg(any(debug_assertions, test))]
pub const PSEUDO_TAG: &str = "en-XA";

#[cfg(any(debug_assertions, test))]
pub const PSEUDO_NATIVE_NAME: &str = "Pseudo (en-XA)";

/// CJK-width pseudo-locale (debug/test builds only): replaces words with
/// full-width CJK characters to catch height and wrapping problems.
#[cfg(any(debug_assertions, test))]
pub const PSEUDO_CJK_TAG: &str = "en-XB";

#[cfg(any(debug_assertions, test))]
pub const PSEUDO_CJK_NATIVE_NAME: &str = "Pseudo CJK (en-XB)";

/// Environment variable overriding `ui_language` and the OS locale (tests and
/// screenshot captures).
pub const ENV_VAR: &str = "RPGT_UI_LANGUAGE";

type BundleMap = HashMap<&'static str, FluentBundle<FluentResource>>;

static BUNDLES: OnceLock<BundleMap> = OnceLock::new();
// Index into `LOCALES`, or `LOCALES.len()` for `en-XA` in debug/test builds.
static GLOBAL_LOCALE_IDX: AtomicUsize = AtomicUsize::new(0);

#[cfg(test)]
thread_local! {
    static TEST_LOCALE: std::cell::Cell<Option<&'static str>> = const { std::cell::Cell::new(None) };
}

fn bundles() -> &'static BundleMap {
    BUNDLES.get_or_init(|| {
        let mut map = HashMap::new();
        for entry in LOCALES {
            map.insert(entry.tag, build_bundle(entry.tag, entry.ftl));
        }
        #[cfg(any(debug_assertions, test))]
        {
            let pseudo_ftl = pseudo_localize_ftl(LOCALES[0].ftl);
            map.insert(PSEUDO_TAG, build_bundle("en", &pseudo_ftl));
            let pseudo_cjk = pseudo_cjk_ftl(LOCALES[0].ftl);
            map.insert(PSEUDO_CJK_TAG, build_bundle("en", &pseudo_cjk));
        }
        map
    })
}

fn build_bundle(lang_tag: &str, ftl: &str) -> FluentBundle<FluentResource> {
    let langid: LanguageIdentifier = lang_tag
        .parse()
        .unwrap_or_else(|_| "en".parse().expect("valid en langid"));
    let mut bundle = FluentBundle::new_concurrent(vec![langid]);
    // egui 0.31 does not interpret Unicode BiDi isolation marks (U+2068/U+2069)
    // and can render them as gaps or missing-glyph boxes.
    bundle.set_use_isolating(false);
    let resource = FluentResource::try_new(ftl.to_owned()).unwrap_or_else(|(res, _)| res);
    let _ = bundle.add_resource(resource);
    bundle
}

/// All locale tags available in this build (includes `en-XA` and `en-XB` in debug/test).
pub fn available_tags() -> Vec<&'static str> {
    let tags = LOCALES.iter().map(|entry| entry.tag);
    #[cfg(any(debug_assertions, test))]
    let tags = tags.chain([PSEUDO_TAG, PSEUDO_CJK_TAG]);
    tags.collect()
}

/// Native display name of a locale tag (shown in its own script).
pub fn native_name(tag: &str) -> &'static str {
    #[cfg(any(debug_assertions, test))]
    if tag.eq_ignore_ascii_case(PSEUDO_TAG) {
        return PSEUDO_NATIVE_NAME;
    } else if tag.eq_ignore_ascii_case(PSEUDO_CJK_TAG) {
        return PSEUDO_CJK_NATIVE_NAME;
    }
    LOCALES
        .iter()
        .find(|entry| entry.tag.eq_ignore_ascii_case(tag))
        .map_or("English", |entry| entry.native_name)
}

/// Resolve a requested BCP-47 tag against a list of available tags.
///
/// Fallback rules:
/// - `en-XA` (debug/test builds only) matches directly when present in `available`.
/// - Exact canonical tag match (`pt-BR` -> `pt-BR`, `zh-Hans` -> `zh-Hans`).
/// - Script-aware match for Chinese (`zh-Hans-CN` -> `zh-Hans`, `zh-TW` -> `zh-Hant`).
/// - Language + region match, then primary language match (`fr-CA` -> `fr`).
/// - Same-language regional fallback only when no bare primary language exists
///   (`pt-PT` -> `pt-BR` when `pt` is absent).
/// - Unknown or unparseable tags fall back to `"en"` (or `available[0]`).
pub fn resolve_locale_from<'a>(requested: Option<&str>, available: &[&'a str]) -> &'a str {
    let default = available
        .iter()
        .copied()
        .find(|tag| tag.eq_ignore_ascii_case("en"))
        .or_else(|| available.first().copied())
        .unwrap_or("en");

    let Some(raw) = requested.map(str::trim).filter(|s| !s.is_empty()) else {
        return default;
    };

    // Strip optional POSIX encoding/modifier suffix (e.g. `en_US.UTF-8@euro`).
    let cleaned = raw
        .split(['.', '@'])
        .next()
        .unwrap_or(raw)
        .replace('_', "-");

    // Direct case-insensitive match (covers `en-XA` when present in `available`).
    if let Some(exact) = available
        .iter()
        .copied()
        .find(|tag| tag.eq_ignore_ascii_case(&cleaned))
    {
        return exact;
    }

    let Ok(langid) = cleaned.parse::<LanguageIdentifier>() else {
        return default;
    };

    let canonical = langid.to_string();
    if let Some(exact) = available
        .iter()
        .copied()
        .find(|tag| tag.eq_ignore_ascii_case(&canonical))
    {
        return exact;
    }

    let lang = langid.language.as_str();
    let script = langid.script.as_ref().map(|s| s.as_str()).or_else(|| {
        if lang.eq_ignore_ascii_case("zh") {
            match langid.region.as_ref().map(|r| r.as_str()) {
                Some("TW" | "HK" | "MO") => Some("Hant"),
                Some("CN" | "SG") | None => Some("Hans"),
                _ => None,
            }
        } else {
            None
        }
    });

    if let Some(script) = script {
        let lang_script = format!("{lang}-{script}");
        if let Some(found) = available
            .iter()
            .copied()
            .find(|tag| tag.eq_ignore_ascii_case(&lang_script))
        {
            return found;
        }
    }

    if let Some(region) = langid.region {
        let lang_region = format!("{lang}-{}", region.as_str());
        if let Some(found) = available
            .iter()
            .copied()
            .find(|tag| tag.eq_ignore_ascii_case(&lang_region))
        {
            return found;
        }
    }

    // Bare primary language (`fr-CA` -> `fr`, `pt-PT` -> `pt` if `pt` exists).
    if let Some(found) = available
        .iter()
        .copied()
        .find(|tag| tag.eq_ignore_ascii_case(lang))
    {
        return found;
    }

    // Regional fallback for the same primary language when no bare tag exists
    // (`pt-PT` -> `pt-BR` when `pt` is absent). Skip for `zh` where scripts
    // differ and were already checked above.
    if !lang.eq_ignore_ascii_case("zh") {
        let prefix = format!("{lang}-");
        if let Some(found) = available.iter().copied().find(|tag| {
            tag.len() > prefix.len()
                && tag[..prefix.len()].eq_ignore_ascii_case(&prefix)
                && !tag.eq_ignore_ascii_case("en-XA")
                && !tag.eq_ignore_ascii_case("en-XB")
        }) {
            return found;
        }
    }

    default
}

/// Resolve a tag against the locales compiled into this build.
pub fn resolve_locale(requested: Option<&str>) -> &'static str {
    let tags = available_tags();
    resolve_locale_from(requested, &tags)
}

/// Detect and resolve the operating system's interface language.
pub fn system_locale() -> &'static str {
    let os = sys_locale::get_locale();
    resolve_locale(os.as_deref())
}

/// Resolve the effective interface language from environment, config, and OS.
/// Priority: `RPGT_UI_LANGUAGE` > `config.ui_language` > `sys-locale` > `"en"`.
pub fn effective_locale(config_ui_language: Option<&str>) -> &'static str {
    if let Ok(env_tag) = std::env::var(ENV_VAR) {
        if !env_tag.trim().is_empty() {
            return resolve_locale(Some(&env_tag));
        }
    }
    if let Some(cfg_tag) = config_ui_language.map(str::trim).filter(|s| !s.is_empty()) {
        return resolve_locale(Some(cfg_tag));
    }
    system_locale()
}

/// Initialize the active interface language at startup.
pub fn init(config_ui_language: Option<&str>) -> &'static str {
    let resolved = effective_locale(config_ui_language);
    set_global_locale(resolved);
    resolved
}

/// Switch the active interface language immediately (no restart required).
/// Passing `None` follows the system language.
pub fn set_locale(requested: Option<&str>) -> &'static str {
    let resolved = match requested.map(str::trim).filter(|s| !s.is_empty()) {
        Some(tag) => resolve_locale(Some(tag)),
        None => system_locale(),
    };
    set_global_locale(resolved);
    #[cfg(test)]
    TEST_LOCALE.with(|cell| {
        if cell.get().is_some() {
            cell.set(Some(resolved));
        }
    });
    resolved
}

fn set_global_locale(tag: &'static str) {
    let position = LOCALES.iter().position(|entry| entry.tag == tag);
    #[cfg(any(debug_assertions, test))]
    let position = position.or(if tag == PSEUDO_TAG {
        Some(LOCALES.len())
    } else if tag == PSEUDO_CJK_TAG {
        Some(LOCALES.len() + 1)
    } else {
        None
    });
    GLOBAL_LOCALE_IDX.store(position.unwrap_or(0), Ordering::Relaxed);
}

/// Currently active interface locale tag.
pub fn current_locale() -> &'static str {
    #[cfg(test)]
    if let Some(tag) = TEST_LOCALE.with(std::cell::Cell::get) {
        return tag;
    }
    let idx = GLOBAL_LOCALE_IDX.load(Ordering::Relaxed);
    if let Some(entry) = LOCALES.get(idx) {
        return entry.tag;
    }
    #[cfg(any(debug_assertions, test))]
    if idx == LOCALES.len() {
        return PSEUDO_TAG;
    } else if idx == LOCALES.len() + 1 {
        return PSEUDO_CJK_TAG;
    }
    LOCALES[0].tag
}

/// RAII override for the active locale on the current test thread.
#[cfg(test)]
pub struct ScopedLocale {
    previous: Option<&'static str>,
}

#[cfg(test)]
impl ScopedLocale {
    pub fn new(tag: &str) -> Self {
        let resolved = resolve_locale(Some(tag));
        let previous = TEST_LOCALE.with(|cell| cell.replace(Some(resolved)));
        Self { previous }
    }
}

#[cfg(test)]
impl Drop for ScopedLocale {
    fn drop(&mut self) {
        TEST_LOCALE.with(|cell| cell.set(self.previous));
    }
}

/// Look up a message with no arguments, falling back to `en` on missing keys
/// or formatting errors.
pub fn tr(key: &str) -> String {
    lookup(current_locale(), key, None)
}

/// Look up a message with named arguments, falling back to `en` on missing
/// keys or formatting errors.
pub fn tr_args<'a>(key: &str, args: &[(&'a str, FluentValue<'a>)]) -> String {
    let mut fluent_args = FluentArgs::with_capacity(args.len());
    for (name, value) in args {
        fluent_args.set(*name, value.clone());
    }
    lookup(current_locale(), key, Some(&fluent_args))
}

fn lookup(locale: &str, key: &str, args: Option<&FluentArgs<'_>>) -> String {
    let map = bundles();
    if let Some(text) = format_from_bundle(map.get(locale), key, args) {
        return text;
    }
    if locale != "en" {
        if let Some(text) = format_from_bundle(map.get("en"), key, args) {
            return text;
        }
    }
    key.to_owned()
}

fn format_from_bundle(
    bundle: Option<&FluentBundle<FluentResource>>,
    key: &str,
    args: Option<&FluentArgs<'_>>,
) -> Option<String> {
    let bundle = bundle?;
    let message = bundle.get_message(key)?;
    let pattern = message.value()?;
    let mut errors = Vec::new();
    let formatted = bundle.format_pattern(pattern, args, &mut errors);
    if errors.is_empty() {
        Some(formatted.into_owned())
    } else {
        None
    }
}

/// Locale-aware integer grouping for the GUI (Rule B4).
/// Core's English `activity::format_count` stays for CLI and logs.
pub fn format_count(value: impl ToString) -> String {
    format_count_for(current_locale(), value)
}

/// Format an integer with the thousands separator of `locale`.
pub fn format_count_for(locale: &str, value: impl ToString) -> String {
    let value = value.to_string();
    let (sign, digits) = value
        .strip_prefix('-')
        .map_or(("", value.as_str()), |digits| ("-", digits));
    let sep = thousands_separator(locale);
    let mut grouped = String::with_capacity(value.len() + (digits.len() / 3) * sep.len());
    grouped.push_str(sign);
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            grouped.push_str(sep);
        }
        grouped.push(digit);
    }
    grouped
}

/// Locale-aware decimal formatting for the GUI (Rule B4).
/// Rounds to `places`, groups the integer part with the locale's thousands
/// separator, and joins with the locale's decimal separator.
pub fn format_decimal(value: f64, places: usize) -> String {
    format_decimal_for(current_locale(), value, places)
}

/// Format a decimal number with the thousands and decimal separators of `locale`.
/// Negative zero and negative values that round to zero omit the minus sign.
pub fn format_decimal_for(locale: &str, value: f64, places: usize) -> String {
    if !value.is_finite() {
        return value.to_string();
    }
    let raw = format!("{value:.places$}");
    let (negative, unsigned) = raw
        .strip_prefix('-')
        .map_or((false, raw.as_str()), |rest| (true, rest));
    let (int_part, frac_part) = match unsigned.split_once('.') {
        Some((int_part, frac_part)) => (int_part, Some(frac_part)),
        None => (unsigned, None),
    };
    let is_zero = int_part.bytes().all(|b| b == b'0')
        && frac_part.is_none_or(|f| f.bytes().all(|b| b == b'0'));
    let grouped = format_count_for(locale, int_part);
    let sign = if negative && !is_zero { "-" } else { "" };
    match frac_part {
        Some(frac) => format!("{sign}{grouped}{}{frac}", decimal_separator(locale)),
        None => format!("{sign}{grouped}"),
    }
}

fn decimal_separator(locale: &str) -> &'static str {
    let primary = locale.split(['-', '_']).next().unwrap_or("en");
    const COMMA_LANGS: &[&str] = &[
        "de", "es", "it", "pt", "nl", "tr", "vi", "id", "da", "el", "ro", "fr", "ru", "uk", "pl",
        "cs", "sv", "nb", "nn", "fi",
    ];
    if COMMA_LANGS
        .iter()
        .any(|lang| lang.eq_ignore_ascii_case(primary))
    {
        ","
    } else {
        "."
    }
}

fn thousands_separator(locale: &str) -> &'static str {
    let primary = locale.split(['-', '_']).next().unwrap_or("en");
    const TABLE: &[(&str, &str)] = &[
        ("de", "."),
        ("es", "."),
        ("it", "."),
        ("pt", "."),
        ("nl", "."),
        ("tr", "."),
        ("vi", "."),
        ("id", "."),
        ("da", "."),
        ("el", "."),
        ("ro", "."),
        ("fr", "\u{00A0}"),
        ("ru", "\u{00A0}"),
        ("pl", "\u{00A0}"),
        ("uk", "\u{00A0}"),
        ("cs", "\u{00A0}"),
        ("fi", "\u{00A0}"),
        ("sv", "\u{00A0}"),
        ("nb", "\u{00A0}"),
        ("nn", "\u{00A0}"),
    ];
    TABLE
        .iter()
        .find(|(lang, _)| lang.eq_ignore_ascii_case(primary))
        .map_or(",", |(_, sep)| *sep)
}

/// Pseudo-localize an English `.ftl` file into `en-XA`: accented Latin letters,
/// ~40% longer, wrapped in brackets, with `{ ... }` placeholders untouched.
#[cfg(any(debug_assertions, test))]
pub(crate) fn pseudo_localize_ftl(ftl: &str) -> String {
    transform_ftl(ftl, pseudo_localize_pattern)
}

/// Pseudo-localize an English `.ftl` file into `en-XB`: each word is replaced
/// with CJK-width full-width characters wrapped in `「`…`」`, with `{ ... }`
/// placeholders untouched, to catch CJK height and wrapping problems.
#[cfg(any(debug_assertions, test))]
pub(crate) fn pseudo_cjk_ftl(ftl: &str) -> String {
    transform_ftl(ftl, pseudo_cjk_pattern)
}

#[cfg(any(debug_assertions, test))]
fn transform_ftl(ftl: &str, transform_pattern: fn(&str) -> String) -> String {
    let mut out = String::with_capacity(ftl.len() * 2);
    let mut in_select = false;

    for line in ftl.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            out.push_str(line);
            out.push('\n');
            continue;
        }

        if in_select {
            if trimmed == "}" {
                in_select = false;
                out.push_str(line);
                out.push('\n');
                continue;
            }
            // Variant line: `    [one] pattern` or `   *[other] pattern`
            if let Some(bracket_end) = line.find(']') {
                let prefix = &line[..=bracket_end];
                let rest = line[bracket_end + 1..].trim_start();
                out.push_str(prefix);
                out.push(' ');
                out.push_str(&transform_pattern(rest));
                out.push('\n');
                continue;
            }
            out.push_str(line);
            out.push('\n');
            continue;
        }

        if trimmed.starts_with('{') && trimmed.ends_with("->") {
            in_select = true;
            out.push_str(line);
            out.push('\n');
            continue;
        }

        if let Some(eq_pos) = line.find('=') {
            let lhs = &line[..=eq_pos];
            let rhs = line[eq_pos + 1..].trim_start();
            if rhs.is_empty() {
                // Multi-line message (e.g. select expression on next line).
                out.push_str(line);
                out.push('\n');
            } else if rhs.starts_with('{') && rhs.ends_with("->") {
                in_select = true;
                out.push_str(line);
                out.push('\n');
            } else {
                out.push_str(lhs);
                out.push(' ');
                out.push_str(&transform_pattern(rhs));
                out.push('\n');
            }
        } else {
            out.push_str(line);
            out.push('\n');
        }
    }

    out
}

/// Transform a single Fluent pattern line into CJK-width text: each ASCII word
/// becomes full-width CJK ideographs, `{ ... }` placeables stay untouched, and
/// the pattern is wrapped in `「`…`」`.
#[cfg(any(debug_assertions, test))]
pub(crate) fn pseudo_cjk_pattern(pattern: &str) -> String {
    const CJK_POOL: &[char] = &[
        '翻', '訳', '設', '定', '画', '面', '表', '示', '処', '理', '確', '認', '選', '択', '保',
        '存', '実', '行', '一', '覧', '項', '目', '詳', '細', '文', '字', '変', '換', '接', '続',
    ];
    let mut body = String::with_capacity(pattern.len() * 3);
    let mut depth = 0usize;
    let mut word_len = 0usize;
    let mut pool_idx = 0usize;
    let flush_word = |body: &mut String, word_len: &mut usize, pool_idx: &mut usize| {
        if *word_len == 0 {
            return;
        }
        // Each CJK ideograph is ~2x an ASCII letter, so ~60% of the ASCII
        // character count yields ~120% of English width in full-width CJK.
        let count = (*word_len * 3).div_ceil(5).max(1);
        for _ in 0..count {
            body.push(CJK_POOL[*pool_idx % CJK_POOL.len()]);
            *pool_idx += 1;
        }
        *word_len = 0;
    };

    for ch in pattern.chars() {
        match ch {
            '{' => {
                flush_word(&mut body, &mut word_len, &mut pool_idx);
                depth += 1;
                body.push(ch);
            }
            '}' => {
                depth = depth.saturating_sub(1);
                body.push(ch);
            }
            _ if depth > 0 => body.push(ch),
            c if c.is_ascii_alphabetic() => {
                word_len += 1;
            }
            ' ' => {
                // CJK text omits spaces between words; keep spaces adjacent to
                // placeholders/symbols so punctuation stays legible.
                flush_word(&mut body, &mut word_len, &mut pool_idx);
            }
            other => {
                flush_word(&mut body, &mut word_len, &mut pool_idx);
                body.push(other);
            }
        }
    }
    flush_word(&mut body, &mut word_len, &mut pool_idx);

    let mut result = String::with_capacity(body.len() + 6);
    result.push('「');
    result.push_str(&body);
    result.push('」');
    result
}

/// Transform a single Fluent pattern line: accent literal text, leave `{ ... }`
/// placeables untouched, pad to ~40% longer, and wrap in `[` ... `]`.
#[cfg(any(debug_assertions, test))]
pub(crate) fn pseudo_localize_pattern(pattern: &str) -> String {
    let mut body = String::with_capacity(pattern.len() * 2);
    let mut depth = 0usize;
    let mut literal_chars = 0usize;

    for ch in pattern.chars() {
        match ch {
            '{' => {
                depth += 1;
                body.push(ch);
            }
            '}' => {
                depth = depth.saturating_sub(1);
                body.push(ch);
            }
            _ if depth > 0 => body.push(ch),
            _ => {
                literal_chars += 1;
                body.push(accent_char(ch));
            }
        }
    }

    // Target ~40% longer overall. Brackets + space add 3 chars; pad with `·`.
    let target_extra = (literal_chars * 4 + 5) / 10;
    let dots = target_extra.saturating_sub(2).max(1);
    let mut result = String::with_capacity(body.len() + dots + 4);
    result.push('[');
    result.push_str(&body);
    result.push(' ');
    for _ in 0..dots {
        result.push('·');
    }
    result.push(']');
    result
}

#[cfg(any(debug_assertions, test))]
fn accent_char(ch: char) -> char {
    match ch {
        'a' => 'á',
        'e' => 'é',
        'i' => 'í',
        'o' => 'ó',
        'u' => 'ú',
        'n' => 'ñ',
        'c' => 'ç',
        'y' => 'ý',
        'A' => 'Á',
        'E' => 'É',
        'I' => 'Í',
        'O' => 'Ó',
        'U' => 'Ú',
        'N' => 'Ñ',
        'C' => 'Ç',
        'Y' => 'Ý',
        other => other,
    }
}
