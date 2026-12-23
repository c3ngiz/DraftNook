//! How frames arrange their content, and how layers get their size.

use draftnook_doc::{
    Align, AutoLayout, BindTarget, Direction, Gap, Grid, GridPlacement, Limits, MAX_LENGTH,
    MAX_TRACKS, Node, NodeKind, Op, Prop, Sizing, Track,
};
use draftnook_editor::{Command, Edit, Editor, Layers, sizing_of};
use draftnook_ui::tokens::{height, space};
use draftnook_ui::{
    FieldResult, Icon, Theme, checkbox, dropdown, icon_button, nine_places, pair, section,
    text_field,
};
use eframe::egui::{self, Id, Layout, Ui, vec2};

use super::variables::bindable;
use super::{Number, named_row};

const COLUMNS: &str = "Columns";
const ALIGNS: [Align; 3] = [Align::Start, Align::Center, Align::End];
/// As high as two fields below each other.
const PLACES_HEIGHT: f32 = 2.0 * height::CONTROL + space::S;

/// Only for frames.
pub fn show(ui: &mut Ui, theme: &Theme, layers: &Layers) -> (Option<Edit>, Option<Command>) {
    if !layers.all(|node| matches!(node.kind, NodeKind::Frame { .. })) {
        return (None, None);
    }
    let is_on = layers.all(|node| node.layout.is_some());
    let (icon, command) = match is_on {
        true => (Icon::Minus, Command::RemoveAutoLayout),
        false => (Icon::Plus, Command::AddAutoLayout),
    };
    let action = Some((icon, command.info().name));
    let (clicked, edit) = section(ui, theme, "Auto layout", action, |ui| {
        is_on.then(|| settings(ui, theme, layers)).flatten()
    });
    (edit, clicked.then_some(command))
}

fn settings(ui: &mut Ui, theme: &Theme, layers: &Layers) -> Option<Edit> {
    // Remembered for all layers, and only until the app is closed.
    let id = Id::unique("separate padding");
    let mut separate = ui.data(|data| data.get_temp(id).unwrap_or(false));
    let direction = directions(ui, theme, layers, &mut separate);
    ui.data_mut(|data| data.insert_temp(id, separate));
    let (align, gap) = pair(
        ui,
        |ui| places(ui, theme, layers),
        |ui| gap(ui, theme, layers),
    );
    let padding = padding(ui, theme, layers, separate);
    let tracks = tracks(ui, theme, layers);
    direction.or(align).or(gap).or(padding).or(tracks)
}

fn directions(ui: &mut Ui, theme: &Theme, layers: &Layers, separate: &mut bool) -> Option<Edit> {
    let row = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = space::XS;
        let mut edit = None;
        let direction = layers.common(|node| node.layout.as_ref().map(|layout| layout.direction));
        let has_grid = all(layers, |layout| layout.grid.is_some());
        for (icon, name, new) in [
            (Icon::ArrowRight, "Row", Direction::Row),
            (Icon::ArrowDown, "Column", Direction::Column),
        ] {
            let is_on = direction == Some(Some(new)) && !has_grid;
            if icon_button(ui, theme, icon, name, None, is_on).clicked() && !is_on {
                edit = Some(change(layers, |layout| {
                    layout.direction = new;
                    layout.grid = None;
                }));
            }
        }
        if icon_button(ui, theme, Icon::LayoutGrid, "Grid", None, has_grid).clicked() && !has_grid {
            edit = Some(change(layers, |layout| {
                // The arrow keys and the mouse move layers along the rows.
                layout.direction = Direction::Row;
                let gap = match layout.gap {
                    Gap::Fixed(gap) => gap,
                    Gap::Auto => 0.0,
                };
                layout.gap = Gap::Fixed(gap);
                layout.grid = Some(Grid {
                    row_gap: gap,
                    ..Grid::new()
                });
            }));
        }
        if is_row(layers) {
            let is_on = all(layers, |layout| layout.wrap.is_some());
            if icon_button(ui, theme, Icon::WrapText, "Wrap", None, is_on).clicked() {
                edit = Some(change(layers, |layout| {
                    let gap = match layout.gap {
                        Gap::Fixed(gap) => gap,
                        Gap::Auto => 0.0,
                    };
                    layout.wrap = (!is_on).then_some(gap);
                }));
            }
            let is_on = all(layers, |layout| layout.align.baseline);
            let name = "Align text baselines";
            if icon_button(ui, theme, Icon::Baseline, name, None, is_on).clicked() {
                edit = Some(change(layers, |layout| layout.align.baseline = !is_on));
            }
        }
        ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
            if icon_button(ui, theme, Icon::Scan, "Separate padding", None, *separate).clicked() {
                *separate = !*separate;
            }
        });
        edit
    });
    row.inner
}

fn places(ui: &mut Ui, theme: &Theme, layers: &Layers) -> Option<Edit> {
    let index = |align| ALIGNS.iter().position(|other| *other == align).unwrap_or(0);
    let shown = layers.common(|node| {
        let align = node.layout.as_ref().map(|layout| layout.align);
        align.map(|align| [index(align.horizontal), index(align.vertical)])
    });
    let mut place = shown.flatten();
    let changed = nine_places(ui, theme, PLACES_HEIGHT, &mut place);
    let [column, row] = place.filter(|_| changed)?;
    Some(change(layers, |layout| {
        layout.align.horizontal = ALIGNS[column];
        layout.align.vertical = ALIGNS[row];
    }))
}

fn gap(ui: &mut Ui, theme: &Theme, layers: &Layers) -> Option<Edit> {
    if all(layers, |layout| layout.grid.is_some()) {
        let columns = fixed_gap(ui, theme, layers);
        let get = |layout: &AutoLayout| layout.grid.as_ref().map_or(0.0, |grid| grid.row_gap);
        let rows = number(ui, theme, layers, "Row gap", get, |layout, gap| {
            if let Some(grid) = &mut layout.grid {
                grid.row_gap = gap;
            }
        });
        return columns.or(rows);
    }
    let gap = main_gap(ui, theme, layers);
    if !all(layers, |layout| layout.wrap.is_some()) || !is_row(layers) {
        return gap;
    }
    let get = |layout: &AutoLayout| layout.wrap.unwrap_or_default();
    let wrap = number(ui, theme, layers, "Rows", get, |layout, gap| {
        layout.wrap = Some(gap);
    });
    gap.or(wrap)
}

fn is_row(layers: &Layers) -> bool {
    all(layers, |layout| {
        layout.direction == Direction::Row && layout.grid.is_none()
    })
}

fn main_gap(ui: &mut Ui, theme: &Theme, layers: &Layers) -> Option<Edit> {
    let content = |ui: &mut Ui| {
        ui.spacing_mut().item_spacing.x = space::XS;
        let is_auto = all(layers, |layout| layout.gap == Gap::Auto);
        let icon = Icon::AlignHorizontalSpaceBetween;
        if icon_button(ui, theme, icon, "Spread evenly", None, is_auto).clicked() {
            let gap = if is_auto { Gap::Fixed(0.0) } else { Gap::Auto };
            return Some(change(layers, |layout| layout.gap = gap));
        }
        let size = vec2(ui.available_width(), height::CONTROL);
        let field = ui.allocate_ui(size, |ui| {
            if is_auto {
                ui.centered_and_justified(|ui| ui.weak("Auto gap"));
                return None;
            }
            fixed_gap(ui, theme, layers)
        });
        field.inner
    };
    let size = vec2(ui.available_width(), height::CONTROL);
    ui.allocate_ui_with_layout(size, Layout::right_to_left(egui::Align::Min), content)
        .inner
}

fn fixed_gap(ui: &mut Ui, theme: &Theme, layers: &Layers) -> Option<Edit> {
    let get = |layout: &AutoLayout| match layout.gap {
        Gap::Fixed(gap) => gap,
        Gap::Auto => 0.0,
    };
    bindable(ui, theme, layers, &[BindTarget::Gap], "Gap", |ui| {
        number(ui, theme, layers, "Gap", get, |layout, gap| {
            layout.gap = Gap::Fixed(gap);
        })
    })
}

/// The columns and rows in the words of CSS, such as `120 1fr auto`.
fn tracks(ui: &mut Ui, theme: &Theme, layers: &Layers) -> Option<Edit> {
    if !all(layers, |layout| layout.grid.is_some()) {
        return None;
    }
    let field = |ui: &mut Ui, name, part: fn(&mut Grid) -> &mut Vec<Track>| {
        let shown = layers.common(|node| {
            let mut grid = node.layout.as_ref()?.grid.clone()?;
            let tracks = part(&mut grid).iter().map(Track::to_string);
            Some(tracks.collect::<Vec<_>>().join(" "))
        });
        let mut text = shown.map_or("Mixed".to_owned(), Option::unwrap_or_default);
        let field = text_field(ui, theme, name, &mut text, None);
        if field != FieldResult::Committed {
            return None;
        }
        let tracks: Result<Vec<Track>, _> = text.split_whitespace().map(str::parse).collect();
        // What cannot be read is forgotten, and the field shows the old one again.
        let tracks = tracks.ok().filter(|tracks| tracks.len() <= MAX_TRACKS)?;
        let is_columns = name == COLUMNS;
        (!tracks.is_empty() || !is_columns).then(|| {
            change(layers, |layout| {
                if let Some(grid) = &mut layout.grid {
                    *part(grid) = tracks.clone();
                }
            })
        })
    };
    let columns = named_row(ui, COLUMNS, |ui| {
        field(ui, COLUMNS, |grid| &mut grid.columns)
    });
    let rows = named_row(ui, "Rows", |ui| {
        field(ui, "Automatic", |grid| &mut grid.rows)
    });
    columns.or(rows)
}

fn padding(ui: &mut Ui, theme: &Theme, layers: &Layers, separate: bool) -> Option<Edit> {
    // The sides are in the order top, right, bottom, left.
    type Side = (&'static str, &'static [usize]);
    let field = |ui: &mut Ui, (label, sides): Side| {
        let get = |layout: &AutoLayout| layout.padding[sides[0]];
        let targets: Vec<_> = sides
            .iter()
            .map(|side| BindTarget::PADDING[*side])
            .collect();
        bindable(ui, theme, layers, &targets, label, |ui| {
            number(ui, theme, layers, label, get, |layout, padding| {
                for side in sides {
                    layout.padding[*side] = padding;
                }
            })
        })
    };
    let row = |ui: &mut Ui, left: Side, right: Side| {
        let (left, right) = pair(ui, |ui| field(ui, left), |ui| field(ui, right));
        left.or(right)
    };
    if !separate {
        return row(ui, ("Padding X", &[3, 1]), ("Padding Y", &[0, 2]));
    }
    let sides = row(ui, ("Left", &[3]), ("Right", &[1]));
    sides.or(row(ui, ("Top", &[0]), ("Bottom", &[2])))
}

fn number(
    ui: &mut Ui,
    theme: &Theme,
    layers: &Layers,
    label: &str,
    get: impl Fn(&AutoLayout) -> f64,
    set: impl Fn(&mut AutoLayout, f64),
) -> Option<Edit> {
    let number = Number {
        label,
        range: 0.0..=MAX_LENGTH,
        unit: "",
    };
    let get = |node: &Node| node.layout.as_ref().map_or(0.0, &get);
    number.show(ui, theme, layers, get, |node, value| {
        changed(node, |layout| set(layout, value))
    })
}

fn all(layers: &Layers, test: impl Fn(&AutoLayout) -> bool) -> bool {
    layers.all(|node| node.layout.as_ref().is_some_and(&test))
}

fn change(layers: &Layers, change: impl Fn(&mut AutoLayout)) -> Edit {
    Edit {
        ops: layers.change(|node| changed(node, &change)),
        done: true,
    }
}

fn changed(node: &Node, change: impl Fn(&mut AutoLayout)) -> Vec<Prop> {
    let mut layout = node.layout.clone();
    layout.as_mut().map(change);
    vec![Prop::Layout(layout)]
}

/// Takes layers out of the auto layout around them.
pub fn absolute(ui: &mut Ui, theme: &Theme, editor: &Editor, layers: &Layers) -> Option<Edit> {
    if !layers.all(|node| editor.document().layout_of_parent(node).is_some()) {
        return None;
    }
    let mut absolute = layers.common(|node| node.absolute);
    let changed = checkbox(ui, theme, "Ignore auto layout", &mut absolute);
    let absolute = absolute.filter(|_| changed)?;
    Some(Edit {
        ops: layers.change(|_| vec![Prop::Absolute(absolute)]),
        done: true,
    })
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
        return Some(Edit {
            ops: ops.collect(),
            done: true,
        });
    }
    if !layers.all(|node| node.grid.is_some()) {
        return None;
    }
    // People count from 1.
    let field = |ui: &mut Ui, label, part: fn(&mut GridPlacement) -> &mut u16, first: u16| {
        let number = Number {
            label,
            range: 1.0..=MAX_TRACKS as f64,
            unit: "",
        };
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
        Some(Edit { ops, done: true })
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

/// A length, or nothing if the field is empty. `shown` is `None` for different values.
pub fn optional_number(
    ui: &mut Ui,
    theme: &Theme,
    name: &str,
    shown: Option<Option<f64>>,
) -> Option<Option<f64>> {
    let mut text = match shown {
        Some(number) => number.map_or(String::new(), |number| number.to_string()),
        None => "Mixed".to_owned(),
    };
    if text_field(ui, theme, name, &mut text, None) != FieldResult::Committed {
        return None;
    }
    let number = text.trim().replace(',', ".").parse().ok();
    let number = number.filter(|number| (0.0..=MAX_LENGTH).contains(number));
    // What is no number is forgotten, and the field shows the old one again.
    (number.is_some() || text.trim().is_empty()).then_some(number)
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
        Some(Edit { ops, done: true })
    };
    let (min, max) = pair(
        ui,
        |ui| field(ui, min, |limits| &mut limits.min),
        |ui| field(ui, max, |limits| &mut limits.max),
    );
    min.or(max)
}
