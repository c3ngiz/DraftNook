//! Styles, which are named combinations of values. Agents see all of them, and can create and
//! change those for texts.

use draftnook_doc::{Op, Parent, Style, StyleKind};
use rmcp::schemars::{self, JsonSchema};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::ids;
use crate::props::{Props, extras, style_kind};
use crate::queue::Design;
use crate::read::{font_warning, paged, start};
use crate::system::is_name;
use crate::write::{NewKind, commit, plain};

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(crate = "schemars")]
pub(crate) struct SetTextStyles {
    styles: Vec<NewTextStyle>,
}

/// What is missing stays. New styles start with Inter, 16 and 400.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(crate = "schemars")]
struct NewTextStyle {
    /// `/` creates groups: `title/large`.
    name: String,
    font: Option<String>,
    font_size: Option<f64>,
    font_weight: Option<u16>,
    line_height: Option<f64>,
    /// In percent of the font size.
    letter_spacing: Option<f64>,
}

pub(crate) fn set_text(design: &mut Design, new: &SetTextStyles) -> Result<Value, String> {
    let mut all = design.editor.document().styles().to_vec();
    let mut changed = vec![];
    for new in &new.styles {
        let id = set_one(design, &mut all, new)
            .map_err(|error| format!("Nothing was changed. \"{}\": {error}", start(&new.name)))?;
        let mut answer = json!({ "id": id, "name": new.name });
        let warning = new
            .font
            .as_ref()
            .and_then(|font| font_warning(design, font));
        if let Some(warning) = warning {
            answer["warning"] = warning.into();
        }
        changed.push(answer);
    }
    let text = "Changed the text styles".to_owned();
    commit(design, vec![Op::SetStyles(all)], text, &[])?;
    Ok(changed.into())
}

/// Returns its ID.
fn set_one(
    design: &mut Design,
    all: &mut Vec<Style>,
    new: &NewTextStyle,
) -> Result<String, String> {
    if !is_name(&new.name) {
        return Err("name: needs 1 to 200 letters".to_owned());
    }
    // Styles of libraries can have the same name, but nobody can change them here.
    let is_wanted = |style: &Style| {
        style.name == new.name && style.value.kind() == StyleKind::Text && !style.id.is_shared()
    };
    let old = all.iter().position(is_wanted);
    let mut sample = plain(NewKind::Text, Parent::Page(design.editor.page()));
    if let Some(old) = old
        && let Some(prop) = all[old].value.prop(&sample)
    {
        sample = sample.with(prop);
    }
    let props = Props {
        font: new.font.clone(),
        font_size: new.font_size,
        font_weight: new.font_weight,
        line_height: new.line_height,
        letter_spacing: new.letter_spacing,
        ..Props::default()
    };
    for (_, prop) in props.changes(design.editor.document(), &sample, &sample)? {
        sample = sample.with(prop);
    }
    let value = StyleKind::Text.value(&sample);
    let value = value.ok_or("this is no text style")?;
    if let Some(old) = old {
        all[old].value = value;
        return Ok(ids::style(all[old].id));
    }
    let id = design.editor.reserve_style_id();
    let name = new.name.clone();
    all.push(Style { id, name, value });
    Ok(ids::style(id))
}

pub(crate) fn list(design: &Design, skip: usize) -> Value {
    let document = design.editor.document();
    let styles = document.styles().iter().map(|style| {
        let kind = style.value.kind();
        let mut answer = json!({
            "id": ids::style(style.id),
            "kind": style_kind(kind),
            "name": style.name,
        });
        // A layer that looks like the style says everything about it.
        let Some(sample) = document.sample_of(style.id) else {
            return answer;
        };
        let props = Props::of(&sample, true);
        let values = match kind {
            StyleKind::Fills => Props {
                fill: props.fill,
                ..Props::default()
            },
            StyleKind::Effects => Props {
                effects: props.effects,
                ..Props::default()
            },
            StyleKind::Text => Props {
                font: props.font,
                font_size: props.font_size,
                font_weight: props.font_weight,
                line_height: props.line_height,
                letter_spacing: props.letter_spacing,
                ..Props::default()
            },
            StyleKind::Guides => Props::default(),
        };
        answer["values"] = serde_json::to_value(values).unwrap_or_default();
        let extras = extras(&sample);
        if !extras.is_empty() {
            answer["also"] = extras.into();
        }
        answer
    });
    paged(styles.collect(), skip)
}
