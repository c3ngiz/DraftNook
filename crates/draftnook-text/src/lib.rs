//! Text: loading fonts, shaping, measuring and glyph outlines.
//!
//! Other crates only see `TextLayout`, never a type of cosmic-text. An update of that
//! library then changes this crate alone.

pub mod caret;
mod fonts;
mod layout;

pub use fonts::{Fonts, INTER};
pub use layout::{Line, TextLayout};
