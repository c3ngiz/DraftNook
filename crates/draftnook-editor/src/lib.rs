//! Editing without a user interface: tools, selection, snapping, commands and prototype playback.
//!
//! `editor` has the state of an open file. `gesture` changes it with the mouse, `command` with
//! the menus and the keyboard, and `edit` with the inspector. The other files and folders
//! add what `Editor` can do about one topic each, and `player` runs prototypes.

mod board;
mod canvas;
mod clipboard;
mod command;
mod components;
mod deck;
mod design_system;
mod dev_mode;
mod edit;
mod editor;
mod find;
mod gesture;
mod handoff;
mod layout;
mod pages;
mod paths;
mod placing;
mod player;
mod prototype;
mod renaming;
mod selection;
mod settle;
mod similar;
mod text;
mod view;

pub use board::NOTE_COLORS;
pub use canvas::measure::Measurement;
pub use canvas::rulers::{RULER_SIZE, RulerLine};
pub use canvas::snap::Snap;
pub use clipboard::PastePlace;
pub use command::{COMMANDS, Command, CommandInfo};
pub use components::libraries::LoadedLibrary;
pub use components::properties::{PropertyChoice, PropertyEdit};
pub use components::updates::Update;
pub use components::variants::{VariantChoice, VariantEdit};
pub use design_system::collections::{group_of, keep_groups_together};
pub use design_system::colors::UsedColor;
pub use design_system::deletion::{Deletion, Uses};
pub use edit::{Edit, Layers};
pub use editor::{Editor, WayBack};
pub use gesture::{
    Connection, CornerHandle, Crop, Dot, DraggedConnection, Drawing, GapHandle, GradientHandles,
    INK_COLORS, Ink, LayoutHandles, Modifiers, NEW_FILL, NEW_STROKE, PaddingHandle, PointIndex,
    SECTION_FILL, SelectedPoints, SelectionBox, ShownPath, Stamp, StopPlace, Tool,
};
pub use handoff::ReadyFrame;
pub use layout::grid::{Axis, SelectedGrid, TrackEdit};
pub use paths::flatten::Simplified;
pub use player::{Player, PlayerEvent, Reaction, Shown};
pub use renaming::Renaming;
pub use text::replace::{Match, Place, Search};
pub use text::typing::{Motion, TextCursor, name_of_text};
pub use view::View;
