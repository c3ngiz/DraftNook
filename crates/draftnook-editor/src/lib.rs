//! Editing without a user interface: tools, selection, snapping, commands and prototype playback.

mod align;
mod arrange;
mod clipboard;
mod command;
mod edit;
mod editor;
mod find;
mod gesture;
mod gradient;
mod group;
mod measure;
mod pages;
mod pattern;
mod pick;
mod placing;
mod resize;
mod snap;
mod text;
mod typing;
mod view;

pub use clipboard::PastePlace;
pub use command::{COMMANDS, Command, CommandInfo};
pub use edit::{Edit, Layers};
pub use editor::Editor;
pub use gesture::{Crop, Modifiers, NEW_FILL, NEW_STROKE, SelectionBox, Tool};
pub use gradient::StopPlace;
pub use snap::Snap;
pub use typing::{Motion, TextCursor};
pub use view::View;
