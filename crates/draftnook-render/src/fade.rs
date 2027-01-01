//! Alpha mask fades along X and Y (`mask-composite: intersect`).

use draftnook_doc::MaskFade;
use draftnook_doc::kurbo::Affine;
use draftnook_scene::SceneItem;
use tiny_skia::Pixmap;

/// Multiplies `pixmap`'s premultiplied RGBA pixels by every visible `MaskFade` on `item`.
pub(crate) fn apply_mask_fades(pixmap: &mut Pixmap, item: &SceneItem, view: Affine) {
    let fades: Vec<&MaskFade> = item.mask_fades().collect();
    if fades.is_empty() {
        return;
    }
    let Some(to_unit) = to_unit_space(item, view) else {
        return;
    };

    let width = pixmap.width() as usize;
    let height = pixmap.height() as usize;
    let [c0, c1, c2, c3, c4, c5] = to_unit.as_coeffs();
    let pixels = pixmap.data_mut();

    if c1.abs() <= 1e-9 && c2.abs() <= 1e-9 {
        let lut_x: Vec<u16> = (0..width)
            .map(|px| {
                let u = c0 * (px as f64 + 0.5) + c4;
                let alpha = fades
                    .iter()
                    .fold(1.0, |acc, fade| acc * MaskFade::alpha_on(&fade.x, u));
                to_u16_alpha(alpha)
            })
            .collect();
        let lut_y: Vec<u16> = (0..height)
            .map(|py| {
                let v = c3 * (py as f64 + 0.5) + c5;
                let alpha = fades
                    .iter()
                    .fold(1.0, |acc, fade| acc * MaskFade::alpha_on(&fade.y, v));
                to_u16_alpha(alpha)
            })
            .collect();

        let all_x_opaque = lut_x.iter().all(|&m| m == 255);
        for (py, row) in pixels.chunks_exact_mut(width * 4).enumerate() {
            let my = lut_y[py];
            if my == 0 {
                row.fill(0);
                continue;
            }
            if my == 255 && all_x_opaque {
                continue;
            }
            for (px, rgba) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                if rgba[3] == 0 {
                    continue;
                }
                let m = (lut_x[px] * my + 127) / 255;
                scale_premultiplied(rgba, m);
            }
        }
        return;
    }

    for (py, row) in pixels.chunks_exact_mut(width * 4).enumerate() {
        let y = py as f64 + 0.5;
        let mut u = c0 * 0.5 + c2 * y + c4;
        let mut v = c1 * 0.5 + c3 * y + c5;
        for rgba in row.as_chunks_mut::<4>().0 {
            if rgba[3] != 0 {
                let alpha = fades
                    .iter()
                    .fold(1.0, |acc, fade| acc * fade.alpha_at(u, v));
                scale_premultiplied(rgba, to_u16_alpha(alpha));
            }
            u += c0;
            v += c1;
        }
    }
}

fn to_unit_space(item: &SceneItem, view: Affine) -> Option<Affine> {
    let from_unit = if item.size.width > 1e-6 && item.size.height > 1e-6 {
        view * item.transform * Affine::scale_non_uniform(item.size.width, item.size.height)
    } else if item.extent.width() > 1e-6 && item.extent.height() > 1e-6 {
        view * Affine::translate(item.extent.origin().to_vec2())
            * Affine::scale_non_uniform(item.extent.width(), item.extent.height())
    } else {
        return None;
    };
    if !from_unit.determinant().is_finite() || from_unit.determinant().abs() <= 1e-12 {
        return None;
    }
    Some(from_unit.inverse())
}

#[inline]
fn to_u16_alpha(alpha: f64) -> u16 {
    (alpha.clamp(0.0, 1.0) * 255.0).round() as u16
}

#[inline]
fn scale_premultiplied(rgba: &mut [u8; 4], m: u16) {
    if m == 255 {
        return;
    }
    if m == 0 {
        rgba.fill(0);
        return;
    }
    for channel in rgba.iter_mut() {
        *channel = ((u16::from(*channel) * m + 127) / 255) as u8;
    }
}

#[cfg(test)]
mod tests {
    use draftnook_doc::kurbo::{Affine, Rect};
    use draftnook_doc::{
        Blur, Color, Document, Effect, EffectKind, FadeStop, MaskFade, Node, Parent,
    };
    use draftnook_text::Fonts;

    use crate::render;

    fn render_rect_with_effects(
        rect: Rect,
        rotation: f64,
        effects: Vec<Effect>,
        width: u32,
        height: u32,
    ) -> tiny_skia::Pixmap {
        let mut document = Document::new();
        let page = document.add_page("Page 1");
        let mut node = Node::rectangle(Parent::Page(page), "Rect", rect, Color::hex(0xFF0000));
        node.transform.rotation = rotation;
        node.effects = effects;
        document.add_node(node).unwrap();
        let scene = draftnook_scene::build(&document, page, &Fonts::new());
        render(&scene, Affine::IDENTITY, width, height).unwrap()
    }

    #[test]
    fn intersected_xy_fade_matches_tailwind_banner_math() {
        let fade = MaskFade {
            x: vec![
                FadeStop::new(0.05, 0.0),
                FadeStop::new(0.45, 1.0),
                FadeStop::new(0.55, 1.0),
                FadeStop::new(0.95, 0.0),
            ],
            y: vec![FadeStop::new(0.45, 1.0), FadeStop::new(0.95, 0.0)],
        };
        let pixmap = render_rect_with_effects(
            Rect::new(0.0, 0.0, 100.0, 100.0),
            0.0,
            vec![Effect::new(EffectKind::MaskFade(fade))],
            100,
            100,
        );
        let alpha = |x: u32, y: u32| pixmap.pixel(x, y).unwrap().alpha();

        // Top-center (u≈0.505, v≈0.205): fully opaque
        assert_eq!(alpha(50, 20), 255);
        // Far-left edge (u≈0.025): fully transparent
        assert_eq!(alpha(2, 20), 0);
        // Bottom edge (v≈0.975): fully transparent
        assert_eq!(alpha(50, 97), 0);
        // Halfway along left X ramp, top Y opaque (u≈0.255, v≈0.205): ~50% alpha
        assert!((i16::from(alpha(25, 20)) - 131).abs() <= 4);
        // Center X opaque, halfway along bottom Y ramp (u≈0.505, v≈0.705): ~50% alpha
        assert!((i16::from(alpha(50, 70)) - 125).abs() <= 4);
        // Both ramps halfway (u≈0.255, v≈0.705): ~25% alpha
        assert!((i16::from(alpha(25, 70)) - 64).abs() <= 5);
    }

    #[test]
    fn mask_fade_runs_after_layer_blur() {
        let fade = MaskFade {
            x: vec![],
            y: vec![FadeStop::new(0.5, 1.0), FadeStop::new(0.8, 0.0)],
        };
        let pixmap = render_rect_with_effects(
            Rect::new(0.0, 0.0, 100.0, 100.0),
            0.0,
            vec![
                Effect::new(EffectKind::LayerBlur(Blur::new(6.0))),
                Effect::new(EffectKind::MaskFade(fade)),
            ],
            100,
            100,
        );
        // Blur spreads color, then MaskFade cleanly zeros alpha past 80% height.
        assert_eq!(pixmap.pixel(50, 95).unwrap().alpha(), 0);
        assert!(pixmap.pixel(50, 25).unwrap().alpha() > 240);
    }

    #[test]
    fn rotated_layer_follows_local_axes() {
        // Rotate 90 degrees clockwise around center: local +Y points toward screen -X.
        let fade = MaskFade {
            x: vec![],
            y: vec![FadeStop::new(0.0, 1.0), FadeStop::new(1.0, 0.0)],
        };
        let pixmap = render_rect_with_effects(
            Rect::new(10.0, 10.0, 90.0, 90.0),
            90.0,
            vec![Effect::new(EffectKind::MaskFade(fade))],
            100,
            100,
        );
        let left_alpha = pixmap.pixel(15, 50).unwrap().alpha();
        let right_alpha = pixmap.pixel(85, 50).unwrap().alpha();
        assert!(
            right_alpha > left_alpha + 150,
            "expected right ({right_alpha}) much more opaque than left ({left_alpha})"
        );
    }
}
