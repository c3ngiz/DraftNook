//! SVG files. The crate usvg does the hard part: it applies styles, resolves references
//! and turns circles, rectangles and so on into paths.

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use draftnook_doc::kurbo::{Affine, BezPath, Point, Rect, Shape, Size};
use draftnook_doc::{
    BlendMode, Blur, Color, Dashes, Document, Effect, EffectKind, Fill, FillRule, Gradient,
    GradientKind, GradientStop, LineCap, LineJoin, MaskMode, Node, NodeId, NodeKind, Outline,
    Paint, Parent, Shadow, Stroke, StrokePosition,
};
use filtra_types::{Input, Primitive};
use usvg::tiny_skia_path::PathSegment;
use usvg::{FontdbResolver, ImageHrefResolver, ImageKind, Options, PaintOrder, Resolvers, Tree};

use crate::{Import, ImportError, picture};

/// More would make the editor slow. Such files are maps, not parts of a screen.
const MAX_LAYERS: usize = 10_000;

/// Whether this could be an SVG file. Everything else is a picture.
pub fn is_svg(bytes: &[u8]) -> bool {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    bytes.trim_ascii_start().starts_with(b"<")
}

/// How many SVG files can lie in each other as pictures. In each of them, usvg allows about
/// a thousand levels.
const MAX_FILES: usize = 3;

/// Every level needs a part of the stack, and without enough of it, the program would end.
/// A usual thread has 2 MB. Memory that is not needed is only reserved.
const STACK_BYTES: usize = 128 * 1024 * 1024;

pub fn read(name: &str, bytes: &[u8]) -> Result<Import, ImportError> {
    thread::scope(|scope| {
        let thread = thread::Builder::new().stack_size(STACK_BYTES);
        let thread = thread.spawn_scoped(scope, || convert(name, bytes))?;
        let broken = |_| Err(ImportError::Damaged("it could not be read".to_owned()));
        thread.join().unwrap_or_else(broken)
    })
}

fn convert(name: &str, bytes: &[u8]) -> Result<Import, ImportError> {
    let inside = ImageHrefResolver::default_data_resolver();
    let files = AtomicUsize::new(1);
    let resolvers = Resolvers {
        image_href: ImageHrefResolver {
            resolve_data: Box::new(move |kind, data, options, resolvers| {
                let is_allowed = files.fetch_add(1, Ordering::Relaxed) < MAX_FILES;
                let found = is_allowed.then(|| inside(kind, data, options, resolvers));
                files.fetch_sub(1, Ordering::Relaxed);
                found.flatten()
            }),
            // A link to another file. Following it could tell a stranger's file what is
            // on this computer.
            resolve_string: Box::new(|_, _, _| None),
        },
        font: &FontdbResolver::system(),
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
        layers: 0,
    };
    let place = Place {
        parent: Parent::Node(frame),
        transform: Affine::IDENTITY,
        opacity: 1.0,
    };
    converter.children(tree.root(), place);
    Ok(Import {
        document: converter.document,
        unsupported: converter.unsupported,
    })
}

/// Where the next layers go.
#[derive(Clone, Copy)]
struct Place {
    parent: Parent,
    /// Leads from the file to the parent.
    transform: Affine,
    /// Of the groups around it that have no layer of their own.
    opacity: f64,
}

struct Converter {
    document: Document,
    /// What is missing in the document, in words for the user.
    unsupported: BTreeSet<&'static str>,
    layers: usize,
}

impl Converter {
    fn children(&mut self, group: &usvg::Group, place: Place) {
        for node in group.children() {
            match node {
                usvg::Node::Group(group) => self.group(group, place),
                usvg::Node::Path(path) if path.is_visible() => self.path(path, place),
                usvg::Node::Image(image) if image.is_visible() => self.image(image, place),
                usvg::Node::Path(_) | usvg::Node::Image(_) => {}
                usvg::Node::Text(text) => {
                    if text.flattened().children().is_empty() {
                        self.miss("text in a font that is not installed");
                    }
                    self.children(text.flattened(), place);
                }
            }
        }
    }

    /// Most groups are there for technical reasons, for example to move something. They
    /// become a layer only if they have a name or change how their content looks.
    fn group(&mut self, group: &usvg::Group, mut place: Place) {
        place.opacity *= f64::from(group.opacity().get());
        if let Some(mask) = group.mask() {
            let mode = match mask.kind() {
                usvg::MaskType::Luminance => MaskMode::Brightness,
                usvg::MaskType::Alpha => MaskMode::Alpha,
            };
            if mask.mask().is_some() {
                self.miss("masks of masks");
            }
            let area = affine(group.abs_transform());
            let Some(inside) = self.mask(mask.root(), area, mode, place) else {
                return;
            };
            place = inside;
        }
        if let Some(clip) = group.clip_path() {
            let Some(rect) = clip_rect(group, clip, place.transform) else {
                if clip.clip_path().is_some() {
                    self.miss("clip paths of clip paths");
                }
                let area = affine(group.abs_transform()) * affine(clip.transform());
                if let Some(inside) = self.mask(clip.root(), area, MaskMode::Outline, place) {
                    self.group_content(group, inside);
                }
                return;
            };
            let content = group.abs_stroke_bounding_box().map(to_rect);
            let content = content.map(|content| place.transform.transform_rect_bbox(content));
            if content.is_some_and(|content| rect.union(content) != rect) {
                let mut frame = Node::frame(place.parent, name(group.id(), "Clip"), rect);
                frame.fills.clear();
                frame.opacity = place.opacity;
                let Some(frame) = self.add(frame) else {
                    return;
                };
                place = Place {
                    parent: Parent::Node(frame),
                    transform: Affine::translate(-rect.origin().to_vec2()) * place.transform,
                    opacity: 1.0,
                };
                if group.filters().is_empty() {
                    return self.children(group, place);
                }
            }
        }
        self.group_content(group, place);
    }

    /// Adds a group with a mask, and returns the place for what the mask cuts. `area` leads
    /// from the mask to the file.
    fn mask(
        &mut self,
        mask: &usvg::Group,
        area: Affine,
        mode: MaskMode,
        place: Place,
    ) -> Option<Place> {
        let group = |parent, name| Node::new(parent, name, Rect::ZERO, NodeKind::Group);
        let mut outer = group(place.parent, "Mask group");
        outer.opacity = place.opacity;
        let inside = Place {
            parent: Parent::Node(self.add(outer)?),
            transform: place.transform,
            opacity: 1.0,
        };
        let mut layer = group(inside.parent, "Mask");
        layer.mask = Some(mode);
        let content = Place {
            parent: Parent::Node(self.add(layer)?),
            transform: place.transform * area,
            opacity: 1.0,
        };
        self.children(mask, content);
        Some(inside)
    }

    fn group_content(&mut self, group: &usvg::Group, mut place: Place) {
        let blend = blend(group.blend_mode());
        let effects = self.effects(group, place.transform);
        let has_reason = place.opacity < 1.0 || !group.id().is_empty();
        if blend.is_some() || !effects.is_empty() || (has_reason && group.children().len() > 1) {
            let name = name(group.id(), "Group");
            let mut layer = Node::new(place.parent, name, Rect::ZERO, NodeKind::Group);
            layer.opacity = place.opacity;
            layer.blend = blend;
            layer.effects = effects;
            let Some(layer) = self.add(layer) else {
                return;
            };
            place.parent = Parent::Node(layer);
            place.opacity = 1.0;
        }
        self.children(group, place);
    }

    fn add(&mut self, node: Node) -> Option<NodeId> {
        if self.layers == MAX_LAYERS {
            self.miss("everything after the first 10,000 layers");
            return None;
        }
        self.layers += 1;
        let id = self.document.add_node(node);
        if id.is_none() {
            self.miss("extremely large or deeply nested parts");
        }
        id
    }

    fn miss(&mut self, what: &'static str) {
        self.unsupported.insert(what);
    }

    /// Filters can do much more. We only have an effect for blurs and shadows.
    fn effects(&mut self, group: &usvg::Group, transform: Affine) -> Vec<Effect> {
        let transform = transform * affine(group.abs_transform());
        let scale = transform.determinant().abs().sqrt();
        // Ours is twice the standard deviation, as in CSS.
        let length = |deviation: f32| 2.0 * f64::from(deviation) * scale;
        let mut effects = vec![];
        for filter in group.filters() {
            let kind = match filter.nodes() {
                [node] if node.inputs == [Input::SourceGraphic] => match &node.primitive {
                    Primitive::GaussianBlur(blur) if blur.std_dev_x == blur.std_dev_y => {
                        Some(EffectKind::LayerBlur(Blur::new(length(blur.std_dev_x))))
                    }
                    Primitive::DropShadow(shadow) if shadow.std_dev_x == shadow.std_dev_y => {
                        let offset = Point::new(shadow.dx.into(), shadow.dy.into());
                        let filtra_types::Color { r, g, b, a } = shadow.color;
                        let color = Color::new([r, g, b, a * shadow.opacity]);
                        Some(EffectKind::DropShadow(Shadow {
                            offset: transform * offset - transform.translation().to_point(),
                            blur: length(shadow.std_dev_x),
                            spread: 0.0,
                            color,
                        }))
                    }
                    _ => None,
                },
                _ => None,
            };
            match kind {
                Some(kind) => effects.push(Effect::new(kind)),
                None => self.miss("some filters"),
            }
        }
        effects
    }

    fn path(&mut self, path: &usvg::Path, place: Place) {
        let transform = place.transform * affine(path.abs_transform());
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
        let name = name(path.id(), "Path");
        let mut node = Node::new(place.parent, name, rect, NodeKind::Path(outline));
        node.opacity = place.opacity;
        let to_layer = Affine::translate(-rect.origin().to_vec2()) * transform;
        if let Some(fill) = path.fill() {
            node.fills
                .extend(self.fill(fill.paint(), fill.opacity(), to_layer, size));
        }
        if let Some(stroke) = path.stroke() {
            node.strokes.extend(self.stroke(stroke, to_layer, size));
        }
        if path.paint_order() == PaintOrder::StrokeAndFill && path.stroke().is_some() {
            self.miss("strokes behind fills");
        }
        self.add(node);
    }

    fn image(&mut self, image: &usvg::Image, place: Place) {
        let transform = place.transform * affine(image.abs_transform());
        let bytes = match image.kind() {
            ImageKind::PNG(bytes) | ImageKind::JPEG(bytes) | ImageKind::WEBP(bytes) => bytes,
            ImageKind::SVG(tree) => {
                return self.children(tree.root(), Place { transform, ..place });
            }
            ImageKind::GIF(_) => return self.miss("GIF images"),
        };
        let Ok(asset) = picture::asset(bytes.to_vec()) else {
            return self.miss("damaged images");
        };
        let [a, b, c, d, ..] = transform.as_coeffs();
        let (x, y) = (a.hypot(b), c.hypot(d));
        // The sides of a layer are always at right angles.
        if x == 0.0 || y == 0.0 || (a * c + b * d).abs() > 0.001 * x * y {
            return self.miss("skewed images");
        }
        let size = image.size();
        let size = Size::new(f64::from(size.width()) * x, f64::from(size.height()) * y);
        let kind = NodeKind::Rectangle;
        let mut node = Node::new(
            place.parent,
            name(image.id(), "Image"),
            size.to_rect(),
            kind,
        );
        let turned = transform * Affine::scale_non_uniform(1.0 / x, 1.0 / y);
        node.transform = node.transform.with_affine(turned, size);
        node.opacity = place.opacity;
        node.fills = vec![picture::fill(self.document.add_asset(asset))];
        self.add(node);
    }

    /// `to_layer` leads from the shape in the file to its layer, which has this size.
    fn fill(
        &mut self,
        paint: &usvg::Paint,
        opacity: usvg::Opacity,
        to_layer: Affine,
        size: Size,
    ) -> Option<Fill> {
        let mut gradient = |base: &usvg::BaseGradient, kind, points: Affine| {
            if base.spread_method() != usvg::SpreadMethod::Pad {
                self.miss("repeated gradients");
            }
            let to_layer = to_layer * affine(base.transform()) * points;
            let stop = |stop: &usvg::Stop| GradientStop {
                offset: stop.offset().get().into(),
                color: color(stop.color()).with_alpha(stop.opacity().get()),
            };
            Paint::Gradient(Gradient {
                kind,
                stops: base.stops().iter().map(stop).collect(),
                transform: Gradient::from_layer(to_layer, size),
            })
        };
        let paint = match paint {
            usvg::Paint::Color(plain) => Paint::Solid(color(*plain)),
            usvg::Paint::LinearGradient(linear) => {
                let start = Point::new(linear.x1().into(), linear.y1().into());
                let end = Point::new(linear.x2().into(), linear.y2().into());
                let line = end - start;
                let points = Affine::new([line.x, line.y, -line.y, line.x, start.x, start.y]);
                gradient(linear, GradientKind::Linear, points)
            }
            usvg::Paint::RadialGradient(radial) => {
                let is_centered = radial.fx() == radial.cx() && radial.fy() == radial.cy();
                let center = (f64::from(radial.cx()), f64::from(radial.cy()));
                let points = Affine::translate(center) * Affine::scale(radial.r().get().into());
                let paint = gradient(radial, GradientKind::Radial, points);
                if !is_centered || radial.fr().get() > 0.0 {
                    self.miss("moved centers of gradients");
                }
                paint
            }
            usvg::Paint::Pattern(_) => {
                self.miss("patterns");
                return None;
            }
        };
        Some(Fill {
            paint,
            opacity: f64::from(opacity.get()),
            ..Fill::solid(Color::hex(0))
        })
    }

    fn stroke(&mut self, stroke: &usvg::Stroke, to_layer: Affine, size: Size) -> Option<Stroke> {
        let scale = to_layer.determinant().abs().sqrt();
        let dashes = stroke.dasharray().and_then(|list| {
            let is_same = |list: &[f32]| list.chunks(2).all(|pair| *pair == list[..2]);
            if list.len() < 2 || !is_same(list) || stroke.dashoffset() != 0.0 {
                self.miss("dashes of different lengths");
                return None;
            }
            Some(Dashes {
                length: round(f64::from(list[0]) * scale),
                gap: round(f64::from(list[1]) * scale),
            })
        });
        // Rounded to nothing, they would not be valid.
        let dashes = dashes.filter(|dashes| dashes.length + dashes.gap > 0.0);
        // Our strokes are equally wide everywhere, even if the file stretches them.
        let [a, b, c, d, ..] = to_layer.as_coeffs();
        if (a.hypot(b) - c.hypot(d)).abs() > 0.01 * a.hypot(b) {
            self.miss("stretched strokes");
        }
        Some(Stroke {
            fill: self.fill(stroke.paint(), stroke.opacity(), to_layer, size)?,
            width: round(f64::from(stroke.width().get()) * scale),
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
            position: StrokePosition::Center,
            dashes,
            sides: None,
        })
    }
}

fn blend(mode: usvg::BlendMode) -> Option<BlendMode> {
    Some(match mode {
        usvg::BlendMode::Normal => return None,
        usvg::BlendMode::Multiply => BlendMode::Multiply,
        usvg::BlendMode::Screen => BlendMode::Screen,
        usvg::BlendMode::Overlay => BlendMode::Overlay,
        usvg::BlendMode::Darken => BlendMode::Darken,
        usvg::BlendMode::Lighten => BlendMode::Lighten,
        usvg::BlendMode::ColorDodge => BlendMode::ColorDodge,
        usvg::BlendMode::ColorBurn => BlendMode::ColorBurn,
        usvg::BlendMode::HardLight => BlendMode::HardLight,
        usvg::BlendMode::SoftLight => BlendMode::SoftLight,
        usvg::BlendMode::Difference => BlendMode::Difference,
        usvg::BlendMode::Exclusion => BlendMode::Exclusion,
        usvg::BlendMode::Hue => BlendMode::Hue,
        usvg::BlendMode::Saturation => BlendMode::Saturation,
        usvg::BlendMode::Color => BlendMode::Color,
        usvg::BlendMode::Luminosity => BlendMode::Luminosity,
        usvg::BlendMode::PlusLighter => BlendMode::LinearDodge,
    })
}

fn name<'a>(id: &'a str, default: &'a str) -> &'a str {
    if id.is_empty() { default } else { id }
}

fn color(color: usvg::Color) -> Color {
    let rgb = [color.red, color.green, color.blue].map(u32::from);
    Color::hex(rgb[0] << 16 | rgb[1] << 8 | rgb[2])
}

fn to_rect(rect: usvg::Rect) -> Rect {
    let [left, top] = [rect.left(), rect.top()].map(f64::from);
    let [right, bottom] = [rect.right(), rect.bottom()].map(f64::from);
    Rect::new(left, top, right, bottom)
}

/// The clip path, if it is a single upright rectangle. A frame can only cut off these.
fn clip_rect(group: &usvg::Group, clip: &usvg::ClipPath, transform: Affine) -> Option<Rect> {
    let mut root = clip.root();
    while let [usvg::Node::Group(only)] = root.children() {
        root = only;
    }
    let [usvg::Node::Path(path)] = root.children() else {
        return None;
    };
    let transforms = [
        group.abs_transform(),
        clip.transform(),
        path.abs_transform(),
    ];
    let transform = transforms
        .map(affine)
        .iter()
        .fold(transform, |all, next| all * *next);
    let shape = outline(path.data(), transform);
    let bounds = shape.bounding_box();
    // No other shape fills its bounds completely.
    let is_rect = (shape.area().abs() - bounds.area()).abs() <= 1e-6 * bounds.area();
    (is_rect && clip.clip_path().is_none()).then_some(bounds)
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

    /// This would end the test program, and not only fail.
    #[test]
    fn deeply_nested_files_do_not_use_up_the_stack() {
        let file = |levels: usize, inside: &str| {
            let (open, close) = ("<g opacity='0.5'>".repeat(levels), "</g>".repeat(levels));
            let head = "<svg xmlns='http://www.w3.org/2000/svg' width='9' height='9'>";
            format!("{head}{open}<path d='M0 0h1v1z'/>{inside}{close}</svg>")
        };
        assert!(read("Deep", file(100_000, "").as_bytes()).is_err());
        let mut nested = file(1000, "");
        for _ in 0..4 {
            let bytes = nested.bytes().map(|byte| format!("%{byte:02X}"));
            let link = format!("data:image/svg+xml,{}", bytes.collect::<String>());
            nested = file(
                1000,
                &format!("<image width='9' height='9' href='{link}'/>"),
            );
        }
        let document = read("Deep", nested.as_bytes()).unwrap().document;
        assert_eq!(document.pages()[0].children.len(), 1);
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
    fn groups_stay_only_if_they_mean_something() {
        let nested = r#"<g><g transform="scale(2)"><g id="Pair"><path d="M0 0h1"/><path d="M0 0v1h1"/></g></g></g>"#;
        let document = import(nested).document;
        let frame = document.pages()[0].children[0];
        let children = |id| document.node(id).unwrap().children.clone();
        let [group] = children(frame)[..] else {
            panic!("one group");
        };
        assert_eq!(document.node(group).unwrap().name, "Pair");
        assert_eq!(children(group).len(), 2);
    }

    #[test]
    fn hostile_files_do_no_harm() {
        let deep = "<g opacity='.9'><path d='M0 0h9v9'/>".repeat(900) + &"</g>".repeat(900);
        let deep = import(&deep);
        let what = "extremely large or deeply nested parts";
        assert_eq!(Vec::from_iter(deep.unsupported), [what]);

        // Every step uses the one before ten times.
        let mut uses = "<defs><path id='u0' d='M0 0h9v9'/>".to_owned();
        for step in 1..=5 {
            let link = format!("<use href='#u{}'/>", step - 1).repeat(10);
            uses += &format!("<g id='u{step}'>{link}</g>");
        }
        let uses = import(&(uses + "</defs><use href='#u5'/>"));
        let what = "everything after the first 10,000 layers";
        assert_eq!(Vec::from_iter(uses.unsupported), [what]);
    }

    #[test]
    fn other_files_are_never_read() {
        let file = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../draftnook-render/tests/reference/images.png"
        );
        assert!(std::path::Path::new(file).exists());
        let image = format!(r#"<image width="9" height="9" href="{file}"/>"#);
        let document = import(&image).document;
        let frame = document.node(document.pages()[0].children[0]).unwrap();
        assert!(frame.children.is_empty());
    }

    #[test]
    fn blurs_and_shadows_become_effects() {
        let content = r##"<filter id="b"><feGaussianBlur stdDeviation="2"/></filter><filter id="s"><feDropShadow dx="1" dy="3" stdDeviation="1" flood-color="#FF0000" flood-opacity=".5"/></filter><g transform="scale(2)"><rect width="9" height="9" filter="url(#b)"/><rect width="9" height="9" filter="url(#s)"/></g>"##;
        let import = import(content);
        assert!(import.unsupported.is_empty());
        let document = import.document;
        let frame = document.node(document.pages()[0].children[0]).unwrap();
        let effect = |index: usize| {
            let layer = document.node(frame.children[index]).unwrap();
            assert_eq!(layer.effects.len(), 1);
            layer.effects[0].kind
        };
        assert_eq!(effect(0), EffectKind::LayerBlur(Blur::new(8.0)));
        let EffectKind::DropShadow(shadow) = effect(1) else {
            panic!("no shadow");
        };
        assert_eq!(
            (shadow.offset.x, shadow.offset.y, shadow.blur),
            (2.0, 6.0, 4.0)
        );
        assert_eq!(shadow.color, Color::hex(0xFF0000).with_alpha(0.5));
    }

    #[test]
    fn missing_parts_are_named() {
        let blurred = r#"<filter id="f"><feMorphology radius="2"/></filter><rect width="9" height="9" filter="url(#f)" stroke="red" stroke-dasharray="2 1 3 1"/>"#;
        let unsupported = import(blurred).unsupported;
        assert_eq!(
            Vec::from_iter(unsupported),
            ["dashes of different lengths", "some filters"]
        );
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
