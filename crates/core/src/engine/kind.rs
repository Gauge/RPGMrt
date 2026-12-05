use serde::{Deserialize, Serialize};
use std::fmt;

/// Engine names used in persisted records and user-facing output.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub enum EngineKind {
    #[serde(rename = "MZ")]
    Mz,
    #[serde(rename = "MV")]
    Mv,
    #[serde(rename = "VXAce")]
    VxAce,
    #[serde(rename = "VX")]
    Vx,
    #[serde(rename = "XP")]
    Xp,
    #[serde(rename = "2K/2K3")]
    RpgMaker2k,
    Unity,
    Unreal,
    Godot,
    #[serde(rename = "Ren'Py")]
    RenPy,
    TyranoBuilder,
    Kirikiri,
    #[serde(rename = "Wolf RPG")]
    WolfRpg,
    GameMaker,
    #[serde(rename = "HTML5")]
    Html5,
    #[default]
    #[serde(rename = "unknown")]
    Unknown,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TextFitMode {
    Runtime,
    InjectWrap,
    None,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct EngineCaps {
    pub load_time: bool,
    pub screen_only: bool,
    pub runtime_hooks: bool,
    pub observer: bool,
    pub text_fit: TextFitMode,
    pub thin_copy: bool,
    /// A game copy holds no translated data, so it is thin as well.
    pub untouched_data: bool,
    /// Text seen during play can be translated then.
    pub auto_fix: bool,
}

impl EngineKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Mz => "MZ",
            Self::Mv => "MV",
            Self::VxAce => "VXAce",
            Self::Vx => "VX",
            Self::Xp => "XP",
            Self::RpgMaker2k => "2K/2K3",
            Self::Unity => "Unity",
            Self::Unreal => "Unreal",
            Self::Godot => "Godot",
            Self::RenPy => "Ren'Py",
            Self::TyranoBuilder => "TyranoBuilder",
            Self::Kirikiri => "Kirikiri",
            Self::WolfRpg => "Wolf RPG",
            Self::GameMaker => "GameMaker",
            Self::Html5 => "HTML5",
            Self::Unknown => "unknown",
        }
    }

    pub const fn is_mv_mz(self) -> bool {
        matches!(self, Self::Mv | Self::Mz)
    }

    pub const fn caps(self) -> EngineCaps {
        let web = self.is_mv_mz();
        let vx_ace = matches!(self, Self::VxAce);
        let unity = matches!(self, Self::Unity);
        EngineCaps {
            load_time: web,
            screen_only: web,
            runtime_hooks: web,
            observer: web,
            text_fit: match self {
                Self::Mv | Self::Mz => TextFitMode::Runtime,
                Self::VxAce => TextFitMode::InjectWrap,
                _ => TextFitMode::None,
            },
            thin_copy: web || vx_ace || unity,
            untouched_data: unity,
            auto_fix: web || unity,
        }
    }
}

impl fmt::Display for EngineKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::EngineKind::*;

    #[test]
    fn engine_names_keep_their_wire_spellings() {
        for (kind, name) in [
            (Mz, "MZ"),
            (Mv, "MV"),
            (VxAce, "VXAce"),
            (Vx, "VX"),
            (Xp, "XP"),
            (RpgMaker2k, "2K/2K3"),
            (Unity, "Unity"),
            (Unreal, "Unreal"),
            (Godot, "Godot"),
            (RenPy, "Ren'Py"),
            (TyranoBuilder, "TyranoBuilder"),
            (Kirikiri, "Kirikiri"),
            (WolfRpg, "Wolf RPG"),
            (GameMaker, "GameMaker"),
            (Html5, "HTML5"),
            (Unknown, "unknown"),
        ] {
            assert_eq!(kind.as_str(), name);
            assert_eq!(kind.to_string(), name);
            let encoded = serde_json::to_string(&kind).unwrap();
            assert_eq!(encoded, format!("\"{name}\""));
            assert_eq!(
                serde_json::from_str::<super::EngineKind>(&encoded).unwrap(),
                kind
            );
        }
    }
}
