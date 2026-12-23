//! The right panel in dev mode: what somebody needs who builds the layer. A click on a row
//! copies its value.

use draftnook_doc::{
    BindTarget, Color, Direction, Document, Gap, Node, NodeKind, Sizing, StyleKind, TextContent,
    VariableId,
};
use draftnook_editor::{Editor, sizing_of};
use draftnook_ui::tokens::{height, radius, space};
use draftnook_ui::{Theme, ValueRow, fonts, icon, section, to_hex, value_row};
use eframe::egui::{
    Align2, Color32, Label, Pos2, Rect, RichText, Role, ScrollArea, Sense, Stroke, StrokeKind, Ui,
    WidgetInfo, vec2,
};

use crate::inspector::paints::rgba;
use crate::layer_tree;

const BOX_HEIGHT: f32 = 112.0;

pub fn show(ui: &mut Ui, theme: &Theme, editor: &Editor) {
    let document = editor.document();
    let [id] = *editor.selection() else {
        ui.weak("Select a layer to inspect it.");
        return;
    };
    // With the size that a group gets from its layers.
    let (Some(node), Some(size)) = (
        document.node(id),
        editor.scene().item(id).map(|item| item.size),
    ) else {
        return;
    };
    ui.horizontal(|ui| {
        let kind = icon(layer_tree::icon(document, id), fonts::size::ICON);
        ui.label(kind.color(theme.text_muted));
        let name = RichText::new(&node.name).font(fonts::semibold(fonts::size::TITLE));
        ui.add(Label::new(name).truncate());
    });
    ScrollArea::vertical().id_salt(id).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let mut rows = Rows {
            ui,
            theme,
            document,
            node,
        };
        let [width, height] = [size.width, size.height].map(number);
        rows.section("Box", |rows| {
            box_model(rows.ui, theme, node, &format!("{width} × {height}"));
            let position = node.transform.position;
            rows.row("X", &number(position.x), "");
            rows.row("Y", &number(position.y), "");
            let [wide, high] = sizing_of(node);
            rows.size("Width", &width, wide, BindTarget::Width);
            rows.size("Height", &height, high, BindTarget::Height);
            if node.transform.rotation != 0.0 {
                rows.row("Angle", &number(node.transform.rotation), "");
            }
            let radii = node.corner_radii;
            if radii.iter().any(|radius| *radius != radii[0]) {
                rows.row("Radii", &radii.map(number).join(" "), "");
            } else if radii[0] > 0.0 {
                rows.number("Radius", radii[0], BindTarget::TopLeftRadius);
            }
            if node.opacity < 1.0 {
                rows.number("Opacity", node.opacity * 100.0, BindTarget::Opacity);
            }
        });
        layout(&mut rows);
        if let NodeKind::Text(content) = &node.kind {
            typography(&mut rows, content);
        }
        colors(&mut rows);
    });
}

fn layout(rows: &mut Rows) {
    let Some(layout) = rows.node.auto_layout() else {
        return;
    };
    rows.section("Layout", |rows| {
        let direction = match layout.direction {
            _ if layout.grid.is_some() => "Grid",
            Direction::Row => "Row",
            Direction::Column => "Column",
        };
        rows.row("Direction", direction, "");
        match layout.gap {
            Gap::Fixed(gap) => rows.number("Gap", gap, BindTarget::Gap),
            Gap::Auto => rows.row("Gap", "Auto", ""),
        }
        let names = [
            "Padding top",
            "Padding right",
            "Padding bottom",
            "Padding left",
        ];
        let sides = names.into_iter().zip(layout.padding);
        for ((name, padding), target) in sides.zip(BindTarget::PADDING) {
            if padding > 0.0 {
                rows.number(name, padding, target);
            }
        }
    });
}

fn typography(rows: &mut Rows, content: &TextContent) {
    rows.section("Type", |rows| {
        let style = rows.node.styles.get(&StyleKind::Text);
        if let Some(style) = style.and_then(|id| rows.document.style(*id)) {
            rows.row("Style", &style.name, "");
        }
        rows.row("Font", &content.family, "");
        rows.number("Size", content.size, BindTarget::FontSize);
        rows.row("Weight", &content.weight.to_string(), "");
        let line_height = content.line_height.map_or("Auto".to_owned(), number);
        rows.row("Line height", &line_height, "");
        if content.letter_spacing != 0.0 {
            let spacing = format!("{}%", number(content.letter_spacing));
            rows.row("Letter spacing", &spacing, "");
        }
    });
    rows.section("Text", |rows| rows.row(&content.text, "", ""));
}

fn colors(rows: &mut Rows) {
    let fills = rows.node.fills.iter().filter(|fill| fill.visible);
    let fills: Vec<_> = fills.filter_map(|fill| fill.color()).collect();
    let mut colors = rows.node.colors();
    colors.retain(|color| !fills.contains(color));
    for (title, colors) in [("Fill", fills), ("Other colors", colors)] {
        if !colors.is_empty() {
            rows.section(title, |rows| {
                for color in colors {
                    rows.color(color);
                }
            });
        }
    }
}

struct Rows<'a> {
    ui: &'a mut Ui,
    theme: &'a Theme,
    document: &'a Document,
    node: &'a Node,
}

impl Rows<'_> {
    fn section(&mut self, title: &str, content: impl FnOnce(&mut Rows)) {
        let Self {
            ui,
            theme,
            document,
            node,
        } = self;
        section(ui, theme, title, None, |ui| {
            content(&mut Rows {
                ui,
                theme,
                document,
                node,
            });
        });
    }

    /// `more` stands before the value and is not copied.
    fn row(&mut self, name: &str, value: &str, more: &str) {
        let shown = match more {
            "" => value.to_owned(),
            more => format!("{more}  {value}"),
        };
        // A text alone is its own value.
        let copied = if value.is_empty() { name } else { value };
        self.copy_row(name, &shown, None, copied);
    }

    fn number(&mut self, name: &str, value: f64, target: BindTarget) {
        let variable = self.node.bindings.get(&target);
        let variable = variable.map_or("", |id| self.variable(*id)).to_owned();
        self.row(name, &number(value), &variable);
    }

    fn size(&mut self, name: &str, value: &str, sizing: Sizing, target: BindTarget) {
        let variable = self.node.bindings.get(&target);
        let more = match sizing {
            Sizing::Fixed => variable.map_or("", |id| self.variable(*id)),
            Sizing::Hug => "Hug",
            Sizing::Fill => "Fill",
        };
        let more = more.to_owned();
        self.row(name, value, &more);
    }

    fn color(&mut self, color: Color) {
        let hex = to_hex(rgba(color));
        let hex = match (color.alpha * 100.0).round() {
            100.0 => format!("#{hex}"),
            percent => format!("#{hex} {percent}%"),
        };
        let variable = color.variable.map_or("", |id| self.variable(id));
        let variable = variable.to_owned();
        self.copy_row(&hex, &variable, Some(color), &hex);
    }

    fn variable(&self, id: VariableId) -> &str {
        let variable = self.document.variable(id);
        variable.map_or("", |variable| &variable.name)
    }

    fn copy_row(&mut self, name: &str, value: &str, color: Option<Color>, copied: &str) {
        let row = ValueRow {
            name,
            color: color.map(rgba),
            value,
            selected: false,
        };
        // Two rows can have the same color.
        let id = self.ui.next_auto_id();
        let row = self.ui.push_id(id, |ui| value_row(ui, self.theme, &row));
        let row = row.inner.on_hover_text(format!("Copy {copied}"));
        if row.clicked() {
            self.ui.ctx().copy_text(copied.to_owned());
        }
    }
}

/// The size inside, and the padding around it.
fn box_model(ui: &mut Ui, theme: &Theme, node: &Node, size: &str) {
    let area = vec2(ui.available_width(), BOX_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(area, Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, size));
    let text = |at: Pos2, text: &str| {
        let font = fonts::regular(fonts::size::LABEL);
        let place = Align2::CENTER_CENTER;
        ui.painter().text(at, place, text, font, theme.text_primary);
    };
    let frame = |rect: Rect, color: Color32| {
        let stroke = Stroke::new(1.0, theme.border_strong);
        let place = StrokeKind::Inside;
        ui.painter()
            .rect(rect, radius::CONTROL, color, stroke, place);
    };
    let outside = rect.shrink2(vec2(0.0, space::S));
    frame(outside, theme.surface_field);
    let Some(layout) = node.auto_layout() else {
        text(outside.center(), size);
        return;
    };
    let inside = outside.shrink2(vec2(2.0 * space::XL, height::CONTROL));
    frame(inside, theme.surface_panel);
    text(inside.center(), size);
    let [top, right, bottom, left] = layout.padding.map(number);
    let middle = |a: Pos2, b: Pos2| a + (b - a) / 2.0;
    text(middle(outside.center_top(), inside.center_top()), &top);
    text(
        middle(outside.right_center(), inside.right_center()),
        &right,
    );
    text(
        middle(outside.center_bottom(), inside.center_bottom()),
        &bottom,
    );
    text(middle(outside.left_center(), inside.left_center()), &left);
}

/// At most two digits after the point.
fn number(value: f64) -> String {
    ((value * 100.0).round() / 100.0).to_string()
}
