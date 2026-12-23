//! Scrolls the frames of a screen. The document stays as it is: only the finished scene
//! moves.

use draftnook_doc::kurbo::{Affine, Point, Size, Vec2};
use draftnook_doc::{
    Constraint, Document, NodeId, Parent, Transition, TransitionKind, WhenScrolled,
};
use draftnook_scene::{Scene, SceneItem};

use super::Sheet;

/// A frame on its way to a layer.
pub(super) struct Scrolling {
    /// The position in `Player::sheets`.
    pub(super) sheet: usize,
    pub(super) frame: NodeId,
    from: Vec2,
    to: Vec2,
    transition: Transition,
    clock: f64,
}

impl Scrolling {
    /// Lets time pass, and returns how far the frame is scrolled now.
    pub(super) fn tick(&mut self, time: f64) -> Vec2 {
        self.clock += time;
        let is_instant = self.transition.kind == TransitionKind::Instant;
        let done = match self.transition.duration {
            duration if is_instant || self.clock >= duration => 1.0,
            duration => self.transition.easing.at(self.clock / duration),
        };
        self.from + (self.to - self.from) * done
    }

    pub(super) fn is_over(&self) -> bool {
        self.clock >= self.transition.duration || self.transition.kind == TransitionKind::Instant
    }
}

impl Sheet {
    /// How far a frame can be scrolled.
    pub(super) fn limit(&self, document: &Document, frame: NodeId) -> Vec2 {
        let (Some(node), Some(item)) = (document.node(frame), self.base.item(frame)) else {
            return Vec2::ZERO;
        };
        let mut window = item.size;
        let mut content = item.size;
        if frame == self.node {
            // The device cuts the screen, so all of it can be scrolled into view.
            window = self.area.size();
        }
        let end = |padding: usize| {
            node.layout
                .as_ref()
                .map_or(0.0, |layout| layout.padding[padding])
        };
        let [horizontal, vertical] = node.scroll.axes();
        for child in node.children.iter().filter_map(|id| document.node(*id)) {
            if !child.visible || child.when_scrolled == WhenScrolled::Fixed {
                continue;
            }
            let place = child.transform.to_affine(child.size);
            let place = place.transform_rect_bbox(child.size.to_rect());
            if horizontal {
                content.width = content.width.max(place.x1 + end(1));
            }
            if vertical {
                content.height = content.height.max(place.y1 + end(2));
            }
        }
        let limit = content - window;
        Vec2::new(limit.width.max(0.0), limit.height.max(0.0))
    }

    /// Returns whether something moved.
    pub(super) fn scroll(&mut self, document: &Document, frame: NodeId, to: Vec2) -> bool {
        let limit = self.limit(document, frame);
        let to = Vec2::new(to.x.clamp(0.0, limit.x), to.y.clamp(0.0, limit.y));
        let old = self.scrolled.insert(frame, to).unwrap_or_default();
        if old != to {
            self.update(document);
        }
        old != to
    }

    /// Builds the scene again from the one that is not scrolled.
    pub(super) fn update(&mut self, document: &Document) {
        let mut scene = Scene::clone(&self.base);
        let hidden = self
            .base
            .item(self.node)
            .map_or(Size::ZERO, |item| item.size)
            - self.area.size();
        for (index, item) in self.base.items.iter().enumerate() {
            let offset = self.scrolled.get(&item.node).copied().unwrap_or_default();
            let is_screen = item.node == self.node;
            let hidden = if is_screen {
                hidden.to_vec2()
            } else {
                Vec2::ZERO
            };
            if offset == Vec2::ZERO && hidden == Vec2::ZERO {
                continue;
            }
            if is_screen {
                // The background goes along until its end is reached.
                let background = Vec2::new(offset.x.min(hidden.x), offset.y.min(hidden.y));
                shift(&mut scene.items[index], -background);
            }
            for (child, _) in self.base.children(index) {
                let by = self.child_offset(document, child, offset, hidden);
                let by = turned(item.transform, by);
                let end = self.base.items[child].end;
                scene.items[child..end]
                    .iter_mut()
                    .for_each(|item| shift(item, by));
            }
        }
        self.scene = scene.into();
    }

    /// `hidden` is how much of the screen does not fit on the device.
    fn child_offset(&self, document: &Document, child: usize, offset: Vec2, hidden: Vec2) -> Vec2 {
        let Some(node) = document.node(self.base.items[child].node) else {
            return -offset;
        };
        match node.when_scrolled {
            WhenScrolled::Moves => -offset,
            // What belongs to the lower end of the screen, like a tab bar, belongs to the
            // lower end of the device.
            WhenScrolled::Fixed => {
                let [x, y] = node.constraints;
                let is_low = self.is_in_lower_half(document, child);
                Vec2::new(
                    if x == Constraint::End { -hidden.x } else { 0.0 },
                    if is_low || y == Constraint::End {
                        -hidden.y
                    } else {
                        0.0
                    },
                )
            }
            WhenScrolled::Sticks => {
                let place = node.transform.to_affine(node.size);
                let top = place.transform_rect_bbox(node.size.to_rect()).y0;
                Vec2::new(-offset.x, -offset.y.min(top.max(0.0)))
            }
        }
    }

    /// Only for auto layouts, because constraints have no effect in them.
    fn is_in_lower_half(&self, document: &Document, child: usize) -> bool {
        let item = &self.base.items[child];
        let Some(Parent::Node(parent)) = document.node(item.node).map(|node| node.parent) else {
            return false;
        };
        let has_layout = document
            .node(parent)
            .is_some_and(|node| node.layout.is_some());
        let center = |item: &SceneItem| item.transform * (item.size / 2.0).to_vec2().to_point();
        let parent = self.base.item(parent);
        has_layout && parent.is_some_and(|parent| center(item).y > center(parent).y)
    }

    /// The innermost frame around a layer that can be scrolled, and how far it has to be
    /// scrolled until the layer is at its start.
    pub(super) fn way_to(
        &self,
        document: &Document,
        layer: NodeId,
        index: usize,
        transition: Transition,
    ) -> Option<Scrolling> {
        let target = self.base.items.iter().position(|item| item.node == layer)?;
        // A layer that starts before the target and ends after it is around it.
        let mut frames = self.base.items[..target].iter().rev();
        let frame = frames
            .find(|item| item.end > target && self.limit(document, item.node) != Vec2::ZERO)?;
        let start = self.base.items[target].transform * Point::ZERO;
        let to = (frame.transform.inverse() * start).to_vec2();
        let limit = self.limit(document, frame.node);
        Some(Scrolling {
            sheet: index,
            frame: frame.node,
            from: self.scrolled.get(&frame.node).copied().unwrap_or_default(),
            to: Vec2::new(to.x.clamp(0.0, limit.x), to.y.clamp(0.0, limit.y)),
            transition,
            clock: 0.0,
        })
    }
}

/// `by` in the coordinates of a layer, on the page.
fn turned(transform: Affine, by: Vec2) -> Vec2 {
    transform * by.to_point() - transform * Point::ZERO
}

fn shift(item: &mut SceneItem, by: Vec2) {
    item.transform = Affine::translate(by) * item.transform;
    item.extent = item.extent + by;
}

/// Layers that stay in their place lie in front of the ones that scroll below them.
pub(super) fn raise_fixed(scene: &mut Scene, document: &Document) {
    for index in 0..scene.items.len() {
        let is_fixed = |item: &SceneItem| {
            let node = document.node(item.node);
            node.is_some_and(|node| !node.when_scrolled.moves())
        };
        let children: Vec<_> = scene
            .children(index)
            .map(|(start, item)| (start, item.end, is_fixed(item)))
            .collect();
        let (Some((first, ..)), Some((_, last, _))) = (children.first(), children.last()) else {
            continue;
        };
        let (first, last) = (*first, *last);
        let (fixed, others): (Vec<_>, Vec<_>) =
            children.iter().partition(|(_, _, is_fixed)| *is_fixed);
        if fixed.is_empty() {
            continue;
        }
        let mut sorted = Vec::with_capacity(last - first);
        for (start, end, _) in others.into_iter().chain(fixed) {
            let new_start = first + sorted.len();
            sorted.extend(
                scene.items[start..end]
                    .iter()
                    .cloned()
                    .map(|item| SceneItem {
                        // Where the content of the item ends moves with it.
                        end: item.end - start + new_start,
                        ..item
                    }),
            );
        }
        scene.items.splice(first..last, sorted);
    }
}
