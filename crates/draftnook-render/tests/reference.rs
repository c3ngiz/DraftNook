//! Compares small pictures with saved ones in `tests/reference/`.
//!
//! After an intended change, write new ones and look at them before committing:
//! `$env:UPDATE_REFERENCE=1; cargo test -p draftnook-render; $env:UPDATE_REFERENCE=$null`

// Clippy only knows that functions marked #[test] are tests, not their helpers.
#![allow(clippy::unwrap_used)]

use std::path::Path;

use draftnook_doc::kurbo::{Affine, BezPath, Point, Rect, Size};
use draftnook_doc::{
    Asset, AssetId, BlendMode, Blur, BooleanOperation, Color, Dashes, Document, Effect, EffectKind,
    FileId, Fill, FillRule, Glass, Gradient, GradientKind, GradientStop, ImageFormat, ImageMode,
    LineCap, LineEnd, LineJoin, MaskMode, Node, NodeKind, Noise, Op, Outline, Paint, Parent,
    Progress, Prop, Shadow, Stroke, StrokePosition, TextAlign, TextCase, TextContent, TextList,
    TextSizing, Texture, VerticalAlign, home_screens,
};
use draftnook_render::{Pixmap, render};
use draftnook_text::Fonts;

/// Processors can round differently. Nobody sees a difference of 2 out of 255.
const TOLERANCE: u8 = 2;

#[test]
fn overlapping_transparent_rectangles() {
    let mut document = Document::new();
    let page = document.add_page("Page 1");
    for (rect, color) in [
        (Rect::new(10.0, 10.0, 80.0, 60.0), 0xF2A33A),
        (Rect::new(40.0, 30.0, 110.0, 80.0), 0x7C3AED),
    ] {
        let color = Color::hex(color).with_alpha(0.5);
        let node = Node::rectangle(Parent::Page(page), "Rectangle", rect, color);
        document.add_node(node).unwrap();
    }
    compare("overlapping", &document, Affine::IDENTITY);
}

#[test]
fn boolean_groups() {
    let mut document = Document::new();
    let page = document.add_page("Page 1");
    let group = |parent, (x, y): (f64, f64), operation| {
        let rect = Rect::from_origin_size((x, y), (0.0, 0.0));
        let mut node = Node::new(parent, "Group", rect, NodeKind::Boolean { operation });
        node.fills = vec![Fill::solid(Color::hex(0x7C3AED))];
        node.strokes = vec![Stroke::border(Color::hex(0xF2A33A), 2.0)];
        node
    };
    for (operation, at) in [
        (BooleanOperation::Union, (10.0, 5.0)),
        (BooleanOperation::Subtract, (65.0, 5.0)),
        (BooleanOperation::Intersect, (10.0, 45.0)),
        (BooleanOperation::Exclude, (65.0, 45.0)),
    ] {
        let outer = group(Parent::Page(page), at, operation);
        let outer = document.add_node(outer).unwrap();
        // The first part is a ring, which is a boolean group itself.
        let ring = group(Parent::Node(outer), (0.0, 0.0), BooleanOperation::Subtract);
        let ring = document.add_node(ring).unwrap();
        let round = NodeKind::FULL_ELLIPSE;
        for (parent, rect, kind) in [
            (ring, Rect::new(0.0, 0.0, 30.0, 30.0), round.clone()),
            (ring, Rect::new(8.0, 8.0, 22.0, 22.0), round),
            (
                outer,
                Rect::new(15.0, 12.0, 45.0, 35.0),
                NodeKind::Rectangle,
            ),
        ] {
            let node = Node::shape(Parent::Node(parent), "Part", rect, Color::hex(0), kind);
            document.add_node(node).unwrap();
        }
    }
    compare("boolean_groups", &document, Affine::IDENTITY);
}

#[test]
fn blend_modes() {
    let mut document = Document::new();
    let page = Parent::Page(document.add_page("Page 1"));
    let colors = [0x7C3AED, 0xF2A33A, 0xFFFFFF].map(Color::hex);
    let mut back = Node::rectangle(page, "Back", Rect::new(0.0, 0.0, 120.0, 90.0), colors[0]);
    let down = Affine::rotate(std::f64::consts::FRAC_PI_2);
    back.fills = vec![gradient(GradientKind::Linear, &colors, down)];
    document.add_node(back).unwrap();
    // The upper half of each square belongs to the layer, and the lower half to its fill.
    for (index, (mode, name)) in BlendMode::ALL.into_iter().enumerate() {
        let (column, row) = ((index % 6) as f64, (index / 6) as f64);
        let at = Point::new(4.0 + column * 19.0, 4.0 + row * 28.0);
        let rect = Rect::from_origin_size(at, (16.0, 12.0));
        let colors = [0xCC4010, 0x20A0C0].map(|color| Color::hex(color).with_alpha(0.9));
        let fill = gradient(GradientKind::Linear, &colors, Affine::IDENTITY);
        let mut layer = Node::rectangle(page, name, rect, colors[0]);
        layer.fills = vec![fill.clone()];
        layer.blend = Some(mode);
        document.add_node(layer).unwrap();
        let below = rect + draftnook_doc::kurbo::Vec2::new(0.0, 12.0);
        let mut layer = Node::rectangle(page, name, below, colors[0]);
        layer.fills = vec![Fill {
            blend: mode,
            ..fill
        }];
        document.add_node(layer).unwrap();
    }
    compare("blend_modes", &document, Affine::IDENTITY);
}

/// Multiplying reaches through a frame with round corners that cuts its content, but not out
/// of one that is transparent or has a mode of its own.
#[test]
fn layers_see_the_colors_behind_their_frame() {
    let color = |opacity, blend, clip| {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let rect = Rect::new(0.0, 0.0, 60.0, 60.0);
        let back = Node::rectangle(page, "Back", rect, Color::hex(0xFF0000));
        document.add_node(back).unwrap();
        let mut frame = Node::frame(page, "Frame", rect);
        frame.fills.clear();
        frame.kind = NodeKind::Frame { clip };
        frame.corner_radii = [20.0; 4];
        (frame.opacity, frame.blend) = (opacity, blend);
        let frame = Parent::Node(document.add_node(frame).unwrap());
        let mut layer = Node::rectangle(frame, "Layer", rect, Color::hex(0x00FF00));
        layer.blend = Some(BlendMode::Multiply);
        document.add_node(layer).unwrap();
        let id = document.pages()[0].id;
        let scene = draftnook_scene::build(&document, id, &Fonts::new());
        let picture = render(&scene, Affine::IDENTITY, 60, 60).unwrap();
        let [corner, center] = [(1, 1), (30, 30)].map(|(x, y)| {
            let pixel = picture.pixel(x, y).unwrap();
            [pixel.red(), pixel.green(), pixel.blue()]
        });
        assert_eq!(corner, if clip { [255, 0, 0] } else { center });
        center
    };
    for clip in [false, true] {
        assert_eq!(color(1.0, None, clip), [0, 0, 0]);
        assert_eq!(color(1.0, Some(BlendMode::Normal), clip), [0, 255, 0]);
    }
}

#[test]
fn smooth_corners() {
    let mut document = Document::new();
    let page = Parent::Page(document.add_page("Page 1"));
    for (column, smoothing) in [0.0, 0.6, 1.0].into_iter().enumerate() {
        let x = 5.0 + 38.0 * column as f64;
        for (y, height, position) in [
            (5.0, 34.0, StrokePosition::Inside),
            (46.0, 34.0, StrokePosition::Outside),
        ] {
            let rect = Rect::new(x, y, x + 34.0, y + height);
            let mut node = Node::rectangle(page, "Icon", rect, Color::hex(0x7C3AED));
            node.corner_radii = [9.0; 4];
            node.corner_smoothing = smoothing;
            node.strokes = vec![Stroke {
                position,
                ..Stroke::solid(Color::hex(0xF2A33A), 3.0)
            }];
            document.add_node(node).unwrap();
        }
    }
    compare("smooth_corners", &document, Affine::IDENTITY);
}

#[test]
fn grain() {
    let mut document = Document::new();
    let page = Parent::Page(document.add_page("Page 1"));
    let noise = EffectKind::Noise(Noise {
        size: 2.0,
        density: 0.3,
        color: Color::hex(0),
    });
    let texture = EffectKind::Texture(Texture {
        size: 5.0,
        depth: 3.0,
    });
    for (index, effects) in [vec![noise], vec![texture], vec![noise, texture]]
        .into_iter()
        .enumerate()
    {
        let x = 5.0 + 38.0 * index as f64;
        let rect = Rect::new(x, 10.0, x + 34.0, 80.0);
        let mut node = Node::rectangle(page, "Paper", rect, Color::hex(0xF2A33A));
        node.corner_radii = [8.0; 4];
        node.effects = effects.into_iter().map(Effect::new).collect();
        document.add_node(node).unwrap();
    }
    compare("grain", &document, Affine::IDENTITY);
}

/// Stripes with a pane on them.
fn pane(effect: EffectKind) -> Document {
    let mut document = Document::new();
    let page = Parent::Page(document.add_page("Page 1"));
    for column in 0..12 {
        let x = f64::from(column) * 10.0;
        let color = Color::hex(if column % 2 == 0 { 0x7C3AED } else { 0xF2A33A });
        let rect = Rect::new(x, 0.0, x + 10.0, 90.0);
        let stripe = Node::rectangle(page, "Stripe", rect, color);
        document.add_node(stripe).unwrap();
    }
    let rect = Rect::new(15.0, 15.0, 105.0, 75.0);
    let color = Color::hex(0xFFFFFF).with_alpha(0.1);
    let mut node = Node::rectangle(page, "Glass", rect, color);
    node.corner_radii = [20.0; 4];
    node.effects = vec![Effect::new(effect)];
    document.add_node(node).unwrap();
    document
}

#[test]
fn glass() {
    let blur = Blur::new(3.0);
    let glass = |strength| {
        EffectKind::Glass(Glass {
            blur,
            depth: 14.0,
            strength,
            angle: -45.0,
        })
    };
    compare("glass", &pane(glass(0.8)), Affine::IDENTITY);
    let picture = |effect| {
        let document = pane(effect);
        let page = document.pages()[0].id;
        let scene = draftnook_scene::build(&document, page, &Fonts::new());
        render(&scene, Affine::IDENTITY, 120, 90).unwrap()
    };
    let (none, only_blur) = (
        picture(glass(0.0)),
        picture(EffectKind::BackgroundBlur(blur)),
    );
    assert_eq!(none.data(), only_blur.data());
}

#[test]
fn glass_shows_what_is_behind_it_now() {
    let mut document = pane(EffectKind::BackgroundBlur(Blur::new(3.0)));
    let page = document.pages()[0].clone();
    let picture = |document: &Document| {
        let scene = draftnook_scene::build(document, page.id, &Fonts::new());
        render(&scene, Affine::IDENTITY, 120, 90).unwrap()
    };
    let before = picture(&document);
    // The second time, the blurry picture comes from the cache.
    assert_eq!(before.data(), picture(&document).data());
    let fills = Prop::Fills(vec![Fill::solid(Color::hex(0))]);
    let stripe = page.children[5];
    let change = Op::Set {
        node: stripe,
        prop: fills,
    };
    document.apply(change).unwrap();
    let after = picture(&document);
    assert_ne!(before.pixel(55, 45), after.pixel(55, 45));
    assert_eq!(before.pixel(90, 45), after.pixel(90, 45));
}

#[test]
fn blurs() {
    let mut document = Document::new();
    let page = Parent::Page(document.add_page("Page 1"));
    let mut add = |parent, rect, color, effect: Option<EffectKind>| {
        let mut node = Node::frame(parent, "Layer", rect);
        node.fills = vec![Fill::solid(color)];
        node.corner_radii = [6.0; 4];
        node.effects = effect.into_iter().map(Effect::new).collect();
        Parent::Node(document.add_node(node).unwrap())
    };
    for column in 0..6 {
        let x = f64::from(column) * 20.0;
        let color = Color::hex(if column % 2 == 0 { 0x7C3AED } else { 0xF2A33A });
        add(page, Rect::new(x, 0.0, x + 20.0, 60.0), color, None);
    }
    let white = Color::hex(0xFFFFFF);
    let ink = Color::hex(0);
    let glass = EffectKind::BackgroundBlur(Blur::new(12.0));
    let card = Rect::new(10.0, 10.0, 80.0, 50.0);
    // What is inside of the glass stays sharp.
    let card = add(page, card, white.with_alpha(0.3), Some(glass));
    add(card, Rect::new(10.0, 10.0, 40.0, 14.0), ink, None);
    let soft = EffectKind::LayerBlur(Blur::new(5.0));
    let soft = add(page, Rect::new(90.0, 20.0, 112.0, 80.0), white, Some(soft));
    add(soft, Rect::new(5.0, 5.0, 17.0, 55.0), ink, None);
    compare("blurs", &document, Affine::IDENTITY);
}

#[test]
fn progressive_blurs() {
    let mut document = Document::new();
    let page = Parent::Page(document.add_page("Page 1"));
    let mut add = |parent, rect, color, effect: Option<EffectKind>| {
        let mut node = Node::frame(parent, "Layer", rect);
        node.fills = vec![Fill::solid(color)];
        node.effects = effect.into_iter().map(Effect::new).collect();
        Parent::Node(document.add_node(node).unwrap())
    };
    let (white, ink) = (Color::hex(0xFFFFFF), Color::hex(0));
    // Sharp on the left, blurry on the right.
    let progress = Progress {
        start: Point::new(0.3, 0.5),
        end: Point::new(0.9, 0.5),
    };
    for (y, is_background) in [(10.0, false), (50.0, true)] {
        let blur = Blur {
            progress: Some(progress),
            ..Blur::new(8.0)
        };
        let row = Rect::new(20.0, y, 100.0, y + 30.0);
        let row = match is_background {
            false => add(page, row, white, Some(EffectKind::LayerBlur(blur))),
            true => add(page, row, white, None),
        };
        for column in 0..8 {
            let x = f64::from(column) * 10.0;
            add(row, Rect::new(x, 0.0, x + 5.0, 30.0), ink, None);
        }
        if is_background {
            let glass = EffectKind::BackgroundBlur(blur);
            let rect = Rect::new(20.0, y, 100.0, y + 30.0);
            add(page, rect, white.with_alpha(0.0), Some(glass));
        }
    }
    compare("progressive_blurs", &document, Affine::IDENTITY);
}

#[test]
fn masks() {
    let mut document = Document::new();
    let page = document.add_page("Page 1");
    let mut add = |parent, (x, y): (f64, f64), size: f64, color, kind, mask| {
        let rect = Rect::from_origin_size((x, y), (size, size));
        let mut node = Node::shape(parent, "Layer", rect, Color::hex(color), kind);
        node.mask = mask;
        document.add_node(node).unwrap()
    };
    let round = NodeKind::FULL_ELLIPSE;
    let mut group = |at| {
        let group = add(Parent::Page(page), at, 0.0, 0, NodeKind::Group, None);
        Parent::Node(group)
    };
    let places = [(5.0, 5.0), (45.0, 5.0), (85.0, 5.0), (5.0, 45.0)];
    let groups = places.map(&mut group);
    let modes = [MaskMode::Alpha, MaskMode::Outline, MaskMode::Brightness];
    let mut masks = vec![];
    for (group, mode) in groups.into_iter().zip(modes) {
        masks.push(add(
            group,
            (0.0, 0.0),
            30.0,
            0x808080,
            round.clone(),
            Some(mode),
        ));
        add(group, (0.0, 0.0), 30.0, 0x7C3AED, NodeKind::Rectangle, None);
        add(
            group,
            (15.0, 15.0),
            30.0,
            0xF2A33A,
            NodeKind::Rectangle,
            None,
        );
    }
    // Only what is inside of both circles is visible.
    let mode = Some(MaskMode::Alpha);
    add(groups[3], (0.0, 0.0), 30.0, 0, round.clone(), mode);
    add(groups[3], (15.0, 0.0), 30.0, 0, round, mode);
    add(
        groups[3],
        (0.0, 0.0),
        45.0,
        0x7C3AED,
        NodeKind::Rectangle,
        None,
    );
    // Half transparent, which makes no difference for the outline.
    for mask in masks {
        let prop = Prop::Opacity(0.5);
        document.apply(Op::Set { node: mask, prop }).unwrap();
    }
    compare("masks", &document, Affine::IDENTITY);
    let scene = draftnook_scene::build(&document, page, &Fonts::new());
    // The corner of the rectangle is cut away.
    assert_eq!(scene.hit_test(Point::new(6.0, 6.0)), None);
    assert!(scene.hit_test(Point::new(20.0, 20.0)).is_some());
}

/// Not a comparison with a file, but of a stroke with the area that it covers.
#[test]
fn outlined_strokes_look_the_same() {
    let star = NodeKind::Star {
        points: 5,
        inner_ratio: 0.5,
    };
    let line = NodeKind::Line {
        start: LineEnd::Plain,
        end: LineEnd::Arrow,
    };
    let dashes = Some(Dashes {
        length: 12.0,
        gap: 9.0,
    });
    for kind in [NodeKind::Rectangle, NodeKind::FULL_ELLIPSE, star, line] {
        for position in [
            StrokePosition::Inside,
            StrokePosition::Center,
            StrokePosition::Outside,
        ] {
            for (dashes, cap, join) in [
                (None, LineCap::Butt, LineJoin::Miter),
                (dashes, LineCap::Round, LineJoin::Round),
                (dashes, LineCap::Butt, LineJoin::Bevel),
            ] {
                let mut document = Document::new();
                let page = document.add_page("Page 1");
                let mut rect = Rect::new(20.0, 20.0, 100.0, 70.0);
                if let NodeKind::Line { .. } = kind {
                    rect.y1 = rect.y0;
                }
                let mut node = Node::new(Parent::Page(page), "Shape", rect, kind.clone());
                node.transform.rotation = 8.0;
                let mut stroke = Stroke::solid(Color::hex(0x7C3AED), 7.0);
                (stroke.dashes, stroke.cap, stroke.join) = (dashes, cap, join);
                stroke.position = position;
                node.strokes = vec![stroke.clone()];
                document.add_node(node).unwrap();

                let mut scene = draftnook_scene::build(&document, page, &Fonts::new());
                let before = render(&scene, Affine::IDENTITY, 120, 90).unwrap();
                let item = &mut scene.items[0];
                item.path = item.stroke_area(&stroke).unwrap();
                item.fills = vec![stroke.fill];
                item.strokes = vec![];
                let after = render(&scene, Affine::IDENTITY, 120, 90).unwrap();
                let alphas = before.pixels().iter().zip(after.pixels());
                let differ = alphas.filter(|(a, b)| a.alpha().abs_diff(b.alpha()) > 128);
                let differ = differ.count();
                // Dashes on a curve may end a little earlier or later.
                assert!(
                    differ < if dashes.is_some() { 25 } else { 5 },
                    "{kind:?} {position:?} {cap:?}: {differ} pixels"
                );
            }
        }
    }
}

#[test]
fn rotated_and_zoomed() {
    let mut document = Document::new();
    let page = document.add_page("Page 1");
    let rect = Rect::new(10.0, 15.0, 50.0, 30.0);
    let color = Color::hex(0x0F766E);
    let mut node = Node::rectangle(Parent::Page(page), "Rectangle", rect, color);
    node.transform.rotation = 30.0;
    document.add_node(node).unwrap();
    compare("rotated_and_zoomed", &document, Affine::scale(2.0));
}

#[test]
fn frames_clip_their_content() {
    let mut document = Document::new();
    let page = document.add_page("Page 1");
    // A round frame inside a turned one, each with a layer that sticks out.
    let mut turned = Node::frame(
        Parent::Page(page),
        "Turned",
        Rect::new(15.0, 15.0, 95.0, 75.0),
    );
    turned.transform.rotation = 10.0;
    let turned = document.add_node(turned).unwrap();
    let mut round = Node::frame(
        Parent::Node(turned),
        "Round",
        Rect::new(30.0, 20.0, 100.0, 50.0),
    );
    round.corner_radii = [15.0, 0.0, 0.0, 15.0];
    round.fills = vec![Fill::solid(Color::hex(0xE4E2DD))];
    let round = document.add_node(round).unwrap();
    for (parent, rect, color) in [
        (turned, Rect::new(-20.0, -10.0, 40.0, 10.0), 0xF2A33A),
        (round, Rect::new(-20.0, 10.0, 90.0, 60.0), 0x7C3AED),
    ] {
        let color = Color::hex(color);
        let node = Node::rectangle(Parent::Node(parent), "Rectangle", rect, color);
        document.add_node(node).unwrap();
    }
    compare("clipped", &document, Affine::IDENTITY);
}

#[test]
fn paths() {
    let mut document = Document::new();
    let page = Parent::Page(document.add_page("Page 1"));
    // Both squares run in the same direction.
    let squares = "M0 0H30V30H0ZM8 8H22V22H8Z";
    let heart = "M15 30C-15 10 5 -10 15 6C25 -10 45 10 15 30Z";
    // Stretched to twice its width, and open at the right.
    let open = "M30 0C0 0 0 30 30 30";
    let shapes = [
        (squares, FillRule::NonZero, Rect::new(5.0, 5.0, 35.0, 35.0)),
        (squares, FillRule::EvenOdd, Rect::new(45.0, 5.0, 75.0, 35.0)),
        (heart, FillRule::NonZero, Rect::new(80.0, 5.0, 110.0, 35.0)),
        (open, FillRule::NonZero, Rect::new(10.0, 45.0, 70.0, 75.0)),
    ];
    for (path, fill_rule, rect) in shapes {
        let kind = NodeKind::Path(Outline {
            path: BezPath::from_svg(path).unwrap(),
            size: Size::new(30.0, 30.0),
            fill_rule,
        });
        let mut node = Node::shape(page, "Path", rect, Color::hex(0xF2A33A), kind);
        node.strokes = vec![Stroke::solid(Color::hex(0x1B1A18), 2.0)];
        document.add_node(node).unwrap();
    }
    compare("paths", &document, Affine::IDENTITY);
}

/// Adds a picture whose pixels are calculated.
fn add_picture(
    document: &mut Document,
    [width, height]: [u32; 2],
    color: impl Fn(f64, f64) -> [u8; 3],
) -> AssetId {
    let mut pixmap = Pixmap::new(width, height).unwrap();
    let pixels = pixmap.data_mut().as_chunks_mut::<4>().0;
    for (index, pixel) in pixels.iter_mut().enumerate() {
        let index = index as u32;
        let [red, green, blue] = color((index % width).into(), (index / width).into());
        *pixel = [red, green, blue, 255];
    }
    document.add_asset(Asset {
        format: ImageFormat::Png,
        width,
        height,
        bytes: pixmap.encode_png().unwrap().into(),
    })
}

fn image_layer(parent: Parent, rect: Rect, asset: AssetId, mode: ImageMode) -> Node {
    let mut node = Node::rectangle(parent, "Image", rect, Color::hex(0));
    node.fills[0].paint = Paint::Image { asset, mode };
    node
}

#[test]
fn caps_and_joins() {
    let mut document = Document::new();
    let page = Parent::Page(document.add_page("Page 1"));
    let corners = [
        (LineCap::Butt, LineJoin::Miter),
        (LineCap::Round, LineJoin::Round),
        (LineCap::Square, LineJoin::Bevel),
    ];
    for (index, (cap, join)) in corners.into_iter().enumerate() {
        let y = 12.0 + 27.0 * index as f64;
        let rect = Rect::new(15.0, y, 105.0, y + 15.0);
        let kind = NodeKind::Path(Outline {
            path: BezPath::from_svg("M0 0H60L30 15H90").unwrap(),
            size: rect.size(),
            fill_rule: FillRule::NonZero,
        });
        let mut node = Node::new(page, "Path", rect, kind);
        node.strokes = vec![Stroke {
            cap,
            join,
            ..Stroke::solid(Color::hex(0x0F766E), 8.0)
        }];
        document.add_node(node).unwrap();
    }
    compare("caps_and_joins", &document, Affine::IDENTITY);
}

#[test]
fn images() {
    let mut document = Document::new();
    // A yellow sun on the left of a sky that gets brighter.
    let asset = add_picture(&mut document, [40, 20], |x, y| {
        match (x - 10.0).hypot(y - 10.0) < 7.0 {
            true => [250, 200, 40],
            false => [60, 90, (100.0 + 3.5 * x) as u8],
        }
    });
    let page = Parent::Page(document.add_page("Page 1"));
    let left = ImageMode::Crop(Rect::new(0.0, 0.0, 0.5, 1.0));
    let modes = [
        ImageMode::Fill,
        ImageMode::Fit,
        left,
        ImageMode::Tile { scale: 0.25 },
    ];
    for (index, mode) in modes.into_iter().enumerate() {
        let x = 5.0 + 28.0 * index as f64;
        let top = Rect::new(x, 5.0, x + 25.0, 40.0);
        let mut node = image_layer(page, top, asset, mode);
        node.strokes = vec![Stroke::solid(Color::hex(0x1B1A18), 1.0)];
        document.add_node(node.clone()).unwrap();
        // Below: turned, round and half transparent.
        node.transform.position.y = 48.0;
        node.transform.rotation = 20.0;
        node.kind = NodeKind::FULL_ELLIPSE;
        node.fills[0].opacity = 0.5;
        document.add_node(node).unwrap();
    }
    compare("images", &document, Affine::IDENTITY);
}

#[test]
fn a_photo_at_a_tenth_of_its_size() {
    let mut document = Document::new();
    let page = Parent::Page(document.add_page("Page 1"));
    // Thin lines that lie closer and closer. Skipping pixels would turn them into noise.
    let asset = add_picture(&mut document, [1200, 900], |x, y| {
        let wave = (x * x / 900.0 + y).sin();
        [(127.0 + 127.0 * wave) as u8; 3]
    });
    let rect = Rect::new(0.0, 0.0, 1200.0, 900.0);
    let node = image_layer(page, rect, asset, ImageMode::Fill);
    document.add_node(node).unwrap();
    compare("photo", &document, Affine::scale(0.1));
}

#[test]
fn a_transparent_layer_is_drawn_as_one() {
    let mut document = Document::new();
    let page = Parent::Page(document.add_page("Page 1"));
    let behind = Rect::new(0.0, 40.0, 120.0, 50.0);
    let behind = Node::rectangle(page, "Behind", behind, Color::hex(0x1B1A18));
    document.add_node(behind).unwrap();
    // Two children overlap each other and the edge of a turned frame.
    let mut group = Node::frame(page, "Group", Rect::new(15.0, 15.0, 95.0, 75.0));
    group.transform.rotation = 10.0;
    group.opacity = 0.5;
    let group = Parent::Node(document.add_node(group).unwrap());
    for (rect, color) in [
        (Rect::new(-10.0, 10.0, 50.0, 40.0), 0xF2A33A),
        (Rect::new(30.0, 25.0, 100.0, 55.0), 0x7C3AED),
    ] {
        let node = Node::rectangle(group, "Rectangle", rect, Color::hex(color));
        document.add_node(node).unwrap();
    }
    compare("group_opacity", &document, Affine::IDENTITY);
}

#[test]
fn later_fills_and_strokes_are_in_front() {
    let mut document = Document::new();
    let page = Parent::Page(document.add_page("Page 1"));
    let rect = Rect::new(20.0, 20.0, 100.0, 70.0);
    let mut node = Node::rectangle(page, "Rectangle", rect, Color::hex(0xF2A33A));
    let mut half = Fill::solid(Color::hex(0x7C3AED));
    half.opacity = 0.5;
    let mut hidden = Fill::solid(Color::hex(0));
    hidden.visible = false;
    node.fills.extend([half, hidden]);
    node.strokes = [(0x1B1A18, 16.0), (0xF2A33A, 4.0)]
        .map(|(color, width)| Stroke::solid(Color::hex(color), width))
        .to_vec();
    document.add_node(node).unwrap();
    compare("several_paints", &document, Affine::IDENTITY);
}

#[test]
fn ellipses() {
    let mut document = Document::new();
    let page = document.add_page("Page 1");
    for (index, (start, sweep, inner_radius)) in [
        (0.0, 360.0, 0.0),
        (-90.0, 270.0, 0.0),
        (0.0, 360.0, 0.6),
        (180.0, 180.0, 0.6),
    ]
    .into_iter()
    .enumerate()
    {
        let origin = (
            (index % 2) as f64 * 55.0 + 5.0,
            (index / 2) as f64 * 43.0 + 4.0,
        );
        let rect = Rect::from_origin_size(origin, (50.0, 38.0));
        let kind = NodeKind::Ellipse {
            start,
            sweep,
            inner_radius,
        };
        let color = Color::hex(0x0F766E);
        let node = Node::shape(Parent::Page(page), "Ellipse", rect, color, kind);
        document.add_node(node).unwrap();
    }
    compare("ellipses", &document, Affine::IDENTITY);
}

#[test]
fn lines_and_arrows() {
    let mut document = Document::new();
    let page = document.add_page("Page 1");
    let (plain, arrow) = (LineEnd::Plain, LineEnd::Arrow);
    for (y, rotation, width, start, end) in [
        (15.0, 0.0, 1.0, plain, plain),
        (30.0, 0.0, 2.0, plain, arrow),
        (65.0, -20.0, 3.0, arrow, arrow),
    ] {
        let rect = Rect::new(15.0, y, 105.0, y);
        let kind = NodeKind::Line { start, end };
        let mut line = Node::new(Parent::Page(page), "Line", rect, kind);
        line.transform.rotation = rotation;
        line.strokes = vec![Stroke::solid(Color::hex(0x7C3AED), width)];
        document.add_node(line).unwrap();
    }
    compare("lines", &document, Affine::IDENTITY);
}

#[test]
fn polygons_and_stars() {
    let mut document = Document::new();
    let page = document.add_page("Page 1");
    let star = |points, inner_ratio| NodeKind::Star {
        points,
        inner_ratio,
    };
    for (index, kind) in [
        NodeKind::Polygon { points: 3 },
        NodeKind::Polygon { points: 6 },
        star(5, 0.4),
        star(12, 0.8),
    ]
    .into_iter()
    .enumerate()
    {
        let origin = (
            (index % 2) as f64 * 55.0 + 5.0,
            (index / 2) as f64 * 43.0 + 4.0,
        );
        let rect = Rect::from_origin_size(origin, (50.0, 38.0));
        let color = Color::hex(0xB45309);
        let node = Node::shape(Parent::Page(page), "Shape", rect, color, kind);
        document.add_node(node).unwrap();
    }
    compare("polygons", &document, Affine::IDENTITY);
}

#[test]
fn a_screen_with_auto_layout_only() {
    let fonts = Fonts::new();
    let measure = |text: &TextContent| fonts.layout(text, Size::ZERO).size;
    let document = home_screens(1, measure);
    let document = draftnook_scene::laid_out(&document, &fonts);
    compare_part("home_screen", &document, Affine::IDENTITY, (390, 760));
}

/// Four screens with components, variables and styles, see
/// `crates/draftnook-app/examples/marlow.rs`.
#[test]
fn the_example_file_in_light_and_dark() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/marlow.dnk");
    let mut document = draftnook_file::open(&path).unwrap();
    let fonts = Fonts::new();
    let show = |name, document: &Document| {
        let document = draftnook_scene::laid_out(document, &fonts);
        compare_part(name, &document, Affine::scale(0.5), (945, 422));
    };
    show("marlow", &document);
    // Published as a library, every ID is another one. If one was forgotten, a layer loses
    // its component, color or font.
    show("marlow", &document.with_shared_ids(FileId::random()));
    // One switch turns a whole screen dark.
    let home = document.pages()[0].children[1];
    let theme = &document.collections()[0];
    let prop = Prop::Mode(theme.id, Some(theme.modes[1].id));
    document.apply(Op::Set { node: home, prop }).unwrap();
    show("marlow_dark_home", &document);
}

fn compare(name: &str, document: &Document, view: Affine) {
    compare_part(name, document, view, (120, 90));
}

fn compare_part(name: &str, document: &Document, view: Affine, (width, height): (u32, u32)) {
    let scene = draftnook_scene::build(document, document.pages()[0].id, &Fonts::new());
    let actual = render(&scene, view, width, height).unwrap();
    let reference = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/reference");
    let reference = reference.join(format!("{name}.png"));
    if std::env::var_os("UPDATE_REFERENCE").is_some() {
        actual.save_png(&reference).unwrap();
        return;
    }

    let expected = Pixmap::load_png(&reference).unwrap();
    assert_eq!(
        (actual.width(), actual.height()),
        (expected.width(), expected.height())
    );
    let mut difference = actual.clone();
    let mut different = 0;
    let pixels = actual.data().chunks(4).zip(expected.data().chunks(4));
    for ((actual, expected), result) in pixels.zip(difference.data_mut().chunks_mut(4)) {
        let same = actual
            .iter()
            .zip(expected)
            .all(|(a, b)| a.abs_diff(*b) <= TOLERANCE);
        // Red where the pictures differ, black everywhere else.
        result.copy_from_slice(if same {
            &[0, 0, 0, 255]
        } else {
            &[255, 0, 0, 255]
        });
        different += usize::from(!same);
    }
    if different > 0 {
        let folder = Path::new(env!("CARGO_TARGET_TMPDIR"));
        let save = |pixmap: &Pixmap, kind| {
            let path = folder.join(format!("{name}_{kind}.png"));
            pixmap.save_png(path).unwrap();
        };
        save(&actual, "actual");
        save(&difference, "difference");
        panic!(
            "{name}: {different} pixels differ, see {}",
            folder.display()
        );
    }
}

#[test]
fn text_style() {
    let mut document = Document::new();
    let page = Parent::Page(document.add_page("Page 1"));
    let content = TextContent {
        size: 11.0,
        list: TextList::Numbers,
        case: TextCase::Upper,
        underline: true,
        strikethrough: true,
        italic: true,
        vertical: VerticalAlign::Bottom,
        paragraph_spacing: 6.0,
        sizing: TextSizing::Fixed,
        ..TextContent::new("Straße und Haus\nEnde")
    };
    let kind = NodeKind::Text(content);
    let rect = Rect::new(8.0, 4.0, 112.0, 76.0);
    let node = Node::shape(page, "Text", rect, Color::hex(0x1B1A18), kind);
    document.add_node(node).unwrap();
    compare("text_style", &document, Affine::IDENTITY);
}

#[test]
fn text() {
    let mut document = Document::new();
    let page = Parent::Page(document.add_page("Page 1"));
    let mut add = |rect, content: TextContent, color| {
        let kind = NodeKind::Text(content);
        let node = Node::shape(page, "Text", rect, Color::hex(color), kind);
        document.add_node(node).unwrap()
    };
    let heading = TextContent {
        size: 24.0,
        weight: 700,
        ..TextContent::new("Größe")
    };
    add(Rect::new(8.0, 4.0, 120.0, 34.0), heading, 0x1B1A18);
    let paragraph = TextContent {
        size: 11.0,
        align: TextAlign::Center,
        sizing: TextSizing::AutoHeight,
        ..TextContent::new("Über uns, schöne Grüße an alle")
    };
    add(Rect::new(8.0, 40.0, 112.0, 80.0), paragraph, 0xB45309);
    compare("text", &document, Affine::IDENTITY);
    compare(
        "text_zoomed",
        &document,
        Affine::scale(3.0) * Affine::translate((-8.0, -8.0)),
    );
}

fn gradient(kind: GradientKind, colors: &[Color], transform: Affine) -> Fill {
    let last = (colors.len() - 1) as f64;
    let stop = |(index, color): (usize, &Color)| GradientStop {
        offset: index as f64 / last,
        color: *color,
    };
    let stops = colors.iter().enumerate().map(stop).collect();
    Fill {
        paint: Paint::Gradient(Gradient {
            kind,
            stops,
            transform,
        }),
        ..Fill::solid(Color::hex(0))
    }
}

#[test]
fn gradients() {
    let mut document = Document::new();
    let page = Parent::Page(document.add_page("Page 1"));
    let [purple, amber, teal] = [0x7C3AED, 0xF2A33A, 0x0F766E].map(Color::hex);
    let center = Affine::translate((0.5, 0.5)) * Affine::scale(0.5);
    let paints = [
        gradient(GradientKind::Linear, &[purple, amber], Affine::IDENTITY),
        // From the top to the bottom.
        gradient(
            GradientKind::Linear,
            &[teal, amber, purple, teal],
            Affine::rotate(std::f64::consts::FRAC_PI_2),
        ),
        gradient(GradientKind::Radial, &[amber, purple], center),
        gradient(GradientKind::Radial, &[teal, teal.with_alpha(0.0)], center),
        // Without a length, only the last color is left.
        gradient(GradientKind::Linear, &[purple, amber], Affine::scale(0.0)),
    ];
    for (index, fill) in paints.into_iter().enumerate() {
        let (x, y) = ((index % 2) as f64, (index / 2) as f64);
        let origin = Point::new(8.0 + 55.0 * x, 6.0 + 29.0 * y);
        let rect = Rect::from_origin_size(origin, (45.0, 24.0));
        let mut node = Node::rectangle(page, "Rectangle", rect, Color::hex(0));
        node.fills = vec![fill];
        document.add_node(node).unwrap();
    }
    // Turned with its layer, and on a line without a height.
    let rect = Rect::new(66.0, 72.0, 100.0, 72.0);
    let kind = NodeKind::Line {
        start: LineEnd::Plain,
        end: LineEnd::Arrow,
    };
    let mut line = Node::new(page, "Line", rect, kind);
    line.transform.rotation = 20.0;
    line.strokes = vec![Stroke {
        fill: gradient(GradientKind::Linear, &[teal, amber], Affine::IDENTITY),
        ..Stroke::solid(Color::hex(0), 4.0)
    }];
    document.add_node(line).unwrap();
    compare("gradients", &document, Affine::IDENTITY);
}

#[test]
fn patterns() {
    let mut document = Document::new();
    let page = Parent::Page(document.add_page("Page 1"));
    let rect = Rect::new(4.0, 4.0, 14.0, 14.0);
    let ellipse = NodeKind::FULL_ELLIPSE;
    let dot = Node::shape(page, "Dot", rect, Color::hex(0x7C3AED), ellipse);
    let source = document.add_node(dot).unwrap();
    let rects = [
        (Rect::new(20.0, 4.0, 65.0, 50.0), 0.0, 1.0),
        (Rect::new(70.0, 4.0, 115.0, 50.0), 5.0, 1.5),
        (Rect::new(20.0, 58.0, 100.0, 82.0), 2.0, 0.5),
    ];
    for (rect, spacing, scale) in rects {
        let mut node = Node::rectangle(page, "Rectangle", rect, Color::hex(0xF2A33A));
        node.fills.push(Fill {
            paint: Paint::Pattern {
                source,
                spacing,
                scale,
            },
            ..Fill::solid(Color::hex(0))
        });
        node.corner_radii = [8.0; 4];
        node.transform.rotation = if spacing == 2.0 { 10.0 } else { 0.0 };
        document.add_node(node).unwrap();
    }
    compare("patterns", &document, Affine::IDENTITY);
}

#[test]
fn angular_and_diamond_gradients() {
    let mut document = Document::new();
    let page = Parent::Page(document.add_page("Page 1"));
    let [purple, amber, teal] = [0x7C3AED, 0xF2A33A, 0x0F766E].map(Color::hex);
    let center = Affine::translate((0.5, 0.5)) * Affine::scale(0.5);
    let kinds = [GradientKind::Angular, GradientKind::Diamond];
    let rotations = [0.0, 25.0];
    for (index, kind) in kinds.into_iter().cycle().take(4).enumerate() {
        let (x, y) = ((index % 2) as f64, (index / 2) as f64);
        let origin = Point::new(10.0 + 55.0 * x, 9.0 + 42.0 * y);
        let rect = Rect::from_origin_size(origin, (45.0, 30.0));
        let mut node = Node::rectangle(page, "Rectangle", rect, Color::hex(0));
        let faded = teal.with_alpha(if index > 1 { 0.0 } else { 1.0 });
        node.fills = vec![gradient(kind, &[purple, amber, faded], center)];
        node.transform.rotation = rotations[index / 2];
        document.add_node(node).unwrap();
    }
    compare("angular_and_diamond_gradients", &document, Affine::IDENTITY);
}

#[test]
fn stroke_positions() {
    let mut document = Document::new();
    let page = Parent::Page(document.add_page("Page 1"));
    let positions = [
        StrokePosition::Inside,
        StrokePosition::Center,
        StrokePosition::Outside,
    ];
    let kinds = [
        NodeKind::Rectangle,
        NodeKind::FULL_ELLIPSE,
        NodeKind::Star {
            points: 5,
            inner_ratio: 0.5,
        },
    ];
    for (row, kind) in kinds.into_iter().enumerate() {
        for (column, position) in positions.into_iter().enumerate() {
            let origin = Point::new(12.0 + 38.0 * column as f64, 7.0 + 28.0 * row as f64);
            let rect = Rect::from_origin_size(origin, (22.0, 18.0));
            let mut node = Node::shape(page, "Shape", rect, Color::hex(0xF2A33A), kind.clone());
            node.corner_radii = [0.0, 6.0, 0.0, 6.0];
            // The first one is exactly one pixel wide, without soft edges.
            let width = if row + column == 0 { 1.0 } else { 3.0 };
            node.strokes = vec![Stroke {
                position,
                ..Stroke::solid(Color::hex(0x7C3AED).with_alpha(0.7), width)
            }];
            document.add_node(node).unwrap();
        }
    }
    compare("stroke_positions", &document, Affine::IDENTITY);
}

#[test]
fn a_border_of_one_pixel_is_exactly_one_pixel_wide() {
    let mut document = Document::new();
    let page = document.add_page("Page 1");
    let rect = Rect::new(2.0, 2.0, 8.0, 8.0);
    let mut node = Node::rectangle(Parent::Page(page), "Card", rect, Color::hex(0xFFFFFF));
    node.strokes = vec![Stroke {
        position: StrokePosition::Inside,
        ..Stroke::solid(Color::hex(0), 1.0)
    }];
    document.add_node(node).unwrap();
    let scene = draftnook_scene::build(&document, page, &Fonts::new());
    let pixmap = draftnook_render::render(&scene, Affine::IDENTITY, 10, 10).unwrap();
    let row = (0..10).map(|x| pixmap.pixel(x, 5).unwrap());
    let row = row.map(|pixel| (pixel.red(), pixel.alpha()));
    let (none, black, white) = ((0, 0), (0, 255), (255, 255));
    let expected = [
        none, none, black, white, white, white, white, black, none, none,
    ];
    assert_eq!(row.collect::<Vec<_>>(), expected);
}

#[test]
fn dashes_and_sides() {
    let mut document = Document::new();
    let page = Parent::Page(document.add_page("Page 1"));
    let mut add = |x: f64, y: f64, stroke: Stroke| {
        let rect = Rect::from_origin_size((x, y), (30.0, 24.0));
        let mut node = Node::rectangle(page, "Shape", rect, Color::hex(0xF2A33A));
        node.corner_radii = [0.0, 8.0, 0.0, 8.0];
        node.strokes = vec![stroke];
        document.add_node(node).unwrap();
    };
    let stroke = Stroke::solid(Color::hex(0x7C3AED).with_alpha(0.7), 3.0);
    let (inside, outside) = (StrokePosition::Inside, StrokePosition::Outside);
    let dashed = |position, length, gap, cap| Stroke {
        position,
        dashes: Some(Dashes { length, gap }),
        cap,
        ..stroke.clone()
    };
    add(6.0, 6.0, dashed(inside, 6.0, 4.0, LineCap::Butt));
    // Dashes without a length and with round ends are dots.
    add(46.0, 6.0, dashed(outside, 0.0, 6.0, LineCap::Round));
    add(86.0, 6.0, dashed(outside, 3.0, 7.0, LineCap::Square));
    let sides = |position, sides| Stroke {
        position,
        sides: Some(sides),
        ..stroke.clone()
    };
    add(6.0, 42.0, sides(inside, [0.0, 0.0, 3.0, 0.0]));
    add(46.0, 42.0, sides(outside, [1.0, 2.0, 3.0, 4.0]));
    // There is no room left for the shape itself.
    add(86.0, 42.0, sides(inside, [14.0, 0.0, 14.0, 0.0]));
    compare("dashes_and_sides", &document, Affine::IDENTITY);
}

fn drop_shadow(offset: (f64, f64), blur: f64, spread: f64) -> Effect {
    Effect::new(EffectKind::DropShadow(Shadow {
        offset: offset.into(),
        blur,
        spread,
        color: Color::hex(0x1B1A18).with_alpha(0.6),
    }))
}

#[test]
fn drop_shadows() {
    let mut document = Document::new();
    let page = Parent::Page(document.add_page("Page 1"));
    let star = NodeKind::Star {
        points: 5,
        inner_ratio: 0.5,
    };
    let orange = Color::hex(0xF2A33A);
    let shapes = [
        (
            NodeKind::Rectangle,
            orange,
            drop_shadow((0.0, 3.0), 6.0, 0.0),
        ),
        // The shadow does not shine through.
        (
            NodeKind::Rectangle,
            orange.with_alpha(0.3),
            drop_shadow((4.0, 4.0), 4.0, 0.0),
        ),
        (
            NodeKind::Rectangle,
            orange,
            drop_shadow((0.0, 8.0), 6.0, -4.0),
        ),
        (star.clone(), orange, drop_shadow((0.0, 0.0), 0.0, 4.0)),
        (star, orange, drop_shadow((0.0, 9.0), 2.0, -2.0)),
    ];
    let mut add = |index: usize, mut node: Node, effect: Effect| {
        let place = Point::new(
            8.0 + 38.0 * (index % 3) as f64,
            8.0 + 42.0 * (index / 3) as f64,
        );
        node.transform.position = place;
        node.effects = vec![effect];
        document.add_node(node).unwrap()
    };
    let rect = Rect::new(0.0, 0.0, 24.0, 22.0);
    for (index, (kind, color, effect)) in shapes.into_iter().enumerate() {
        let mut node = Node::shape(page, "Shape", rect, color, kind);
        node.corner_radii = [6.0; 4];
        add(index, node, effect);
    }
    // A layer without a fill casts the shadow of what is inside.
    let mut empty = Node::frame(page, "Empty", rect);
    empty.fills.clear();
    let empty = add(5, empty, drop_shadow((3.0, 3.0), 2.0, 0.0));
    for x in [2.0, 14.0] {
        let rect = Rect::new(x, 4.0, x + 8.0, 18.0);
        let child = Node::rectangle(Parent::Node(empty), "Child", rect, orange);
        document.add_node(child).unwrap();
    }
    compare("drop_shadows", &document, Affine::IDENTITY);
}

#[test]
fn a_large_shadow_looks_the_same_at_every_zoom() {
    let mut document = Document::new();
    let page = document.add_page("Page 1");
    let rect = Rect::new(20.0, 20.0, 40.0, 40.0);
    let mut node = Node::rectangle(Parent::Page(page), "Card", rect, Color::hex(0xFFFFFF));
    node.effects = vec![drop_shadow((0.0, 0.0), 12.0, 0.0)];
    document.add_node(node).unwrap();
    let scene = draftnook_scene::build(&document, page, &Fonts::new());
    // The second one is blurred with fewer pixels.
    let small = render(&scene, Affine::scale(2.0), 120, 120).unwrap();
    let large = render(&scene, Affine::scale(10.0), 600, 600).unwrap();
    for x in 2..58 {
        let alpha =
            |picture: &Pixmap, zoom: u32| picture.pixel(x * zoom, 30 * zoom).unwrap().alpha();
        let difference = alpha(&small, 2).abs_diff(alpha(&large, 10));
        // Half a pixel of the small one makes a difference, too.
        assert!(
            difference <= 6 || (19..=40).contains(&x),
            "{x}: {difference}"
        );
    }
}

#[test]
fn inner_shadows() {
    let mut document = Document::new();
    let page = Parent::Page(document.add_page("Page 1"));
    let inner = |offset: (f64, f64), blur, spread, color| {
        Effect::new(EffectKind::InnerShadow(Shadow {
            offset: offset.into(),
            blur,
            spread,
            color: Color::hex(color).with_alpha(0.7),
        }))
    };
    let star = NodeKind::Star {
        points: 5,
        inner_ratio: 0.5,
    };
    let all = [
        (NodeKind::Rectangle, vec![inner((0.0, 4.0), 6.0, 0.0, 0)]),
        (star, vec![inner((0.0, 0.0), 0.0, 2.0, 0)]),
        // The last one is in front.
        (
            NodeKind::Rectangle,
            vec![
                drop_shadow((0.0, 3.0), 4.0, 0.0),
                inner((6.0, 0.0), 0.0, 0.0, 0xFF0000),
                inner((0.0, 6.0), 0.0, 0.0, 0x0000FF),
            ],
        ),
    ];
    for (index, (kind, effects)) in all.into_iter().enumerate() {
        let x = 8.0 + 38.0 * index as f64;
        let rect = Rect::new(x, 20.0, x + 28.0, 50.0);
        let mut node = Node::shape(page, "Shape", rect, Color::hex(0xF2A33A), kind);
        node.corner_radii = [6.0; 4];
        node.effects = effects;
        node.strokes = vec![Stroke::border(Color::hex(0xFFFFFF), 1.0)];
        document.add_node(node).unwrap();
    }
    compare("inner_shadows", &document, Affine::IDENTITY);
}
