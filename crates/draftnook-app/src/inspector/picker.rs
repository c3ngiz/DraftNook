//! A list of components with previews and a search.

use draftnook_doc::NodeId;
use draftnook_editor::Editor;
use draftnook_ui::tokens::space;
use draftnook_ui::{Icon, Theme, fonts, search_dropdown};
use eframe::egui::{Align2, Rect, Ui, vec2};

use crate::previews::Previews;

/// What all controls for components need.
pub struct Picker<'a> {
    pub theme: &'a Theme,
    pub editor: &'a Editor,
    pub previews: &'a mut Previews,
}

impl Picker<'_> {
    /// Returns another component than `current`, which is `None` if there are several.
    pub fn pick(
        &mut self,
        ui: &mut Ui,
        name: &str,
        current: Option<NodeId>,
        options: &[NodeId],
    ) -> Option<NodeId> {
        let label = current.map_or("Mixed", |id| name_of(self.editor, id));
        let new = self.list(ui, name, label, current, &[], options)?;
        Some(new).filter(|new| Some(*new) != current)
    }

    /// `checked` get a check mark.
    pub fn list(
        &mut self,
        ui: &mut Ui,
        name: &str,
        label: &str,
        current: Option<NodeId>,
        checked: &[NodeId],
        options: &[NodeId],
    ) -> Option<NodeId> {
        let (theme, editor) = (self.theme, self.editor);
        let names = options.iter().map(|id| {
            let name = name_of(editor, *id);
            match editor.library_of(*id) {
                Some(library) => format!("{name} – {library}"),
                None => name.to_owned(),
            }
        });
        let names: Vec<_> = names.collect();
        let names: Vec<_> = names.iter().map(String::as_str).collect();
        let index = options.iter().position(|id| Some(*id) == current);
        let draw = |ui: &mut Ui, area: Rect, index: usize| {
            let side = area.height() - 2.0 * space::XXS;
            let corner = area.min + vec2(0.0, space::XXS);
            let picture = Rect::from_min_size(corner, vec2(side, side));
            self.previews
                .draw(ui, theme, editor, options[index], picture);
            ui.painter().with_clip_rect(area).text(
                picture.right_center() + vec2(space::S, 0.0),
                Align2::LEFT_CENTER,
                names[index],
                fonts::regular(fonts::size::BODY),
                theme.text_primary,
            );
            if checked.contains(&options[index]) {
                ui.painter().text(
                    area.right_center(),
                    Align2::RIGHT_CENTER,
                    char::from(Icon::Check),
                    fonts::icon_font(fonts::size::ICON),
                    theme.text_primary,
                );
            }
        };
        let new = search_dropdown(ui, theme, name, label, &names, index, draw)?;
        Some(options[new])
    }
}

fn name_of(editor: &Editor, id: NodeId) -> &str {
    let document = editor.document_with(id);
    document.component_name(id).unwrap_or_default()
}
