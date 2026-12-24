//! How layers get their size, and their place in the layout around them.

use draftnook_doc::{GridPlacement, Limits, MAX_TRACKS, Node, Op, Prop, Sizing, sizing_of};
use draftnook_editor::{Edit, Editor, Layers};
use draftnook_ui::{Theme, checkbox, dropdown, pair};
use eframe::egui::Ui;

use super::{Number, optional_number};

/// Takes layers out of the auto layout around them.
pub fn absolute(ui: &mut Ui, theme: &Theme, editor: &Editor, layers: &Layers) -> Option<Edit> {
    if !layers.all(|node| editor.document().layout_of_parent(node).is_some()) {
        return None;
    }
    let mut absolute = layers.common(|node| node.absolute);
    let changed = checkbox(ui, theme, "Ignore auto layout", &mut absolute);
    let absolute = absolute.filter(|_| changed)?;
    Some(layers.set(Prop::Absolute(absolute)))
}

/// The cells of layers in a grid.
pub fn cells(ui: &mut Ui, theme: &Theme, editor: &Editor, layers: &Layers) -> Option<Edit> {
    let is_in_grid = |node: &Node| {
        let layout = editor.document().layout_around(node);
        layout.is_some_and(|layout| layout.grid.is_some())
    };
    if !layers.all(is_in_grid) {
        return None;
    }
    let mut automatic = layers.common(|node| node.grid.is_none());
    if checkbox(ui, theme, "Next free cell", &mut automatic) {
        let ops = editor.selection().iter().map(|id| {
            let place = match automatic {
                Some(false) => editor.cells(*id),
                _ => None,
            };
            let prop = Prop::Grid(place);
            Op::Set { node: *id, prop }
        });
        return Some(Edit::finished(ops.collect()));
    }
    if !layers.all(|node| node.grid.is_some()) {
        return None;
    }
    // People count from 1.
    let field = |ui: &mut Ui, label, part: fn(&mut GridPlacement) -> &mut u16, first: u16| {
        let number = Number::new(label, 1.0..=MAX_TRACKS as f64, "");
        let get = |node: &Node| {
            node.grid
                .map_or(1.0, |mut place| f64::from(*part(&mut place) + first))
        };
        number.show(ui, theme, layers, get, |node, value| {
            let mut place = node.grid;
            if let Some(place) = &mut place {
                *part(place) = value.round() as u16 - first;
            }
            vec![Prop::Grid(place)]
        })
    };
    let (column, columns) = pair(
        ui,
        |ui| field(ui, "Column", |place| &mut place.column, 1),
        |ui| field(ui, "Span X", |place| &mut place.column_span, 0),
    );
    let (row, rows) = pair(
        ui,
        |ui| field(ui, "Row", |place| &mut place.row, 1),
        |ui| field(ui, "Span Y", |place| &mut place.row_span, 0),
    );
    column.or(columns).or(row).or(rows)
}

/// How the layers get their width and height. Nothing is shown if both can only be fixed.
pub fn sizings(ui: &mut Ui, theme: &Theme, editor: &Editor, layers: &Layers) -> Option<Edit> {
    let options = [0, 1].map(|axis| editor.sizings(axis));
    if options.iter().all(|options| options.len() == 1) {
        return None;
    }
    let field = |ui: &mut Ui, axis: usize| {
        let names = options[axis].iter().map(|sizing| {
            let name = match sizing {
                Sizing::Fixed => "Fixed",
                Sizing::Hug => "Hug",
                Sizing::Fill => "Fill",
            };
            (*sizing, name)
        });
        let names: Vec<_> = names.collect();
        let name = ["Width sizing", "Height sizing"][axis];
        let mut value = layers.common(|node| sizing_of(node)[axis]);
        let changed = dropdown(ui, theme, name, &mut value, &names);
        let value = value.filter(|_| changed)?;
        let ops = editor.set_sizing(axis, value);
        Some(Edit::finished(ops))
    };
    let (width, height) = pair(ui, |ui| field(ui, 0), |ui| field(ui, 1));
    let mut edit = width.or(height);
    for (axis, names) in [("Min W", "Max W"), ("Min H", "Max H")]
        .into_iter()
        .enumerate()
    {
        if layers.all(|node| can_have_limits(node, axis)) {
            edit = edit.or(limits(ui, theme, layers, axis, names));
        }
    }
    edit
}

/// A text that hugs its content is exactly as large as its lines.
fn can_have_limits(node: &Node, axis: usize) -> bool {
    match sizing_of(node)[axis] {
        Sizing::Fixed => false,
        Sizing::Hug => node.auto_layout().is_some(),
        Sizing::Fill => true,
    }
}

fn limits(
    ui: &mut Ui,
    theme: &Theme,
    layers: &Layers,
    axis: usize,
    (min, max): (&str, &str),
) -> Option<Edit> {
    let field = |ui: &mut Ui, name: &str, part: fn(&mut Limits) -> &mut Option<f64>| {
        let shown = layers.common(|node| *part(&mut node.limits[axis].clone()));
        let limit = optional_number(ui, theme, name, shown)?;
        let ops = layers.change(|node| {
            let mut limits = node.limits;
            *part(&mut limits[axis]) = limit;
            vec![Prop::Limits(limits)]
        });
        Some(Edit::finished(ops))
    };
    let (min, max) = pair(
        ui,
        |ui| field(ui, min, |limits| &mut limits.min),
        |ui| field(ui, max, |limits| &mut limits.max),
    );
    min.or(max)
}
