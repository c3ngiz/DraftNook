//! Turns a document into a scene: resolving, auto layout, constraints and hit testing.

use std::collections::{BTreeMap, BTreeSet};
use std::slice;
use std::sync::Arc;

use draftnook_doc::kurbo::{
    Affine, BezPath, Ellipse, ParamCurveNearest, PathEl, Point, Rect, Shape, Size, Vec2,
};
use draftnook_doc::{
    Asset, AssetId, BlendMode, Blur, BooleanOperation, Color, Document, Effect, EffectKind, Fill,
    FillRule, LineEnd, MAX_LENGTH, MaskMode, Node, NodeId, NodeKind, PageId, Stroke, Texture,
    kurbo,
};
use draftnook_text::{Fonts, TextLayout};
use draftnook_vector::{closed, combine};

mod between;
mod board;
mod code;
mod connector;
mod grid;
mod layout;
mod stroke;
mod table;
mod text;

use board::Part;

pub use between::between;
pub use board::board_size;
pub use grid::{GridPlaces, grid_places};
pub use layout::laid_out;
pub use stroke::{Corners, ShapeKind, StrokePart, StrokeShape};
pub use text::fitted;

/// How far curves may differ from the exact shape. At the largest zoom of 6400% this is
/// a sixteenth of a pixel.
const TOLERANCE: f64 = 0.001;

/// How many patterns can contain each other. Each level multiplies the work.
const MAX_PATTERN_DEPTH: usize = 4;

/// A page as a flat list with final positions, from back to front. A layer comes right
/// before everything inside it. Drawing, export and hit testing all read this list, so
/// they cannot disagree.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Scene {
    /// The color of the page. Only `render_page` draws it.
    pub background: Option<Color>,
    pub items: Vec<SceneItem>,
    /// The images that the items use.
    pub assets: BTreeMap<AssetId, Asset>,
    /// The layers that patterns repeat, each in its own scene.
    pub patterns: BTreeMap<NodeId, Scene>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SceneItem {
    pub node: NodeId,
    /// Set for a text inside of a board layer: its place in `NodeKind::texts`. The layer
    /// itself is the item before.
    pub part: Option<usize>,
    pub name: String,
    /// Converts a point of the layer, where (0, 0) is its top left corner, into a point
    /// of the page.
    pub transform: Affine,
    pub size: Size,
    /// The shape of the layer. For text, this is its box.
    pub path: BezPath,
    pub fill_rule: FillRule,
    /// The path already contains the shapes of the layers inside, so they are not drawn.
    pub is_combined: bool,
    pub kind: ShapeKind,
    pub text: Option<Arc<TextLayout>>,
    pub fills: Vec<Fill>,
    pub strokes: Vec<Stroke>,
    pub effects: Vec<Effect>,
    /// Belongs to the layer together with everything inside it.
    pub opacity: f64,
    /// `None` draws everything inside directly on what is behind it.
    pub blend: Option<BlendMode>,
    /// The layer is not drawn, but hides parts of the items after it in the same parent.
    pub mask: Option<MaskMode>,
    /// Hides everything inside this layer that is outside of its path.
    pub clip: bool,
    /// Clicks on the canvas ignore this layer and everything inside it.
    pub locked: bool,
    /// The items from the next one up to this index lie inside this layer.
    pub end: usize,
    /// Everything that the layer and its content can cover on the page.
    pub extent: Rect,
}

impl SceneItem {
    pub fn visible_effects(&self) -> impl Iterator<Item = &Effect> {
        self.effects.iter().filter(|effect| effect.visible)
    }

    /// The extent together with what its effects add.
    fn with_effects(&self) -> Rect {
        let mut all = self.extent;
        for effect in self.visible_effects() {
            let EffectKind::DropShadow(shadow) = effect.kind else {
                continue;
            };
            let offset = self.transform * shadow.offset.to_point();
            let offset = offset - self.transform.translation().to_point();
            let reach = shadow.reach().max(0.0);
            all = all.union(self.extent.inflate(reach, reach) + offset);
        }
        let blur = self.layer_blur().map_or(0.0, |blur| blur.reach());
        let reach = blur + self.texture().map_or(0.0, |texture| texture.depth);
        all.inflate(reach, reach)
    }

    pub fn texture(&self) -> Option<Texture> {
        self.visible_effects().find_map(|effect| match effect.kind {
            EffectKind::Texture(texture) => Some(texture),
            _ => None,
        })
    }

    /// The strongest one. Two would look like one that is only a little stronger.
    pub fn layer_blur(&self) -> Option<Blur> {
        let blurs = self
            .visible_effects()
            .filter_map(|effect| match effect.kind {
                EffectKind::LayerBlur(blur) if blur.blur > 0.0 => Some(blur),
                _ => None,
            });
        blurs.max_by(|a, b| a.blur.total_cmp(&b.blur))
    }

    /// The smallest upright rectangle around the item, in page coordinates.
    pub fn bounds(&self) -> Rect {
        self.transform.transform_rect_bbox(self.size.to_rect())
    }

    /// What fills and strokes are painted on.
    pub fn painted(&self) -> &BezPath {
        self.text.as_ref().map_or(&self.path, |text| &text.path)
    }

    /// Whether clipping changes nothing, because the content does not reach the edge.
    /// `area` is in page coordinates.
    pub fn surrounds(&self, area: Rect) -> bool {
        let to_layer = self.transform.inverse();
        let corners = [
            (area.x0, area.y0),
            (area.x1, area.y0),
            (area.x1, area.y1),
            (area.x0, area.y1),
        ];
        // The path of a layer has no dents, so it contains everything between points
        // that it contains. The tiny change of size forgives rounding errors.
        let center = area.center();
        corners.into_iter().all(|corner| {
            let corner = center + (Point::from(corner) - center) * (1.0 - 1e-9);
            self.path.contains(to_layer * corner)
        })
    }

    /// Whether the box of the layer and this rectangle on the page overlap.
    pub fn touches(&self, area: Rect) -> bool {
        // Two rectangles are apart if one of them lies beside a side of the other. So it
        // is enough to look at both, once upright on the page and once in the layer.
        let in_layer = self.transform.inverse().transform_rect_bbox(area);
        self.bounds().overlaps(area) && self.size.to_rect().overlaps(in_layer)
    }

    /// `point` is in the coordinates of the layer.
    fn is_inside(&self, point: Point) -> bool {
        if !self.path.bounding_box().contains(point) {
            return false;
        }
        let winding = closed(&self.path).winding(point);
        match self.fill_rule {
            FillRule::NonZero => winding != 0,
            FillRule::EvenOdd => winding % 2 != 0,
        }
    }

    /// Moving the point into the layer is easier than rotating the shape.
    /// `reach` is how far beside a line the pointer still finds it.
    fn contains(&self, page: Point, reach: f64) -> bool {
        let point = self.transform.inverse() * page;
        let is_line = self.kind == ShapeKind::Open && self.fills.is_empty();
        if !is_line && self.is_inside(point) {
            return true;
        }
        let strokes = self.strokes.iter();
        let beside = strokes
            .map(|stroke| self.kind.outwards(stroke))
            .fold(0.0, f64::max);
        let reach = if is_line { reach.max(beside) } else { beside };
        // Finding the closest point is slow, so only do it where it can succeed.
        reach > 0.0
            && self
                .path
                .bounding_box()
                .inflate(reach, reach)
                .contains(point)
            && self
                .path
                .segments()
                .any(|segment| segment.nearest(point, TOLERANCE).distance_sq <= reach * reach)
    }
}

impl Scene {
    /// The smallest rectangle around everything, or `None` for an empty page.
    pub fn bounds(&self) -> Option<Rect> {
        self.top_items()
            .map(|(_, item)| item.extent)
            .reduce(|all, item| all.union(item))
    }

    /// The items directly on the page.
    pub fn top_items(&self) -> Siblings<'_> {
        Siblings {
            scene: self,
            next: 0,
            end: self.items.len(),
        }
    }

    /// The items directly inside the item with this index.
    pub fn children(&self, index: usize) -> Siblings<'_> {
        Siblings {
            scene: self,
            next: index + 1,
            end: self.items.get(index).map_or(0, |item| item.end),
        }
    }

    pub fn item(&self, node: NodeId) -> Option<&SceneItem> {
        self.items.iter().find(|item| item.node == node)
    }

    /// The layer in front at this point of the page. Only its shape counts, so the
    /// corners cut off by rounding are not part of it.
    pub fn hit_test(&self, page: Point) -> Option<NodeId> {
        self.hit_path(page, 0.0, &[]).last().copied()
    }

    /// All layers around the one that `hit_test` finds, from the outermost to itself.
    /// `reach` makes thin lines easier to find, in units of the page.
    /// Layers in `ignored` and everything inside them do not count.
    pub fn hit_path(&self, page: Point, reach: f64, ignored: &[NodeId]) -> Vec<NodeId> {
        let mut found = vec![];
        self.hit(
            self.top_items(),
            page,
            reach,
            ignored,
            &mut vec![],
            &mut found,
        );
        found
    }

    /// Whether the layer or anything inside it is at this point.
    fn covers(&self, index: usize, page: Point) -> bool {
        let item = &self.items[index];
        let inside = item.contains(page, 0.0);
        let mut children = self.children(index);
        inside || (!item.clip && children.any(|(index, _)| self.covers(index, page)))
    }

    /// Later items are in front, so the last hit wins.
    fn hit(
        &self,
        items: Siblings,
        page: Point,
        reach: f64,
        ignored: &[NodeId],
        parents: &mut Vec<NodeId>,
        found: &mut Vec<NodeId>,
    ) {
        for (index, item) in items {
            // Nothing after it is visible here.
            if item.mask.is_some() && !self.covers(index, page) {
                break;
            }
            if item.locked || ignored.contains(&item.node) {
                continue;
            }
            parents.push(item.node);
            let inside = item.contains(page, reach);
            if inside {
                found.clone_from(parents);
            }
            if inside || !item.clip {
                self.hit(self.children(index), page, reach, ignored, parents, found);
            }
            parents.pop();
        }
    }
}

/// Steps from one item to the next in the same parent, with their indexes.
#[derive(Clone)]
pub struct Siblings<'a> {
    scene: &'a Scene,
    next: usize,
    end: usize,
}

impl<'a> Iterator for Siblings<'a> {
    type Item = (usize, &'a SceneItem);

    fn next(&mut self) -> Option<Self::Item> {
        if self.next >= self.end {
            return None;
        }
        let index = self.next;
        let item = &self.scene.items[index];
        self.next = item.end;
        Some((index, item))
    }
}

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

fn path(node: &Node) -> BezPath {
    let rect = node.size.to_rect();
    match &node.kind {
        NodeKind::Ellipse {
            start,
            sweep,
            inner_radius,
        } => ellipse(
            node.size,
            start.to_radians(),
            sweep.to_radians(),
            *inner_radius,
        ),
        NodeKind::Polygon { points } => star(node.size, *points, None),
        NodeKind::Star {
            points,
            inner_ratio,
        } => star(node.size, *points, Some(*inner_ratio)),
        NodeKind::Line { start, end } => line(node, *start, *end),
        // Clicks between the layers of a group do not hit it.
        // The shape of a boolean group is calculated elsewhere, if that is possible.
        NodeKind::Group | NodeKind::Boolean { .. } => BezPath::new(),
        NodeKind::Path(outline) => outline.stretched(node.size),
        // The component of an instance is missing here. With a shape, the instance can still
        // be found and removed. For the board, see `board::look`.
        NodeKind::Instance(_) | NodeKind::Text(_) | NodeKind::Board(_) => rect.to_path(TOLERANCE),
        NodeKind::Frame { .. } | NodeKind::Section | NodeKind::Rectangle
            if node.corner_radii == [0.0; 4] =>
        {
            rect.to_path(TOLERANCE)
        }
        NodeKind::Frame { .. } | NodeKind::Section | NodeKind::Rectangle => {
            Corners::of(node).path(rect)
        }
    }
}

fn widest(strokes: &[Stroke]) -> f64 {
    let widths = strokes.iter().map(|stroke| stroke.width);
    widths.fold(0.0, f64::max)
}

fn line(node: &Node, start: LineEnd, end: LineEnd) -> BezPath {
    let length = node.size.width;
    let head = 4.0 * widest(&node.strokes);
    let mut path = BezPath::new();
    path.move_to((0.0, 0.0));
    path.line_to((length, 0.0));
    // `back` leads from the tip back along the line.
    for (kind, tip, back) in [(start, 0.0, head), (end, length, -head)] {
        if kind == LineEnd::Arrow {
            path.move_to((tip + back, -head));
            path.line_to((tip, 0.0));
            path.line_to((tip + back, head));
        }
    }
    path
}

/// Without an inner ratio, this is a polygon.
fn star(size: Size, points: u32, inner_ratio: Option<f64>) -> BezPath {
    let center = size.to_rect().center();
    let step = std::f64::consts::TAU / f64::from(points);
    let corner = |angle: f64, ratio: f64| {
        // An angle of 0 is at the top.
        let direction = Vec2::new(angle.sin() * size.width, -angle.cos() * size.height);
        center + direction / 2.0 * ratio
    };
    let mut path = BezPath::new();
    path.move_to(corner(0.0, 1.0));
    for index in 0..points {
        let angle = f64::from(index) * step;
        if index > 0 {
            path.line_to(corner(angle, 1.0));
        }
        if let Some(ratio) = inner_ratio {
            path.line_to(corner(angle + step / 2.0, ratio));
        }
    }
    path.close_path();
    path
}

fn ellipse(size: Size, start: f64, sweep: f64, inner_radius: f64) -> BezPath {
    let center = size.to_rect().center();
    let radii = size.to_vec2() / 2.0;
    let full = sweep.abs() >= std::f64::consts::TAU;
    if full && inner_radius == 0.0 {
        return Ellipse::new(center, radii, 0.0).to_path(TOLERANCE);
    }
    let outer = kurbo::Arc::new(center, radii, start, sweep, 0.0);
    // The inner edge runs backwards. That is what makes it a hole.
    let inner = kurbo::Arc::new(center, radii * inner_radius, start + sweep, -sweep, 0.0);
    let inner = inner.to_path(TOLERANCE);
    let mut path = outer.to_path(TOLERANCE);
    if full {
        path.close_path();
        path.extend(inner.elements().iter().copied());
    } else if inner_radius == 0.0 {
        path.line_to(center);
    } else {
        // One outline that goes there on the outside and comes back on the inside.
        let mut elements = inner.elements().iter().copied();
        if let Some(PathEl::MoveTo(start)) = elements.next() {
            path.line_to(start);
        }
        path.extend(elements);
    }
    path.close_path();
    path
}

#[cfg(test)]
mod tests {
    use super::*;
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
    fn hit_test_finds_the_front_layer_by_its_exact_shape() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let back = rectangle(page, (0.0, 0.0, 100.0, 100.0));
        let back = document.add_node(back).unwrap();
        let mut round = rectangle(page, (50.0, 50.0, 100.0, 100.0));
        round.corner_radii = [20.0, 0.0, 0.0, 0.0];
        let round = document.add_node(round).unwrap();
        // Turned by 45 degrees, the corners reach 70.7 from the center at (300, 50).
        let mut turned = rectangle(page, (250.0, 0.0, 100.0, 100.0));
        turned.transform.rotation = 45.0;
        let turned = document.add_node(turned).unwrap();

        let scene = build(&document, document.pages()[0].id, &Fonts::new());
        for (point, expected) in [
            ((10.0, 10.0), Some(back)),
            ((75.0, 75.0), Some(round)),
            // In the corner that the rounding cuts off, the back layer is visible.
            ((52.0, 52.0), Some(back)),
            ((148.0, 52.0), Some(round)),
            ((150.5, 100.0), None),
            ((300.0, -19.0), Some(turned)),
            ((300.0, -22.0), None),
            ((252.0, 2.0), None),
        ] {
            assert_eq!(scene.hit_test(point.into()), expected, "{point:?}");
        }
    }

    #[test]
    fn frames_hide_what_sticks_out() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let rect = Rect::new(0.0, 0.0, 100.0, 100.0);
        let frame = document.add_node(Node::frame(page, "Frame", rect)).unwrap();
        let inside = rectangle(Parent::Node(frame), (80.0, 80.0, 100.0, 20.0));
        let inside = document.add_node(inside).unwrap();
        let open = Node {
            kind: NodeKind::Frame { clip: false },
            ..Node::frame(page, "Open", Rect::new(0.0, 200.0, 100.0, 300.0))
        };
        let open = document.add_node(open).unwrap();
        let sticking = rectangle(Parent::Node(open), (80.0, 80.0, 100.0, 20.0));
        let sticking = document.add_node(sticking).unwrap();

        let scene = build(&document, document.pages()[0].id, &Fonts::new());
        assert_eq!(scene.hit_test((90.0, 90.0).into()), Some(inside));
        assert_eq!(
            scene.hit_path((90.0, 90.0).into(), 0.0, &[]),
            [frame, inside]
        );
        assert_eq!(scene.hit_path((90.0, 90.0).into(), 0.0, &[inside]), [frame]);
        assert_eq!(scene.hit_test((150.0, 90.0).into()), None);
        assert_eq!(scene.hit_test((150.0, 290.0).into()), Some(sticking));
        assert_eq!(scene.bounds(), Some(Rect::new(0.0, 0.0, 180.0, 300.0)));
        let ends: Vec<_> = scene.items.iter().map(|item| item.end).collect();
        assert_eq!(ends, [2, 2, 4, 4]);
        assert!(!scene.items[0].surrounds(Rect::new(80.0, 80.0, 180.0, 100.0)));
        assert!(scene.items[0].surrounds(rect));
    }

    #[test]
    fn hidden_and_locked_include_the_content() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let rect = Rect::new(0.0, 0.0, 100.0, 100.0);
        let frame = document.add_node(Node::frame(page, "Frame", rect)).unwrap();
        let inside = rectangle(Parent::Node(frame), (0.0, 0.0, 50.0, 50.0));
        document.add_node(inside).unwrap();
        let mut set = |prop| {
            document.apply(Op::Set { node: frame, prop }).unwrap();
            build(&document, document.pages()[0].id, &Fonts::new())
        };
        let locked = set(Prop::Locked(true));
        assert_eq!(locked.items.len(), 2);
        assert_eq!(locked.hit_test((10.0, 10.0).into()), None);
        assert_eq!(set(Prop::Visible(false)).items, []);
    }

    #[test]
    fn lines_are_found_within_reach() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let rect = Rect::new(0.0, 50.0, 100.0, 50.0);
        let kind = NodeKind::Line {
            start: LineEnd::Plain,
            end: LineEnd::Plain,
        };
        let mut line = Node::new(page, "Line", rect, kind);
        line.strokes = vec![Stroke::solid(Color::hex(0), 2.0)];
        document.add_node(line).unwrap();
        let scene = build(&document, document.pages()[0].id, &Fonts::new());
        let hit = |y, reach| !scene.hit_path((50.0, y).into(), reach, &[]).is_empty();
        // 4 pixels on the screen are 8 units at 50% and 1 unit at 400%.
        assert!(hit(57.0, 8.0) && !hit(59.0, 8.0));
        assert!(hit(50.9, 1.0) && !hit(51.1, 1.0));
        assert!(hit(50.9, 0.1), "the stroke itself always counts");
    }

    #[test]
    fn ellipses_can_be_pies_and_rings() {
        let hits = |start, sweep, inner_radius| {
            let path = ellipse(Size::new(100.0, 100.0), start, sweep, inner_radius);
            // Top left and bottom right of the center, and almost the center itself.
            [(30.0, 30.0), (70.0, 70.0), (49.9, 49.9)].map(|point| path.contains(point.into()))
        };
        let full = std::f64::consts::TAU;
        assert_eq!(hits(0.0, full, 0.0), [true, true, true]);
        assert_eq!(hits(0.0, full, 0.5), [true, true, false]);
        // A quarter from the right to the bottom.
        assert_eq!(hits(0.0, full / 4.0, 0.0), [false, true, false]);
        assert_eq!(hits(0.0, full / 4.0, 0.6), [false, false, false]);
        assert_eq!(hits(0.0, full / 4.0, 0.5), [false, true, false]);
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
}

#[cfg(test)]
mod pattern_tests {
    use super::*;
    use draftnook_doc::{Color, Op, Parent, Prop};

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
