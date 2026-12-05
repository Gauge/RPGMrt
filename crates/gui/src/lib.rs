//! RPGT's desktop workbench.

#![deny(clippy::disallowed_methods)]
#![cfg_attr(
    test,
    allow(
        clippy::disallowed_methods,
        reason = "Tests drive and inspect worker completion"
    )
)]
pub mod gui;

#[cfg(test)]
#[path = "../../../tests/support/gguf.rs"]
mod test_gguf;

use rpgt_core::*;

#[cfg(test)]
#[path = "../../../tests/support/test_home.rs"]
mod test_home;

#[cfg(test)]
#[path = "../../../tests/support/test_dir.rs"]
mod test_dir;
