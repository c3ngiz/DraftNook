//! The scale tool: everything in the selection becomes larger or smaller, also strokes,
//! radii, texts and gaps.

use draftnook_doc::kurbo::{Point, Size, Vec2};
use draftnook_doc::{Node, NodeId, NodeKind, Op, Prop, Sizing, Transform, Unscaled};

use crate::gesture::Modifiers;
use crate::resize::{Handle, resize};
use crate::{Editor, SelectionBox, sizing_of};

/// Nothing can be scaled to a size that cannot be scaled back.
const MIN_FACTOR: f64 = 0.01;

impl Editor {
    /// The operations that scale the selection. The top left corner around it stays.
    pub fn scale(&self, factor: f64) -> Vec<Op> {
        let corner = self
            .selection_box()
            .map(|area| area.transform * Point::ZERO);
        self.scale_around(factor, corner.unwrap_or_default())
    }

    /// `fixed` is the point on the page that stays.
    pub(crate) fn scale_around(&self, factor: f64, fixed: Point) -> Vec<Op> {
        let factor = factor.max(MIN_FACTOR);
        let mut ops = vec![];
        for root in self.top_selection() {
            for id in self.scaled_layers(root) {
                let Some(node) = self.document.node(id) else {
                    continue;
                };
                let (mut new, _) = node.scaled(factor);
                if id == root {
                    let fixed = self.document.to_page(node.parent).inverse() * fixed;
                    new.transform.position += fixed.to_vec2() * (1.0 - factor);
                }
                if new.kind == node.kind || !matches!(node.kind, NodeKind::Text(_)) {
                    new.size = followed_size(node, new.size, id == root);
                }
                // Always, because layers without a place would follow the size of their frame.
                let mut props = vec![Prop::Transform(new.transform)];
                let others = [
                    (new.size != node.size, Prop::Size(new.size)),
                    (new.kind != node.kind, Prop::Kind(new.kind)),
                    (new.limits != node.limits, Prop::Limits(new.limits)),
                    (new.layout != node.layout, Prop::Layout(new.layout)),
                    (new.guides != node.guides, Prop::Guides(new.guides)),
                    (
                        new.ruler_lines != node.ruler_lines,
                        Prop::RulerLines(new.ruler_lines),
                    ),
                    (new.fills != node.fills, Prop::Fills(new.fills)),
                    (new.strokes != node.strokes, Prop::Strokes(new.strokes)),
                    (new.effects != node.effects, Prop::Effects(new.effects)),
                    (
                        new.corner_radii != node.corner_radii,
                        Prop::CornerRadii(new.corner_radii),
                    ),
                ];
                props.extend(
                    others
                        .into_iter()
                        .filter_map(|(is_new, prop)| is_new.then_some(prop)),
                );
                ops.extend(props.into_iter().map(|prop| Op::Set { node: id, prop }));
            }
        }
        ops
    }

    /// Everything in the selection that would not scale, and whether there are instances:
    /// what is inside of them belongs to their component.
    pub fn unscaled(&self) -> (Unscaled, bool) {
        let mut all = Unscaled::default();
        let mut has_instances = false;
        for root in self.top_selection() {
            for id in self.scaled_layers(root) {
                has_instances |= self.document.instance(id).is_some();
                if let Some(node) = self.document.node(id) {
                    let (_, unscaled) = node.scaled(2.0);
                    all.targets.extend(unscaled.targets);
                    all.styles.extend(unscaled.styles);
                }
            }
        }
        all.targets.sort_unstable();
        all.targets.dedup();
        all.styles.sort_unstable();
        all.styles.dedup();
        (all, has_instances)
    }

    fn scaled_layers(&self, root: NodeId) -> Vec<NodeId> {
        let all = self.document.with_descendants(root).into_iter();
        all.filter(|id| !self.document.is_inside_instance(*id))
            .collect()
    }
}

/// A frame that hugs its content gets its size from there, and a layer that fills its
/// frame follows that one, unless only the layer is scaled.
fn followed_size(node: &Node, new: Size, is_root: bool) -> Size {
    let follows = sizing_of(node).map(|sizing| match sizing {
        Sizing::Fixed => false,
        Sizing::Hug => true,
        Sizing::Fill => !is_root,
    });
    Size::new(
        if follows[0] {
            node.size.width
        } else {
            new.width
        },
        if follows[1] {
            node.size.height
        } else {
            new.height
        },
    )
}

/// How much a dragged handle scales the box, and which point of the page stays. The
/// largest side gets a whole number.
pub(crate) fn scale_by_handle(
    area: &SelectionBox,
    handle: Handle,
    distance: Vec2,
    alt: bool,
) -> (f64, Point) {
    let modifiers = Modifiers {
        shift: true,
        alt,
        ctrl: false,
    };
    let old = area.size;
    // A line has no height, and so no proportions to keep.
    let (_, new) = resize(
        (Transform::at(Point::ZERO), old),
        handle,
        distance,
        modifiers,
    );
    let (old_side, new_side) = match old.width >= old.height {
        true => (old.width, new.width),
        false => (old.height, new.height),
    };
    let factor = match old_side > 0.0 {
        true => new_side.round() / old_side,
        false => 1.0,
    };
    let fixed = |side: i8, length: f64| match side {
        1 if !alt => 0.0,
        -1 if !alt => length,
        _ => length / 2.0,
    };
    let fixed = Point::new(fixed(handle.x, old.width), fixed(handle.y, old.height));
    (factor.max(MIN_FACTOR), area.transform * fixed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Command, Tool};
    use draftnook_doc::kurbo::Rect;
    use draftnook_doc::{AutoLayout, Color, Direction, Document, Parent, TextAlign, TextContent};

    #[test]
    fn everything_inside_follows_and_goes_back() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let rect = Rect::new(100.0, 100.0, 300.0, 200.0);
        let frame = document.add_node(Node::frame(page, "Frame", rect)).unwrap();
        let inside = Parent::Node(frame);
        let mut row = Node::frame(inside, "Row", Rect::new(20.0, 40.0, 120.0, 90.0));
        row.layout = Some(AutoLayout {
            padding: [10.0; 4],
            ..AutoLayout::new(Direction::Row)
        });
        row.sizing = [Sizing::Hug; 2];
        let row = document.add_node(row).unwrap();
        let rect = Rect::new(0.0, 0.0, 40.0, 20.0);
        let mut item = Node::rectangle(Parent::Node(row), "Item", rect, Color::hex(0));
        item.corner_radii = [4.0; 4];
        let item = document.add_node(item).unwrap();
        let mut content = TextContent::new("Centered");
        content.align = TextAlign::Center;
        let kind = NodeKind::Text(content);
        let rect = Rect::new(60.0, 0.0, 130.0, 19.0);
        let text = document
            .add_node(Node::new(inside, "Text", rect, kind))
            .unwrap();

        let mut editor = Editor::new(document);
        editor.selection = vec![frame];
        // The layer gets the size of its text.
        editor.commit(editor.scale(1.0));
        let before = editor.document.clone();
        let bounds = |editor: &Editor, id| editor.scene().item(id).unwrap().bounds();
        let old = bounds(&editor, text);
        editor.commit(editor.scale(2.0));
        assert_eq!(
            bounds(&editor, frame),
            Rect::new(100.0, 100.0, 500.0, 300.0)
        );
        assert_eq!(bounds(&editor, row), Rect::new(140.0, 180.0, 260.0, 260.0));
        assert_eq!(bounds(&editor, item), Rect::new(160.0, 200.0, 240.0, 240.0));
        let node = |editor: &Editor, id| editor.document.node(id).unwrap().clone();
        assert_eq!(node(&editor, row).sizing, [Sizing::Hug; 2]);
        assert_eq!(node(&editor, item).corner_radii, [8.0; 4]);
        let center = (old.center() - Point::new(100.0, 100.0)) * 2.0;
        let moved = bounds(&editor, text).center() - Point::new(100.0, 100.0) - center;
        assert!(moved.hypot() < 1.0, "{moved:?}");
        editor.commit(editor.scale(0.5));
        for (id, old) in before.nodes().filter(|(id, _)| *id != text) {
            assert_eq!(node(&editor, id), *old);
        }
        // A text is as wide as its letters, rounded up.
        let moved = bounds(&editor, text).center() - old.center();
        assert!(moved.hypot() < 1.0, "{moved:?}");
    }

    #[test]
    fn the_tool_scales_by_dragging_a_corner() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let rect = Rect::new(0.0, 0.0, 100.0, 50.0);
        let mut node = Node::rectangle(page, "Rectangle", rect, Color::hex(0));
        node.corner_radii = [10.0; 4];
        let id = document.add_node(node).unwrap();
        let mut editor = Editor::new(document);
        editor.selection = vec![id];
        editor.run(Command::ScaleTool);
        let drag = |editor: &mut Editor, from: (f64, f64), to: (f64, f64)| {
            editor.pointer_down(from.into(), Modifiers::NONE);
            editor.pointer_move(to.into(), Modifiers::NONE);
            editor.pointer_up();
        };
        drag(&mut editor, (100.0, 50.0), (150.0, 50.0));
        let node = editor.document.node(id).unwrap();
        assert_eq!(node.size, Size::new(150.0, 75.0));
        assert_eq!(node.corner_radii, [15.0; 4]);
        drag(&mut editor, (0.0, 0.0), (75.0, 38.0));
        let node = editor.document.node(id).unwrap();
        assert_eq!(node.transform.position, Point::new(75.0, 37.5));
        assert_eq!(editor.tool, Tool::Scale);
    }
}
