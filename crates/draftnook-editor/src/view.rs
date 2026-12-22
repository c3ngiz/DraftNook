use draftnook_doc::kurbo::{Affine, Point, Vec2};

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
}
