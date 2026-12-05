//! The advanced translation editor and its shared CLI operations.

mod chips;
mod model;
mod view;

pub(super) use model::Sources;
pub use model::{EditorModel, Filter};
pub(super) use view::{Editor, UndoHistory};

#[cfg(any(debug_assertions, test))]
mod preview;
#[cfg(any(debug_assertions, test))]
pub(super) use preview::stage;
