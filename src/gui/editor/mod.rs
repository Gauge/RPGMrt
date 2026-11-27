//! The advanced translation editor and its shared CLI operations.

mod chips;
mod model;
mod view;

pub(super) use model::Sources;
pub use model::{EditorModel, Filter};
pub(super) use view::{Editor, UndoHistory};

#[cfg(all(debug_assertions, not(test)))]
mod preview;
#[cfg(all(debug_assertions, not(test)))]
pub(super) use preview::stage;
