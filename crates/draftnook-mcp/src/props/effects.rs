//! Shadows and blurs, as agents read and write them.

use draftnook_doc::kurbo::Vec2;
use draftnook_doc::{Blur, Document, Effect, EffectKind, FadeStop, MaskFade, Shadow};
use rmcp::schemars::{self, JsonSchema};
use serde::{Deserialize, Serialize};

use super::{color_name, read_color};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[schemars(crate = "schemars")]
pub(crate) enum EffectProps {
    DropShadow(ShadowProps),
    InnerShadow(ShadowProps),
    /// Of the layer and everything inside it.
    LayerBlur(BlurProps),
    /// Of what is behind the layer, like frosted glass. Needs a fill that lets it through.
    BackgroundBlur(BlurProps),
    /// Fades layer opacity along X and/or Y (`mask-composite: intersect`).
    MaskFade(MaskFadeProps),
}

/// One stop along an axis of a mask fade.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(crate = "schemars")]
pub(crate) struct FadeStopProps {
    /// Position along the axis, from 0 to 1.
    offset: f64,
    /// Opacity kept at this stop, from 0 (transparent) to 1 (opaque).
    alpha: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(crate = "schemars")]
pub(crate) struct MaskFadeProps {
    /// Horizontal stops (left = 0, right = 1), sorted by `offset`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    x: Vec<FadeStopProps>,
    /// Vertical stops (top = 0, bottom = 1), sorted by `offset`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    y: Vec<FadeStopProps>,
}

/// The numbers mean the same as in `box-shadow` of CSS.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(crate = "schemars")]
pub(crate) struct ShadowProps {
    #[serde(default)]
    x: f64,
    #[serde(default)]
    y: f64,
    #[serde(default)]
    blur: f64,
    #[serde(default)]
    spread: f64,
    /// `#RRGGBBAA` or the ID of a color variable.
    color: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(crate = "schemars")]
pub(crate) struct BlurProps {
    blur: f64,
}

/// `None` if one of them has more than these properties can say.
pub(super) fn describe(effects: &[Effect]) -> Option<Vec<EffectProps>> {
    let blur = |blur: Blur| {
        let is_even = blur.progress.is_none();
        is_even.then_some(BlurProps { blur: blur.blur })
    };
    let fade_stops = |stops: &[FadeStop]| {
        stops
            .iter()
            .map(|stop| FadeStopProps {
                offset: stop.offset,
                alpha: stop.alpha,
            })
            .collect()
    };
    let describe = |effect: &Effect| {
        Some(match &effect.kind {
            _ if !effect.visible => return None,
            EffectKind::DropShadow(shadow) => EffectProps::DropShadow(shadow_props(shadow)),
            EffectKind::InnerShadow(shadow) => EffectProps::InnerShadow(shadow_props(shadow)),
            EffectKind::LayerBlur(all) => EffectProps::LayerBlur(blur(*all)?),
            EffectKind::BackgroundBlur(all) => EffectProps::BackgroundBlur(blur(*all)?),
            EffectKind::MaskFade(fade) => EffectProps::MaskFade(MaskFadeProps {
                x: fade_stops(&fade.x),
                y: fade_stops(&fade.y),
            }),
            EffectKind::Glass(_) | EffectKind::Noise(_) | EffectKind::Texture(_) => return None,
        })
    };
    effects.iter().map(describe).collect()
}

fn shadow_props(shadow: &Shadow) -> ShadowProps {
    ShadowProps {
        x: shadow.offset.x,
        y: shadow.offset.y,
        blur: shadow.blur,
        spread: shadow.spread,
        color: color_name(shadow.color),
    }
}

/// All effects in a few words, for layers where `describe` gives up.
pub(super) fn names(effects: &[Effect]) -> String {
    let names = effects.iter().map(|effect| match &effect.kind {
        _ if !effect.visible => "a hidden effect",
        EffectKind::DropShadow(_) => "a drop shadow",
        EffectKind::InnerShadow(_) => "an inner shadow",
        EffectKind::LayerBlur(_) => "a layer blur",
        EffectKind::BackgroundBlur(_) => "a background blur",
        EffectKind::Glass(_) => "glass",
        EffectKind::Noise(_) => "noise",
        EffectKind::Texture(_) => "texture",
        EffectKind::MaskFade(_) => "a mask fade",
    });
    names.collect::<Vec<_>>().join(", ")
}

impl EffectProps {
    pub(super) fn read(&self, document: &Document) -> Result<Effect, String> {
        let shadow = |props: &ShadowProps| {
            let color = read_color(document, "effects", &props.color)?;
            Ok::<_, String>(Shadow {
                offset: Vec2::new(props.x, props.y),
                blur: props.blur,
                spread: props.spread,
                color: color.ok_or("effects: a shadow needs a color")?,
            })
        };
        Ok(Effect::new(match self {
            Self::DropShadow(props) => EffectKind::DropShadow(shadow(props)?),
            Self::InnerShadow(props) => EffectKind::InnerShadow(shadow(props)?),
            Self::LayerBlur(props) => EffectKind::LayerBlur(Blur::new(props.blur)),
            Self::BackgroundBlur(props) => EffectKind::BackgroundBlur(Blur::new(props.blur)),
            Self::MaskFade(props) => {
                let to_stops = |stops: &[FadeStopProps]| {
                    stops
                        .iter()
                        .map(|stop| FadeStop::new(stop.offset, stop.alpha))
                        .collect()
                };
                let fade = MaskFade {
                    x: to_stops(&props.x),
                    y: to_stops(&props.y),
                };
                if !fade.is_valid() {
                    return Err(
                        "effects: mask_fade stops must be sorted with offset and alpha in 0..=1"
                            .to_owned(),
                    );
                }
                EffectKind::MaskFade(fade)
            }
        }))
    }
}
