//! Escape parsers verified on the Show Text route.

use super::{layout, plugins, plugins_meta};
use crate::{codes::EscapeBoundaries, detect::Game};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

pub(super) fn load(game: &Game) -> EscapeBoundaries {
    // Both shipped engines expand currency before dispatching escape codes.
    let mut fixed = BTreeSet::from([r"\G".to_owned()]);
    let mut alignment = false;
    for entry in plugins::read(game)
        .into_iter()
        .flatten()
        .filter(plugins_meta::enabled)
    {
        let Some(name) = entry["name"].as_str() else {
            continue;
        };
        if !matches!(
            name,
            "YEP_MessageCore"
                | "YEP_X_ExtMesPack1"
                | "SRD_ShakingText"
                | "SRD_ShakingTextMZ"
                | "MessageCore"
                | "VisuMZ_1_MessageCore"
                | "VisuMZ_3_MsgLetterSounds"
                | "RS_MessageAlign"
        ) {
            continue;
        }
        let Ok(bytes) = std::fs::read(layout::js_path(game, &format!("plugins/{name}.js"))) else {
            continue;
        };
        let source = String::from_utf8_lossy(&bytes);
        let prefixes: &[&str] = match name {
            "YEP_MessageCore" => &["FB", "FI", "FR"],
            "YEP_X_ExtMesPack1" => &["AUTO", "PLAYTIME", "MSGRESET", "LSON", "LSOFF", "LSR"],
            "VisuMZ_3_MsgLetterSounds" => &["LSON", "LSOFF"],
            "SRD_ShakingText" | "SRD_ShakingTextMZ" => {
                for code in ["SHAKE", "WAVE", "SLIDE", "CIRCLE", "RESETSHAKE"] {
                    let pattern = format!(
                        ".slice(textState.index, textState.index+{}).match(/{}/i)",
                        code.len(),
                        code.to_ascii_lowercase()
                    );
                    if source.contains(&pattern) {
                        fixed.insert(format!(r"\{code}"));
                    }
                }
                &[]
            }
            "MessageCore" | "VisuMZ_1_MessageCore" => {
                // These builds hide the tokenizer behind a string table. A
                // changed or unverified build takes the conservative route.
                let hash = format!("{:x}", Sha256::digest(&bytes));
                if matches!(
                    hash.as_str(),
                    "5a7faa110511a819f71bc7d4e1050136b2cda0d791a2f474f0aef49c69898570"
                        | "538cc455aff13c792e11f668b343d86d8c1c5a911f89f9b95abefa20d03a9281"
                        | "583ea24a08e9fd6714afdc0aabf51efe3277ac2cf2cabe9e4f86782208bdef6b"
                        | "d124606fffbcff33578340df51ca15764d63421f05155c78a4256a1eb7d187ce"
                ) {
                    configured_prefixes(&entry["parameters"], &mut fixed);
                }
                &[]
            }
            "RS_MessageAlign" => {
                alignment = source.contains(r"</LEFT>|<\/CENTER>|<\/RIGHT>")
                    || source.contains(r"<\/LEFT>|<\/CENTER>|<\/RIGHT>");
                alignment &= source.contains(r"'\x1bAEND'") || source.contains(r#""\x1bAEND""#);
                &[]
            }
            _ => &[],
        };
        for code in prefixes {
            if source.contains(&format!(r"/\x1b{code}/gi")) {
                fixed.insert(format!(r"\{code}"));
            }
        }
    }
    EscapeBoundaries {
        fixed: fixed.into_iter().collect(),
        alignment,
    }
}

fn configured_prefixes(params: &Value, fixed: &mut BTreeSet<String>) {
    for key in ["TextCodeActions:arraystruct", "TextCodeReplace:arraystruct"] {
        let Some(rows) = params[key]
            .as_str()
            .and_then(|s| serde_json::from_str::<Vec<String>>(s).ok())
        else {
            continue;
        };
        for row in rows {
            let Ok(row) = serde_json::from_str::<Value>(&row) else {
                continue;
            };
            if let Some(code) = row["Match:str"]
                .as_str()
                .filter(|code| !code.is_empty() && code.bytes().all(|b| b.is_ascii_alphabetic()))
            {
                if row["Type:str"].as_str() == Some("") {
                    fixed.insert(format!(r"\{}", code.to_ascii_uppercase()));
                }
            }
        }
    }
}
