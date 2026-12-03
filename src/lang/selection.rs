//! Language selection and persisted source detection.

use crate::config::{self, Settings};
use crate::game_store::source_state_path;

/// An explicit source selection wins over config. An empty value means auto.
pub fn source_language(cfg: &Settings, pinned: Option<&str>) -> String {
    pinned
        .or(cfg.translation.source_language.as_deref())
        .map(str::trim)
        .filter(|s| !s.eq_ignore_ascii_case("auto") && !s.eq_ignore_ascii_case("unknown"))
        .unwrap_or_default()
        .to_string()
}

pub const SOURCE_NOT_DETECTED: &str = "source language not detected yet";
pub(crate) const PICK_SOURCE: &str =
    "Could not confidently detect the source language. Pick it in the game page or pass --lang.";
const SOURCE_STATE_VERSION: u32 = 1;

#[derive(serde::Serialize, serde::Deserialize)]
struct DetectedSource {
    version: u32,
    source: String,
}

pub fn game_source_language(
    cfg: &Settings,
    pinned: Option<&str>,
    game: &std::path::Path,
) -> anyhow::Result<Option<String>> {
    let explicit = source_language(cfg, pinned);
    if !explicit.is_empty() {
        return Ok(Some(explicit));
    }
    let path = source_state_path(game)?;
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    let state: DetectedSource =
        config::parse_versioned(&bytes, "source state", SOURCE_STATE_VERSION.into())?;
    let source = source_language(&Settings::default(), Some(&state.source));
    Ok((!source.is_empty()).then_some(source))
}

pub(crate) fn save_detected_source(game: &std::path::Path, source: &str) -> anyhow::Result<()> {
    anyhow::ensure!(
        !source_language(&Settings::default(), Some(source)).is_empty(),
        "{SOURCE_NOT_DETECTED}"
    );
    let path = source_state_path(game)?;
    std::fs::create_dir_all(config::state_dir())?;
    let state = DetectedSource {
        version: SOURCE_STATE_VERSION,
        source: source.to_owned(),
    };
    config::atomic_write(&path, &serde_json::to_vec(&state)?)
}

pub fn target_language(cfg: &Settings) -> String {
    cfg.translation
        .target_language
        .as_deref()
        .unwrap_or("English")
        .to_string()
}

pub fn same_language(source: &str, target: &str) -> bool {
    let source = crate::lang::canonical_lang_key(source);
    source != "unknown" && source == crate::lang::canonical_lang_key(target)
}

pub fn already_in_language(target: &str) -> String {
    format!(
        "This game is already in {}.",
        crate::llm::detect_display_name(target)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `state/source-*.json` without a version reads as version
    /// 1, the current file reads, and a newer version is refused.
    #[test]
    fn detected_source_state_reads_old_and_current_files_and_refuses_newer() {
        let read = |text: &str| {
            config::parse_versioned::<DetectedSource>(
                text.as_bytes(),
                "source state",
                SOURCE_STATE_VERSION.into(),
            )
        };
        assert_eq!(read(r#"{"source":"Japanese"}"#).unwrap().version, 1);
        let current = serde_json::to_string(&DetectedSource {
            version: SOURCE_STATE_VERSION,
            source: "Turkish".into(),
        })
        .unwrap();
        assert_eq!(read(&current).unwrap().source, "Turkish");
        let error = read(r#"{"version":2,"source":"Japanese"}"#).err().unwrap();
        assert!(error.to_string().contains("version 2"), "{error}");
    }
}
