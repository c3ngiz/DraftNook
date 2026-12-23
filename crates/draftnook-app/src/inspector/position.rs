use std::ops::RangeInclusive;

use draftnook_doc::kurbo::{Point, Size};
use draftnook_doc::{BindTarget, MAX_LENGTH, Node, NodeKind, Prop};
use draftnook_editor::{Command, Edit, Editor, Layers};
use draftnook_ui::tokens::space;
use draftnook_ui::{Icon, Theme, icon_button, pair, section};
use eframe::egui::Ui;

use super::variables::bindable;
use super::{Number, auto_layout, constraints};

/// A layer without any size could not be seen or clicked.
const SIZE: RangeInclusive<f64> = 0.01..=MAX_LENGTH;

/// The position counts from the top left corner of the parent.
pub fn show(ui: &mut Ui, theme: &Theme, editor: &Editor, layers: &Layers) -> Option<Edit> {
    let angle = Number {
        label: "Angle",
        // Several turns are fine, and mean the rest of them.
        range: -3600.0..=3600.0,
        unit: "°",
    };
    let length = |label, range| Number {
        label,
        range,
        unit: "",
    };
    let anywhere = -MAX_LENGTH..=MAX_LENGTH;
    let (_, edit) = section(ui, theme, "Position", None, |ui| {
        // Places and sizes inside of an instance come from its component.
        if editor.is_structure_fixed() {
            ui.disable();
        }
        // An auto layout decides about the places of its layers.
        let is_free = !editor.is_structure_fixed()
            && layers.all(|node| editor.document().layout_around(node).is_none());
        let place = |ui: &mut Ui| {
            pair(
                ui,
                |ui| {
                    let get = |node: &Node| corner(node).x;
                    length("X", anywhere.clone()).show(ui, theme, layers, get, |node, x| {
                        moved(node, Point::new(x, corner(node).y))
                    })
                },
                |ui| {
                    let get = |node: &Node| corner(node).y;
                    length("Y", anywhere.clone()).show(ui, theme, layers, get, |node, y| {
                        moved(node, Point::new(corner(node).x, y))
                    })
                },
            )
        };
        let (x, y) = ui.add_enabled_ui(is_free, place).inner;
        let (width, height) = pair(
            ui,
            |ui| {
                bindable(ui, theme, layers, &[BindTarget::Width], "W", |ui| {
                    let get = |node: &Node| node.size.width;
                    length("W", SIZE).show(ui, theme, layers, get, |node, width| {
                        resized(node, Size::new(width, node.size.height))
                    })
                })
            },
            |ui| {
                // Lines have no height.
                let is_line = |node: &Node| matches!(node.kind, NodeKind::Line { .. });
                if layers.all(is_line) {
                    return None;
                }
                bindable(ui, theme, layers, &[BindTarget::Height], "H", |ui| {
                    let get = |node: &Node| node.size.height;
                    length("H", SIZE).show(ui, theme, layers, get, |node, height| {
                        if is_line(node) {
                            return vec![];
                        }
                        resized(node, Size::new(node.size.width, height))
                    })
                })
            },
        );
        let get = |node: &Node| node.transform.rotation;
        let (angle, flipped) = pair(
            ui,
            |ui| {
                angle.show(ui, theme, layers, get, |node, degrees| {
                    vec![Prop::Transform(node.transform.with_rotation(degrees))]
                })
            },
            |ui| {
                let buttons = [
                    // The icons are named after their middle line.
                    (Command::FlipHorizontal, Icon::FlipVertical2),
                    (Command::FlipVertical, Icon::FlipHorizontal2),
                ];
                let mut clicked = None;
                ui.spacing_mut().item_spacing.x = space::XS;
                ui.horizontal(|ui| {
                    for (command, icon) in buttons {
                        let info = command.info();
                        let shortcut = Some(info.shortcut());
                        if icon_button(ui, theme, icon, info.name, shortcut, false).clicked() {
                            clicked = Some(command == Command::FlipHorizontal);
                        }
                    }
                });
                let ops = editor.flip(clicked?);
                Some(Edit { ops, done: true })
            },
        );
        let sizing = auto_layout::sizings(ui, theme, editor, layers);
        let absolute = auto_layout::absolute(ui, theme, editor, layers);
        let cells = auto_layout::cells(ui, theme, editor, layers);
        let constraints = constraints::show(ui, theme, editor, layers);
        let size = width.or(height).or(sizing);
        let place = x.or(y).or(angle).or(flipped).or(cells).or(constraints);
        place.or(size).or(absolute)
    });
    edit
}

fn corner(node: &Node) -> Point {
    node.transform.corner(node.size)
}

fn moved(node: &Node, corner: Point) -> Vec<Prop> {
    vec![Prop::Transform(
        node.transform.with_corner(corner, node.size),
    )]
}

/// Layers rotate around their center, which moves with the size. The top left corner
/// should stay in its place, so the position has to make up for that.
fn resized(node: &Node, size: Size) -> Vec<Prop> {
    vec![
        Prop::Size(size),
        Prop::Transform(node.transform.with_corner(corner(node), size)),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use draftnook_doc::kurbo::Rect;
    use draftnook_doc::{Color, Document, Parent};

    #[test]
    fn the_top_left_corner_of_a_rotated_layer_stays() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let rect = Rect::new(10.0, 20.0, 110.0, 70.0);
        let mut node = Node::rectangle(page, "Rectangle", rect, Color::hex(0));
        node.transform.rotation = 30.0;
        let corner = |node: &Node| node.transform.to_affine(node.size) * Point::ZERO;
        let before = corner(&node);
        for prop in resized(&node.clone(), Size::new(300.0, 50.0)) {
            match prop {
                Prop::Size(size) => node.size = size,
                Prop::Transform(transform) => node.transform = transform,
                _ => {}
            }
        }
        assert!((corner(&node) - before).hypot() < 1e-6);
        assert_eq!(node.transform.rotation, 30.0);
    }
}
