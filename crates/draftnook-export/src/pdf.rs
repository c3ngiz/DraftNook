//! PDF files. krilla writes them, and this tells it what to draw.

use draftnook_doc::kurbo::{Affine, BezPath, PathEl, Size};
use draftnook_doc::{BlendMode, ExportScale, FillRule, ImageFormat, LineCap, LineJoin, MaskMode};
use draftnook_scene::Scene;
use krilla::blend::BlendMode as Blend;
use krilla::color::rgb;
use krilla::geom::{self, Path, PathBuilder, Transform};
use krilla::image::Image;
use krilla::mask::{Mask, MaskType};
use krilla::num::NormalizedF32;
use krilla::page::PageSettings;
use krilla::paint::{self, Fill, LinearGradient, Paint, RadialGradient, Stop, Stroke, StrokeDash};
use krilla::stream::Stream;
use krilla::surface::Surface;

use crate::drawing::{Abilities, Group, Ink, Line, Part, Shape, drawing};
use crate::fallback::Picture;
use crate::{ExportError, Exported, factor};

/// One page for each scene, in its size. One unit of the canvas is one point, unless the scale
/// says something else.
pub fn pdf(pages: &[Scene], scale: ExportScale) -> Result<Exported, ExportError> {
    let mut document = krilla::Document::new();
    let mut notes = std::collections::BTreeSet::new();
    let can = Abilities {
        text: false,
        blurs: false,
    };
    for scene in pages {
        let scale = factor(scene, scale)?;
        let drawing = drawing(scene, can).ok_or(ExportError::Empty)?;
        let size = drawing.size * scale;
        let settings = PageSettings::from_wh(size.width as f32, size.height as f32);
        let mut page = document.start_page_with(settings.ok_or(ExportError::Empty)?);
        let mut surface = page.surface();
        surface.push_transform(&transform(Affine::scale(scale)));
        parts(&mut surface, &drawing.parts);
        surface.pop();
        surface.finish();
        page.finish();
        notes.extend(drawing.notes);
    }
    let bytes = document.finish();
    let bytes = bytes.map_err(|error| ExportError::Encoding(error.to_string()))?;
    Ok(Exported { bytes, notes })
}

fn parts(surface: &mut Surface, parts: &[Part]) {
    for part in parts {
        match part {
            Part::Group(group) => self::group(surface, group),
            Part::Shape(shape) => self::shape(surface, shape),
            Part::Picture(picture) => self::picture(surface, picture),
            Part::Text(_) => {}
        }
    }
}

fn group(surface: &mut Surface, group: &Group) {
    // Each of these has to be taken back at the end.
    let mut pushed = 0;
    if let Some(mode) = group.blend {
        match mode {
            BlendMode::Normal => surface.push_isolated(),
            mode => surface.push_blend_mode(blend(mode)),
        }
        pushed += 1;
    }
    if group.opacity < 1.0 {
        surface.push_opacity(share(group.opacity));
        pushed += 1;
    }
    match &group.clip[..] {
        [] => {}
        [(path, rule)] => {
            // Without a shape, nothing is visible.
            let Some(path) = self::path(path) else {
                (0..pushed).for_each(|_| surface.pop());
                return;
            };
            surface.push_clip_path(&path, &fill_rule(*rule));
            pushed += 1;
        }
        shapes => {
            let mask = stream(surface, |surface| {
                surface.set_stroke(None);
                for (path, rule) in shapes {
                    surface.set_fill(Some(Fill {
                        rule: fill_rule(*rule),
                        ..Fill::default()
                    }));
                    if let Some(path) = self::path(path) {
                        surface.draw_path(&path);
                    }
                }
            });
            surface.push_mask(Mask::new(mask, MaskType::Alpha));
            pushed += 1;
        }
    }
    if let Some(mask) = &group.mask {
        let content = stream(surface, |surface| parts(surface, &mask.parts));
        let kind = match mask.mode {
            MaskMode::Brightness => MaskType::Luminosity,
            MaskMode::Alpha | MaskMode::Outline => MaskType::Alpha,
        };
        surface.push_mask(Mask::new(content, kind));
        pushed += 1;
    }
    parts(surface, &group.parts);
    (0..pushed).for_each(|_| surface.pop());
}

/// Something that is drawn later or used as a mask.
fn stream(surface: &mut Surface, draw: impl FnOnce(&mut Surface)) -> Stream {
    let mut builder = surface.stream_builder();
    let mut surface = builder.surface();
    draw(&mut surface);
    surface.finish();
    builder.finish()
}

fn shape(surface: &mut Surface, shape: &Shape) {
    let Some(path) = path(&shape.path) else {
        return;
    };
    let (paint, opacity) = ink(&shape.ink);
    let is_mixed = !shape.blend.is_normal();
    if is_mixed {
        surface.push_blend_mode(blend(shape.blend));
    }
    if let Some(line) = &shape.line {
        surface.set_fill(None);
        surface.set_stroke(Some(stroke(line, paint, opacity)));
    } else {
        surface.set_stroke(None);
        surface.set_fill(Some(Fill {
            paint,
            opacity,
            rule: fill_rule(shape.fill_rule),
        }));
    }
    surface.draw_path(&path);
    if is_mixed {
        surface.pop();
    }
}

fn picture(surface: &mut Surface, picture: &Picture) {
    let bytes = picture.bytes.to_vec().into();
    let image = match picture.format {
        ImageFormat::Png => Image::from_png(bytes, true),
        ImageFormat::Jpeg => Image::from_jpeg(bytes, true),
        ImageFormat::WebP => Image::from_webp(bytes, true),
    };
    let Size { width, height } = picture.size;
    let size = geom::Size::from_wh(width as f32, height as f32);
    // The canvas shows nothing for a damaged image either.
    if let (Ok(image), Some(size)) = (image, size) {
        surface.push_transform(&transform(picture.place));
        surface.draw_image(image, size);
        surface.pop();
    }
}

/// The alpha of a color is not part of it here. Gradients have one for each stop.
fn ink(ink: &Ink) -> (Paint, NormalizedF32) {
    let color = |color: draftnook_doc::Color| {
        let [red, green, blue, _] = color.to_bytes();
        rgb::Color::new(red, green, blue)
    };
    let ramp = match ink {
        Ink::Solid(solid) => return (color(*solid).into(), share(solid.alpha.into())),
        Ink::Gradient(ramp) => ramp,
    };
    let stops = ramp.stops.iter().map(|stop| Stop {
        offset: share(stop.offset),
        color: color(stop.color).into(),
        opacity: share(stop.color.alpha.into()),
    });
    let (stops, transform) = (stops.collect(), transform(ramp.place));
    let spread_method = paint::SpreadMethod::Pad;
    let paint = match ramp.is_radial {
        true => RadialGradient {
            fx: 0.0,
            fy: 0.0,
            fr: 0.0,
            cx: 0.0,
            cy: 0.0,
            cr: 1.0,
            transform,
            spread_method,
            stops,
            anti_alias: true,
        }
        .into(),
        false => LinearGradient {
            x1: 0.0,
            y1: 0.0,
            x2: 1.0,
            y2: 0.0,
            transform,
            spread_method,
            stops,
            anti_alias: true,
        }
        .into(),
    };
    (paint, NormalizedF32::ONE)
}

fn stroke(line: &Line, paint: Paint, opacity: NormalizedF32) -> Stroke {
    Stroke {
        paint,
        opacity,
        width: line.width as f32,
        // The same as on the canvas.
        miter_limit: 4.0,
        line_cap: match line.cap {
            LineCap::Butt => paint::LineCap::Butt,
            LineCap::Round => paint::LineCap::Round,
            LineCap::Square => paint::LineCap::Square,
        },
        line_join: match line.join {
            LineJoin::Miter => paint::LineJoin::Miter,
            LineJoin::Round => paint::LineJoin::Round,
            LineJoin::Bevel => paint::LineJoin::Bevel,
        },
        dash: line.dashes.map(|dashes| StrokeDash {
            array: dashes.map(|length| length as f32).to_vec(),
            offset: 0.0,
        }),
    }
}

fn share(value: f64) -> NormalizedF32 {
    NormalizedF32::new(value.clamp(0.0, 1.0) as f32).unwrap_or(NormalizedF32::ONE)
}

fn fill_rule(rule: FillRule) -> paint::FillRule {
    match rule {
        FillRule::NonZero => paint::FillRule::NonZero,
        FillRule::EvenOdd => paint::FillRule::EvenOdd,
    }
}

fn blend(mode: BlendMode) -> Blend {
    match mode {
        // Never appears here, because only few formats know them.
        BlendMode::LinearBurn | BlendMode::LinearDodge => Blend::Normal,
        BlendMode::Normal => Blend::Normal,
        BlendMode::Darken => Blend::Darken,
        BlendMode::Multiply => Blend::Multiply,
        BlendMode::ColorBurn => Blend::ColorBurn,
        BlendMode::Lighten => Blend::Lighten,
        BlendMode::Screen => Blend::Screen,
        BlendMode::ColorDodge => Blend::ColorDodge,
        BlendMode::Overlay => Blend::Overlay,
        BlendMode::SoftLight => Blend::SoftLight,
        BlendMode::HardLight => Blend::HardLight,
        BlendMode::Difference => Blend::Difference,
        BlendMode::Exclusion => Blend::Exclusion,
        BlendMode::Hue => Blend::Hue,
        BlendMode::Saturation => Blend::Saturation,
        BlendMode::Color => Blend::Color,
        BlendMode::Luminosity => Blend::Luminosity,
    }
}

fn transform(transform: Affine) -> Transform {
    let [a, b, c, d, e, f] = transform.as_coeffs().map(|value| value as f32);
    Transform::from_row(a, b, c, d, e, f)
}

/// `None` for a path without an area or a length.
fn path(path: &BezPath) -> Option<Path> {
    let mut builder = PathBuilder::new();
    for element in path.elements() {
        match *element {
            PathEl::MoveTo(to) => builder.move_to(to.x as f32, to.y as f32),
            PathEl::LineTo(to) => builder.line_to(to.x as f32, to.y as f32),
            PathEl::QuadTo(control, to) => {
                let [x1, y1, x, y] = [control.x, control.y, to.x, to.y].map(|value| value as f32);
                builder.quad_to(x1, y1, x, y);
            }
            PathEl::CurveTo(first, second, to) => {
                let [x1, y1, x2, y2] =
                    [first.x, first.y, second.x, second.y].map(|value| value as f32);
                builder.cubic_to(x1, y1, x2, y2, to.x as f32, to.y as f32);
            }
            PathEl::ClosePath => builder.close(),
        }
    }
    builder.finish()
}
