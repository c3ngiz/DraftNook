//! Everything about a stroke except its color.

use draftnook_doc::{
    BindTarget, Dashes, LineCap, LineJoin, MAX_LENGTH, Node, NodeKind, Prop, Stroke, StrokePosition,
};
use draftnook_editor::{Edit, Layers};
use draftnook_ui::tokens::{height, space};
use draftnook_ui::{Icon, Theme, checkbox, dropdown, icon_button, number_field, pair};
use eframe::egui::{Id, Rect, Ui, UiBuilder, Vec2, vec2};

use super::Number;
use super::variables::bindable;

/// All layers have the same strokes, or else the list would not be visible.
pub fn show(
    ui: &mut Ui,
    theme: &Theme,
    layers: &Layers,
    stroke: &Stroke,
    index: usize,
) -> Option<Edit> {
    let target = Target { layers, index };
    // Lines have no inside.
    let is_line = layers.all(|node| matches!(node.kind, NodeKind::Line { .. }));
    let place = ui.cursor().right_top() + vec2(space::XS, 0.0);
    let (width, position) = pair(
        ui,
        |ui| {
            bindable(
                ui,
                theme,
                layers,
                &[BindTarget::StrokeWidth],
                "Width",
                |ui| width(ui, theme, &target, stroke),
            )
        },
        |ui| (!is_line).then(|| position(ui, theme, &target, stroke)),
    );

    // Remembered for all layers, and only until the app is closed.
    let id = Id::unique("more about strokes");
    let mut more = ui.data(|data| data.get_temp(id).unwrap_or(false));
    // Below the button that removes the stroke.
    let place = Rect::from_min_size(place, Vec2::splat(height::CONTROL));
    let mut corner = ui.new_child(UiBuilder::new().max_rect(place));
    let name = "More about this stroke";
    if icon_button(
        &mut corner,
        theme,
        Icon::SlidersHorizontal,
        name,
        None,
        more,
    )
    .clicked()
    {
        more = !more;
    }
    ui.data_mut(|data| data.insert_temp(id, more));
    let details = more.then(|| details(ui, theme, &target, stroke));
    width.or(position.flatten()).or(details.flatten())
}

/// One stroke of all selected layers.
struct Target<'a> {
    layers: &'a Layers<'a>,
    index: usize,
}

impl Target<'_> {
    fn change(&self, node: &Node, change: impl FnOnce(&mut Stroke)) -> Vec<Prop> {
        let mut strokes = node.strokes.clone();
        if let Some(stroke) = strokes.get_mut(self.index) {
            change(stroke);
        }
        vec![Prop::Strokes(strokes)]
    }

    fn set(&self, change: impl Fn(&mut Stroke)) -> Edit {
        Edit {
            ops: self.layers.change(|node| self.change(node, &change)),
            done: true,
        }
    }

    fn number(
        &self,
        ui: &mut Ui,
        theme: &Theme,
        label: &str,
        get: impl Fn(&Stroke) -> f64,
        set: impl Fn(&mut Stroke, f64),
    ) -> Option<Edit> {
        let number = Number {
            label,
            range: 0.0..=MAX_LENGTH,
            unit: "",
        };
        let get = |node: &Node| node.strokes.get(self.index).map_or(0.0, &get);
        number.show(ui, theme, self.layers, get, |node, value| {
            self.change(node, |stroke| set(stroke, value))
        })
    }

    fn choice<T: PartialEq + Copy>(
        &self,
        ui: &mut Ui,
        theme: &Theme,
        name: &str,
        (value, options): (T, &[(T, &str)]),
        set: impl Fn(&mut Stroke, T),
    ) -> Option<Edit> {
        let mut chosen = Some(value);
        let changed = dropdown(ui, theme, name, &mut chosen, options);
        let chosen = chosen.filter(|_| changed)?;
        Some(self.set(|stroke| set(stroke, chosen)))
    }
}

fn width(ui: &mut Ui, theme: &Theme, target: &Target, stroke: &Stroke) -> Option<Edit> {
    let edit = number_field(ui, theme, "Width", stroke.even_width(), "")?;
    let new = |old| edit.change.apply(old, &(0.0..=MAX_LENGTH));
    let change = |stroke: &mut Stroke| {
        stroke.width = new(stroke.width);
        stroke.sides = stroke.sides.map(|sides| sides.map(new));
    };
    Some(Edit {
        done: edit.done,
        ..target.set(change)
    })
}

fn position(ui: &mut Ui, theme: &Theme, target: &Target, stroke: &Stroke) -> Option<Edit> {
    let options = [
        (StrokePosition::Inside, "Inside"),
        (StrokePosition::Center, "Center"),
        (StrokePosition::Outside, "Outside"),
    ];
    let value = (stroke.position, &options[..]);
    target.choice(ui, theme, "Position", value, |stroke, position| {
        stroke.position = position;
    })
}

fn details(ui: &mut Ui, theme: &Theme, target: &Target, stroke: &Stroke) -> Option<Edit> {
    let layers = target.layers;
    let has_sides = layers.all(Node::has_corners);
    let sides = has_sides
        .then(|| sides(ui, theme, target, stroke))
        .flatten();
    if has_sides && stroke.sides.is_some() {
        // The sides are areas and not lines, so nothing below would do anything.
        return sides;
    }

    let options = [(false, "Solid line"), (true, "Dashed line")];
    let value = (stroke.dashes.is_some(), &options[..]);
    let style = target.choice(ui, theme, "Style", value, |stroke, is_dashed| {
        let length = (4.0 * stroke.width).clamp(1.0, MAX_LENGTH);
        stroke.dashes = is_dashed.then_some(Dashes {
            length,
            gap: length,
        });
    });
    let dashes = stroke.dashes.and_then(|_| {
        let (length, gap) = pair(
            ui,
            |ui| {
                let get = |stroke: &Stroke| stroke.dashes.map_or(0.0, |dashes| dashes.length);
                target.number(ui, theme, "Dash", get, |stroke, length| {
                    set_dashes(stroke, |dashes| dashes.length = length);
                })
            },
            |ui| {
                let get = |stroke: &Stroke| stroke.dashes.map_or(0.0, |dashes| dashes.gap);
                target.number(ui, theme, "Gap", get, |stroke, gap| {
                    set_dashes(stroke, |dashes| dashes.gap = gap);
                })
            },
        );
        length.or(gap)
    });

    let is_line = |node: &Node| matches!(node.kind, NodeKind::Line { .. });
    let has_ends = |node: &Node| is_line(node) || matches!(node.kind, NodeKind::Path(_));
    let cap = (stroke.dashes.is_some() || !layers.all(|node| !has_ends(node))).then(|| {
        let options = [
            (LineCap::Butt, "Flat ends"),
            (LineCap::Round, "Round ends"),
            (LineCap::Square, "Square ends"),
        ];
        let value = (stroke.cap, &options[..]);
        target.choice(ui, theme, "Ends", value, |stroke, cap| stroke.cap = cap)
    });
    let has_no_corners = |node: &Node| is_line(node) || node.kind == NodeKind::FULL_ELLIPSE;
    let join = (!layers.all(has_no_corners)).then(|| {
        let options = [
            (LineJoin::Miter, "Sharp corners"),
            (LineJoin::Round, "Round corners"),
            (LineJoin::Bevel, "Cut corners"),
        ];
        let value = (stroke.join, &options[..]);
        target.choice(ui, theme, "Corners", value, |stroke, join| {
            stroke.join = join;
        })
    });
    let line = style.or(dashes).or(cap.flatten()).or(join.flatten());
    sides.or(line)
}

/// Without a dash and without a gap, the line is solid again.
fn set_dashes(stroke: &mut Stroke, change: impl FnOnce(&mut Dashes)) {
    if let Some(dashes) = &mut stroke.dashes {
        change(dashes);
    }
    let is_some = |dashes: &Dashes| dashes.length + dashes.gap > 0.0;
    stroke.dashes = stroke.dashes.filter(is_some);
}

fn sides(ui: &mut Ui, theme: &Theme, target: &Target, stroke: &Stroke) -> Option<Edit> {
    let mut separate = Some(stroke.sides.is_some());
    if checkbox(ui, theme, "Separate sides", &mut separate) {
        return Some(target.set(|stroke| {
            stroke.sides = match stroke.sides {
                None => Some([stroke.width; 4]),
                Some(_) => None,
            }
        }));
    }
    stroke.sides?;
    let field = |ui: &mut Ui, side: usize, label| {
        let get = |stroke: &Stroke| stroke.sides.map_or(0.0, |sides| sides[side]);
        target.number(ui, theme, label, get, |stroke, width| {
            if let Some(sides) = &mut stroke.sides {
                sides[side] = width;
            }
        })
    };
    let first = pair(ui, |ui| field(ui, 0, "Top"), |ui| field(ui, 1, "Right"));
    let second = pair(ui, |ui| field(ui, 2, "Bottom"), |ui| field(ui, 3, "Left"));
    first.0.or(first.1).or(second.0).or(second.1)
}
