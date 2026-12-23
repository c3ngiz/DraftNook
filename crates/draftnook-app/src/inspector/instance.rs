//! The component that an instance shows.

use draftnook_doc::NodeId;
use draftnook_editor::Editor;
use draftnook_ui::{Theme, fonts, search_dropdown, section};
use eframe::egui::{Align2, Rect, Ui};

/// Only for instances. Returns the component that they should show from now on.
pub fn show(ui: &mut Ui, theme: &Theme, editor: &Editor) -> Option<NodeId> {
    let document = editor.document();
    let mut ids = editor.selection().iter();
    if !ids.all(|id| document.instance(*id).is_some()) {
        return None;
    }
    let (_, chosen) = section(ui, theme, "Instance", None, |ui| {
        let current = editor.selected_component();
        let name = |id: NodeId| document.node(id).map_or("", |node| node.name.as_str());
        let options = editor.swap_options();
        let names: Vec<_> = options.iter().map(|id| name(*id)).collect();
        let index = options.iter().position(|id| Some(*id) == current);
        let label = current.map_or("Mixed", name);
        let draw = |ui: &mut Ui, area: Rect, index: usize| {
            let font = fonts::regular(fonts::size::BODY);
            ui.painter().with_clip_rect(area).text(
                area.left_center(),
                Align2::LEFT_CENTER,
                names[index],
                font,
                theme.text_primary,
            );
        };
        let new = search_dropdown(ui, theme, "Component", label, &names, index, draw)?;
        Some(options[new]).filter(|new| Some(*new) != current)
    });
    chosen
}
