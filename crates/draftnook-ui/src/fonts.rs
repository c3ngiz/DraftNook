//! The fonts of the interface: Inter for text and Lucide for icons.

use std::sync::Arc;

use egui::epaint::text::VariationCoords;
use egui::{FontData, FontDefinitions, FontFamily, FontId, RichText};
pub use lucide_icons::Icon;

static INTER: &[u8] = include_bytes!("../assets/InterVariable.ttf");

const SEMIBOLD: &str = "inter-semibold";
const ICONS: &str = "lucide";

/// Text sizes, in points.
pub mod size {
    pub const LABEL: f32 = 11.0;
    pub const BODY: f32 = 12.0;
    pub const TITLE: f32 = 13.0;
    pub const DIALOG_TITLE: f32 = 16.0;
    pub const ICON: f32 = 16.0;
    pub const TOOLBAR_ICON: f32 = 20.0;
}

/// Our fonts first, then egui's own as a fallback for characters Inter does not have.
pub(crate) fn definitions() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let fallback = fonts.families[&FontFamily::Proportional].clone();

    for (name, weight) in [("inter", 400.0), (SEMIBOLD, 600.0)] {
        let mut data = FontData::from_static(INTER);
        data.tweak.coords = VariationCoords::new([(b"wght", weight)]);
        fonts.font_data.insert(name.to_owned(), Arc::new(data));
    }
    let icons = FontData::from_static(lucide_icons::LUCIDE_FONT_BYTES);
    fonts.font_data.insert(ICONS.to_owned(), Arc::new(icons));

    let with_fallback = |first: &str| {
        let mut names = vec![first.to_owned()];
        names.extend(fallback.iter().cloned());
        names
    };
    let regular = with_fallback("inter");
    let semibold = with_fallback(SEMIBOLD);
    fonts.families.insert(FontFamily::Proportional, regular);
    fonts
        .families
        .insert(FontFamily::Name(SEMIBOLD.into()), semibold);
    fonts
        .families
        .insert(FontFamily::Name(ICONS.into()), vec![ICONS.to_owned()]);
    fonts
}

pub fn regular(size: f32) -> FontId {
    FontId::proportional(size)
}

pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(SEMIBOLD.into()))
}

pub(crate) fn icon_font(size: f32) -> FontId {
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
    fn semibold_is_wider_than_regular() {
        let ctx = egui::Context::default();
        crate::apply(&ctx, &crate::tokens::DARK);
        let mut widths = [0.0; 2];
        let output = ctx.run_ui(egui::RawInput::default(), |ui| {
            widths = [regular(100.0), semibold(100.0)].map(|font| {
                let text = "Größe ändern".to_owned();
                let color = crate::tokens::DARK.text_primary;
                ui.painter().layout_no_wrap(text, font, color).size().x
            });
        });
        output.drop_without_applying_deltas();
        // Equal widths would mean that the font ignores the weight.
        assert!(widths[1] > widths[0], "widths: {widths:?}");
    }
}
