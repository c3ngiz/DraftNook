//! Translates styles into the classes of Tailwind 4. A value that is not on its scale gets
//! brackets, like `p-[13px]`.

use super::css::{Style, VARIABLE};
use super::number;

const RADII: [(&str, &str); 8] = [
    ("2px", "xs"),
    ("4px", "sm"),
    ("6px", "md"),
    ("8px", "lg"),
    ("12px", "xl"),
    ("16px", "2xl"),
    ("24px", "3xl"),
    ("32px", "4xl"),
];
const FONT_SIZES: [(&str, &str); 8] = [
    ("12px", "xs"),
    ("14px", "sm"),
    ("16px", "base"),
    ("18px", "lg"),
    ("20px", "xl"),
    ("24px", "2xl"),
    ("30px", "3xl"),
    ("36px", "4xl"),
];
const WEIGHTS: [(&str, &str); 9] = [
    ("100", "thin"),
    ("200", "extralight"),
    ("300", "light"),
    ("400", "normal"),
    ("500", "medium"),
    ("600", "semibold"),
    ("700", "bold"),
    ("800", "extrabold"),
    ("900", "black"),
];

pub(crate) fn classes(style: &Style) -> String {
    let native_mask = style
        .iter()
        .any(|(property, value)| *property == "mask-image" && mask_image_classes(value).is_some());
    let classes = style.iter().filter_map(|(property, value)| {
        if *property == "mask-composite" && value == "intersect" && native_mask {
            return None;
        }
        class(property, value)
    });
    classes.collect::<Vec<_>>().join(" ")
}

fn class(property: &str, value: &str) -> Option<String> {
    let parts: Vec<_> = value.split(' ').collect();
    let known = match (property, value) {
        // `line-clamp` brings these along.
        ("display", "-webkit-box") | ("-webkit-box-orient", _) => return None,
        ("-webkit-line-clamp", _) => format!("line-clamp-{value}"),
        ("position", _) | ("display", _) | ("text-transform", _) => value.to_owned(),
        ("text-decoration", "underline" | "line-through") => value.to_owned(),
        ("font-style" | "font-variant-numeric", _) => value.to_owned(),
        ("flex", "1 1 0") => "flex-1".to_owned(),
        ("flex-shrink", _) => "shrink-0".to_owned(),
        ("flex-direction", _) => "flex-col".to_owned(),
        ("flex-wrap", _) => "flex-wrap".to_owned(),
        ("align-self", _) => format!("self-{value}"),
        ("justify-self", _) => format!("justify-self-{value}"),
        ("justify-content", _) => format!("justify-{}", value.trim_start_matches("space-")),
        ("align-items", _) => format!("items-{value}"),
        ("justify-items", _) => format!("justify-items-{value}"),
        ("overflow", _) => format!("overflow-{value}"),
        ("text-align", _) => format!("text-{value}"),
        ("white-space", _) => format!("whitespace-{value}"),
        ("left" | "top", _) => length(property, value),
        ("width", _) => length("w", value),
        ("height", _) => length("h", value),
        ("min-width", _) => length("min-w", value),
        ("min-height", _) => length("min-h", value),
        ("max-width", _) => length("max-w", value),
        ("max-height", _) => length("max-h", value),
        ("line-height", _) => length("leading", value),
        ("letter-spacing", _) => format!("tracking-[{value}]"),
        ("gap", _) => match parts[..] {
            [rows, columns] => format!("{} {}", length("gap-x", columns), length("gap-y", rows)),
            _ => length("gap", value),
        },
        ("padding", _) => edges("p", &parts),
        ("margin", _) => edges("m", &parts),
        ("grid-template-columns", _) => format!("grid-cols-{}", brackets(value)),
        ("grid-template-rows", _) => format!("grid-rows-{}", brackets(value)),
        ("border-radius", _) => scale("rounded", &RADII, value, "length"),
        ("font-size", _) => scale("text", &FONT_SIZES, value, "length"),
        ("font-weight", _) => scale("font", &WEIGHTS, value, "weight"),
        ("color", _) => color("text", value)?,
        ("background", _) if let Some(color) = color("bg", value) => color,
        ("box-shadow", _) => format!("shadow-{}", brackets(value)),
        ("opacity", _) => match value.parse::<f64>().map(|share| number(share * 100.0)) {
            Ok(percent) if !percent.contains('.') => format!("opacity-{percent}"),
            _ => format!("opacity-[{value}]"),
        },
        // Quotes would end the attribute that the classes are in.
        ("font-family", _) => format!("font-{}", brackets(&value.replace('"', "'"))),
        ("mask-image", _) if let Some(mask) = mask_image_classes(value) => mask,
        ("mask-composite", "intersect") => "mask-intersect".to_owned(),
        (VARIABLE, _) => format!("[--{}]", underscores(&value.replacen(": ", ":", 1))),
        _ => format!("[{property}:{}]", underscores(value)),
    };
    Some(known)
}

/// Translates intersected linear alpha `mask-image` gradients into Tailwind v4 `mask-*`
/// utilities when every layer matches a built-in edge or symmetric axis fade.
fn mask_image_classes(value: &str) -> Option<String> {
    let mut out = Vec::new();
    for layer in split_css_layers(value) {
        let inner = layer.strip_prefix("linear-gradient(")?.strip_suffix(')')?;
        let mut parts = inner.split(", ");
        let direction = parts.next()?;
        let stops: Vec<(f64, f64)> = parts.map(parse_mask_stop).collect::<Option<_>>()?;
        let axis = match direction {
            "to right" => 'x',
            "to bottom" => 'y',
            _ => return None,
        };
        let approx = |a: f64, b: f64| (a - b).abs() <= 0.05;
        match stops.as_slice() {
            [(a0, p0), (a1, p1)] if approx(*a0, 1.0) && approx(*a1, 0.0) => {
                let side = if axis == 'x' { 'r' } else { 'b' };
                out.push(format!("mask-{side}-from-{}%", number(*p0)));
                out.push(format!("mask-{side}-to-{}%", number(*p1)));
            }
            [(a0, p0), (a1, p1)] if approx(*a0, 0.0) && approx(*a1, 1.0) => {
                let side = if axis == 'x' { 'l' } else { 't' };
                out.push(format!("mask-{side}-from-{}%", number(100.0 - *p1)));
                out.push(format!("mask-{side}-to-{}%", number(100.0 - *p0)));
            }
            [(a0, p0), (a1, p1), (a2, p2), (a3, p3)]
                if approx(*a0, 0.0)
                    && approx(*a1, 1.0)
                    && approx(*a2, 1.0)
                    && approx(*a3, 0.0)
                    && approx(*p0 + *p3, 100.0)
                    && approx(*p1 + *p2, 100.0) =>
            {
                out.push(format!("mask-{axis}-from-{}%", number(*p2)));
                out.push(format!("mask-{axis}-to-{}%", number(*p3)));
            }
            _ => return None,
        }
    }
    (!out.is_empty()).then(|| out.join(" "))
}

fn split_css_layers(value: &str) -> Vec<&str> {
    let mut result = Vec::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    for (idx, ch) in value.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                result.push(value[start..idx].trim());
                start = idx + 1;
            }
            _ => {}
        }
    }
    let tail = value[start..].trim();
    if !tail.is_empty() {
        result.push(tail);
    }
    result
}

fn parse_mask_stop(stop: &str) -> Option<(f64, f64)> {
    let stop = stop.trim();
    let (color, percent) = stop.rsplit_once(' ')?;
    let pct = percent.strip_suffix('%')?.parse::<f64>().ok()?;
    let alpha = match color.trim() {
        "black" => 1.0,
        "transparent" => 0.0,
        _ => return None,
    };
    Some((alpha, pct))
}

/// One step is 4 pixels. Half steps exist as well.
fn length(prefix: &str, value: &str) -> String {
    if let Some(name) = variable(value) {
        return format!("{prefix}-({name})");
    }
    let pixels = match value {
        "0" => Some(0.0),
        _ => value
            .strip_suffix("px")
            .and_then(|value| value.parse::<f64>().ok()),
    };
    match pixels {
        Some(pixels) if pixels % 2.0 == 0.0 => {
            let sign = if pixels < 0.0 { "-" } else { "" };
            format!("{sign}{prefix}-{}", number(pixels.abs() / 4.0))
        }
        _ => format!("{prefix}-{}", brackets(value)),
    }
}

fn edges(prefix: &str, parts: &[&str]) -> String {
    let side = |side: &str, value: &str| length(&format!("{prefix}{side}"), value);
    match parts {
        [vertical, horizontal] => format!("{} {}", side("y", vertical), side("x", horizontal)),
        [top, right, bottom, left] => {
            let sides = [("t", top), ("r", right), ("b", bottom), ("l", left)];
            sides.map(|(name, value)| side(name, value)).join(" ")
        }
        _ => length(prefix, parts.first().copied().unwrap_or("0")),
    }
}

/// `kind` tells Tailwind what a variable contains, because `text-` is for sizes and colors.
fn scale(prefix: &str, names: &[(&str, &str)], value: &str, kind: &str) -> String {
    match names.iter().find(|(known, _)| *known == value) {
        Some((_, name)) => format!("{prefix}-{name}"),
        None => match variable(value) {
            Some(name) => format!("{prefix}-({kind}:{name})"),
            None => format!("{prefix}-{}", brackets(value)),
        },
    }
}

/// `None` for anything that is not a single color.
fn color(prefix: &str, value: &str) -> Option<String> {
    Some(match value {
        "#FFFFFF" => format!("{prefix}-white"),
        "#000000" => format!("{prefix}-black"),
        "transparent" => format!("{prefix}-transparent"),
        _ if value.starts_with('#') => format!("{prefix}-[{value}]"),
        _ if value.starts_with("color-mix") => format!("{prefix}-[color:{}]", underscores(value)),
        _ => format!("{prefix}-(color:{})", variable(value)?),
    })
}

/// The name in `var(--name)`.
fn variable(value: &str) -> Option<&str> {
    let name = value.strip_prefix("var(")?.strip_suffix(')')?;
    (!name.contains(['(', ' '])).then_some(name)
}

fn brackets(value: &str) -> String {
    format!("[{}]", underscores(value))
}

/// A space would start the next class. Tailwind turns underscores back into spaces.
fn underscores(value: &str) -> String {
    let value = value.replace('_', "\\_");
    value.replace(", ", ",").replace(' ', "_")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_values_have_a_name_and_others_brackets() {
        for (property, value, expected) in [
            ("padding", "12px", "p-3"),
            ("padding", "13px", "p-[13px]"),
            ("padding", "4px 13px", "py-1 px-[13px]"),
            ("padding", "0 2px 4px 6px", "pt-0 pr-0.5 pb-1 pl-1.5"),
            ("left", "-110px", "-left-27.5"),
            ("left", "-3px", "left-[-3px]"),
            ("gap", "4px 8px", "gap-x-2 gap-y-1"),
            ("gap", "var(--space-m)", "gap-(--space-m)"),
            ("border-radius", "8px", "rounded-lg"),
            ("border-radius", "14px", "rounded-[14px]"),
            ("border-radius", "8px 8px 0 0", "rounded-[8px_8px_0_0]"),
            ("font-size", "16px", "text-base"),
            ("font-size", "15px", "text-[15px]"),
            ("font-size", "var(--body)", "text-(length:--body)"),
            ("font-weight", "600", "font-semibold"),
            ("font-weight", "450", "font-[450]"),
            ("color", "#FFFFFF", "text-white"),
            ("color", "var(--ink)", "text-(color:--ink)"),
            ("background", "#7C3AED", "bg-[#7C3AED]"),
            (
                "background",
                "linear-gradient(180deg, #000000 0%, #FFFFFF 100%)",
                "[background:linear-gradient(180deg,#000000_0%,#FFFFFF_100%)]",
            ),
            ("opacity", "0.8", "opacity-80"),
            ("opacity", "0.805", "opacity-[0.805]"),
            ("line-height", "24px", "leading-6"),
            ("line-height", "1.2", "leading-[1.2]"),
            (
                "font-family",
                "\"My_Font One\", serif",
                "font-['My\\_Font_One',serif]",
            ),
            ("justify-content", "space-between", "justify-between"),
            (VARIABLE, "ink: #FFFFFF", "[--ink:#FFFFFF]"),
            ("mix-blend-mode", "multiply", "[mix-blend-mode:multiply]"),
            (
                "mask-image",
                "linear-gradient(to right, transparent 5%, black 45%, black 55%, transparent 95%), linear-gradient(to bottom, black 45%, transparent 95%)",
                "mask-x-from-55% mask-x-to-95% mask-b-from-45% mask-b-to-95%",
            ),
            (
                "mask-image",
                "linear-gradient(to bottom, transparent 0%, black 60%)",
                "mask-t-from-40% mask-t-to-100%",
            ),
            ("mask-composite", "intersect", "mask-intersect"),
        ] {
            assert_eq!(
                class(property, value).unwrap(),
                expected,
                "{property}: {value}"
            );
        }

        // Combined native mask-image + mask-composite omits redundant mask-intersect.
        let style = vec![
            (
                "mask-image",
                "linear-gradient(to right, transparent 5%, black 45%, black 55%, transparent 95%), linear-gradient(to bottom, black 45%, transparent 95%)".to_owned(),
            ),
            ("mask-composite", "intersect".to_owned()),
        ];
        assert_eq!(
            classes(&style),
            "mask-x-from-55% mask-x-to-95% mask-b-from-45% mask-b-to-95%"
        );
    }
}
