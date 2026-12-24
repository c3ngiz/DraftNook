//! How frames arrange their content.

use draftnook_doc::{
    Align, AutoLayout, BindTarget, Direction, Gap, Grid, MAX_LENGTH, MAX_TRACKS, Node, Prop, Track,
};
use draftnook_editor::{Command, Edit, Layers};
use draftnook_ui::tokens::{height, space};
use draftnook_ui::{
    FieldResult, Icon, Theme, icon_button, nine_places, pair, section, text_field, with_button,
};
use eframe::egui::{self, Id, Layout, Ui};

use super::variables::bindable;
use super::{Number, named_row};

const COLUMNS: &str = "Columns";
const ALIGNS: [Align; 3] = [Align::Start, Align::Center, Align::End];
/// As high as two fields below each other.
const PLACES_HEIGHT: f32 = 2.0 * height::CONTROL + space::S;

/// Only for frames. In an instance, only the distances can be different. `is_own` is false
/// there.
pub fn show(
    ui: &mut Ui,
    theme: &Theme,
    layers: &Layers,
    is_own: bool,
) -> (Option<Edit>, Option<Command>) {
    let is_on = layers.all(|node| node.layout.is_some());
    // An instance cannot get one, so the section would be empty.
    if !layers.all(Node::is_frame) || !(is_on || is_own) {
        return (None, None);
    }
    let (icon, command) = match is_on {
        true => (Icon::Minus, Command::RemoveAutoLayout),
        false => (Icon::Plus, Command::AddAutoLayout),
    };
    let action = is_own.then_some((icon, command.info().name));
    let (clicked, edit) = section(ui, theme, "Auto layout", action, |ui| {
        is_on.then(|| settings(ui, theme, layers, is_own)).flatten()
    });
    (edit, clicked.then_some(command))
}

fn settings(ui: &mut Ui, theme: &Theme, layers: &Layers, is_own: bool) -> Option<Edit> {
    // Remembered for all layers, and only until the app is closed.
    let id = Id::unique("separate padding");
    let mut separate = ui.data(|data| data.get_temp(id).unwrap_or(false));
    let direction = directions(ui, theme, layers, &mut separate, is_own);
    ui.data_mut(|data| data.insert_temp(id, separate));
    let (align, gap) = pair(
        ui,
        |ui| {
            let places = |ui: &mut Ui| places(ui, theme, layers);
            ui.add_enabled_ui(is_own, places).inner
        },
        |ui| gap(ui, theme, layers),
    );
    let padding = padding(ui, theme, layers, separate);
    // Without a grid, not even an empty place.
    let tracks = all(layers, |layout| layout.grid.is_some()).then(|| {
        let tracks = |ui: &mut Ui| tracks(ui, theme, layers);
        ui.add_enabled_ui(is_own, tracks).inner
    });
    direction.or(align).or(gap).or(padding).or(tracks.flatten())
}

fn directions(
    ui: &mut Ui,
    theme: &Theme,
    layers: &Layers,
    separate: &mut bool,
    is_own: bool,
) -> Option<Edit> {
    let row = ui.horizontal(|ui| {
        let choices = |ui: &mut Ui| ui.horizontal(|ui| choices(ui, theme, layers)).inner;
        let edit = ui.add_enabled_ui(is_own, choices).inner;
        ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
            if icon_button(ui, theme, Icon::Scan, "Separate padding", None, *separate).clicked() {
                *separate = !*separate;
            }
        });
        edit
    });
    row.inner
}

fn choices(ui: &mut Ui, theme: &Theme, layers: &Layers) -> Option<Edit> {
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
            let gap = layout.gap.length();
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
                layout.wrap = (!is_on).then_some(layout.gap.length());
            }));
        }
        let is_on = all(layers, |layout| layout.align.baseline);
        let name = "Align text baselines";
        if icon_button(ui, theme, Icon::Baseline, name, None, is_on).clicked() {
            edit = Some(change(layers, |layout| layout.align.baseline = !is_on));
        }
    }
    edit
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
    let is_auto = all(layers, |layout| layout.gap == Gap::Auto);
    let field = |ui: &mut Ui| {
        if is_auto {
            ui.centered_and_justified(|ui| ui.weak("Auto gap"));
            return None;
        }
        fixed_gap(ui, theme, layers)
    };
    let button = |ui: &mut Ui| {
        let icon = Icon::AlignHorizontalSpaceBetween;
        let button = icon_button(ui, theme, icon, "Spread evenly", None, is_auto);
        let gap = if is_auto { Gap::Fixed(0.0) } else { Gap::Auto };
        let spread = || change(layers, |layout| layout.gap = gap);
        button.clicked().then(spread)
    };
    let (field, button) = with_button(ui, field, button);
    button.or(field)
}

fn fixed_gap(ui: &mut Ui, theme: &Theme, layers: &Layers) -> Option<Edit> {
    let get = |layout: &AutoLayout| layout.gap.length();
    bindable(ui, theme, layers, &[BindTarget::Gap], "Gap", |ui| {
        number(ui, theme, layers, "Gap", get, |layout, gap| {
            layout.gap = Gap::Fixed(gap);
        })
    })
}

/// The columns and rows in the words of CSS, such as `120 1fr auto`.
fn tracks(ui: &mut Ui, theme: &Theme, layers: &Layers) -> Option<Edit> {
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
    let number = Number::new(label, 0.0..=MAX_LENGTH, "");
    let get = |node: &Node| node.layout.as_ref().map_or(0.0, &get);
    number.show(ui, theme, layers, get, |node, value| {
        changed(node, |layout| set(layout, value))
    })
}

fn all(layers: &Layers, test: impl Fn(&AutoLayout) -> bool) -> bool {
    layers.all(|node| node.layout.as_ref().is_some_and(&test))
}

fn change(layers: &Layers, change: impl Fn(&mut AutoLayout)) -> Edit {
    Edit::finished(layers.change(|node| changed(node, &change)))
}

fn changed(node: &Node, change: impl Fn(&mut AutoLayout)) -> Vec<Prop> {
    let mut layout = node.layout.clone();
    layout.as_mut().map(change);
    vec![Prop::Layout(layout)]
}
