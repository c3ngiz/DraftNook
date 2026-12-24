//! Choosing, creating and changing styles.

use draftnook_doc::{Color, Style, StyleId, StyleKind, StyleValue};
use draftnook_editor::{Edit, Editor, Layers, LoadedLibrary};
use draftnook_ui::tokens::space;
use draftnook_ui::{
    ButtonKind, ChipKind, FieldResult, Icon, Theme, ValueRow, button, chip, icon_button, section,
    text_field, value_row,
};
use eframe::egui::{Id, Popup, PopupCloseBehavior, RectAlign, Response, ScrollArea, Ui};

use super::colors::rgba;
use super::paints::{self, Look};
use super::{effects, guides, typography};

const LIST_HEIGHT: f32 = 280.0;
const WIDTH: f32 = 224.0;

/// What an edit cannot do, because it needs a new ID or a free name.
pub enum Request {
    Create(StyleKind, String),
    Rename(StyleId, String),
    Delete(StyleId),
}

/// The button that opens the list of styles.
pub fn open_button(ui: &mut Ui, look: &mut Look, layers: &Layers, kind: StyleKind) -> Option<Edit> {
    if layers.is_style() {
        return None;
    }
    let button = icon_button(ui, look.theme, Icon::SwatchBook, "Styles", None, false);
    popup(look, layers, kind, &button)
}

/// A section for layers that all use the same style.
pub fn styled_section(
    ui: &mut Ui,
    look: &mut Look,
    layers: &Layers,
    kind: StyleKind,
    title: &str,
) -> Option<Edit> {
    let theme = look.theme;
    let show = |ui: &mut Ui| current(ui, look, layers, kind);
    section(ui, theme, title, None, show).1
}

/// The name of the style that all layers use.
pub fn current(ui: &mut Ui, look: &mut Look, layers: &Layers, kind: StyleKind) -> Option<Edit> {
    let id = common(layers, kind)?;
    let style = look.editor.document().style(id)?;
    let chip = chip(ui, look.theme, "", &style.name, ChipKind::Style);
    if chip.removed {
        return Some(use_style(look.editor, kind, None));
    }
    popup(look, layers, kind, &chip.response)
}

pub fn common(layers: &Layers, kind: StyleKind) -> Option<StyleId> {
    layers.common(|node| node.styles.get(&kind).copied())?
}

fn use_style(editor: &Editor, kind: StyleKind, style: Option<StyleId>) -> Edit {
    Edit::finished(editor.use_style(kind, style))
}

fn popup(look: &mut Look, layers: &Layers, kind: StyleKind, button: &Response) -> Option<Edit> {
    let popup = Popup::menu(button)
        .align(RectAlign::LEFT_START)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .gap(space::L);
    let shown = popup.show(|ui| {
        ui.set_width(WIDTH);
        let current = common(layers, kind);
        let chosen = list(ui, look.theme, look.editor, kind, current);
        if current.is_none() {
            create(ui, look, kind);
        }
        if chosen.is_some() {
            ui.close();
        }
        chosen
    });
    let chosen = shown?.inner?;
    Some(use_style(look.editor, kind, Some(chosen)))
}

fn create(ui: &mut Ui, look: &mut Look, kind: StyleKind) {
    let id = Id::unique("name of the new style");
    let mut name: String = ui.data(|data| data.get_temp(id).unwrap_or_default());
    if text_field(ui, look.theme, "Name", &mut name, None) == FieldResult::Committed {
        ui.data_mut(|data| data.insert_temp(id, name.clone()));
    }
    if button(ui, look.theme, "Create style", ButtonKind::Secondary).clicked() {
        ui.data_mut(|data| data.remove_temp::<String>(id));
        look.request = Some(Request::Create(kind, name));
        ui.close();
    }
}

/// All styles of one kind. Returns the one that was clicked.
fn list(
    ui: &mut Ui,
    theme: &Theme,
    editor: &Editor,
    kind: StyleKind,
    selected: Option<StyleId>,
) -> Option<StyleId> {
    let styles = editor.offered_styles(kind);
    if styles.is_empty() {
        ui.weak("No styles yet");
        return None;
    }
    let mut chosen = None;
    let area = ScrollArea::vertical().max_height(LIST_HEIGHT);
    area.show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let mut last = None;
        for (library, style) in styles {
            if let Some(library) = library.filter(|_| library != last) {
                ui.weak(library);
            }
            last = library;
            let is_selected = selected == Some(style.id);
            if row(ui, theme, editor, style, is_selected) {
                chosen = Some(style.id);
            }
        }
    });
    chosen
}

fn row(ui: &mut Ui, theme: &Theme, editor: &Editor, style: &Style, selected: bool) -> bool {
    let row = ValueRow {
        name: &style.name,
        color: color(editor, style).map(rgba),
        value: &about(&style.value),
        selected,
    };
    let row = ui.push_id(style.id, |ui| value_row(ui, theme, &row));
    row.inner.clicked()
}

/// What a color cannot show.
fn about(value: &StyleValue) -> String {
    match value {
        StyleValue::Text(style) => format!("{} {}", style.family, style.size),
        StyleValue::Fills(_) | StyleValue::Effects(_) | StyleValue::Guides(_) => String::new(),
    }
}

/// The first color stands for the whole style.
fn color(editor: &Editor, style: &Style) -> Option<Color> {
    let others = editor.libraries().iter().map(LoadedLibrary::document);
    let mut documents = [editor.shown()].into_iter().chain(others);
    let sample = documents.find_map(|document| document.sample_of(style.id))?;
    match &style.value {
        StyleValue::Fills(_) => sample.colors().first().copied(),
        StyleValue::Text(_) | StyleValue::Effects(_) | StyleValue::Guides(_) => None,
    }
}

/// All styles of the document. A click opens one for changing.
pub fn all(ui: &mut Ui, look: &mut Look) -> Option<Edit> {
    let (theme, editor) = (look.theme, look.editor);
    let id = Id::unique("open style");
    let mut open: Option<StyleId> = ui.data(|data| data.get_temp(id)).flatten();
    let mut edit = None;
    for kind in StyleKind::ALL {
        let styles = editor.document().styles().iter();
        let styles = styles.filter(|style| style.value.kind() == kind);
        // The others can only be changed in their library.
        let mut styles = styles.filter(|style| !style.id.is_shared()).peekable();
        if styles.peek().is_none() {
            continue;
        }
        let title = match kind {
            StyleKind::Fills => "Color styles",
            StyleKind::Text => "Text styles",
            StyleKind::Effects => "Effect styles",
            StyleKind::Guides => "Layout guide styles",
        };
        section(ui, theme, title, None, |ui| {
            for style in styles {
                let is_open = open == Some(style.id);
                if row(ui, theme, editor, style, is_open) {
                    open = (!is_open).then_some(style.id);
                }
                if is_open {
                    let own = ui.push_id(("open", style.id), |ui| details(ui, look, style));
                    edit = edit.take().or(own.inner);
                }
            }
        });
    }
    ui.data_mut(|data| data.insert_temp(id, open));
    edit
}

fn details(ui: &mut Ui, look: &mut Look, style: &Style) -> Option<Edit> {
    let mut name = style.name.clone();
    if text_field(ui, look.theme, "Name of the style", &mut name, None) == FieldResult::Committed {
        look.request = Some(Request::Rename(style.id, name));
    }
    let editor = look.editor;
    let layers = editor.layers_of_style(style.id)?;
    let edit = match style.value.kind() {
        StyleKind::Fills => paints::fills(ui, look, &layers),
        StyleKind::Text => typography::font(ui, look.theme, &layers),
        StyleKind::Effects => effects::show(ui, look, &layers),
        StyleKind::Guides => guides::show(ui, look, &layers),
    };
    if button(ui, look.theme, "Delete style", ButtonKind::Secondary).clicked() {
        look.request = Some(Request::Delete(style.id));
    }
    Some(editor.change_style(style.id, edit?))
}
