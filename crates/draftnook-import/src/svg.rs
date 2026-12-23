//! SVG files. The crate usvg does the hard part: it applies styles, resolves references
//! and turns circles, rectangles and so on into paths.

use std::collections::BTreeSet;

use draftnook_doc::kurbo::{Affine, BezPath, Point, Rect, Shape, Size};
use draftnook_doc::{
    Color, Document, Fill, FillRule, LineCap, LineJoin, Node, NodeKind, Outline, Paint, Parent,
    Stroke,
};
use usvg::tiny_skia_path::PathSegment;
use usvg::{ImageHrefResolver, Options, PaintOrder, Resolvers, Tree};

use crate::{Import, ImportError};

/// Whether this could be an SVG file. Everything else is a picture.
pub fn is_svg(bytes: &[u8]) -> bool {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    bytes.trim_ascii_start().starts_with(b"<")
}

pub fn read(name: &str, bytes: &[u8]) -> Result<Import, ImportError> {
    let resolvers = Resolvers {
        image_href: ImageHrefResolver {
            resolve_data: ImageHrefResolver::default_data_resolver(),
            // A link to another file. Following it could tell a stranger's file what is
            // on this computer.
            resolve_string: Box::new(|_, _, _| None),
        },
    };
    let tree = Tree::from_data(bytes, &Options::default(), &resolvers);
    let tree = tree.map_err(|error| ImportError::Damaged(error.to_string()))?;

    let mut document = Document::new();
    let page = Parent::Page(document.add_page("Page 1"));
    let size = Size::new(tree.size().width().into(), tree.size().height().into());
    let mut frame = Node::frame(page, name, size.to_rect());
    frame.fills.clear();
    let frame = document.add_node(frame).ok_or(ImportError::TooLarge)?;
    let mut converter = Converter {
        document,
        unsupported: BTreeSet::new(),
    };
    converter.group(tree.root(), Parent::Node(frame));
    Ok(Import {
        document: converter.document,
        unsupported: converter.unsupported,
    })
}

struct Converter {
    document: Document,
    /// What is missing in the document, in words for the user.
    unsupported: BTreeSet<&'static str>,
}

impl Converter {
    /// Every layer gets its final place in the frame, so the groups of the file, which
    /// are often there for technical reasons only, can be left out.
    fn group(&mut self, group: &usvg::Group, parent: Parent) {
        for node in group.children() {
            match node {
                usvg::Node::Group(group) => {
                    self.check_group(group);
                    self.group(group, parent);
                }
                usvg::Node::Path(path) if path.is_visible() => self.path(path, parent),
                usvg::Node::Path(_) => {}
                usvg::Node::Image(_) => self.miss("images"),
                usvg::Node::Text(_) => self.miss("text"),
            }
        }
    }

    fn miss(&mut self, what: &'static str) {
        self.unsupported.insert(what);
    }

    fn check_group(&mut self, group: &usvg::Group) {
        if group.opacity().get() < 1.0 {
            self.miss("transparent groups");
        }
        if group.clip_path().is_some() {
            self.miss("clip paths");
        }
        if group.mask().is_some() {
            self.miss("masks");
        }
        if !group.filters().is_empty() {
            self.miss("filters");
        }
        if group.blend_mode() != usvg::BlendMode::Normal {
            self.miss("blend modes");
        }
    }

    fn path(&mut self, path: &usvg::Path, parent: Parent) {
        let transform = affine(path.abs_transform());
        let shape = outline(path.data(), transform);
        let bounds = shape.bounding_box();
        // A layer cannot be thinner than this, so it becomes a line without a width.
        let side = |length: f64| if length < 0.001 { 0.0 } else { length };
        let size = Size::new(side(bounds.width()), side(bounds.height()));
        let outline = Outline {
            path: Affine::translate(-bounds.origin().to_vec2()) * shape,
            size,
            fill_rule: match path.fill().map(usvg::Fill::rule) {
                Some(usvg::FillRule::EvenOdd) => FillRule::EvenOdd,
                _ => FillRule::NonZero,
            },
        };
        let rect = Rect::from_origin_size(bounds.origin(), size);
        let name = if path.id().is_empty() {
            "Path"
        } else {
            path.id()
        };
        let mut node = Node::new(parent, name, rect, NodeKind::Path(outline));
        if let Some(fill) = path.fill() {
            node.fills.extend(self.fill(fill.paint(), fill.opacity()));
        }
        if let Some(stroke) = path.stroke() {
            node.strokes.extend(self.stroke(stroke, transform));
        }
        if path.paint_order() == PaintOrder::StrokeAndFill && path.stroke().is_some() {
            self.miss("strokes behind fills");
        }
        if self.document.add_node(node).is_none() {
            self.miss("extremely large or deeply nested parts");
        }
    }

    fn fill(&mut self, paint: &usvg::Paint, opacity: usvg::Opacity) -> Option<Fill> {
        let paint = match paint {
            usvg::Paint::Color(color) => {
                let rgb = [color.red, color.green, color.blue].map(u32::from);
                Paint::Solid(Color::hex(rgb[0] << 16 | rgb[1] << 8 | rgb[2]))
            }
            usvg::Paint::LinearGradient(_) | usvg::Paint::RadialGradient(_) => {
                self.miss("gradients");
                return None;
            }
            usvg::Paint::Pattern(_) => {
                self.miss("patterns");
                return None;
            }
        };
        Some(Fill {
            paint,
            opacity: f64::from(opacity.get()),
            visible: true,
        })
    }

    fn stroke(&mut self, stroke: &usvg::Stroke, transform: Affine) -> Option<Stroke> {
        if stroke.dasharray().is_some() {
            self.miss("dashes");
        }
        // Our strokes are equally wide everywhere, even if the file stretches them.
        let [a, b, c, d, ..] = transform.as_coeffs();
        if (a.hypot(b) - c.hypot(d)).abs() > 0.01 * a.hypot(b) {
            self.miss("stretched strokes");
        }
        Some(Stroke {
            fill: self.fill(stroke.paint(), stroke.opacity())?,
            width: round(f64::from(stroke.width().get()) * transform.determinant().abs().sqrt()),
            cap: match stroke.linecap() {
                usvg::LineCap::Butt => LineCap::Butt,
                usvg::LineCap::Round => LineCap::Round,
                usvg::LineCap::Square => LineCap::Square,
            },
            join: match stroke.linejoin() {
                usvg::LineJoin::Miter | usvg::LineJoin::MiterClip => LineJoin::Miter,
                usvg::LineJoin::Round => LineJoin::Round,
                usvg::LineJoin::Bevel => LineJoin::Bevel,
            },
        })
    }
}

fn affine(transform: usvg::Transform) -> Affine {
    let usvg::Transform {
        sx,
        kx,
        ky,
        sy,
        tx,
        ty,
    } = transform;
    Affine::new([sx, ky, kx, sy, tx, ty].map(f64::from))
}

/// usvg calculates with f32, whose 0.1 is 0.10000000149. This hides that.
fn round(value: f64) -> f64 {
    (value * 1e5).round() / 1e5
}

fn outline(path: &usvg::tiny_skia_path::Path, transform: Affine) -> BezPath {
    let point = |point: usvg::tiny_skia_path::Point| {
        let point = transform * Point::new(point.x.into(), point.y.into());
        Point::new(round(point.x), round(point.y))
    };
    let mut shape = BezPath::new();
    for segment in path.segments() {
        match segment {
            PathSegment::MoveTo(to) => shape.move_to(point(to)),
            PathSegment::LineTo(to) => shape.line_to(point(to)),
            PathSegment::QuadTo(control, to) => shape.quad_to(point(control), point(to)),
            PathSegment::CubicTo(first, second, to) => {
                shape.curve_to(point(first), point(second), point(to));
            }
            PathSegment::Close => shape.close_path(),
        }
    }
    shape
}

#[cfg(test)]
mod tests {
    use super::*;

    fn import(content: &str) -> Import {
        let start = r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24">"#;
        read("Icon", format!("{start}{content}</svg>").as_bytes()).unwrap()
    }

    #[test]
    fn shapes_become_layers_in_a_frame() {
        let circle = r##"<g transform="translate(2 3)"><circle id="Dot" cx="5" cy="5" r="4" fill="#F2A33A" stroke="red" stroke-width="2"/></g>"##;
        let document = import(circle).document;
        let frame = document.node(document.pages()[0].children[0]).unwrap();
        assert_eq!((frame.name.as_str(), frame.size.width), ("Icon", 24.0));
        let dot = document.node(frame.children[0]).unwrap();
        assert_eq!(dot.name, "Dot");
        assert_eq!(dot.transform.position, Point::new(3.0, 4.0));
        assert_eq!((dot.size.width, dot.size.height), (8.0, 8.0));
        assert_eq!(dot.fills, [Fill::solid(Color::hex(0xF2A33A))]);
        assert_eq!(dot.strokes, [Stroke::solid(Color::hex(0xFF0000), 2.0)]);
    }

    #[test]
    fn missing_parts_are_named() {
        let blurred = r#"<filter id="f"><feGaussianBlur stdDeviation="2"/></filter><rect width="9" height="9" filter="url(#f)" stroke="red" stroke-dasharray="2"/>"#;
        let unsupported = import(blurred).unsupported;
        assert_eq!(Vec::from_iter(unsupported), ["dashes", "filters"]);
    }

    #[test]
    fn damaged_files_are_refused() {
        for text in ["<svg", "<html></html>"] {
            assert!(is_svg(text.as_bytes()));
            let result = read("", text.as_bytes());
            assert!(matches!(result, Err(ImportError::Damaged(_))), "{text}");
        }
    }
}
