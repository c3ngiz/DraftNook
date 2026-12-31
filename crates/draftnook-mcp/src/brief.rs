//! Says the same with fewer characters, because agents pay for all of them.

use serde_json::{Number, Value};

/// Writes `120.0` as `120`, and `#132E45FF` as `#132E45`. Agents can send both back.
pub(crate) fn shorten(value: &mut Value) {
    match value {
        Value::Number(number) => {
            if let Some(whole) = whole(number) {
                *value = whole.into();
            }
        }
        Value::Array(items) => items.iter_mut().for_each(shorten),
        Value::Object(fields) => {
            for (name, field) in fields {
                match (name.as_str(), field) {
                    // The names in there come from the user, and the texts as well.
                    ("values" | "modes", _) => {}
                    ("fill" | "stroke" | "color" | "background", Value::String(color)) => {
                        shorten_color(color);
                    }
                    (_, field) => shorten(field),
                }
            }
        }
        _ => {}
    }
}

fn whole(number: &Number) -> Option<i64> {
    let value = number.as_f64().filter(|_| number.is_f64())?;
    // Larger ones are not exact.
    (value.fract() == 0.0 && value.abs() < 1e15).then_some(value as i64)
}

fn shorten_color(color: &mut String) {
    if color.starts_with('#') && color.len() == 9 && color.ends_with("FF") {
        color.truncate(7);
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn only_the_writing_changes() {
        let mut answer = json!({
            "box": [0.0, -4.0, 62.5, 1e300],
            "count": 3,
            "text": "#132E45FF",
            "values": { "color": "#132E45FF" },
            "props": { "fill": "#132E45FF", "stroke": "#132E4580" },
            "stops": [{ "at": 1.0, "color": "v3" }],
        });
        shorten(&mut answer);
        let expected = json!({
            "box": [0, -4, 62.5, 1e300],
            "count": 3,
            "text": "#132E45FF",
            "values": { "color": "#132E45FF" },
            "props": { "fill": "#132E45", "stroke": "#132E4580" },
            "stops": [{ "at": 1, "color": "v3" }],
        });
        assert_eq!(answer, expected);
    }
}
