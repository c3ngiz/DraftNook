//! The interface design system: tokens, icons and widgets.
//!
//! `tokens` has the colors and sizes, `fonts` the text sizes and icons. Every other file is
//! one widget, and `paint`, `list` and `section` are what several of them share. They know
//! nothing about documents. `cargo run -- --gallery` shows them all.

mod button;
mod card;
mod check;
mod chip;
mod choice;
mod color;
mod color_fields;
mod color_picker;
mod dialog;
mod dropdown;
mod entry;
mod expression;
pub mod eyedropper;
mod fade_editor;
pub mod fonts;
mod gradient_bar;
mod list;
mod menu;
mod nine_places;
mod number_field;
mod paint;
mod palette;
mod pins;
mod row;
mod search_dropdown;
mod section;
mod style;
#[cfg(test)]
mod testing;
mod text_area;
mod text_field;
pub mod tokens;
mod tree;

pub use button::{
    ButtonKind, button, icon_button, large_button, large_icon_button, tool_button, wide_button,
};
pub use card::{Card, CardResponse, card, card_height};
pub use check::{checkbox, toggle};
pub use chip::{ChipKind, ChipResponse, ValueRow, chip, field_button, value_row};
pub use choice::{icon_segments, segmented_control, tabs};
pub use color::{Rgba, parse_hex, to_hex};
pub use color_picker::{
    ColorEdit, arrow_keys, color_button, color_choice, color_swatches, paint_button,
};
pub use dialog::{MessageKind, MessageResult, dialog, dialog_sized, dialog_with, message};
pub use dropdown::dropdown;
pub use entry::{EntryResponse, entry};
pub use expression::{ExpressionError, evaluate};
pub use fade_editor::{
    AlphaStop, FadeAxis, FadeEdit, FadeOptions, FadePresetAction, FadePresetItem, FadeSelection,
    fade_button, fade_editor, fade_summary, fade_swatch,
};
pub use fonts::{Icon, icon};
pub use gradient_bar::{ColorStop, gradient_bar};
pub use list::{disclosure, draw_with_font, table_row};
pub use menu::{
    ARROW_WIDTH, MenuItem, context_menu, icon_menu, main_menu, menu_button, title_menu,
};
pub use nine_places::nine_places;
pub use number_field::{NumberChange, NumberEdit, number_field};
pub use paint::{drop_shadow, focus_ring, hover_t, lerp_color, pointing, press_t, top_sheen};
pub use palette::{PaletteResult, palette};
pub use pins::pins;
pub use row::{right_end, with_button};
pub use search_dropdown::search_dropdown;
pub use section::{empty_section, pair, section, section_with};
pub use style::{apply, apply_theme};
pub use text_area::text_area;
pub use text_field::{FieldResult, live_field, rename_field, search_field, text_field};
pub use tokens::Theme;
pub use tree::{INDENT, RowAction, TreeRow, TreeRowResponse, tree_row};
