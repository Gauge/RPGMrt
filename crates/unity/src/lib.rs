//! Unity games for RPGT. This crate knows nothing about the app: the app passes
//! in its downloader, its write guard and its translator.
//!
//! A session, in order:
//! 1. [`detect`] the game, then pick its [`packages::for_game`].
//! 2. [`packages::collect`] the files and [`install::install`] them into a copy.
//! 3. [`install::configure`] XUnity and write the known [`install::translations`].
//! 4. Start a [`Bridge`], write its [`Launch`] session file with
//!    [`install::start_session`], and start the game.
//! 5. After the game: [`install::end_session`], and drop the [`Bridge`].
//!
//! The wire protocol is in `docs/unity-protocol.md`.

pub mod assets;
mod bridge;
mod codes;
mod copy;
pub mod corlibs;
mod detect;
pub mod install;
mod launch;
pub mod packages;
mod text;

pub use bridge::{Batch, Bridge, Connection, Line, Translator};
pub use codes::{find as codes, too_many_numbers};
pub use copy::{GameCopy, Guard};
pub use detect::{detect, Backend, Game, Loader, Platform, Refusal};
pub use launch::Launch;

fn sha256(bytes: &[u8]) -> String {
    use sha2::Digest as _;
    hex(&sha2::Sha256::digest(bytes))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}
