//! The components of this file (S-2, Assets). They can be dragged onto the canvas.

use draftnook_doc::{Document, NodeId};
use draftnook_editor::{Command, Editor};
use draftnook_ui::tokens::{radius, space};
use draftnook_ui::{ButtonKind, MenuItem, Theme, button, context_menu, fonts, search_field};
use eframe::egui::{
    Align2, Color32, CursorIcon, Id, Key, LayerId, Order, Pos2, Rect, RichText, Role, ScrollArea,
    Sense, Ui, WidgetInfo, pos2, vec2,
};

use crate::previews::{Previews, SIDE, WHOLE};

/// What only the panel knows.
#[derive(Default)]
pub struct Assets {
    filter: String,
    dragged: Option<NodeId>,
}

pub enum Request {
    /// Without a point, the instance goes to the middle of the canvas.
    Place(NodeId, Option<Pos2>),
    Show(NodeId),
    /// Opens the list of libraries.
    Libraries,
}

impl Assets {
    pub fn show(
        &mut self,
        ui: &mut Ui,
        theme: &Theme,
        editor: &Editor,
        previews: &mut Previews,
    ) -> Option<Request> {
        let libraries = Command::Libraries.info().name;
        let is_opened = button(ui, theme, libraries, ButtonKind::Secondary).clicked();
        search_field(ui, theme, "Search components", &mut self.filter);
        let document = editor.document();
        let mut found = groups(document, own_components(document), &self.filter);
        for (name, document, ids) in editor.library_components() {
            let components = ids.into_iter().map(|id| (name, id));
            found.extend(groups(document, components, &self.filter));
        }
        if found.is_empty() {
            let name = match self.filter.trim() {
                "" => format!(
                    "No components yet. Select a layer and press {}.",
                    Command::CreateComponent.info().shortcut()
                ),
                _ => "Nothing found".to_owned(),
            };
            ui.label(RichText::new(name).color(theme.text_muted));
        }
        previews.forget_deleted(editor);
        let area = ScrollArea::vertical().auto_shrink(false);
        let request = area.show(ui, |ui| {
            let mut request = None;
            for (name, components) in found {
                ui.weak(name);
                for id in components {
                    let row = ui.push_id(id, |ui| self.row(ui, theme, editor, previews, id));
                    request = request.or(row.inner);
                }
                ui.add_space(space::S);
            }
            request
        });
        let request = self.drag(ui, previews).or(request.inner);
        request.or(is_opened.then_some(Request::Libraries))
    }

    fn row(
        &mut self,
        ui: &mut Ui,
        theme: &Theme,
        editor: &Editor,
        previews: &mut Previews,
        id: NodeId,
    ) -> Option<Request> {
        let document = editor.document_with(id);
        let name = document.component_name(id)?;
        let size = vec2(ui.available_width(), SIDE + space::XS);
        let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
        if !ui.is_rect_visible(rect) {
            return None;
        }
        if response.hovered() || response.has_focus() {
            ui.painter()
                .rect_filled(rect, radius::CONTROL, theme.surface_field);
        }
        let corner = rect.min + vec2(space::XXS, space::XXS);
        let area = Rect::from_min_size(corner, vec2(SIDE, SIDE));
        previews.draw(ui, theme, editor, id, area);
        let label = Rect::from_min_max(pos2(area.right() + space::S, rect.top()), rect.max);
        let painter = ui.painter().with_clip_rect(label.intersect(ui.clip_rect()));
        let write = |place: Pos2, text: &str, size: f32, color: Color32| {
            painter.text(
                place,
                Align2::LEFT_CENTER,
                text,
                fonts::regular(size),
                color,
            );
        };
        let owner = document.node(document.property_owner(id))?;
        let description = &owner.as_component()?.description;
        let middle = label.left_center();
        let distance = vec2(0.0, space::S);
        let place = match description.is_empty() {
            true => middle,
            false => {
                write(
                    middle + distance,
                    description,
                    fonts::size::LABEL,
                    theme.text_muted,
                );
                middle - distance
            }
        };
        write(
            place,
            short_name(name),
            fonts::size::BODY,
            theme.text_primary,
        );
        if response.drag_started() {
            self.dragged = Some(id);
        }
        let item = |label, action| MenuItem {
            action,
            label,
            shortcut: "",
            // A component of a library lies in another file.
            enabled: action || !id.is_shared(),
        };
        let items = vec![
            item("Place in the middle", true),
            item(Command::GoToComponent.info().name, false),
        ];
        let is_clicked = response.secondary_clicked();
        let chosen = context_menu(ui, theme, &response, is_clicked, &[items]);
        let is_entered = response.has_focus() && ui.input(|input| input.key_pressed(Key::Enter));
        response.on_hover_text("Drag it onto the canvas");
        match chosen {
            _ if is_entered => Some(Request::Place(id, None)),
            Some(true) => Some(Request::Place(id, None)),
            Some(false) => Some(Request::Show(id)),
            None => None,
        }
    }

    /// The preview follows the pointer until it is released.
    fn drag(&mut self, ui: &Ui, previews: &Previews) -> Option<Request> {
        let id = self.dragged?;
        let (pointer, is_down, is_cancelled) = ui.input(|input| {
            let pointer = &input.pointer;
            let is_cancelled = input.key_pressed(Key::Escape);
            (pointer.latest_pos(), pointer.primary_down(), is_cancelled)
        });
        if is_cancelled || !is_down {
            self.dragged = None;
            return (!is_cancelled).then_some(Request::Place(id, Some(pointer?)));
        }
        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        let texture = previews.texture(id)?;
        let layer = LayerId::new(Order::Tooltip, Id::unique("dragged component"));
        let area = Rect::from_center_size(pointer?, vec2(SIDE, SIDE));
        let painter = ui.ctx().layer_painter(layer);
        painter.image(texture, area, WHOLE, Color32::WHITE);
        None
    }
}

/// `Button/Primary` is shown as `Primary` in the group `Button`.
fn short_name(name: &str) -> &str {
    name.rsplit('/').next().unwrap_or(name).trim()
}

/// With their pages. One variant stands for its set.
fn own_components(document: &Document) -> impl Iterator<Item = (&str, NodeId)> {
    document.components().filter_map(|(page, id)| {
        let is_first = document.default_variant(id) == id;
        is_first.then_some((document.page(page)?.name.as_str(), id))
    })
}

/// The components whose names contain the filter, for each place and group of names. The
/// place is a page of this file or the name of a library.
fn groups<'a>(
    document: &Document,
    components: impl Iterator<Item = (&'a str, NodeId)>,
    filter: &str,
) -> Vec<(String, Vec<NodeId>)> {
    let filter = filter.trim().to_lowercase();
    let mut groups: Vec<(String, Vec<NodeId>)> = vec![];
    for (place, id) in components {
        let Some(component) = document.component_name(id) else {
            continue;
        };
        if !component.to_lowercase().contains(&filter) {
            continue;
        }
        let name = match component.rsplit_once('/') {
            Some((group, _)) => format!("{place} / {}", group.trim()),
            None => place.to_owned(),
        };
        match groups.iter_mut().find(|(other, _)| *other == name) {
            Some((_, components)) => components.push(id),
            None => groups.push((name, vec![id])),
        }
    }
    groups
}

#[cfg(test)]
mod tests {
    use super::*;
    use draftnook_doc::kurbo::Rect;
    use draftnook_doc::{Component, Node, Parent};

    fn example() -> (Document, [NodeId; 4]) {
        let mut document = Document::new();
        let [first, second] = ["Page 1", "Page 2"].map(|name| document.add_page(name));
        let components = [
            (first, "Button/Primary"),
            (first, "Card"),
            (first, "Button/Secondary"),
            (second, "Icon"),
        ];
        let ids = components.map(|(page, name)| {
            let rect = Rect::new(0.0, 0.0, 80.0, 30.0);
            let mut node = Node::frame(Parent::Page(page), name, rect);
            node.component = Some(Component::default());
            document.add_node(node).unwrap()
        });
        (document, ids)
    }

    #[test]
    fn components_are_grouped_by_page_and_name() {
        let (document, [primary, card, secondary, icon]) = example();
        let expected = [
            ("Page 1 / Button".to_owned(), vec![primary, secondary]),
            ("Page 1".to_owned(), vec![card]),
            ("Page 2".to_owned(), vec![icon]),
        ];
        let groups = |filter| groups(&document, own_components(&document), filter);
        assert_eq!(groups(""), expected);
        assert_eq!(
            groups(" SECOND"),
            [("Page 1 / Button".to_owned(), vec![secondary])]
        );
        assert_eq!(short_name("Button/Primary"), "Primary");
    }
}
