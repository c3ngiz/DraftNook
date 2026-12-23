//! Editing without a user interface: tools, selection, snapping, commands and prototype playback.

mod align;
mod arrange;
mod auto_layout;
mod board;
mod bucket;
mod clipboard;
mod collections;
mod colors;
mod command;
mod constraints;
mod deck;
mod deletion;
mod dev_mode;
mod edit;
mod editor;
mod find;
mod flatten;
mod flip;
mod gesture;
mod grid;
mod group;
mod guides;
mod handoff;
mod instances;
mod libraries;
mod measure;
mod pages;
mod pattern;
mod pick;
mod placing;
mod player;
mod properties;
mod prototype;
mod renaming;
mod replace;
mod resize;
mod rulers;
mod scale;
mod similar;
mod snap;
mod styles;
mod text;
mod typing;
mod updates;
mod variables;
mod variants;
mod view;

pub use board::NOTE_COLORS;
pub use clipboard::PastePlace;
pub use collections::{group_of, keep_groups_together};
pub use colors::UsedColor;
pub use command::{COMMANDS, Command, CommandInfo};
pub use deletion::{Deletion, Uses};
pub use edit::{Edit, Layers};
pub use editor::Editor;
pub use flatten::Simplified;
pub use gesture::{
    Connection, Crop, Dot, DraggedConnection, Drawing, GradientHandles, INK_COLORS, Ink, Modifiers,
    NEW_FILL, NEW_STROKE, PointIndex, SelectedPoints, SelectionBox, ShownPath, Stamp, StopPlace,
    Tool,
};
pub use grid::{Axis, SelectedGrid, TrackEdit};
pub use handoff::ReadyFrame;
pub use libraries::LoadedLibrary;
pub use player::{Player, PlayerEvent, Reaction, Shown};
pub use properties::{PropertyChoice, PropertyEdit};
pub use renaming::Renaming;
pub use replace::{Match, Place, Search};
pub use rulers::{RULER_SIZE, RulerLine};
pub use snap::Snap;
pub use typing::{Motion, TextCursor};
pub use updates::Update;
pub use variants::{VariantChoice, VariantEdit};
pub use view::View;
