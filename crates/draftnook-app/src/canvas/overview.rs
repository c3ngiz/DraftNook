//! Keep artwork outside the last detailed viewport available during zoom-out.
use std::sync::{Arc, Weak};

use draftnook_doc::kurbo::{Affine, Rect as Bounds};
use draftnook_scene::Scene;
use eframe::egui::{Color32, Rect, TextureHandle, TextureOptions, Ui};

use super::{Renderer, Request, Target, Update, WHOLE, position};

#[derive(Default)]
pub(super) struct Overview {
    renderer: Option<Renderer>,
    pending: bool,
    scene: Weak<Scene>,
    ready: Option<(Target, TextureHandle)>,
}

impl Overview {
    /// At most one background render, shared across every zoom level of this scene.
    pub(super) fn update(&mut self, ui: &Ui, scene: &Arc<Scene>, settled: bool) {
        if let Some(picture) = self.renderer.as_ref().and_then(Renderer::picture) {
            self.pending = false;
            if Arc::ptr_eq(scene, &picture.scene)
                && let Some(Update::Full(image)) = picture.update
            {
                let texture = ui
                    .ctx()
                    .load_texture("page overview", image, TextureOptions::LINEAR);
                self.ready = Some((picture.target, texture));
            }
        }
        if self.scene.ptr_eq(&Arc::downgrade(scene)) {
            return;
        }
        self.ready = None;
        self.scene = Weak::new();
        if self.pending || !settled {
            return;
        }
        self.scene = Arc::downgrade(scene);
        let limit = ui.input(|input| input.max_texture_side).min(1536);
        let Some(target) = scene
            .bounds()
            .and_then(|bounds| overview_target(bounds, limit))
        else {
            return;
        };
        let renderer = self
            .renderer
            .get_or_insert_with(|| Renderer::start(ui.ctx().clone()));
        self.pending = renderer.request(Request {
            scene: Arc::clone(scene),
            target,
            base: None,
        });
    }

    /// Clip to the uncovered strips so transparent designs aren't composited twice.
    pub(super) fn fill_gaps(&self, ui: &Ui, area: Rect, view: Affine, detail: Rect) {
        let Some((target, texture)) = &self.ready else {
            return;
        };
        if detail.contains_rect(area) {
            return;
        }
        let pixels = position(target, view);
        let scale = ui.pixels_per_point();
        let rect = Rect::from_min_max(pixels.min / scale, pixels.max / scale)
            .translate(area.min.to_vec2());
        for gap in gaps(area, detail) {
            if gap.is_positive() && gap.intersects(rect) {
                ui.painter()
                    .with_clip_rect(gap)
                    .image(texture.id(), rect, WHOLE, Color32::WHITE);
            }
        }
    }
}

fn gaps(area: Rect, detail: Rect) -> [Rect; 4] {
    let middle = area
        .with_min_y(detail.top().max(area.top()))
        .with_max_y(detail.bottom().min(area.bottom()));
    [
        area.with_max_y(detail.top().min(area.bottom())),
        area.with_min_y(detail.bottom().max(area.top())),
        middle.with_max_x(detail.left().min(area.right())),
        middle.with_min_x(detail.right().max(area.left())),
    ]
}

fn overview_target(bounds: Bounds, limit: usize) -> Option<Target> {
    let longest = bounds.width().max(bounds.height());
    if !bounds.is_finite() || longest <= 0. || limit < 4 {
        return None;
    }
    let scale = ((limit - 2) as f64 / longest).min(1.);
    let view = Affine::translate((1., 1.))
        * Affine::scale(scale)
        * Affine::translate(-bounds.origin().to_vec2());
    let size = [bounds.width(), bounds.height()]
        .map(|n| ((n * scale).ceil() as u32 + 2).min(limit as u32));
    Some(Target { view, size })
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::pos2;

    #[test]
    fn overview_covers_distant_frames_with_a_bounded_texture() {
        let page = Bounds::new(-2000., -600., 8000., 1800.);
        let target = overview_target(page, 1536).unwrap();
        assert_eq!(target.size[0], 1536);
        let mapped = target.view.transform_rect_bbox(page);
        assert!(Bounds::new(0., 0., 1536., target.size[1].into()).contains_rect(mapped));
    }

    #[test]
    fn zoom_out_fills_only_missing_pixels() {
        let area = Rect::from_min_max(pos2(20., 40.), pos2(820., 640.));
        for offset in [-400., 0., 350., 900.] {
            let detail = Rect::from_min_max(pos2(offset, 100.), pos2(offset + 300., 500.));
            let gaps = gaps(area, detail);
            let visible = |rect: Rect| if rect.is_positive() { rect.area() } else { 0. };
            let covered = visible(area.intersect(detail));
            assert_eq!(
                gaps.into_iter().map(visible).sum::<f32>() + covered,
                area.area()
            );
            for gap in gaps {
                assert!(!gap.intersect(detail).is_positive());
            }
        }
    }
}
