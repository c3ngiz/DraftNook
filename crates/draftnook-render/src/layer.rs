//! Draws one layer with everything inside of it.

use draftnook_doc::kurbo::{Affine, Rect};
use draftnook_doc::{EffectKind, MaskMode};
use draftnook_scene::{Scene, SceneItem, Siblings};
use tiny_skia::{FillRule, Mask, MaskType, Pixmap, Transform};

use crate::blur::draw_blurred;
use crate::fade::apply_mask_fades;
use crate::merge::{Merge, draw_apart, draw_cut};
use crate::paint::{draw_paint, solid};
use crate::path::{fill_rule, mask_of, outline, zoom};
use crate::{behind, draw, grain, shadow, visible};

/// How much of each pixel in `layer` stays visible.
pub(crate) fn mask(
    layer: &Pixmap,
    scene: &Scene,
    index: usize,
    item: &SceneItem,
    mode: MaskMode,
    view: Affine,
) -> Option<Mask> {
    let (width, height) = (layer.width(), layer.height());
    let kind = match mode {
        MaskMode::Outline => {
            let mut mask = Mask::new(width, height)?;
            add_shapes(&mut mask, scene, index, item, view);
            return Some(mask);
        }
        MaskMode::Alpha => MaskType::Alpha,
        MaskMode::Brightness => MaskType::Luminance,
    };
    let mut picture = Pixmap::new(width, height)?;
    draw_layer(&mut picture, scene, index, item, view);
    Some(Mask::from_pixmap(picture.as_ref(), kind))
}

fn add_shapes(mask: &mut Mask, scene: &Scene, index: usize, item: &SceneItem, view: Affine) {
    if let Some(path) = outline(item.painted(), view * item.transform) {
        mask.fill_path(&path, fill_rule(item), true, Transform::identity());
    }
    if !item.clip && !item.is_combined {
        for (index, child) in scene.children(index) {
            add_shapes(mask, scene, index, child, view);
        }
    }
}

pub(crate) fn draw_layer(
    pixmap: &mut Pixmap,
    scene: &Scene,
    index: usize,
    item: &SceneItem,
    view: Affine,
) {
    let extent = view.transform_rect_bbox(item.extent);
    if !extent.overlaps(visible(pixmap)) || item.opacity <= 0.0 {
        return;
    }
    behind::draw_behind(pixmap, item, view);
    let blur = item.layer_blur();
    let has_fade = item.mask_fades().next().is_some();
    if item.opacity >= 1.0 && item.blend.is_none() && blur.is_none() && !has_fade {
        return draw_item(pixmap, scene, index, item, view);
    }
    // Everything becomes transparent together. Otherwise, the back of the layer would
    // shine through its front.
    let merge = Merge {
        opacity: item.opacity,
        blend: item.blend.unwrap_or_default(),
    };
    draw_apart(pixmap, extent, merge, view, |layer, view| {
        if let Some(blur) = blur {
            let extent = view.transform_rect_bbox(item.extent);
            let deviation = blur.deviation() * zoom(view);
            let strength = (deviation, behind::blur_line(item, &blur, view));
            draw_blurred(layer, extent, strength, view, |picture, view| {
                draw_item(picture, scene, index, item, view);
            });
        } else {
            draw_item(layer, scene, index, item, view);
        }
        if has_fade {
            apply_mask_fades(layer, item, view);
        }
    });
}

fn draw_item(pixmap: &mut Pixmap, scene: &Scene, index: usize, item: &SceneItem, view: Affine) {
    for effect in item.visible_effects() {
        if let EffectKind::DropShadow(shadow) = &effect.kind {
            shadow::drop_shadow(pixmap, scene, index, shadow, view);
        }
    }
    draw_content(pixmap, scene, index, item, view);
}

/// Everything but the drop shadows of the layer.
pub(crate) fn draw_content(
    pixmap: &mut Pixmap,
    scene: &Scene,
    index: usize,
    item: &SceneItem,
    view: Affine,
) {
    let path = outline(item.painted(), view * item.transform);
    if let Some(texture) = item.texture() {
        let extent = view.transform_rect_bbox(item.extent);
        let views = (view, item.transform);
        grain::draw_rough(pixmap, extent, &texture, views, |layer, view| {
            if let Some(path) = outline(item.painted(), view * item.transform) {
                draw_paint(layer, scene, item, &path, view);
            }
        });
    } else if let Some(path) = &path {
        draw_paint(pixmap, scene, item, path, view);
    }
    for (shape, color) in item.text.iter().flat_map(|text| &text.colored) {
        if let Some(path) = outline(shape, view * item.transform)
            && let Some(paint) = solid(*color, 1.0)
        {
            let transform = Transform::identity();
            pixmap.fill_path(&path, &paint, FillRule::Winding, transform, None);
        }
    }
    if item.is_combined {
        return;
    }
    let children = scene.children(index);
    if !item.clip || !needs_clip(item, children.clone(), view, visible(pixmap)) {
        draw(pixmap, scene, children, view);
    } else if let Some(path) = path {
        let extent = view.transform_rect_bbox(item.extent);
        draw_cut(pixmap, extent, view, |layer, layer_view| {
            draw(layer, scene, children, layer_view);
            // Cuts away what is outside of the frame.
            let to_layer = (layer_view * view.inverse()).translation();
            let to_layer = Transform::from_translate(to_layer.x as f32, to_layer.y as f32);
            mask_of(layer, &path, FillRule::Winding, to_layer)
        });
    }
}

/// Clipping costs time, and usually nothing sticks out of the frame, or its edges are
/// not visible.
fn needs_clip(item: &SceneItem, children: Siblings, view: Affine, visible: Rect) -> bool {
    let extents = children.map(|(_, child)| child.extent);
    let Some(content) = extents.reduce(|all, child| all.union(child)) else {
        return false;
    };
    let on_page = view.inverse().transform_rect_bbox(visible);
    !item.surrounds(content.intersect(on_page))
}
