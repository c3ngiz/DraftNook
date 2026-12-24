//! Text: loading fonts, shaping, measuring and glyph outlines.
//!
//! Other crates only see `TextLayout`, never a type of cosmic-text or swash. An update of those
//! libraries then changes this crate alone.
//!
//! `fonts` finds a font, `layout` breaks the text into lines, `glyph` has the outlines of the
//! letters, and `caret` answers where a text cursor is.

pub mod caret;
mod case;
mod fonts;
mod glyph;
mod layout;
mod run;

pub use case::shown_text;
pub use fonts::{FontFamily, FontFile, Fonts, INTER};
pub use glyph::{LEAN, icon};
pub use layout::{Line, TextLayout};
pub use run::{FontId, RunGlyph, TextRun};
