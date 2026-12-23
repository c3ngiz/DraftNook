//! The paint bucket: fills the areas between the lines of a path.

use draftnook_doc::kurbo::{Affine, BezPath, Point, Rect, Shape};
use draftnook_doc::{
    BooleanOperation, Fill, FillRule, Node, NodeId, NodeKind, Op, Parent, Prop, StyleKind, Subtree,
};
use draftnook_scene::SceneItem;
use draftnook_vector::{areas, combine};

use crate::flatten::plain;
use crate::gesture::{NEW_FILL, fitted};
use crate::{Editor, Tool};

impl Editor {
    /// Fills the area under the pointer, or clears it if it has a fill. `screen` counts from
    /// the top left corner of the canvas.
    pub(crate) fn pour(&mut self, screen: Point) {
        let page = self.view.to_page(screen);
        let scene = self.scene().clone();
        for item in scene.items.iter().rev() {
            if !item.extent.contains(page) || item.locked || !self.can_edit_path(item.node) {
                continue;
            }
            let point = item.transform.inverse() * page;
            // Without a result, the layer stays as it is.
            let Some(areas) = areas(item.painted()) else {
                continue;
            };
            let Some(hit) = areas.iter().position(|area| area.contains(point)) else {
                continue;
            };
            match areas.len() {
                1 => self.toggle_fill(item.node),
                _ => self.split_into_areas(item, &areas, hit),
            }
            // Usually more than one area is filled.
            self.tool = Tool::Bucket;
            return;
        }
    }

    fn toggle_fill(&mut self, id: NodeId) {
        let Some(node) = self.document.node(id) else {
            return;
        };
        let fills = match has_fill(node) {
            true => vec![],
            false => vec![self.fill_beside(node)],
        };
        let prop = Prop::Fills(fills);
        self.commit(self.without_bindings(Op::Set { node: id, prop }));
        self.select_new(vec![id]);
    }

    /// The color of another area of the same drawing, so that it does not need to be chosen
    /// for each one.
    fn fill_beside(&self, node: &Node) -> Fill {
        let siblings = match node.parent {
            Parent::Node(parent) => self.document.node(parent),
            Parent::Page(_) => None,
        };
        let siblings = siblings.filter(|parent| parent.kind == NodeKind::Group);
        let siblings = siblings.into_iter().flat_map(|parent| &parent.children);
        let mut siblings = siblings.filter_map(|id| self.document.node(*id));
        let other = siblings.find(|node| has_fill(node));
        let fill = other.and_then(|node| node.fills.iter().find(|fill| fill.visible));
        fill.cloned().unwrap_or_else(|| Fill::solid(NEW_FILL))
    }

    /// Replaces a path with a group that has a path for every area.
    ///
    /// shortcut: a line between two areas belongs to both, so it is drawn twice. This is only
    /// visible if it is transparent. Lines of their own would need a different file format.
    fn split_into_areas(&mut self, item: &SceneItem, areas: &[BezPath], hit: usize) {
        let id = item.node;
        let (Some(old), Some((parent, index))) = (self.document.node(id), self.document.place(id))
        else {
            return;
        };
        let top = self.source.reserve_id();
        // Its place is that of the parent, so nothing inside has to move.
        let mut group = Node::new(parent, old.name.clone(), Rect::ZERO, NodeKind::Group);
        (group.opacity, group.effects) = (old.opacity, old.effects.clone());
        let mut ops = vec![Op::Insert {
            subtree: Subtree::single(top, group),
            parent,
            index: index + 1,
        }];
        let place = self.document.to_page(parent).inverse() * item.transform;
        let mut poured = top;
        for (index, area) in areas.iter().enumerate() {
            let was_filled = has_fill(old) && is_inside(area, item);
            let (outline, bounds) = fitted(area.clone(), FillRule::NonZero);
            let mut node = plain(old, Parent::Node(top), NodeKind::Path(outline));
            node.name = "Area".into();
            node.size = bounds.size();
            let place = place * Affine::translate(bounds.origin().to_vec2());
            node.transform = old.transform.with_affine(place, node.size);
            (node.opacity, node.effects) = (1.0, vec![]);
            node.styles.remove(&StyleKind::Effects);
            if was_filled == (index == hit) {
                node.styles.remove(&StyleKind::Fills);
                node.fills.clear();
            } else if !has_fill(old) {
                node.fills = vec![Fill::solid(NEW_FILL)];
            }
            // Nothing may stay bound to a fill that is gone.
            let node = plain(&node, Parent::Node(top), node.kind.clone());
            let id = self.source.reserve_id();
            if index == hit {
                poured = id;
            }
            ops.push(Op::Insert {
                subtree: Subtree::single(id, node),
                parent: Parent::Node(top),
                index,
            });
        }
        ops.push(Op::Remove { node: id });
        self.commit(ops);
        self.select_new(vec![poured]);
    }
}

fn has_fill(node: &Node) -> bool {
    node.fills.iter().any(|fill| fill.visible)
}

/// Whether the shape covers the area, or leaves it out as a hole.
fn is_inside(area: &BezPath, item: &SceneItem) -> bool {
    let parts = [
        (area.clone(), FillRule::NonZero),
        (item.painted().clone(), item.fill_rule),
    ];
    let common = combine(BooleanOperation::Intersect, &parts);
    common.is_none_or(|common| common.area().abs() > area.area().abs() / 2.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Command, Modifiers};
    use draftnook_doc::kurbo::Circle;
    use draftnook_doc::{Color, Document};

    fn fills(editor: &Editor) -> Vec<Option<Color>> {
        let items = editor.scene().items.iter();
        let paths = items.filter_map(|item| {
            let node = editor.document.node(item.node)?;
            let is_path = matches!(node.kind, NodeKind::Path(_));
            is_path.then(|| node.fills.first().and_then(Fill::color))
        });
        paths.collect()
    }

    #[test]
    fn a_click_fills_or_clears_one_area() {
        let mut document = Document::new();
        let page = document.add_page("Page 1");
        let circles = [40.0, 60.0].map(|x| Circle::new((x, 50.0), 20.0).to_path(0.01));
        let circles: BezPath = circles.into_iter().flatten().collect();
        let (outline, bounds) = fitted(circles, FillRule::EvenOdd);
        let kind = NodeKind::Path(outline);
        let color = Color::hex(0xCC0033);
        let node = Node::shape(Parent::Page(page), "Logo", bounds, color, kind);
        document.add_node(node).unwrap();
        let mut editor = Editor::new(document);
        editor.run(Command::BucketTool);
        let mut click = |x: f64| {
            let point = editor.view.to_screen(Point::new(x, 50.0));
            editor.pointer_down(point, Modifiers::NONE);
            editor.pointer_up();
            assert_eq!(editor.tool, Tool::Bucket);
            fills(&editor)
        };
        // Nothing is there.
        assert_eq!(click(200.0), [Some(color)]);
        // The hole in the middle gets the color of the rest.
        assert_eq!(click(50.0), [Some(color); 3]);
        let cleared = click(30.0);
        assert_eq!(cleared.iter().filter(|fill| fill.is_none()).count(), 1);
        // An area without a fill can still be found.
        assert_eq!(click(30.0), [Some(color); 3]);
        editor.run(Command::Undo);
        assert_eq!(fills(&editor), cleared);
    }
}
