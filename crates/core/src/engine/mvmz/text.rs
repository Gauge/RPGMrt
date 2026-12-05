//! Text and JavaScript classification for MV/MZ data and plugin parameters.

use crate::rpgmaker::has_letter;
use fancy_regex::Regex;
use std::sync::OnceLock;

fn path_ext_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?i)\.(png|jpe?g|gif|webp|bmp|ogg|wav|mp3|m4a|aac|flac|json|js|ttf|otf|woff2?|xml|csv|lua|py|dat|exe|dll|bak|bdic|mp4)\s*$",
        )
        .unwrap()
    })
}

fn numeric_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^[\d\s.,%:+=\-]+$").unwrap())
}

fn tag_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^<[^<>]*>$").unwrap())
}

/// True if `s` looks like player-facing natural-language text, in ANY
/// writing system (script-agnostic: no hard-coded CJK range). Rejects
/// empties, paths, lone tags, pure numbers and machine syntax.
pub fn is_translatable(s: &str) -> bool {
    let t = s.trim();
    if t.is_empty() || crate::codes::code_scan_issue(t).is_some() || crate::codes::text_key_only(t)
    {
        return false;
    }
    // Rooted paths and URLs are recognizable without treating slash-separated
    // choices (Yes/No/Maybe) as file names.
    if t.starts_with('/')
        || t.ends_with('/')
        || t.starts_with("./")
        || t.starts_with("../")
        || t.contains("://")
    {
        return false;
    }
    if path_ext_re().find(t).ok().flatten().is_some() {
        return false;
    }
    // A value with a single "/" is only text if every part contains a letter
    // (rejects fractions like "1/2").
    if t.contains('/') {
        for p in t.split('/') {
            if !p.trim().is_empty() && !has_letter(p) {
                return false;
            }
        }
    }
    // A lone XML/HTML tag.
    if tag_re().find(t).ok().flatten().is_some() {
        return false;
    }
    // Pure numbers / numeric formats (digits plus separators only).
    if numeric_re().find(t).ok().flatten().is_some() {
        return false;
    }
    // Must contain at least one letter (any script).
    if !has_letter(t) {
        return false;
    }
    // Machine syntax (script line, expression, identifier, JSON) is not text.
    !looks_like_code(t)
}

/// Recognizable ECMAScript structure, using Unicode identifiers throughout.
/// Avoid keyword and operator fragments that also occur in ordinary dialogue.
fn script_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        let ident = r"[\p{L}_$][\p{L}\p{M}\p{N}_$]*";
        let member = format!(r"{ident}(?:\.{ident}|\[\s*[0-9]+\s*\])+");
        let dot = format!(r"{ident}(?:\.{ident})+");
        Regex::new(&format!(
            r"(?x)
              ^(?:let|var|const)\s+{ident}\s*(?:=(?!=)|;|,)
            | ^(?:async\s+)?function\s*(?:{ident}\s*)?\([^)]*\)\s*\{{
            | ^(?:if|while|for|switch|catch)\s*\([^)]*\)\s*(?:\{{|{ident}\([^)]*\)\s*;)
            | ^(?:return|throw|delete|await|yield)\s+[^\n]+;\s*$
            | ^(?:return|throw|delete|await|yield|typeof|void)\s+(?:{member}$|{ident}\([^)]*\)$)
            | ^(?:return|break|continue)\s*;\s*$
            | ^(?:{ident}|{member})\s*(?:===|!==|==|!=|[+*/-]=)\s*\S
            | ^(?:{member}\s*=|{ident}=)\s*\S
            | ^(?:{ident}|{member})(?:\s*\+\+\s*;?|\s*--\s*;)\s*$
            | ^(?:{ident}|{member}|\([^)]*\))\s*=>
            | ^!?\$(?:game|data)[A-Za-z][A-Za-z0-9_]*\b
            | ^!?{dot}\([^)]*\)(?:$|[.;\[]|\s*(?:[-+*/<>!=]|&&|\|\|))
            | ^{ident}\([^)]*\)\s*;
            | ^{ident}\(\s*\)$
            | ^{ident}\s*;\s*$
            | ^[a-z][a-z0-9_]?\[[0-9]+\]$
            | ^[\p{{L}}&&\P{{Lu}}][\p{{L}}\p{{M}}\p{{N}}_$]*(?:\.{ident})+(?:\s*[-+*/;]|\s*(?:&&|\|\||<<|>>)|$)
            | ^[\p{{Lu}}\p{{Ll}}][\p{{Lu}}\p{{Ll}}0-9]*(?:_+[\p{{Lu}}\p{{Ll}}0-9]+)+$
            | ^\${ident}$
            | ^(?:undefined|null|true|false|NaN)$"
        )).expect("script structure regex")
    })
}

/// True when `s` is script, expression, identifier or structured JSON.
pub fn looks_like_code(s: &str) -> bool {
    let t = s.trim();
    if t.starts_with(['{', '[', '"']) && serde_json::from_str::<serde_json::Value>(t).is_ok() {
        return true;
    }
    script_re().find(t).ok().flatten().is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_accepts_any_script() {
        assert!(is_translatable("この村は危険です")); // Japanese
        assert!(is_translatable("Деревня в опасности")); // Russian
        assert!(is_translatable("The village is in danger"));
        assert!(is_translatable("危险"));
    }

    #[test]
    fn non_text_rejected() {
        assert!(!is_translatable(""));
        assert!(!is_translatable("   "));
        assert!(!is_translatable("img/system/Avatar.png")); // path
        assert!(!is_translatable("KMS_wave")); // identifier
        assert!(!is_translatable("$gameActors.actor(1).ep * 0.05")); // script
        assert!(!is_translatable("1/2")); // fraction
        assert!(!is_translatable("42"));
        assert!(!is_translatable("<br>")); // lone tag
        assert!(!is_translatable("{\"Layer1\":\"false\"}")); // JSON
        assert!(!is_translatable("s[12]")); // switch idiom
        assert!(!is_translatable("Item_Consumable"));
    }

    #[test]
    fn code_keywords_and_punctuation_are_valid_in_dialogue() {
        for line in [
            "ナズナ(東)",
            "Potion(L)",
            "Sword(+1)",
            "Potion(x3)",
            "Wait--",
            "No--",
            "待って--",
            "잠깐--",
            "Lv.MAX",
            "Mr.Smith",
            "St.Louis",
            "Mt.Fuji",
            "Infinity",
            "Love = pain",
            "E = mc2",
            "Stage[1]",
            "Floor[3]",
            "Dr.Smith - the doctor",
            "灰色_の森",
            "Let's go!",
            "Continue",
            "Return to town",
            "Wait--what?",
            "Yes/No/Maybe",
            "Lower the bridge >> to the right.",
            "No; please wait.",
            "朝だ。 Continue",
            "Постой--куда?",
        ] {
            assert!(is_translatable(line), "{line}");
        }
        for code in [
            "$gameParty.gold() >= 100",
            "$gameVariables.value(1) >= 10",
            "$gameSwitches.value(1) && !$gameParty.inBattle()",
            "!$gameSwitches.value(3)",
            "Math.random() < 0.5",
            "if (a) b();",
            "noop;",
            "img/pictures/",
            "audio/se/",
            "let lamp = 1",
            "return actor.hp;",
            "switch (x) { break; }",
            "delete actor.name",
            "counter--;",
            "v[12]",
            "扉.状態",
            "$gameActors",
            "扉を開く(1);",
            "Math.max(a, b) + 2",
            r#"{"enabled":true}"#,
        ] {
            assert!(!is_translatable(code), "{code}");
        }
    }

    #[test]
    fn prose_with_punctuation_survives() {
        assert!(is_translatable("A.B.C. Inc. presents"));
        assert!(is_translatable("Runes of the North (Prologue)"));
    }
}
