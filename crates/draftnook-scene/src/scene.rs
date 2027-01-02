//! A page as a list of layers with their final places, and questions about it.

use std::collections::BTreeMap;
use std::sync::Arc;

use draftnook_doc::kurbo::{Affine, BezPath, Point, Rect, Shape, Size};
use draftnook_doc::{
    Asset, AssetId, BlendMode, Blur, Color, Effect, EffectKind, Fill, FillRule, MaskFade, MaskMode,
    NodeId, Stroke, Texture,
};
use draftnook_text::TextLayout;

use crate::ShapeKind;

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
    pub(crate) fn with_effects(&self) -> Rect {
        let mut all = self.extent;
        for effect in self.visible_effects() {
            let EffectKind::DropShadow(shadow) = &effect.kind else {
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
        self.visible_effects()
            .find_map(|effect| match &effect.kind {
                EffectKind::Texture(texture) => Some(*texture),
                _ => None,
            })
    }

    /// The strongest one. Two would look like one that is only a little stronger.
    pub fn layer_blur(&self) -> Option<Blur> {
        let blurs = self
            .visible_effects()
            .filter_map(|effect| match &effect.kind {
                EffectKind::LayerBlur(blur) if blur.blur > 0.0 => Some(*blur),
                _ => None,
            });
        blurs.max_by(|a, b| a.blur.total_cmp(&b.blur))
    }

    /// Visible mask fades that attenuate at least one axis.
    pub fn mask_fades(&self) -> impl Iterator<Item = &MaskFade> {
        self.visible_effects()
            .filter_map(|effect| match &effect.kind {
                EffectKind::MaskFade(fade) if !fade.is_empty() => Some(fade),
                _ => None,
            })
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
}

impl Scene {
    /// Move an entire subtree to the front of the page, preserving the
    /// exclusive end indices of its ancestors, descendants and later siblings.
    pub fn lift_to_front(&mut self, index: usize) {
        let end = self.items[index].end;
        let count = end - index;
        let shift = self.items.len() - end;
        for ancestor in &mut self.items[..index] {
            if ancestor.end > index {
                ancestor.end -= count;
            }
        }
        for child in &mut self.items[index..end] {
            child.end += shift;
        }
        for later in &mut self.items[end..] {
            later.end -= count;
        }
        self.items[index..].rotate_left(count);
    }

    /// Insert the final page subtree as the last child of an earlier frame.
    pub fn nest_last(&mut self, parent: usize, count: usize) {
        let start = self.items.len() - count;
        let dest = self.items[parent].end;
        for ancestor in &mut self.items[..=parent] {
            if ancestor.end > parent {
                ancestor.end += count;
            }
        }
        for later in &mut self.items[dest..start] {
            later.end += count;
        }
        for child in &mut self.items[start..] {
            child.end -= start - dest;
        }
        self.items[dest..].rotate_right(count);
    }

    /// Recompute the painted bounds of an unclipped frame after editing a child.
    pub fn refresh_frame_extent(&mut self, index: usize) {
        let frame = &self.items[index];
        let reach = SceneItem::stroke_reach(frame.kind, &frame.strokes);
        let own = frame
            .transform
            .transform_rect_bbox(frame.path.bounding_box().inflate(reach, reach));
        let extent = self
            .children(index)
            .fold(own, |all, (_, child)| all.union(child.extent));
        let frame = &mut self.items[index];
        frame.extent = extent;
        frame.extent = frame.with_effects();
    }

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
