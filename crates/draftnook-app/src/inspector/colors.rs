//! Fields for a color: with the picker, as text or from a variable.

use draftnook_doc::{Color, Op, Page, PageProp, VariableKind};
use draftnook_editor::Edit;
use draftnook_ui::tokens::{height, space};
use draftnook_ui::{
    ChipKind, ColorStop, FieldResult, Icon, Rgba, chip, color_choice, icon_button, paint_button,
    parse_hex, section, tabs, text_field, to_hex,
};
use eframe::egui::{Id, Ui, vec2};

use super::variables;
use crate::inspector::paints::Look;

/// The background of the page, for when no layer is selected.
pub fn background(ui: &mut Ui, look: &Look, page: &Page) -> Option<Edit> {
    let mode = |ui: &mut Ui| {
        let current = |id| Some(page.modes.get(&id).copied());
        let chosen = variables::modes(ui, look.theme, look.editor, current);
        chosen.map(|(collection, mode)| (PageProp::Mode(collection, mode), true))
    };
    let (_, edit) = section(ui, look.theme, "Page", None, |ui| {
        ui.horizontal(|ui| {
            let width = ui.available_width();
            color(ui, look, page.background, width)
        })
        .inner
        .map(|(color, done)| (PageProp::Background(color), done))
        .or(mode(ui))
    });
    let (prop, done) = edit?;
    let op = Op::SetPage {
        page: page.id,
        prop,
    };
    Some(Edit {
        ops: vec![op],
        done,
    })
}

/// A color as a button for the picker, and as a text field or the name of its variable.
/// Returns the new color, and whether it is final.
pub fn color(ui: &mut Ui, look: &Look, old: Color, width: f32) -> Option<(Color, bool)> {
    let start = ui.cursor().left();
    let (offset, shown) = (0.0, rgba(old));
    let stops = [ColorStop {
        offset,
        color: shown,
    }];
    let (edit, picked) = paint_button(ui, look.theme, "Color", &stops, |ui, button| {
        color_or_variable(ui, look, button, old)
    });
    let picked = picked.map(|color| (Color::new(color), true));
    let size = vec2(start + width - ui.cursor().left(), height::CONTROL);
    let typed = ui.allocate_ui(size, |ui| color_value(ui, look, old)).inner;
    let typed = typed.map(|color| (color, true));
    picked.or(edit).or(typed)
}

/// The hex text of a color, or the name of its variable.
pub(super) fn color_value(ui: &mut Ui, look: &Look, old: Color) -> Option<Color> {
    let theme = look.theme;
    let variable = old
        .variable
        .and_then(|id| look.editor.document().variable(id));
    if let Some(variable) = variable {
        let chip = chip(ui, theme, "", &variable.name, ChipKind::Variable);
        return chip.removed.then(|| old.plain());
    }
    let mut hex = to_hex(rgba(old));
    let result = text_field(ui, theme, "HEX", &mut hex, None);
    let typed = (result == FieldResult::Committed).then(|| parse_hex(&hex, rgba(old)));
    typed.flatten().map(Color::new)
}

/// The content of the picker. The second tab only appears if there are variables.
pub(super) fn color_or_variable(
    ui: &mut Ui,
    look: &Look,
    button: Id,
    old: Color,
) -> Option<(Color, bool)> {
    let theme = look.theme;
    if !look.editor.offered_collections().is_empty() {
        let id = ui.scope_id().with("variables");
        let is_bound = old.variable.is_some();
        let mut show = ui.data(|data| data.get_temp(id).unwrap_or(is_bound));
        tabs(
            ui,
            theme,
            &mut show,
            &[(false, "Color"), (true, "Variables")],
        );
        ui.data_mut(|data| data.insert_temp(id, show));
        if show {
            let kind = VariableKind::Color;
            let chosen =
                variables::choose(ui, theme, look.editor, kind, old.variable, look.edited)?;
            return Some((look.editor.variable_color(chosen)?, true));
        }
    }
    // The table of variables hides the canvas.
    let button = look.edited.is_none().then_some(button);
    let used = look.editor.document().colors(look.editor.page());
    let used: Vec<_> = used.into_iter().map(rgba).collect();
    let edit = color_choice(ui, theme, button, rgba(old), &used)?;
    Some((Color::new(edit.color), edit.done))
}

/// More would make the panel slow, and nobody looks through them.
const MAX_COLORS: usize = 30;

/// All colors of several layers. Also returns the one whose layers should be selected.
pub fn selection_colors(ui: &mut Ui, look: &Look) -> (Option<Edit>, Option<Color>) {
    let (theme, editor) = (look.theme, look.editor);
    let used = editor.selection_colors();
    if used.is_empty() {
        return (None, None);
    }
    let (mut result, mut target) = (None, None);
    section(ui, theme, "Selection colors", None, |ui| {
        for (index, used) in used.iter().take(MAX_COLORS).enumerate() {
            ui.push_id(index, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = space::XS;
                    let width = ui.available_width() - height::CONTROL - space::XS;
                    if let Some((new, done)) = color(ui, look, used.shown, width) {
                        let ops = editor.replace_color(used.saved, new);
                        result = Some(Edit { ops, done });
                    }
                    let name = "Select layers with this color";
                    if icon_button(ui, theme, Icon::Crosshair, name, None, false).clicked() {
                        target = Some(used.saved);
                    }
                })
            });
        }
        if let Some(more) = used.len().checked_sub(MAX_COLORS).filter(|more| *more > 0) {
            let text = format!("And {more} more");
            ui.weak(text);
        }
    });
    (result, target)
}

/// For the picker, which does not know the types of the document.
pub fn rgba(color: Color) -> Rgba {
    [color.red, color.green, color.blue, color.alpha]
}
