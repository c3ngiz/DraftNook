//! Making a layer larger together with everything that has a length.

use crate::{
    BindTarget, Effect, EffectKind, Fill, Gap, GuideKind, GuideTracks, ImageMode, LayoutGuide,
    Node, NodeKind, Paint, StyleKind, TextContent, Track,
};

/// What keeps its length, because another place decides about it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Unscaled {
    pub targets: Vec<BindTarget>,
    pub styles: Vec<StyleKind>,
}

impl Node {
    /// The layer in another size. Its position is measured from the parent, which scales
    /// too. Values that come from a variable or a style stay as they are.
    #[must_use]
    pub fn scaled(&self, factor: f64) -> (Self, Unscaled) {
        let mut node = self.clone();
        node.transform.position = (node.transform.position.to_vec2() * factor).to_point();
        node.size *= factor;
        for radius in &mut node.corner_radii {
            *radius *= factor;
        }
        for limits in &mut node.limits {
            for limit in [&mut limits.min, &mut limits.max].into_iter().flatten() {
                *limit *= factor;
            }
        }
        node.fills
            .iter_mut()
            .for_each(|fill| scale_fill(fill, factor));
        for stroke in &mut node.strokes {
            scale_fill(&mut stroke.fill, factor);
            stroke.width *= factor;
            stroke.sides = stroke.sides.map(|sides| sides.map(|side| side * factor));
            if let Some(dashes) = &mut stroke.dashes {
                dashes.length *= factor;
                dashes.gap *= factor;
            }
        }
        node.effects
            .iter_mut()
            .for_each(|effect| scale_effect(effect, factor));
        node.guides
            .iter_mut()
            .for_each(|guide| scale_guide(guide, factor));
        for line in node.ruler_lines.iter_mut().flatten() {
            *line *= factor;
        }
        if let Some(layout) = &mut node.layout {
            layout.padding = layout.padding.map(|side| side * factor);
            layout.wrap = layout.wrap.map(|gap| gap * factor);
            if let Gap::Fixed(gap) = &mut layout.gap {
                *gap *= factor;
            }
            if let Some(grid) = &mut layout.grid {
                grid.row_gap *= factor;
                for track in grid.columns.iter_mut().chain(&mut grid.rows) {
                    if let Track::Fixed(size) = track {
                        *size *= factor;
                    }
                }
            }
        }
        if let NodeKind::Text(content) = &mut node.kind {
            let (min, max) = TextContent::SIZES.into_inner();
            content.size = (content.size * factor).clamp(min, max);
            content.line_height = content.line_height.map(|height| height * factor);
            content.paragraph_spacing *= factor;
        }
        let unscaled = self.restore(&mut node);
        (node, unscaled)
    }

    /// Takes back every change of a value that this layer does not decide about.
    fn restore(&self, node: &mut Self) -> Unscaled {
        let mut unscaled = Unscaled::default();
        for kind in self.styles.keys() {
            let old = kind.value(self);
            if old != kind.value(node)
                && let Some(prop) = old.and_then(|old| old.prop(node))
            {
                prop.swap(node);
                unscaled.styles.push(*kind);
            }
        }
        for target in self.bindings.keys() {
            let old = target.value(self);
            if old != target.value(node)
                && let Some(prop) = old.and_then(|old| target.prop(node, &old))
            {
                prop.swap(node);
                unscaled.targets.push(*target);
            }
        }
        unscaled
    }
}

fn scale_fill(fill: &mut Fill, factor: f64) {
    let (min, max) = Fill::PATTERN_SCALE.into_inner();
    // The gap of a pattern grows with its scale. Gradients and other pictures already
    // follow the size of the layer.
    if let Paint::Pattern { scale, .. }
    | Paint::Image {
        mode: ImageMode::Tile { scale },
        ..
    } = &mut fill.paint
    {
        *scale = (*scale * factor).clamp(min, max);
    }
}

fn scale_effect(effect: &mut Effect, factor: f64) {
    match &mut effect.kind {
        EffectKind::DropShadow(shadow) | EffectKind::InnerShadow(shadow) => {
            shadow.offset *= factor;
            shadow.blur *= factor;
            shadow.spread *= factor;
        }
        EffectKind::LayerBlur(blur) | EffectKind::BackgroundBlur(blur) => blur.blur *= factor,
        EffectKind::Glass(glass) => {
            glass.blur.blur *= factor;
            glass.depth *= factor;
        }
        EffectKind::Noise(noise) => noise.size *= factor,
        EffectKind::Texture(texture) => {
            texture.size *= factor;
            texture.depth *= factor;
        }
        // Normalized 0..=1 stops follow the layer size automatically.
        EffectKind::MaskFade(_) => {}
    }
}

fn scale_guide(guide: &mut LayoutGuide, factor: f64) {
    match &mut guide.kind {
        GuideKind::Columns(tracks) | GuideKind::Rows(tracks) => {
            let GuideTracks {
                width, margin, gap, ..
            } = tracks;
            *width = width.map(|width| width * factor);
            *margin *= factor;
            *gap *= factor;
        }
        GuideKind::Grid(size) => *size *= factor,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AutoLayout, Color, Direction, Document, Parent, Stroke, VariableId};
    use kurbo::Rect;

    #[test]
    fn half_of_the_double_is_the_same() {
        let page = Parent::Page(Document::new().add_page("Page 1"));
        let mut frame = Node::frame(page, "Frame", Rect::new(10.0, 20.0, 110.0, 70.0));
        frame.corner_radii = [8.0; 4];
        frame.strokes = vec![Stroke::border(Color::hex(0), 1.0)];
        frame.layout = Some(AutoLayout {
            padding: [16.0; 4],
            gap: Gap::Fixed(12.0),
            ..AutoLayout::new(Direction::Row)
        });
        let (double, unscaled) = frame.scaled(2.0);
        assert_eq!(unscaled, Unscaled::default());
        assert_eq!(double.size, (200.0, 100.0).into());
        assert_eq!(double.strokes[0].width, 2.0);
        assert_eq!(double.scaled(0.5).0, frame);

        // A variable decides about the gap, and about nothing else.
        frame.bindings.insert(BindTarget::Gap, VariableId(1));
        let (double, unscaled) = frame.scaled(2.0);
        assert_eq!(unscaled.targets, [BindTarget::Gap]);
        let layout = double.layout.unwrap();
        assert_eq!((layout.gap, layout.padding), (Gap::Fixed(12.0), [32.0; 4]));
    }
}
