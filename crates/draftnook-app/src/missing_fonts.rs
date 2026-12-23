//! Asks what to do about fonts of a file that are not installed (S-15).

use std::collections::BTreeMap;

use draftnook_editor::Editor;
use draftnook_text::Fonts;
use draftnook_ui::tokens::space;
use draftnook_ui::{ButtonKind, Theme, dialog_with, search_dropdown};
use eframe::egui::{Context, ScrollArea, Ui};

use crate::font_preview;

const LIST_HEIGHT: f32 = 240.0;
/// More names would not help to recognize the layers.
const MAX_NAMES: usize = 3;

pub struct MissingFonts {
    /// For each font the names of the layers that use it.
    layers: BTreeMap<String, Vec<String>>,
    replacements: BTreeMap<String, String>,
}

impl MissingFonts {
    /// `None` if all fonts are there.
    pub fn find(editor: &Editor) -> Option<Self> {
        let layers = editor.missing_fonts();
        (!layers.is_empty()).then(|| Self {
            layers,
            replacements: BTreeMap::new(),
        })
    }

    /// Returns true when there was an answer.
    pub fn ask(&mut self, ctx: &Context, theme: &Theme, editor: &mut Editor) -> bool {
        let choices = [
            (true, "Replace", ButtonKind::Primary),
            (false, "Keep", ButtonKind::Secondary),
        ];
        let title = "Some fonts are not installed";
        let text = "The layers are shown in Inter. If you keep the fonts, the file does not \
                    change, and it looks right on a computer that has them.";
        let content = |ui: &mut Ui| {
            ScrollArea::vertical()
                .max_height(LIST_HEIGHT)
                .show(ui, |ui| self.list(ui, theme, editor.fonts()));
            ui.add_space(space::S);
        };
        let answer = dialog_with(ctx, theme, title, text, &choices, content);
        if answer == Some(true) {
            editor.replace_fonts(&self.replacements);
        }
        answer.is_some()
    }

    fn list(&mut self, ui: &mut Ui, theme: &Theme, fonts: &Fonts) {
        let families = fonts.families();
        let names: Vec<_> = families.iter().map(|family| family.name.as_str()).collect();
        for (missing, layers) in &self.layers {
            ui.push_id(missing, |ui| {
                ui.label(format!("{missing}: {}", summary(layers)));
                let chosen = self.replacements.get(missing);
                let label = chosen.map_or("Keep", String::as_str);
                let current = chosen.and_then(|name| names.iter().position(|own| own == name));
                let draw = |ui: &mut Ui, area, index: usize| {
                    font_preview::draw(ui, theme, fonts, names[index], area);
                };
                let new = search_dropdown(ui, theme, "Replacement", label, &names, current, draw);
                if let Some(new) = new {
                    let new = names[new].to_owned();
                    self.replacements.insert(missing.clone(), new);
                }
            });
        }
    }
}

fn summary(layers: &[String]) -> String {
    let names = layers[..layers.len().min(MAX_NAMES)].join(", ");
    match layers.len().saturating_sub(MAX_NAMES) {
        0 => names,
        more => format!("{names} and {more} more"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_lists_are_shortened() {
        let names = ["A", "B", "C", "D", "E"].map(str::to_owned);
        assert_eq!(summary(&names[..1]), "A");
        assert_eq!(summary(&names[..3]), "A, B, C");
        assert_eq!(summary(&names), "A, B, C and 2 more");
    }
}
