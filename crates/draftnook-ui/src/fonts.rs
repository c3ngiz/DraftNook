//! The fonts of the interface: Inter for text and Lucide for icons.

use std::sync::Arc;

use egui::epaint::text::VariationCoords;
use egui::{FontData, FontDefinitions, FontFamily, FontId, RichText};
pub use lucide_icons::{Icon, LUCIDE_FONT_BYTES as ICON_FONT};

const MEDIUM: &str = "inter-medium";
const SEMIBOLD: &str = "inter-semibold";
const ICONS: &str = "lucide";

/// Text sizes, in points.
pub mod size {
    pub const LABEL: f32 = 12.0;
    pub const BODY: f32 = 13.0;
    pub const TITLE: f32 = 15.0;
    pub const DIALOG_TITLE: f32 = 18.0;
    pub const SCREEN_TITLE: f32 = 24.0;
    pub const ICON: f32 = 16.0;
}

/// Our fonts first, then egui's own as a fallback for characters Inter does not have.
pub(crate) fn definitions(inter: &'static [u8]) -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let fallback = fonts.families[&FontFamily::Proportional].clone();

    for (name, weight) in [("inter", 400.0), (MEDIUM, 500.0), (SEMIBOLD, 600.0)] {
        let mut data = FontData::from_static(inter);
        data.tweak.coords = VariationCoords::new([(b"wght", weight)]);
        fonts.font_data.insert(name.to_owned(), Arc::new(data));
    }
    let icons = FontData::from_static(ICON_FONT);
    fonts.font_data.insert(ICONS.to_owned(), Arc::new(icons));

    let with_fallback = |first: &str| {
        let mut names = vec![first.to_owned()];
        names.extend(fallback.iter().cloned());
        names
    };
    let regular = with_fallback("inter");
    fonts.families.insert(FontFamily::Proportional, regular);
    for name in [MEDIUM, SEMIBOLD] {
        let family = FontFamily::Name(name.into());
        fonts.families.insert(family, with_fallback(name));
    }
    fonts
        .families
        .insert(FontFamily::Name(ICONS.into()), vec![ICONS.to_owned()]);
    fonts
}

pub fn regular(size: f32) -> FontId {
    FontId::proportional(size)
}

/// For buttons, tabs and selected rows.
pub fn medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(MEDIUM.into()))
}

/// The name in a row. The weight shows the choice as well, not only the color.
pub(crate) fn row(selected: bool) -> FontId {
    match selected {
        true => medium(size::BODY),
        false => regular(size::BODY),
    }
}

pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(SEMIBOLD.into()))
}

pub fn icon_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(ICONS.into()))
}

/// An icon that can be placed wherever egui accepts text.
pub fn icon(icon: Icon, size: f32) -> RichText {
    RichText::new(char::from(icon)).font(icon_font(size))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heavier_text_is_wider() {
        let ctx = egui::Context::default();
        crate::apply(&ctx, &crate::tokens::DARK, crate::testing::INTER);
        let mut widths = [0.0; 3];
        let output = ctx.run_ui(egui::RawInput::default(), |ui| {
            widths = [regular(100.0), medium(100.0), semibold(100.0)].map(|font| {
                let text = "Größe ändern".to_owned();
                let color = crate::tokens::DARK.text_primary;
                ui.painter().layout_no_wrap(text, font, color).size().x
            });
        });
        output.drop_without_applying_deltas();
        // Equal widths would mean that the font ignores the weight.
        assert!(widths.is_sorted_by(|a, b| a < b), "widths: {widths:?}");
    }
}
