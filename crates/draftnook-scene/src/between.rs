//! A scene on the way from one to another one, for Smart Animate.
//!
//! Layers with the same name at the same place in the tree belong together. They move and
//! change, and all others fade. The layout is finished by now, so no step calculates it again.

use draftnook_doc::kurbo::{Affine, BezPath, PathEl, Point, Rect, RoundedRectRadii, Size, Vec2};
use draftnook_doc::{Color, Effect, EffectKind, FadeStop, Fill, GradientStop, Paint, Stroke};

use crate::{Corners, Scene, SceneItem, ShapeKind};

/// Something with a middle.
trait Blend: Sized {
    /// From `self` at 0 to `to` at 1. A spring can go a little further.
    fn blend(&self, to: &Self, done: f64) -> Self;
}

impl Blend for f64 {
    fn blend(&self, to: &Self, done: f64) -> Self {
        self + (to - self) * done
    }
}

impl Blend for Point {
    fn blend(&self, to: &Self, done: f64) -> Self {
        self.lerp(*to, done)
    }
}

impl Blend for Size {
    fn blend(&self, to: &Self, done: f64) -> Self {
        // A spring cannot make anything smaller than nothing.
        let side = |from: f64, to: f64| from.blend(&to, done).max(0.0);
        Self::new(side(self.width, to.width), side(self.height, to.height))
    }
}

impl Blend for Color {
    fn blend(&self, to: &Self, done: f64) -> Self {
        let part = |from: f32, to: f32| {
            let part = f64::from(from).blend(&to.into(), done);
            part.clamp(0.0, 1.0) as f32
        };
        Self::new([
            part(self.red, to.red),
            part(self.green, to.green),
            part(self.blue, to.blue),
            part(self.alpha, to.alpha),
        ])
    }
}

/// `done` is how much of the way is done. The scenes have one screen each, and `shift` leads
/// from a point of the old one to the same point of the new one.
pub fn between(old: &Scene, new: &Scene, shift: Vec2, done: f64) -> Scene {
    let mut moved = old.clone();
    for item in &mut moved.items {
        item.transform = Affine::translate(shift) * item.transform;
        item.extent = item.extent + shift;
    }
    let mut result = Scene {
        items: vec![],
        ..new.clone()
    };
    result.assets.extend(old.assets.clone());
    result.patterns.extend(old.patterns.clone());
    if !moved.items.is_empty() && !new.items.is_empty() {
        both(&moved, 0, new, 0, done, &mut result.items);
    }
    result
}

/// Adds a layer that is in both scenes, with everything inside of it.
fn both(
    old: &Scene,
    old_index: usize,
    new: &Scene,
    new_index: usize,
    done: f64,
    result: &mut Vec<SceneItem>,
) {
    let [from, to] = [&old.items[old_index], &new.items[new_index]];
    let is_leaf = |item: &SceneItem, index| item.end == index + 1;
    let is_simple = is_leaf(from, old_index) && is_leaf(to, new_index);
    let Some(item) = item(from, to, done, is_simple) else {
        // Both fade at the place where one layer would be.
        for (one, share) in [(from, 1.0 - done), (to, done)] {
            let mut item = one.clone();
            item.transform = transform(from, to, one.size, done);
            item.extent = extent(from, to, done);
            item.opacity *= share.clamp(0.0, 1.0);
            item.end = result.len() + 1;
            result.push(item);
        }
        return;
    };
    let start = result.len();
    result.push(item);

    let old_children: Vec<_> = old.children(old_index).map(|(index, _)| index).collect();
    let mut open = old_children.clone();
    let pairs = new.children(new_index).map(|(index, _)| {
        let layer = &new.items[index];
        let belongs = |old_index: &usize| {
            let old = &old.items[*old_index];
            old.name == layer.name && old.text.is_some() == layer.text.is_some()
        };
        let partner = open.iter().position(belongs);
        (index, partner.map(|partner| open.remove(partner)))
    });
    let pairs: Vec<_> = pairs.collect();
    // What disappears stays right in front of the layer that was behind it.
    let gone_after = |behind: Option<usize>, result: &mut Vec<SceneItem>| {
        let first = behind.map_or(0, |behind| {
            let place = old_children.iter().position(|index| *index == behind);
            place.map_or(0, |place| place + 1)
        });
        for index in &old_children[first..] {
            if !open.contains(index) {
                break;
            }
            alone(old, *index, 1.0 - done, result);
        }
    };
    gone_after(None, result);
    for (index, partner) in pairs {
        match partner {
            Some(partner) => {
                both(old, partner, new, index, done, result);
                gone_after(Some(partner), result);
            }
            None => alone(new, index, done, result),
        }
    }
    result[start].end = result.len();
}

/// Adds a layer that is only in one of the scenes, with everything inside of it.
fn alone(scene: &Scene, index: usize, opacity: f64, result: &mut Vec<SceneItem>) {
    let start = result.len();
    let end = scene.items[index].end;
    result.extend(scene.items[index..end].iter().cloned().map(|mut item| {
        item.end = item.end - index + start;
        item
    }));
    result[start].opacity *= opacity.clamp(0.0, 1.0);
}

/// `None` if there is nothing in the middle. That is only allowed for `is_simple` layers.
fn item(from: &SceneItem, to: &SceneItem, done: f64, is_simple: bool) -> Option<SceneItem> {
    let size = from.size.blend(&to.size, done);
    let mut kind = to.kind;
    let mut text = to.text.clone();
    let path = match (from.kind, to.kind) {
        _ if from.text.is_some() || to.text.is_some() => {
            let same = from.text.as_ref().zip(to.text.as_ref());
            let same = same.filter(|(from, to)| from.path == to.path && from.colored == to.colored);
            text = Some(same?.1.clone());
            to.path.clone()
        }
        (ShapeKind::Rectangle(from), ShapeKind::Rectangle(to)) => {
            let corners = from.blend(&to, done);
            kind = ShapeKind::Rectangle(corners);
            corners.path(size.to_rect())
        }
        _ => match paths(&from.path, &to.path, done) {
            Some(path) => path,
            None if is_simple => return None,
            None => to.path.clone(),
        },
    };
    Some(SceneItem {
        transform: transform(from, to, size, done),
        size,
        path,
        kind,
        text,
        fills: fills(&from.fills, &to.fills, done),
        strokes: strokes(&from.strokes, &to.strokes, done),
        effects: effects(&from.effects, &to.effects, done),
        opacity: from.opacity.blend(&to.opacity, done).clamp(0.0, 1.0),
        extent: extent(from, to, done),
        ..to.clone()
    })
}

/// The center moves in a straight line, and the layer turns around it the short way.
fn transform(from: &SceneItem, to: &SceneItem, size: Size, done: f64) -> Affine {
    let center = |item: &SceneItem| item.transform * (item.size / 2.0).to_vec2().to_point();
    let center = center(from).blend(&center(to), done);
    let [a, b] = [from, to].map(|item| item.transform);
    let linear = if a.determinant().signum() == b.determinant().signum() {
        let turned = b * a.inverse();
        let [cos, sin, ..] = turned.as_coeffs();
        let angle = Vec2::new(cos, sin).atan2();
        let [a, b, c, d, ..] = a.as_coeffs();
        Affine::rotate(angle * done) * Affine::new([a, b, c, d, 0.0, 0.0])
    } else {
        // Through a flat line, like a card that is turned around.
        let [a, b] = [a.as_coeffs(), b.as_coeffs()];
        let part = |index: usize| a[index].blend(&b[index], done);
        Affine::new([part(0), part(1), part(2), part(3), 0.0, 0.0])
    };
    Affine::translate(center.to_vec2()) * linear * Affine::translate(-(size / 2.0).to_vec2())
}

fn extent(from: &SceneItem, to: &SceneItem, done: f64) -> Rect {
    let [a, b] = [from.extent, to.extent];
    let start = a.origin().blend(&b.origin(), done);
    let end = Point::new(a.x1, a.y1).blend(&Point::new(b.x1, b.y1), done);
    a.union(b).union(Rect::from_points(start, end))
}

/// `None` if the lists do not fit together.
fn pairs<T>(from: &[T], to: &[T], blend: impl Fn(&T, &T) -> Option<T>) -> Option<Vec<T>> {
    if from.len() != to.len() {
        return None;
    }
    let pairs = from.iter().zip(to);
    pairs.map(|(from, to)| blend(from, to)).collect()
}

/// Only for paths that are made of the same parts.
fn paths(from: &BezPath, to: &BezPath, done: f64) -> Option<BezPath> {
    let elements = pairs(from.elements(), to.elements(), |from, to| {
        Some(match (from, to) {
            (PathEl::MoveTo(a), PathEl::MoveTo(b)) => PathEl::MoveTo(a.blend(b, done)),
            (PathEl::LineTo(a), PathEl::LineTo(b)) => PathEl::LineTo(a.blend(b, done)),
            (PathEl::QuadTo(a, b), PathEl::QuadTo(c, d)) => {
                PathEl::QuadTo(a.blend(c, done), b.blend(d, done))
            }
            (PathEl::CurveTo(a, b, c), PathEl::CurveTo(d, e, f)) => {
                PathEl::CurveTo(a.blend(d, done), b.blend(e, done), c.blend(f, done))
            }
            (PathEl::ClosePath, PathEl::ClosePath) => PathEl::ClosePath,
            _ => return None,
        })
    });
    elements.map(BezPath::from_vec)
}

impl Blend for Corners {
    fn blend(&self, to: &Self, done: f64) -> Self {
        let [a, b] = [self.radii, to.radii];
        let radius = |from: f64, to: f64| from.blend(&to, done).max(0.0);
        Self {
            radii: RoundedRectRadii::new(
                radius(a.top_left, b.top_left),
                radius(a.top_right, b.top_right),
                radius(a.bottom_right, b.bottom_right),
                radius(a.bottom_left, b.bottom_left),
            ),
            smoothing: self.smoothing.blend(&to.smoothing, done).clamp(0.0, 1.0),
        }
    }
}

/// `None` if there is no paint in the middle.
fn fill(from: &Fill, to: &Fill, done: f64) -> Option<Fill> {
    if from.visible != to.visible || from.blend != to.blend {
        return None;
    }
    let paint = match (&from.paint, &to.paint) {
        (Paint::Solid(from), Paint::Solid(to)) => Paint::Solid(from.blend(to, done)),
        (Paint::Gradient(from), Paint::Gradient(to))
            if from.kind == to.kind && from.stops.len() == to.stops.len() =>
        {
            let mut gradient = to.clone();
            let stops = from.stops.iter().zip(&to.stops);
            let stops = stops.map(|(from, to)| GradientStop {
                offset: from.offset.blend(&to.offset, done).clamp(0.0, 1.0),
                color: from.color.blend(&to.color, done),
            });
            gradient.stops = stops.collect();
            let [from, to] = [from.transform.as_coeffs(), to.transform.as_coeffs()];
            let coeffs = std::array::from_fn(|index| from[index].blend(&to[index], done));
            gradient.transform = Affine::new(coeffs);
            Paint::Gradient(gradient)
        }
        (from, to) if from == to => to.clone(),
        _ => return None,
    };
    Some(Fill {
        paint,
        opacity: from.opacity.blend(&to.opacity, done).clamp(0.0, 1.0),
        ..to.clone()
    })
}

/// Lists that do not fit together fade.
fn fills(from: &[Fill], to: &[Fill], done: f64) -> Vec<Fill> {
    pairs(from, to, |from, to| fill(from, to, done))
        .unwrap_or_else(|| faded(from, to, done, |fill| fill))
}

fn strokes(from: &[Stroke], to: &[Stroke], done: f64) -> Vec<Stroke> {
    let blended = pairs(from, to, |from, to| {
        let width = from.width.blend(&to.width, done).max(0.0);
        let fill = fill(&from.fill, &to.fill, done)?;
        // Everything else has to be the same.
        let same = Stroke {
            fill: to.fill.clone(),
            width: to.width,
            ..from.clone()
        };
        (same == *to).then_some(Stroke {
            fill,
            width,
            ..same
        })
    });
    blended.unwrap_or_else(|| faded(from, to, done, |stroke| &mut stroke.fill))
}

fn faded<T: Clone>(from: &[T], to: &[T], done: f64, fill: fn(&mut T) -> &mut Fill) -> Vec<T> {
    let with = |list: &[T], share: f64| {
        let mut list = list.to_vec();
        for entry in &mut list {
            fill(entry).opacity *= share.clamp(0.0, 1.0);
        }
        list
    };
    let mut all = with(from, 1.0 - done);
    all.extend(with(to, done));
    all
}

/// Shadows and mask fades change smoothly; other effects jump in the middle.
fn effects(from: &[Effect], to: &[Effect], done: f64) -> Vec<Effect> {
    let blend_stops = |a: &[FadeStop], b: &[FadeStop]| -> Option<Vec<FadeStop>> {
        pairs(a, b, |from, to| {
            Some(FadeStop {
                offset: from.offset.blend(&to.offset, done).clamp(0.0, 1.0),
                alpha: from.alpha.blend(&to.alpha, done).clamp(0.0, 1.0),
            })
        })
    };
    let blended = pairs(from, to, |from, to| {
        let mut effect = to.clone();
        match (&from.kind, &mut effect.kind) {
            (EffectKind::DropShadow(from), EffectKind::DropShadow(to))
            | (EffectKind::InnerShadow(from), EffectKind::InnerShadow(to)) => {
                to.offset = from.offset.lerp(to.offset, done);
                to.blur = from.blur.blend(&to.blur, done).max(0.0);
                to.spread = from.spread.blend(&to.spread, done);
                to.color = from.color.blend(&to.color, done);
            }
            (EffectKind::MaskFade(from), EffectKind::MaskFade(to)) => {
                to.x = blend_stops(&from.x, &to.x)?;
                to.y = blend_stops(&from.y, &to.y)?;
            }
            (from, to) if from == to => {}
            _ => return None,
        }
        (from.visible == to.visible).then_some(effect)
    });
    blended.unwrap_or_else(|| match done < 0.5 {
        true => from.to_vec(),
        false => to.to_vec(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build_layers;
    use draftnook_doc::kurbo::Shape;
    use draftnook_doc::{Document, Node, NodeId, Parent, TextContent};
    use draftnook_text::Fonts;

    /// Two screens, 500 apart. A card moves, grows, turns and gets another color, "Gone" and
    /// "New" are only on one of them, and there are two dots with the same name.
    fn example() -> (Document, [NodeId; 2]) {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let rect = Rect::new(0.0, 0.0, 100.0, 200.0);
        let screens = [0.0, 500.0].map(|x| {
            let screen = Node::frame(page, "Screen", rect + Vec2::new(x, 0.0));
            document.add_node(screen).unwrap()
        });
        let add = |screen: usize, name: &str, rect: [f64; 4], color| {
            let [x0, y0, x1, y1] = rect;
            let parent = Parent::Node(screens[screen]);
            let mut node = Node::frame(parent, name, Rect::new(x0, y0, x1, y1));
            node.fills = vec![Fill::solid(Color::hex(color))];
            node
        };
        let mut turned = add(1, "Card", [10.0, 100.0, 90.0, 120.0], 0xFFFFFF);
        turned.transform.rotation = 90.0;
        turned.corner_radii = [8.0; 4];
        let nodes = [
            add(0, "Gone", [0.0, 0.0, 10.0, 10.0], 0),
            add(0, "Card", [10.0, 20.0, 50.0, 60.0], 0),
            add(0, "Dot", [0.0, 180.0, 10.0, 190.0], 0),
            add(0, "Dot", [20.0, 180.0, 30.0, 190.0], 0),
            add(1, "New", [0.0, 0.0, 10.0, 10.0], 0),
            turned,
            add(1, "Dot", [40.0, 180.0, 50.0, 190.0], 0),
            add(1, "Dot", [80.0, 180.0, 90.0, 190.0], 0),
        ];
        for node in nodes {
            document.add_node(node).unwrap();
        }
        (document, screens)
    }

    fn scenes(document: &Document, screens: [NodeId; 2]) -> [Scene; 2] {
        let fonts = Fonts::default();
        screens.map(|screen| build_layers(document, &[screen], &fonts))
    }

    fn names(scene: &Scene) -> Vec<&str> {
        scene.items.iter().map(|item| &item.name[..]).collect()
    }

    #[test]
    fn it_starts_and_ends_with_the_screens() {
        let (document, screens) = example();
        let [old, new] = scenes(&document, screens);
        let shift = Vec2::new(500.0, 0.0);
        for (done, end, moved) in [(0.0, &old, shift), (1.0, &new, Vec2::ZERO)] {
            let mut scene = between(&old, &new, shift, done);
            scene.items.retain(|item| item.opacity > 0.0);
            assert_eq!(names(&scene), names(end));
            for (item, expected) in scene.items.iter().zip(&end.items) {
                let place = Affine::translate(moved) * expected.transform;
                let [a, b] = [item.transform.as_coeffs(), place.as_coeffs()];
                assert!(
                    a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-9),
                    "{}",
                    item.name
                );
                assert_eq!((item.size, &item.fills), (expected.size, &expected.fills));
                // Corners without a radius are still curves.
                assert!((item.path.area() - expected.path.area()).abs() < 1e-6);
            }
        }
    }

    #[test]
    fn layers_change_in_the_middle() {
        let (document, screens) = example();
        let [old, new] = scenes(&document, screens);
        let scene = between(&old, &new, Vec2::new(500.0, 0.0), 0.5);
        assert_eq!(
            names(&scene),
            ["Screen", "Gone", "New", "Card", "Dot", "Dot"]
        );
        assert_eq!(scene.items[0].end, 6);
        let opacities: Vec<_> = scene.items.iter().map(|item| item.opacity).collect();
        assert_eq!(opacities, [1.0, 0.5, 0.5, 1.0, 1.0, 1.0]);

        let card = &scene.items[3];
        assert_eq!(card.size, Size::new(60.0, 30.0));
        assert_eq!(
            card.fills[0].paint,
            Paint::Solid(Color::new([0.5, 0.5, 0.5, 1.0]))
        );
        let ends = [&old.items[2], &new.items[2]].map(|item| item.bounds().center());
        let middle = (ends[0] + Vec2::new(500.0, 0.0)).midpoint(ends[1]);
        assert!(card.bounds().center().distance(middle) < 1e-9);
        let [cos, sin, ..] = card.transform.as_coeffs();
        assert!((cos - sin).abs() < 1e-9 && cos > 0.0);
        // The first dot belongs to the first dot.
        let left = |index: usize| scene.items[index].bounds().x0 - 500.0;
        assert_eq!([left(4), left(5)], [20.0, 50.0]);
    }

    #[test]
    fn another_text_fades() {
        let (mut document, screens) = example();
        for (screen, text) in screens.into_iter().zip(["1", "2"]) {
            let kind = draftnook_doc::NodeKind::Text(TextContent::new(text));
            let rect = Rect::new(0.0, 50.0, 40.0, 70.0);
            let node = Node::new(Parent::Node(screen), "Count", rect, kind);
            document.add_node(node).unwrap();
        }
        let [old, new] = scenes(&document, screens);
        let scene = between(&old, &new, Vec2::new(500.0, 0.0), 0.25);
        let texts = scene.items.iter().filter(|item| item.name == "Count");
        let texts: Vec<_> = texts.map(|item| (item.opacity, item.bounds().x0)).collect();
        assert_eq!(texts, [(0.75, 500.0), (0.25, 500.0)]);
    }
}
