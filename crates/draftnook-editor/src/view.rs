//! Which part of the page is visible, and how large.

use draftnook_doc::kurbo::{Affine, Point, Rect, Size, Vec2};

const MIN_ZOOM: f64 = 0.02;
const MAX_ZOOM: f64 = 64.0;
/// Free space around the content after `fit`, enough for the toolbar.
const FIT_MARGIN: f64 = 72.0;

/// Which part of the page is visible. Screen coordinates start at the top left corner
/// of the canvas.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    /// Where the origin of the page is on the screen.
    offset: Vec2,
    /// 1 means 100%.
    zoom: f64,
}

impl Default for View {
    fn default() -> Self {
        Self {
            offset: Vec2::ZERO,
            zoom: 1.0,
        }
    }
}

impl View {
    /// Converts page coordinates into screen coordinates.
    pub fn to_affine(self) -> Affine {
        Affine::translate(self.offset) * Affine::scale(self.zoom)
    }

    pub fn to_screen(self, page: Point) -> Point {
        self.to_affine() * page
    }

    pub fn to_page(self, screen: Point) -> Point {
        ((screen.to_vec2() - self.offset) / self.zoom).to_point()
    }

    #[must_use]
    pub fn pan_by(self, distance: Vec2) -> Self {
        Self {
            offset: self.offset + distance,
            ..self
        }
    }

    pub fn zoom(self) -> f64 {
        self.zoom
    }

    /// Shows all of `content` in the middle of a canvas of this size. Without content,
    /// for example on an empty page, the result is 100%.
    pub fn fit(content: Option<Rect>, canvas: Size) -> Self {
        let Some(content) = content else {
            return Self::default();
        };
        let space = |side: f64| (side - 2.0 * FIT_MARGIN).max(1.0);
        // A side of 0 gives an infinite zoom, which the limit then corrects.
        let zoom = (space(canvas.width) / content.width())
            .min(space(canvas.height) / content.height())
            .clamp(MIN_ZOOM, MAX_ZOOM);
        Self {
            offset: canvas.to_vec2() / 2.0 - content.center().to_vec2() * zoom,
            zoom,
        }
    }

    /// Zooms from 2% to 6400%. The page point under `pointer` stays where it is.
    #[must_use]
    pub fn zoom_at(self, pointer: Point, factor: f64) -> Self {
        let zoom = (self.zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
        // The limits can make the real factor smaller than the requested one.
        let factor = zoom / self.zoom;
        let pointer = pointer.to_vec2();
        Self {
            offset: pointer - (pointer - self.offset) * factor,
            zoom,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn to_page_reverses_to_screen() {
        let view = View {
            offset: Vec2::new(30.0, -12.5),
            zoom: 0.4,
        };
        let point = Point::new(123.0, 45.0);
        assert!(view.to_page(view.to_screen(point)).distance(point) < 1e-9);
    }

    #[test]
    fn panning_moves_by_screen_distances() {
        let view = View {
            offset: Vec2::ZERO,
            zoom: 4.0,
        };
        let moved = view.pan_by(Vec2::new(10.0, 20.0));
        assert_eq!(moved.to_screen(Point::ZERO), Point::new(10.0, 20.0));
    }

    #[test]
    fn fit_shows_everything_in_the_middle() {
        let canvas = Size::new(800.0, 600.0);
        let content = Rect::new(1000.0, 1000.0, 9000.0, 2000.0);
        let view = View::fit(Some(content), canvas);
        let shown = view.to_affine().transform_rect_bbox(content);
        assert!(shown.center().distance(Point::new(400.0, 300.0)) < 1e-9);
        assert!((shown.x0 - FIT_MARGIN).abs() < 1e-9, "{shown:?}");
        assert!(shown.y0 > FIT_MARGIN, "{shown:?}");
    }

    #[test]
    fn fit_handles_extreme_content() {
        let canvas = Size::new(800.0, 600.0);
        assert_eq!(View::fit(None, canvas).zoom(), 1.0);
        let point = Rect::new(5.0, 5.0, 5.0, 5.0);
        assert_eq!(View::fit(Some(point), canvas).zoom(), MAX_ZOOM);
        let line = Rect::new(0.0, 0.0, 656.0, 0.0);
        assert_eq!(View::fit(Some(line), canvas).zoom(), 1.0);
        let huge = Rect::new(0.0, 0.0, 1e9, 1e9);
        assert_eq!(View::fit(Some(huge), Size::ZERO).zoom(), MIN_ZOOM);
    }

    #[test]
    fn the_point_under_the_pointer_stays() {
        let view = View {
            offset: Vec2::new(30.0, -12.5),
            zoom: 0.4,
        };
        let pointer = Point::new(200.0, 100.0);
        // The last two would go beyond the limits.
        for (factor, zoom) in [(2.0, 0.8), (0.5, 0.2), (1e6, MAX_ZOOM), (1e-6, MIN_ZOOM)] {
            let zoomed = view.zoom_at(pointer, factor);
            assert!((zoomed.zoom - zoom).abs() < 1e-12, "{zoomed:?}");
            let moved = zoomed.to_page(pointer).distance(view.to_page(pointer));
            assert!(moved < 1e-9, "factor {factor} moved the page by {moved}");
        }
    }
}
