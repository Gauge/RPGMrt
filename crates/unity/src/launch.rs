//! What the app needs to start the game, as data.

use crate::packages::TRANSLATORS;
use crate::{Connection, Game};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Launch {
    /// File name of the program, in the game copy.
    pub program: String,
    /// DLLs that Proton must load from the game folder, as `name=order`.
    /// Windows loads them without help.
    pub dll_overrides: Vec<&'static str>,
    /// Variables the game must not inherit: they would win over the session file.
    pub remove_env: [&'static str; 2],
    /// Path in the copy and content. It holds the session's token.
    pub session_file: (String, String),
}

impl Launch {
    /// `fit` has the player's text fitting settings, or is null.
    pub fn new(game: &Game, connection: &Connection, fit: serde_json::Value) -> Self {
        let content =
            serde_json::json!({ "url": connection.url, "token": connection.token, "fit": fit });
        Self {
            program: game.program.clone(),
            dll_overrides: vec!["winhttp=n,b"],
            remove_env: ["RPGT_TRANSLATE_URL", "RPGT_TRANSLATE_TOKEN"],
            session_file: (session_path(), content.to_string()),
        }
    }

    /// The value for `WINEDLLOVERRIDES`, keeping what is already set.
    pub fn wine_dll_overrides(&self, existing: &str) -> String {
        // Wine uses the last entry for a DLL.
        std::iter::once(existing)
            .filter(|existing| !existing.is_empty())
            .chain(self.dll_overrides.iter().copied())
            .collect::<Vec<_>>()
            .join(";")
    }
}

pub(crate) fn session_path() -> String {
    format!("{TRANSLATORS}RPGTTranslate.json")
}

/// The texts the plugin could not fit, as one JSON string per line.
pub(crate) fn unfit_path() -> String {
    format!("{TRANSLATORS}RPGTTranslate.unfit.txt")
}
