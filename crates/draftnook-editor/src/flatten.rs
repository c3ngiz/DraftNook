//! Turns layers into plain paths, whose points can be edited.

use draftnook_doc::kurbo::{Affine, BezPath, Point, Rect, Size};
use draftnook_doc::{
    BooleanOperation, Effect, EffectKind, Fill, FillRule, Node, NodeId, NodeKind, Op, Parent, Prop,
    Sizing, StyleKind, Subtree, Transform,
};
use draftnook_scene::{SceneItem, ShapeKind};
use draftnook_vector::{Contour, combine, contours, simplified};

use crate::Editor;
use crate::arrange::in_page_order;
use crate::gesture::{fitted, with_contours};

impl Editor {
    /// The visible shapes in the selection, from back to front. `None` if there is something
    /// that has more than a shape, such as a frame.
    fn selected_shapes(&self) -> Option<Vec<&SceneItem>> {
        let mut shapes = vec![];
        for id in in_page_order(&self.document, self.page, &self.top_selection()) {
            self.add_shapes(id, &mut shapes)?;
        }
        (!shapes.is_empty()).then_some(shapes)
    }

    fn add_shapes<'a>(&'a self, id: NodeId, shapes: &mut Vec<&'a SceneItem>) -> Option<()> {
        let node = self.document.node(id)?;
        if !node.visible {
            return Some(());
        }
        let item = self.scene().item(id)?;
        match node.kind {
            NodeKind::Frame { .. } | NodeKind::Section | NodeKind::Instance(_) => return None,
            NodeKind::Group => {
                for child in &node.children {
                    self.add_shapes(*child, shapes)?;
                }
            }
            // This one could not be calculated.
            NodeKind::Boolean { .. } if !item.is_combined => return None,
            _ => shapes.push(item),
        }
        Some(())
    }

    pub(crate) fn can_flatten(&self) -> bool {
        match self.selected_shapes().as_deref() {
            None => false,
            // A path is already flat.
            Some([only]) => {
                let node = self.document.node(only.node);
                !node.is_some_and(|node| matches!(node.kind, NodeKind::Path(_)))
                    || self.selection != [only.node]
            }
            Some(_) => true,
        }
    }

    /// Replaces the selection with one path, which looks like the layer in front.
    pub(crate) fn flatten(&mut self) {
        let old = in_page_order(&self.document, self.page, &self.top_selection());
        let Some(shapes) = self.selected_shapes() else {
            return;
        };
        let Some((front, place)) = shapes.last().zip(old.last()) else {
            return;
        };
        let Some((parent, index)) = self.document.place(*place) else {
            return;
        };
        let page = self.document.to_page(parent);
        let (path, fill_rule, base) = match shapes[..] {
            // A turned layer stays turned.
            [only] => (only.painted().clone(), only.fill_rule, only.transform),
            _ => {
                let parts = shapes.iter().map(|shape| {
                    let place = page.inverse() * shape.transform;
                    (place * shape.painted().clone(), shape.fill_rule)
                });
                let parts: Vec<_> = parts.collect();
                let has_lines = shapes.iter().any(|shape| shape.kind == ShapeKind::Open);
                // A line has no area, so there is nothing to combine.
                let union = match has_lines {
                    true => None,
                    false => combine(BooleanOperation::Union, &parts),
                };
                let all = || parts.iter().flat_map(|(path, _)| path.iter()).collect();
                (union.unwrap_or_else(all), FillRule::NonZero, page)
            }
        };
        let Some(look) = self.document.node(front.node) else {
            return;
        };
        let (outline, area) = fitted(path, fill_rule);
        let place = page.inverse() * base * Affine::translate(area.origin().to_vec2());
        let mut node = plain(look, parent, NodeKind::Path(outline));
        node.name = "Path".into();
        node.size = area.size();
        node.transform = look.transform.with_affine(place, node.size);
        let id = self.source.reserve_id();
        let mut ops = vec![Op::Insert {
            subtree: Subtree::single(id, node),
            parent,
            index: index + 1,
        }];
        ops.extend(old.into_iter().map(|node| Op::Remove { node }));
        self.commit(ops);
        self.select_new(vec![id]);
    }
}

/// A layer whose strokes become shapes.
struct Outlined {
    node: NodeId,
    /// The strokes from back to front, in the coordinates of the layer.
    strokes: Vec<(Fill, BezPath)>,
}

impl Editor {
    /// Nothing if one of the strokes cannot be calculated.
    fn outlined(&self) -> Vec<Outlined> {
        let shapes = self.selected_shapes().unwrap_or_default().into_iter();
        let outlined = shapes.filter_map(|item| {
            let strokes = item.strokes.iter().filter(|stroke| stroke.fill.visible);
            let strokes =
                strokes.map(|stroke| Some((stroke.fill.clone(), item.stroke_area(stroke)?)));
            let strokes: Vec<_> = strokes.collect::<Option<_>>()?;
            (!strokes.is_empty()).then_some(Outlined {
                node: item.node,
                strokes,
            })
        });
        outlined.collect()
    }

    pub(crate) fn has_strokes(&self) -> bool {
        self.selected_shapes().is_some_and(|shapes| {
            let mut strokes = shapes.iter().flat_map(|item| &item.strokes);
            strokes.any(|stroke| stroke.fill.visible)
        })
    }

    /// Turns every stroke into a path that is filled. A layer that also has a fill becomes a
    /// group of its fill and its strokes.
    pub(crate) fn outline_strokes(&mut self) {
        let mut ops = vec![];
        let mut new = vec![];
        for Outlined { node: id, strokes } in self.outlined() {
            let (Some(old), Some(measured), Some((parent, index))) = (
                self.document.node(id),
                self.document.measured(id),
                self.document.place(id),
            ) else {
                continue;
            };
            let path = |parent, fill: Fill, path| {
                let (outline, area) = fitted(path, FillRule::NonZero);
                let place = measured.transform.to_affine(measured.size);
                let place = place * Affine::translate(area.origin().to_vec2());
                let mut node = plain(old, parent, NodeKind::Path(outline));
                node.size = area.size();
                node.transform = old.transform.with_affine(place, node.size);
                node.fills = vec![fill];
                node.strokes = vec![];
                // It was the style of the old fill.
                node.styles.remove(&StyleKind::Fills);
                node
            };
            let top = self.source.reserve_id();
            new.push(top);
            let has_fill = old.fills.iter().any(|fill| fill.visible);
            if let ([(fill, area)], false) = (&strokes[..], has_fill) {
                let node = path(parent, fill.clone(), area.clone());
                ops.extend([
                    Op::Insert {
                        subtree: Subtree::single(top, node),
                        parent,
                        index: index + 1,
                    },
                    Op::Remove { node: id },
                ]);
                continue;
            }
            // Its place is that of the parent, so nothing inside has to move.
            let mut group = Node::new(parent, old.name.clone(), Rect::ZERO, NodeKind::Group);
            group.opacity = old.opacity;
            let is_inner = |effect: &Effect| matches!(effect.kind, EffectKind::InnerShadow(_));
            let (inner, outer) = old.effects.iter().cloned().partition(is_inner);
            group.effects = outer;
            let inside = Parent::Node(top);
            ops.extend([
                Op::Insert {
                    subtree: Subtree::single(top, group),
                    parent,
                    index: index + 1,
                },
                Op::Move {
                    node: id,
                    parent: inside,
                    index: 0,
                },
            ]);
            let bare = [
                Prop::Strokes(vec![]),
                Prop::Opacity(1.0),
                Prop::Effects(inner),
            ];
            ops.extend(bare.map(|prop| Op::Set { node: id, prop }));
            for (index, (fill, area)) in strokes.into_iter().enumerate() {
                let mut node = path(inside, fill, area);
                node.name = "Stroke".into();
                node.opacity = 1.0;
                node.effects = vec![];
                node.styles.remove(&StyleKind::Effects);
                ops.push(Op::Insert {
                    subtree: Subtree::single(self.source.reserve_id(), node),
                    parent: inside,
                    index: index + 1,
                });
            }
        }
        if !ops.is_empty() {
            self.commit(ops);
            self.select_new(new);
        }
    }
}

impl Editor {
    pub(crate) fn has_only_texts(&self) -> bool {
        let is_text = |node: &Node| matches!(node.kind, NodeKind::Text(_)) && node.visible;
        !self.selection.is_empty() && self.selected_nodes().all(is_text)
    }

    /// Replaces each selected text with a group that has a path for every letter.
    pub(crate) fn convert_texts(&mut self) {
        let (mut ops, mut new) = (vec![], vec![]);
        for id in in_page_order(&self.document, self.page, &self.top_selection()) {
            let (Some(old), Some((parent, index)), Some(text)) = (
                self.document.node(id),
                self.document.place(id),
                self.scene().item(id).and_then(|item| item.text.clone()),
            ) else {
                continue;
            };
            let elements = text.path.elements();
            let ends = text.glyphs.iter().copied().chain([elements.len()]);
            let ends: Vec<_> = ends.collect();
            let letters = ends.windows(2).map(|pair| &elements[pair[0]..pair[1]]);
            let letters = letters.map(|letter| (BezPath::from_vec(letter.to_vec()), None));
            let colored = text.colored.iter();
            let colored = colored.map(|(path, color)| (path.clone(), Some(*color)));
            // Spaces have no outline.
            let paths = letters.chain(colored).filter(|(path, _)| !path.is_empty());

            let top = self.source.reserve_id();
            new.push(top);
            let mut group = plain(old, parent, NodeKind::Group);
            (group.fills, group.strokes) = (vec![], vec![]);
            (group.size, group.transform) = (Size::ZERO, Transform::at(Point::ZERO));
            ops.push(Op::Insert {
                subtree: Subtree::single(top, group),
                parent,
                index: index + 1,
            });
            let inside = Parent::Node(top);
            for (index, (path, color)) in paths.enumerate() {
                let (outline, area) = fitted(path, FillRule::NonZero);
                let place = old.transform.to_affine(old.size);
                let place = place * Affine::translate(area.origin().to_vec2());
                let mut node = Node::new(inside, "Letter", area, NodeKind::Path(outline));
                node.transform = old.transform.with_affine(place, area.size());
                (node.fills, node.strokes) = (old.fills.clone(), old.strokes.clone());
                match color {
                    // Emoji bring their own colors.
                    Some(color) => (node.fills, node.strokes) = (vec![Fill::solid(color)], vec![]),
                    None => {
                        let style = old.styles.get_key_value(&StyleKind::Fills);
                        node.styles.extend(style.map(|(kind, id)| (*kind, *id)));
                    }
                }
                ops.push(Op::Insert {
                    subtree: Subtree::single(self.source.reserve_id(), node),
                    parent: inside,
                    index,
                });
            }
            ops.push(Op::Remove { node: id });
        }
        self.commit(ops);
        self.select_new(new);
    }
}

/// What `Editor::simplify` would do.
#[derive(Debug, Clone, PartialEq)]
pub struct Simplified {
    pub ops: Vec<Op>,
    /// How many points there are now, and how many there would be.
    pub points: [usize; 2],
}

impl Editor {
    pub(crate) fn can_simplify(&self) -> bool {
        !self.selection.is_empty() && self.selection.iter().all(|id| self.can_edit_path(*id))
    }

    /// Fewer points for the selected paths. The new shape may be off by `tolerance`.
    pub fn simplify(&self, tolerance: f64) -> Simplified {
        let mut result = Simplified {
            ops: vec![],
            points: [0; 2],
        };
        let count = |all: &[Contour]| {
            all.iter()
                .map(|contour| contour.anchors.len())
                .sum::<usize>()
        };
        for id in &self.selection {
            let Some(node) = self.document.node(*id) else {
                continue;
            };
            let NodeKind::Path(outline) = &node.kind else {
                continue;
            };
            let old = contours(&outline.stretched(node.size));
            let new = simplified(&old, tolerance);
            result.points[0] += count(&old);
            result.points[1] += count(&new);
            if new != old {
                let props = with_contours(node, &new).into_iter().flatten();
                result
                    .ops
                    .extend(props.map(|prop| Op::Set { node: *id, prop }));
            }
        }
        result
    }
}

/// The same look for another kind of layer. What it cannot have is left out.
pub(crate) fn plain(look: &Node, parent: Parent, kind: NodeKind) -> Node {
    let mut node = look.clone();
    node.parent = parent;
    node.children = vec![];
    node.corner_radii = [0.0; 4];
    node.sizing = [Sizing::Fixed; 2];
    node.kind = kind;
    node.links.clear();
    let bare = node.clone();
    node.bindings
        .retain(|target, _| target.value(&bare).is_some());
    node.styles.retain(|kind, _| kind.value(&bare).is_some());
    node
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Command;
    use draftnook_doc::kurbo::Shape;
    use draftnook_doc::{Color, Document, Stroke, TextContent};
    use draftnook_scene::Scene;

    /// Whether both cover the same points of the page. A few at the edges may differ.
    pub(super) fn looks_same(before: &Scene, after: &Scene) -> bool {
        let points = (0..100 * 100).map(|index| {
            let step = |index: i32| f64::from(index) * 0.97 + 0.31;
            Point::new(step(index % 100), step(index / 100))
        });
        let covers = |scene: &Scene, point| scene.hit_test(point).is_some();
        let points: Vec<_> = points.collect();
        let covered = points.iter().filter(|point| covers(before, **point));
        assert!(covered.count() > 200, "nothing to compare");
        let differ = points
            .iter()
            .filter(|point| covers(before, **point) != covers(after, **point));
        differ.count() < 5
    }

    fn editor(kinds: &[NodeKind]) -> Editor {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let mut ids = vec![];
        for (index, kind) in kinds.iter().enumerate() {
            let at = 10.0 + 15.0 * index as f64;
            let rect = Rect::new(at, at, at + 40.0, at + 30.0);
            let color = Color::hex(0x7C3AED);
            let mut node = Node::shape(page, "Shape", rect, color, kind.clone());
            node.transform.rotation = 20.0;
            if node.has_corners() {
                node.corner_radii = [8.0, 0.0, 4.0, 0.0];
            }
            ids.push(document.add_node(node).unwrap());
        }
        let mut editor = Editor::new(document);
        editor.selection = ids;
        editor
    }

    #[test]
    fn a_flat_layer_looks_the_same() {
        let star = NodeKind::Star {
            points: 5,
            inner_ratio: 0.4,
        };
        for kinds in [
            vec![NodeKind::Rectangle],
            vec![star.clone()],
            vec![NodeKind::Rectangle, star, NodeKind::FULL_ELLIPSE],
        ] {
            let mut editor = editor(&kinds);
            let before = editor.scene().clone();
            assert!(editor.is_enabled(Command::Flatten));
            editor.run(Command::Flatten);
            let after = editor.scene();
            assert_eq!(after.items.len(), 1);
            assert!(looks_same(&before, after), "{kinds:?}");
            assert!(!editor.is_enabled(Command::Flatten));
        }
    }

    #[test]
    fn strokes_become_paths() {
        for has_fill in [false, true] {
            let mut editor = editor(&[NodeKind::Rectangle]);
            let id = editor.selection[0];
            assert!(!editor.is_enabled(Command::OutlineStrokes));
            let stroke = |color| Stroke::solid(Color::hex(color), 4.0);
            let mut node = editor.document.node(id).unwrap().clone();
            if !has_fill {
                node.fills.clear();
            }
            let count = if has_fill { 2 } else { 1 };
            node.strokes = (0..count).map(stroke).collect();
            node.opacity = 0.5;
            for prop in [
                Prop::Fills(node.fills),
                Prop::Strokes(node.strokes),
                Prop::Opacity(0.5),
            ] {
                editor.commit(vec![Op::Set { node: id, prop }]);
            }
            let before = editor.scene().clone();
            editor.run(Command::OutlineStrokes);
            let top = editor.document.node(editor.selection[0]).unwrap();
            assert_eq!(top.opacity, 0.5);
            let layers = editor.scene().items.iter().map(|item| item.node);
            let layers: Vec<_> = layers.map(|id| editor.document.node(id).unwrap()).collect();
            assert_eq!(layers.len(), if has_fill { 4 } else { 1 });
            assert!(layers.iter().all(|node| node.strokes.is_empty()));
            let last = layers.last().unwrap();
            assert_eq!(last.fills, [stroke(count - 1).fill]);
            if has_fill {
                assert!(looks_same(&before, editor.scene()));
            }
            editor.run(Command::Undo);
            assert_eq!(editor.scene().items, before.items);
        }
    }

    #[test]
    fn letters_become_paths_with_their_holes() {
        let mut content = TextContent::new("Gr öße");
        content.size = 40.0;
        let mut editor = editor(&[NodeKind::Text(content)]);
        // The same outlines at the same places.
        let area = |scene: &Scene| {
            let paths = scene
                .items
                .iter()
                .map(|item| item.transform * item.painted());
            let all: BezPath = paths.flatten().collect();
            (all.area(), all.bounding_box())
        };
        let before = area(editor.scene());
        editor.run(Command::ConvertText);
        let group = editor.document.node(editor.selection[0]).unwrap();
        assert_eq!(group.children.len(), 5, "one for each letter");
        let after = area(editor.scene());
        assert!((before.0 - after.0).abs() < 1e-6, "{before:?} {after:?}");
        assert!((before.1.origin() - after.1.origin()).hypot() < 1e-6);
        // The ö is an o with a hole, and two dots.
        let NodeKind::Path(outline) = &editor.document.node(group.children[2]).unwrap().kind else {
            panic!("not a path");
        };
        assert_eq!(contours(&outline.path).len(), 4);
    }

    #[test]
    fn simplifying_keeps_the_shape() {
        let mut editor = editor(&[NodeKind::Rectangle, NodeKind::FULL_ELLIPSE]);
        editor.run(Command::Flatten);
        assert!(editor.is_enabled(Command::Simplify));
        let before = editor.scene().clone();
        let simplified = editor.simplify(0.05);
        let [old, new] = simplified.points;
        assert!(new < old, "{old} to {new}");
        editor.commit(simplified.ops);
        assert!(looks_same(&before, editor.scene()));
        assert_eq!(editor.simplify(0.05).points[0], new);
    }

    #[test]
    fn a_boolean_group_becomes_a_path_and_a_frame_does_not() {
        let mut editor = editor(&[NodeKind::Rectangle, NodeKind::FULL_ELLIPSE]);
        editor.run(Command::Subtract);
        // Without the parts, which are found where they are cut away.
        let mut before = editor.scene().as_ref().clone();
        before.items.truncate(1);
        before.items[0].end = 1;
        editor.run(Command::Flatten);
        assert_eq!(editor.scene().items.len(), 1);
        assert!(looks_same(&before, editor.scene()));
        editor.run(Command::WrapInFrame);
        assert!(!editor.is_enabled(Command::Flatten));
    }
}
