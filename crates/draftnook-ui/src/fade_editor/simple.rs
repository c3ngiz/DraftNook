//! Convert only recognized masks to a direction and length. Inspecting a mask never edits it.
use super::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Edge {
    Top,
    Bottom,
    Left,
    Right,
    Sides,
    All,
}

const EDGES: [Edge; 6] = [
    Edge::Top,
    Edge::Bottom,
    Edge::Left,
    Edge::Right,
    Edge::Sides,
    Edge::All,
];

impl Edge {
    fn name(self) -> &'static str {
        match self {
            Self::Top => "Top",
            Self::Bottom => "Bottom",
            Self::Left => "Left",
            Self::Right => "Right",
            Self::Sides => "Sides",
            Self::All => "All edges",
        }
    }

    fn max_length(self) -> f32 {
        if matches!(self, Self::Sides | Self::All) {
            50.
        } else {
            100.
        }
    }

    fn default_length(self) -> f32 {
        if matches!(self, Self::Sides | Self::All) {
            25.
        } else {
            60.
        }
    }

    fn stops(self, percent: f32) -> (Vec<AlphaStop>, Vec<AlphaStop>) {
        let d = percent.clamp(1., self.max_length()) / 100.;
        let stop = AlphaStop::new;
        match self {
            Self::Top => (vec![], vec![stop(0., 0.), stop(d, 1.)]),
            Self::Bottom => (vec![], vec![stop(1. - d, 1.), stop(1., 0.)]),
            Self::Left => (vec![stop(0., 0.), stop(d, 1.)], vec![]),
            Self::Right => (vec![stop(1. - d, 1.), stop(1., 0.)], vec![]),
            Self::Sides | Self::All => {
                // Preserve the original Sides preset's transparent 5% margins.
                let margin = if self == Self::Sides {
                    0.05_f32.min(0.5 - d)
                } else {
                    0.
                };
                let inside = (margin + d).min(0.5);
                let both = vec![
                    stop(margin, 0.),
                    stop(inside, 1.),
                    stop(1. - inside, 1.),
                    stop(1. - margin, 0.),
                ];
                if self == Self::All {
                    (both.clone(), both)
                } else {
                    (both, vec![])
                }
            }
        }
    }

    pub(super) fn apply(
        self,
        length: f32,
        x: &mut Vec<AlphaStop>,
        y: &mut Vec<AlphaStop>,
        selection: &mut FadeSelection,
    ) {
        (*x, *y) = self.stops(length);
        *selection = FadeSelection {
            axis: if x.is_empty() {
                FadeAxis::Y
            } else {
                FadeAxis::X
            },
            stop: 0,
        };
    }
}

fn recognize(x: &[AlphaStop], y: &[AlphaStop]) -> Option<(Edge, f32)> {
    let stops = if x.is_empty() { y } else { x };
    let [a, b, ..] = stops else { return None };
    let length = ((b.offset - a.offset) * 10000.).round() / 100.;
    let same = |a: &[AlphaStop], b: &[AlphaStop]| {
        a.len() == b.len()
            && a.iter()
                .zip(b)
                .all(|(a, b)| a.alpha == b.alpha && (a.offset - b.offset).abs() < 1e-6)
    };
    EDGES.into_iter().find_map(|edge| {
        let (px, py) = edge.stops(length);
        (same(x, &px) && same(y, &py)).then_some((edge, length))
    })
}

pub fn fade_summary(x: &[AlphaStop], y: &[AlphaStop]) -> String {
    if x.is_empty() && y.is_empty() {
        return "No fade".into();
    }
    recognize(x, y).map_or_else(
        || "Custom fade".into(),
        |(edge, length)| format!("{} · {length}%", edge.name()),
    )
}

fn tile(ui: &mut Ui, theme: &Theme, edge: Edge, selected: bool) -> bool {
    let (area, response) = ui.allocate_exact_size(vec2(ui.available_width(), 58.), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), edge.name()));
    paint::control(
        ui,
        theme,
        &response,
        if selected {
            theme.surface_selected
        } else {
            theme.surface_field
        },
    );
    if selected {
        ui.painter().rect_stroke(
            area,
            radius::CONTROL,
            Stroke::new(1.5, theme.accent_line),
            StrokeKind::Inside,
        );
    }
    let mut sample = area.shrink(6.);
    sample.max.y -= 20.;
    let (x, y) = edge.stops(edge.default_length());
    paint_2d_mask(ui, theme, sample, &x, &y);
    ui.painter().text(
        area.center_bottom() - vec2(0., 5.),
        Align2::CENTER_BOTTOM,
        edge.name(),
        fonts::medium(fonts::size::LABEL),
        theme.text_primary,
    );
    paint::pointing(ui, response).clicked()
}

pub(super) fn controls(
    ui: &mut Ui,
    theme: &Theme,
    x: &mut Vec<AlphaStop>,
    y: &mut Vec<AlphaStop>,
    selection: &mut FadeSelection,
) -> Option<bool> {
    let active = recognize(x, y);
    ui.horizontal(|ui| {
        ui.label("Fade edges");
        ui.weak(fade_summary(x, y));
    });
    let mut changed = None;
    for row in EDGES.as_chunks::<3>().0 {
        ui.columns_const(|cols: &mut [Ui; 3]| {
            for (col, &edge) in cols.iter_mut().zip(row) {
                if tile(
                    col,
                    theme,
                    edge,
                    active.is_some_and(|(current, _)| current == edge),
                ) {
                    edge.apply(edge.default_length(), x, y, selection);
                    changed = Some(true);
                }
            }
        });
    }
    let Some((edge, mut length)) = recognize(x, y) else {
        ui.weak("Choose an edge to replace this mask, or edit its stops in Advanced.");
        return changed;
    };
    let max = edge.max_length();
    if let Some(edit) = number_field(ui, theme, "Fade length", Some(length.into()), "%") {
        length = field_percent(ui, "length", edit, length, 1., max);
        changed = Some(edit.done);
    }
    length_slider(ui, &mut length, max, &mut changed)
        .on_hover_text("Distance from the edge to full opacity");
    if changed.is_some() {
        edge.apply(length, x, y, selection);
    }
    changed
}

fn length_slider(
    ui: &mut Ui,
    length: &mut f32,
    max: f32,
    changed: &mut Option<bool>,
) -> egui::Response {
    ui.spacing_mut().slider_width = ui.available_width();
    let slider = ui.add(
        egui::Slider::new(length, 1.0..=max)
            .show_value(false)
            .clamping(egui::SliderClamping::Edits)
            .step_by(1.),
    );
    if slider.changed() || slider.dragged() || slider.drag_stopped() {
        *changed = Some(!slider.dragged());
    }
    slider
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn drag_length_previews_until_release_and_preserves_fractional_input() {
        use crate::testing::{Screen, pointer};
        use std::cell::Cell;
        let mut screen = Screen::new();
        let mut length = 42.5;
        let rail = Cell::new(egui::Pos2::ZERO);
        let mut edits = vec![];
        let mut show = |ui: &mut Ui| {
            ui.set_width(300.);
            let mut changed = None;
            let response = length_slider(ui, &mut length, 100., &mut changed);
            if edits.is_empty() {
                assert_eq!(length, 42.5);
            }
            edits.push(changed);
            rail.set(response.rect.center());
        };
        screen.frame(vec![], &mut show);
        let start = rail.get();
        let end = start + vec2(75., 0.);
        screen.frame(vec![egui::Event::PointerMoved(start)], &mut show);
        screen.frame(vec![pointer(start, true)], &mut show);
        screen.frame(vec![egui::Event::PointerMoved(end)], &mut show);
        screen.frame(vec![], &mut show);
        screen.frame(vec![pointer(end, false)], &mut show);
        assert_eq!(edits[0], None);
        assert_eq!(edits[4], Some(false));
        assert_eq!(edits[5], Some(true));
        assert!(length > 65.);
    }

    #[test]
    fn presets_round_trip_and_keep_valid_sorted_stops() {
        for edge in EDGES {
            for length in [1., edge.default_length(), 44.5, edge.max_length()] {
                let (x, y) = edge.stops(length);
                assert_eq!(recognize(&x, &y), Some((edge, length)));
                for axis in [x, y] {
                    assert!(axis.windows(2).all(|w| w[0].offset <= w[1].offset));
                }
            }
        }
        let (mut x, y) = Edge::Sides.stops(25.);
        assert_eq!(x[0].offset, 0.05);
        x[2].alpha = 0.8;
        assert_eq!(fade_summary(&x, &y), "Custom fade");
        assert_eq!(fade_summary(&[], &[]), "No fade");
    }
}
