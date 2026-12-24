//! Builds a scene from the layers of a document.

use std::collections::BTreeSet;
use std::slice;
use std::sync::Arc;

use draftnook_doc::kurbo::{Affine, BezPath, Rect, Shape};
use draftnook_doc::{
    BooleanOperation, Document, Fill, FillRule, MAX_LENGTH, Node, NodeId, NodeKind, PageId, Stroke,
};
use draftnook_text::Fonts;
use draftnook_vector::combine;

use crate::board::Part;
use crate::shapes::path;
use crate::{Scene, SceneItem, ShapeKind, TOLERANCE, board};

/// How many patterns can contain each other. Each level multiplies the work.
const MAX_PATTERN_DEPTH: usize = 4;

/// A page that does not exist gives an empty scene.
pub fn build(document: &Document, page: PageId, fonts: &Fonts) -> Scene {
    let nodes = document.page(page).map(|page| &page.children[..]);
    let builder = Builder {
        document,
        fonts,
        cut: &[],
        shows_hidden: false,
    };
    let place = (Affine::IDENTITY, nodes.unwrap_or_default());
    Scene {
        background: document.page(page).map(|page| page.background),
        ..builder.scene(&[place], &mut vec![])
    }
}

/// The shapes of all layers, even of hidden ones, as lines on nothing.
pub fn outlines(document: &Document, page: PageId, fonts: &Fonts, line: &Stroke) -> Scene {
    let nodes = document.page(page).map(|page| &page.children[..]);
    let builder = Builder {
        document,
        fonts,
        cut: &[],
        shows_hidden: true,
    };
    let mut scene = Scene::default();
    builder.add(&mut scene, nodes.unwrap_or_default(), Affine::IDENTITY);
    for item in &mut scene.items {
        let is_group = document
            .node(item.node)
            .is_some_and(|node| node.kind.is_group());
        // Shows the parts and not the result.
        item.is_combined = false;
        item.fills.clear();
        item.effects.clear();
        if is_group {
            item.path = BezPath::new();
        }
        item.strokes = if is_group { vec![] } else { vec![line.clone()] };
        item.opacity = 1.0;
        item.clip = false;
        item.mask = None;
        item.blend = None;
        // What was cut off can lie anywhere.
        item.extent = Rect::new(-MAX_LENGTH, -MAX_LENGTH, MAX_LENGTH, MAX_LENGTH);
    }
    scene
}

/// Only these layers and what is inside of them, at their places on the page. A frame is
/// cut at its border, even if it shows more on the canvas.
pub fn build_layers(document: &Document, nodes: &[NodeId], fonts: &Fonts) -> Scene {
    let builder = Builder {
        document,
        fonts,
        cut: nodes,
        shows_hidden: false,
    };
    let places = nodes.iter().filter_map(|id| {
        let parent = document.node(*id)?.parent;
        Some((document.to_page(parent), slice::from_ref(id)))
    });
    builder.scene(&places.collect::<Vec<_>>(), &mut vec![])
}

struct Builder<'a> {
    document: &'a Document,
    fonts: &'a Fonts,
    /// These frames hide what sticks out of them.
    cut: &'a [NodeId],
    shows_hidden: bool,
}

impl Builder<'_> {
    /// Each place is the transform of a parent, with layers inside of it. `sources` are
    /// the layers of the patterns that lead here.
    fn scene(&self, places: &[(Affine, &[NodeId])], sources: &mut Vec<NodeId>) -> Scene {
        let mut scene = Scene::default();
        for (parent, nodes) in places {
            self.add(&mut scene, nodes, *parent);
        }
        let fills = scene.items.iter().flat_map(|item| {
            let strokes = item.strokes.iter().map(|stroke| &stroke.fill);
            item.fills.iter().chain(strokes)
        });
        let patterns: BTreeSet<_> = fills.filter_map(Fill::pattern).collect();
        for source in patterns {
            // Moving layers or a damaged file can still create a pattern in itself.
            if sources.contains(&source) || sources.len() == MAX_PATTERN_DEPTH {
                continue;
            }
            sources.push(source);
            let pattern = self.scene(&[(Affine::IDENTITY, &[source])], sources);
            sources.pop();
            scene.patterns.insert(source, pattern);
        }
        scene
    }

    fn add(&self, scene: &mut Scene, nodes: &[NodeId], parent: Affine) {
        let Self {
            document,
            fonts,
            cut,
            shows_hidden,
        } = self;
        // What the last mask leaves visible at most.
        let mut masked: Option<Rect> = None;
        for (position, id) in nodes.iter().enumerate() {
            let node = document.node(*id);
            let Some(node) = node.filter(|node| node.visible || *shows_hidden) else {
                continue;
            };
            let inside = parent * node.transform.to_affine(node.size);
            let combined = self.combined(node);
            // A group paints nothing itself.
            let is_group = node.kind.is_group() && combined.is_none();
            let Some(node) = document.measured(*id) else {
                continue;
            };
            let transform = parent * node.transform.to_affine(node.size);
            let index = scene.items.len();
            let is_combined = combined.is_some();
            let mut parts = vec![];
            let path = if let Some(path) = combined {
                transform.inverse() * inside * path
            } else if let Some(look) = board::look(document, *id, &node, fonts) {
                parts = look.parts;
                look.path
            } else {
                path(&node)
            };
            let kind = ShapeKind::of(&node, &path);
            let reach = SceneItem::stroke_reach(kind, &node.strokes);
            let text = match &node.kind {
                NodeKind::Text(content) => Some(fonts.layout(content, node.size)),
                _ => None,
            };
            let mut painted = path.bounding_box();
            if let Some(text) = &text {
                painted = painted.union(text.bounds);
            }
            let painted = painted.inflate(reach, reach);
            let extent = transform.transform_rect_bbox(painted);
            let clip = match node.kind {
                NodeKind::Frame { clip } => clip || cut.contains(id),
                _ => false,
            };
            let mut effects = node.effects.clone();
            // A group has no shape of its own.
            effects.retain(|effect| !is_group || !effect.kind.needs_shape());
            for id in node.assets() {
                if let Some(asset) = document.asset(id) {
                    scene.assets.insert(id, asset.clone());
                }
            }
            scene.items.push(SceneItem {
                node: *id,
                part: None,
                name: node.name.clone(),
                transform,
                size: node.size,
                path,
                kind,
                fill_rule: match &node.kind {
                    NodeKind::Path(outline) => outline.fill_rule,
                    _ => FillRule::NonZero,
                },
                is_combined,
                text,
                fills: node.fills.clone(),
                strokes: node.strokes.clone(),
                effects,
                opacity: node.opacity,
                blend: node.blend,
                // Without anything after it, a mask is a normal layer. Otherwise it could not
                // be seen or exported alone.
                mask: node.mask.filter(|_| {
                    let mut others = nodes[position + 1..].iter();
                    others.any(|id| document.node(*id).is_some_and(|node| node.visible))
                }),
                clip,
                locked: node.locked,
                end: 0,
                extent,
            });
            for part in parts {
                let item = self.part(&scene.items[index], part, scene.items.len());
                scene.items.push(item);
            }
            self.add(scene, &node.children, inside);

            // Only now it is known how many items lie inside, and how far they reach.
            scene.items[index].end = scene.items.len();
            if !clip && !is_combined {
                let content = scene.children(index).map(|(_, child)| child.extent);
                let own = (!is_group).then_some(extent).into_iter();
                let all = own.chain(content).reduce(|all, child| all.union(child));
                scene.items[index].extent = all.unwrap_or(extent);
            }
            let item = &mut scene.items[index];
            item.extent = item.with_effects();
            if let Some(masked) = masked {
                item.extent = item.extent.intersect(masked);
            }
            if item.mask.is_some() {
                masked = Some(item.extent);
            }
        }
    }

    /// The item for a text inside of a layer, which is `whole`.
    fn part(&self, whole: &SceneItem, part: Part, index: usize) -> SceneItem {
        let transform = whole.transform * Affine::translate(part.area.origin().to_vec2());
        let size = part.area.size();
        let mut text = self.fonts.layout(&part.content, size);
        if let Some(shown) = &part.only {
            let is_shown = |index| shown.iter().any(|range| range.contains(&index));
            text = Arc::new(text.only(is_shown));
        }
        SceneItem {
            part: Some(part.index),
            transform,
            size,
            path: size.to_rect().to_path(TOLERANCE),
            kind: ShapeKind::Other,
            fill_rule: FillRule::NonZero,
            extent: transform.transform_rect_bbox(size.to_rect().union(text.bounds)),
            text: Some(text),
            fills: part.fills,
            strokes: vec![],
            effects: vec![],
            opacity: 1.0,
            blend: None,
            mask: None,
            // A click selects the whole layer.
            locked: true,
            end: index + 1,
            node: whole.node,
            name: whole.name.clone(),
            is_combined: whole.is_combined,
            clip: whole.clip,
        }
    }

    /// The shape of a boolean group, in its own coordinates. `None` for other layers, and if
    /// the calculation fails.
    fn combined(&self, node: &Node) -> Option<BezPath> {
        let NodeKind::Boolean { operation } = node.kind else {
            return None;
        };
        combine(operation, &self.parts(node))
    }

    fn parts(&self, group: &Node) -> Vec<(BezPath, FillRule)> {
        let parts = group.children.iter().filter_map(|id| self.shape(*id));
        parts.collect()
    }

    /// The shape of a layer in the coordinates of its parent. Moving the parent does not
    /// change it, so the result of the last time can be used again.
    fn shape(&self, id: NodeId) -> Option<(BezPath, FillRule)> {
        let node = self.document.node(id).filter(|node| node.visible)?;
        let place = node.transform.to_affine(node.size);
        if node.kind == NodeKind::Group {
            let path = combine(BooleanOperation::Union, &self.parts(node))?;
            return Some((place * path, FillRule::NonZero));
        }
        if let Some(path) = self.combined(node) {
            return Some((place * path, FillRule::NonZero));
        }
        let (path, fill_rule) = match &node.kind {
            NodeKind::Text(content) => {
                let text = self.fonts.layout(content, node.size);
                (text.path.clone(), FillRule::NonZero)
            }
            NodeKind::Path(outline) => (path(node), outline.fill_rule),
            _ => (path(node), FillRule::NonZero),
        };
        Some((place * path, fill_rule))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use draftnook_doc::kurbo::{Point, Size};
    use draftnook_doc::{Color, Node, Op, Outline, Parent, Prop};

    fn rectangle(parent: Parent, rect: (f64, f64, f64, f64)) -> Node {
        let (x, y, width, height) = rect;
        let rect = Rect::from_origin_size((x, y), (width, height));
        Node::rectangle(parent, "Rectangle", rect, Color::hex(0))
    }

    #[test]
    fn the_fill_rule_decides_about_holes() {
        for (fill_rule, is_hit) in [(FillRule::NonZero, true), (FillRule::EvenOdd, false)] {
            let mut document = Document::new();
            let page = document.add_page("Page 1");
            // The outer square is not closed, but clicks see it as it is filled.
            let path = BezPath::from_svg("M0 0H30V30H0M10 10H20V20H10Z").unwrap();
            let size = Size::new(30.0, 30.0);
            let mut node = rectangle(Parent::Page(page), (0.0, 0.0, 60.0, 60.0));
            node.kind = NodeKind::Path(Outline {
                path,
                size,
                fill_rule,
            });
            let node = document.add_node(node).unwrap();
            let scene = build(&document, page, &Fonts::new());
            let hit = |x, y| scene.hit_test(Point::new(x, y)) == Some(node);
            assert!(hit(2.0, 30.0) && hit(50.0, 30.0));
            assert_eq!(hit(30.0, 30.0), is_hit);
        }
    }

    #[test]
    fn items_go_from_back_to_front() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let rect = (0.0, 0.0, 10.0, 10.0);
        let back = document.add_node(rectangle(page, rect)).unwrap();
        let front = document.add_node(rectangle(page, rect)).unwrap();
        let inside_back = document
            .add_node(rectangle(Parent::Node(back), rect))
            .unwrap();

        let scene = build(&document, document.pages()[0].id, &Fonts::new());
        let order: Vec<_> = scene.items.iter().map(|item| item.node).collect();
        assert_eq!(order, [back, inside_back, front]);
    }

    #[test]
    fn positions_add_up() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let outer = rectangle(page, (100.0, 50.0, 80.0, 80.0));
        let outer = document.add_node(outer).unwrap();
        let inner = rectangle(Parent::Node(outer), (10.0, 5.0, 20.0, 30.0));
        document.add_node(inner).unwrap();

        let scene = build(&document, document.pages()[0].id, &Fonts::new());
        assert_eq!(scene.items[1].bounds(), Rect::new(110.0, 55.0, 130.0, 85.0));
        assert_eq!(scene.bounds(), Some(Rect::new(100.0, 50.0, 180.0, 130.0)));
    }

    #[test]
    fn outlines_show_hidden_layers_without_their_colors() {
        let mut document = Document::new();
        let page = document.add_page("Page 1");
        let rect = Rect::new(0.0, 0.0, 10.0, 10.0);
        let mut node = Node::rectangle(Parent::Page(page), "Hidden", rect, Color::hex(0));
        node.visible = false;
        document.add_node(node).unwrap();
        let line = Stroke::solid(Color::hex(0x123456), 1.0);
        let scene = outlines(&document, page, &Fonts::new(), &line);
        assert_eq!(build(&document, page, &Fonts::new()).items.len(), 0);
        assert_eq!(scene.items.len(), 1);
        assert!(scene.items[0].fills.is_empty());
        assert_eq!(scene.items[0].strokes, [line]);
    }

    #[test]
    fn bounds_include_the_rotation() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let mut node = rectangle(page, (0.0, 0.0, 100.0, 40.0));
        node.transform.rotation = 90.0;
        document.add_node(node).unwrap();

        let bounds = build(&document, document.pages()[0].id, &Fonts::new()).items[0].bounds();
        let expected = Rect::new(30.0, -30.0, 70.0, 70.0);
        assert!((bounds.x0 - expected.x0).abs() < 1e-9, "{bounds:?}");
        assert!((bounds.y1 - expected.y1).abs() < 1e-9, "{bounds:?}");
    }

    #[test]
    fn layers_of_other_pages_stay_out() {
        let mut document = Document::new();
        let first = document.add_page("Page 1");
        let second = document.add_page("Page 2");
        let node = rectangle(Parent::Page(second), (0.0, 0.0, 10.0, 10.0));
        document.add_node(node).unwrap();
        assert_eq!(build(&document, first, &Fonts::new()).items, []);
    }

    fn pattern(source: NodeId) -> Vec<Fill> {
        vec![Fill {
            paint: draftnook_doc::Paint::Pattern {
                source,
                spacing: 0.0,
                scale: 1.0,
            },
            ..Fill::solid(Color::hex(0))
        }]
    }

    #[test]
    fn a_pattern_in_itself_ends() {
        let mut document = Document::new();
        let page = document.add_page("Page 1");
        let rect = Rect::new(0.0, 0.0, 10.0, 10.0);
        let mut add = |parent| {
            let node = Node::rectangle(parent, "Rectangle", rect, Color::hex(0));
            document.add_node(node).unwrap()
        };
        let source = add(Parent::Page(page));
        let layer = add(Parent::Page(page));
        let prop = Prop::Fills(pattern(source));
        document.apply(Op::Set { node: layer, prop }).unwrap();
        assert!(document.draws(layer, source));
        assert!(!document.draws(source, layer));
        let scene = build(&document, page, &Fonts::new());
        assert_eq!(scene.patterns[&source].items.len(), 1);

        // Now the source repeats the layer that repeats the source.
        let prop = Prop::Fills(pattern(layer));
        document.apply(Op::Set { node: source, prop }).unwrap();
        assert!(document.draws(source, layer));
        let scene = build(&document, page, &Fonts::new());
        assert!(scene.patterns[&source].patterns[&layer].patterns.is_empty());

        // Without its source, a pattern is empty.
        document.apply(Op::Remove { node: source }).unwrap();
        let scene = build(&document, page, &Fonts::new());
        assert!(scene.patterns[&source].items.is_empty());
    }
}
