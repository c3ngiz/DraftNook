//! The ruler stays put as a responsive card snaps to the drafting grid.
use std::f32::consts::PI;

use draftnook_ui::Theme;
use eframe::egui::{
    Color32, ColorImage, Context, Image, Pos2, Rect, Stroke, StrokeKind, TextureHandle, Ui, vec2,
};
use resvg::{tiny_skia, usvg};

pub(super) struct Mark {
    ruler: TextureHandle,
}

fn rasterize(svg: &[u8]) -> ColorImage {
    let tree = usvg::Tree::from_data(svg, &Default::default(), &Default::default())
        .expect("built-in startup artwork");
    let mut image = tiny_skia::Pixmap::new(288, 288).expect("fixed size");
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(3., 3.),
        &mut image.as_mut(),
    );
    ColorImage::from_rgba_premultiplied([288, 288], image.data())
}

fn ease(t: f32) -> f32 {
    (1. - (t.clamp(0., 1.) * PI).cos()) / 2.
}

// Expand by two grid columns, pause on the snap, then return to the original mark.
fn resize(ms: f32) -> (f32, f32) {
    let t = ms % 3000.;
    let width = 28. * (ease((t - 180.) / 760.) - ease((t - 1800.) / 800.));
    let guide = ease((t - 750.) / 190.) - ease((t - 1130.) / 420.);
    (width, guide)
}

pub(super) fn bar(ms: f32, progress: Option<f32>, reduced: bool) -> (f32, f32) {
    if let Some(value) = progress {
        return (0., value.clamp(0., 1.));
    }
    let position = if reduced {
        0.5
    } else {
        ease(1. - (ms % 1400. / 700. - 1.).abs())
    };
    (position * 0.68, 0.32)
}

impl Mark {
    pub fn new(ctx: &Context) -> Self {
        let load = |name, svg: &[u8]| ctx.load_texture(name, rasterize(svg), Default::default());
        Self {
            ruler: load("ruler", include_bytes!("../../assets/ruler.svg")),
        }
    }

    pub fn paint(&self, ui: &Ui, theme: &Theme, center: Pos2, ms: f32) {
        let p = ui.painter();
        for row in -6..=5 {
            for col in -10..=10 {
                let offset = vec2(col as f32 * 14., row as f32 * 14.);
                let fade = (1. - (offset / vec2(148., 90.)).length_sq()).max(0.);
                p.circle_filled(
                    center + offset,
                    1.,
                    theme.text_primary.gamma_multiply(fade * 0.13),
                );
            }
        }
        Image::new(&self.ruler).paint_at(ui, Rect::from_center_size(center, vec2(96., 96.)));
        let (extra, guide) = resize(ms);
        let at = |x, y| center + vec2(x, y);
        let rect = |x, y, w, h| Rect::from_min_size(at(x, y), vec2(w, h));
        let teal = Color32::from_rgb(8, 102, 95);
        let ink = Color32::from_rgb(188, 181, 171);
        let right = 42. + extra;
        let snap = theme.canvas_selection.gamma_multiply(guide);
        if guide > 0. {
            p.line_segment([at(70., -52.), at(70., 54.)], (1., snap));
            p.line_segment([at(42., -34.), at(70., -34.)], (1., snap));
            p.circle_filled(at(70., -34.), 2.5, snap);
        }
        let card = rect(-16., -17., 58. + extra, 58.);
        p.rect_filled(
            card.translate(vec2(0., 3.)),
            7.,
            Color32::from_black_alpha(42),
        );
        p.rect(
            card,
            7.,
            Color32::from_rgb(246, 243, 237),
            (1., Color32::WHITE),
            StrokeKind::Inside,
        );
        p.rect_filled(
            rect(-10., -11., 20., 3.5),
            2.,
            Color32::from_rgb(206, 199, 189),
        );
        for x in [right - 14., right - 8.] {
            p.circle_filled(at(x, -9.), 1.8, ink);
        }
        let selected = rect(-10., -2., 46. + extra, 20.);
        p.rect(
            selected,
            1.,
            Color32::from_rgb(234, 230, 222),
            (1.4, Color32::from_rgb(38, 159, 144)),
            StrokeKind::Middle,
        );
        p.rect_filled(
            rect(-6., 2., 20. + extra * 0.4, 3.5),
            2.,
            Color32::from_rgb(74, 71, 65),
        );
        p.rect_filled(rect(-6., 7.5, 29. + extra, 2.), 1., ink);
        p.rect_filled(rect(-6., 11.5, 13., 3.5), 2., theme.accent);
        for corner in [
            selected.left_top(),
            selected.left_bottom(),
            selected.right_top(),
            selected.right_bottom(),
        ] {
            p.rect(
                Rect::from_center_size(corner, vec2(5., 5.)),
                1.,
                Color32::WHITE,
                Stroke::new(1.2, teal),
                StrokeKind::Middle,
            );
        }
        // A third tile unfolds between the existing two as space becomes available.
        let tile = |x: f32, w: f32| {
            p.rect_filled(rect(x, 23., w, 11.), 3., Color32::from_rgb(223, 218, 209));
            if w > 8. {
                p.rect_filled(rect(x + 4., 27., w - 8., 2.5), 2., ink);
            }
        };
        tile(-10., 20.);
        tile(16. + extra, 20.);
        if extra > 6. {
            tile(16., extra - 6.);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn layout_snaps_and_returns_to_rest() {
        let ruler = rasterize(include_bytes!("../../assets/ruler.svg"));
        assert!(ruler.pixels().iter().filter(|p| p.a() > 0).count() > 15000);
        assert_eq!(resize(0.), (0., 0.));
        assert_eq!(resize(1000.), (28., 1.));
        assert_eq!(resize(1700.), (28., 0.));
        assert_eq!(resize(2999.), resize(3000.));
    }
    #[test]
    fn progress_does_not_depend_on_motion() {
        assert_eq!(bar(0., Some(0.7), true), (0., 0.7));
        assert_eq!(bar(10., None, true), bar(700., None, true));
        assert_ne!(bar(10., None, false), bar(700., None, false));
    }
}
