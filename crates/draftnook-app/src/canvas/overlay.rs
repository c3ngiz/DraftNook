//! Lines and labels on top of the canvas. They keep their size at every zoom level.

use draftnook_doc::kurbo::{
    self, Affine, BezPath, Line, PathEl, Point, Rect as PageRect, Shape as _, Size,
};
use draftnook_doc::{Color, GuideKind, NodeId};
use draftnook_editor::{Editor, GradientHandles, Modifiers, SelectionBox, ShownPath};
use draftnook_ui::tokens::{Theme, radius, space};
use draftnook_ui::{Icon, fonts};
use eframe::egui::{
    Align2, Color32, CornerRadius, CursorIcon, Pos2, Rect, Shape, Stroke, StrokeKind, Ui, Vec2,
    pos2, vec2,
};

const HANDLE_SIZE: f32 = 8.0;
const PIXEL_GRID_ZOOM: f64 = 8.0;

/// `pointer` is where the pointer is while it is over the canvas.
pub fn show(ui: &Ui, theme: &Theme, editor: &Editor, pointer: Option<Point>) {
    let mut theme = theme.clone();
    let mut selected_ids = editor.selection().iter();
    if !editor.selection().is_empty() && selected_ids.all(|id| editor.is_component(*id)) {
        theme.canvas_selection = theme.canvas_component;
    }
    let theme = &theme;
    pixel_grid(ui, theme, editor);
    layout_guides(ui, theme, editor);
    if let Some(area) = editor.marquee() {
        let corners = [(area.x0, area.y0), (area.x1, area.y1)];
        let [min, max] = corners.map(|corner| position(ui, editor, corner.into()));
        let color = theme.canvas_selection;
        ui.painter().rect(
            Rect::from_min_max(min, max),
            CornerRadius::ZERO,
            color.gamma_multiply(0.1),
            Stroke::new(1.0, color),
            StrokeKind::Inside,
        );
        if let Some(path) = editor.edited_path() {
            return edited_path(ui, theme, editor, &path);
        }
        return selected(ui, theme, editor);
    }
    let measures = editor.is_dev_mode() || ui.input(|input| input.modifiers.alt);
    if let Some(pointer) = pointer.filter(|_| measures) {
        for distance in editor.distances(pointer) {
            measure(ui, theme, editor, distance);
        }
    }
    let snap = editor.guides();
    for line in &snap.guides {
        guide(ui, theme, editor, *line);
    }
    for gap in &snap.gaps {
        measure(ui, theme, editor, *gap);
    }
    if let Some(frame) = editor.drop_target() {
        outline(ui, theme, editor, frame.transform, frame.size, 3.0);
    }
    for (transform, area) in editor.drop_cells() {
        let transform = transform * Affine::translate(area.origin().to_vec2());
        outline(ui, theme, editor, transform, area.size(), 3.0);
    }
    if let Some(line) = editor.insertion_line() {
        let ends = [line.p0, line.p1].map(|end| position(ui, editor, end));
        let stroke = Stroke::new(3.0, theme.canvas_selection);
        ui.painter().line_segment(ends, stroke);
    }
    if let Some(drawing) = editor.drawing(pointer, modifiers(ui)) {
        let stroke = match editor.ink() {
            Some(ink) => Stroke::new((ink.width * editor.view.zoom()) as f32, color32(ink.color)),
            None => Stroke::new(1.0, theme.canvas_selection),
        };
        curve(ui, editor, &drawing.line, stroke);
        for line in &drawing.snap.guides {
            guide(ui, theme, editor, *line);
        }
        if let Some(last) = drawing.anchors.last() {
            for handle in [last.before, last.after] {
                curve_handle(ui, theme, editor, last.point, last.point + handle);
            }
        }
        for anchor in &drawing.anchors {
            point(ui, theme, editor, anchor.point, false);
        }
    }
    if let Some(path) = editor.edited_path() {
        return edited_path(ui, theme, editor, &path);
    }
    selected(ui, theme, editor);
    connections(ui, theme, editor);
    for shown in pointer.into_iter().flat_map(|pointer| editor.dots(pointer)) {
        dot(ui, theme, editor, shown.at, shown.is_active);
    }
    let Some(area) = editor.selection_box().filter(|_| !editor.is_typing()) else {
        return;
    };
    if editor.selection().len() > 1 {
        outline(ui, theme, editor, area.transform, area.size, 1.0);
    }
    if !editor.is_dragging() && !area.is_locked && !editor.is_dev_mode() {
        handles(ui, theme, editor, &area);
    }
    if let Some(ends) = editor.connector_ends() {
        for end in ends {
            dot(ui, theme, editor, end, false);
        }
    } else if editor.shown_angle().is_none() {
        size_label(ui, theme, editor, &area);
    }
    if let Some(handles) = editor.gradient_handles() {
        gradient(ui, theme, &handles);
    } else if let Some(line) = editor.blur_ends() {
        // Like a gradient without colors.
        let handles = GradientHandles {
            line,
            width: None,
            stops: vec![],
            selected: 0,
        };
        gradient(ui, theme, &handles);
    }
    if let Some(crop) = editor.crop() {
        let origin = crop.area.origin().to_vec2();
        let transform = crop.transform * Affine::translate(origin);
        let size = crop.area.size();
        outline(ui, theme, editor, transform, size, 1.0);
        for (x, y) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
            let corner = Point::new(x * size.width, y * size.height);
            let center = position(ui, editor, transform * corner);
            let (fill, line) = (theme.canvas_handle, theme.canvas_selection);
            let stroke = Stroke::new(1.0, line);
            ui.painter().circle(center, HANDLE_SIZE / 2.0, fill, stroke);
        }
    }
}

/// The line of a path and its points. The selected ones are filled.
fn edited_path(ui: &Ui, theme: &Theme, editor: &Editor, path: &ShownPath) {
    let stroke = Stroke::new(1.0, theme.canvas_selection);
    curve(ui, editor, &path.line(), stroke);
    for (_, _, from, to) in path.handles() {
        curve_handle(ui, theme, editor, from, to);
    }
    for (index, at) in path.points() {
        point(ui, theme, editor, at, path.selected.contains(&index));
    }
}

/// The line from a point of a path to one of its handles.
fn curve_handle(ui: &Ui, theme: &Theme, editor: &Editor, from: Point, to: Point) {
    if from == to {
        return;
    }
    let stroke = Stroke::new(1.0, theme.canvas_selection);
    let ends = [from, to].map(|end| position(ui, editor, end));
    ui.painter().line_segment(ends, stroke);
    let square = Rect::from_center_size(ends[1], Vec2::splat(HANDLE_SIZE - 2.0));
    let (fill, side) = (theme.canvas_handle, StrokeKind::Middle);
    ui.painter()
        .rect(square, CornerRadius::ZERO, fill, stroke, side);
}

fn point(ui: &Ui, theme: &Theme, editor: &Editor, at: Point, is_selected: bool) {
    let stroke = Stroke::new(1.0, theme.canvas_selection);
    let fill = match is_selected {
        true => theme.canvas_selection,
        false => theme.canvas_handle,
    };
    let center = position(ui, editor, at);
    ui.painter().circle(center, HANDLE_SIZE / 2.0, fill, stroke);
}

/// Where the layers lead in a prototype.
fn connections(ui: &Ui, theme: &Theme, editor: &Editor) {
    let color = theme.canvas_selection;
    let stroke = Stroke::new(2.0, color);
    let mut lines: Vec<_> = editor
        .connections()
        .iter()
        .map(|shown| shown.line)
        .collect();
    if let Some(dragged) = editor.dragged_connection() {
        lines.push(dragged.line);
        if let Some(item) = dragged.target.and_then(|id| editor.scene().item(id)) {
            outline(ui, theme, editor, item.transform, item.size, 3.0);
        }
    }
    for line in lines {
        curve(ui, editor, &line.to_path(0.1), stroke);
        let tip = position(ui, editor, line.p3);
        // Lines always arrive at a right angle, so this has a length.
        let back = (position(ui, editor, line.p2) - tip).normalized() * HANDLE_SIZE;
        let side = back.rot90() / 2.0;
        let corners = vec![tip, tip + back + side, tip + back - side];
        ui.painter()
            .add(Shape::convex_polygon(corners, color, Stroke::NONE));
    }
    if let Some(at) = editor.connect_handle().filter(|_| !editor.is_dragging()) {
        let at = ui.max_rect().min + vec2(at.x as f32, at.y as f32);
        let line = Stroke::new(1.0, theme.canvas_handle);
        ui.painter().circle(at, HANDLE_SIZE * 0.75, color, line);
    }
}

fn curve(ui: &Ui, editor: &Editor, path: &BezPath, stroke: Stroke) {
    let mut line: Vec<Pos2> = vec![];
    // A quarter of a pixel on the screen is too little to see.
    let tolerance = 0.25 / editor.view.zoom();
    let mut add = |element| match element {
        PathEl::MoveTo(point) => {
            let done = std::mem::replace(&mut line, vec![position(ui, editor, point)]);
            ui.painter().line(done, stroke);
        }
        PathEl::LineTo(point) => line.push(position(ui, editor, point)),
        PathEl::ClosePath => line.extend(line.first().copied()),
        // Flattening leaves only lines.
        PathEl::QuadTo(..) | PathEl::CurveTo(..) => {}
    };
    kurbo::flatten(path, tolerance, &mut add);
    ui.painter().line(line, stroke);
}

/// Lines between the pixels, once they are large enough to see them.
fn pixel_grid(ui: &Ui, theme: &Theme, editor: &Editor) {
    if editor.view.zoom() < PIXEL_GRID_ZOOM {
        return;
    }
    let area = ui.max_rect();
    let start = editor.view.to_page(Point::ZERO).ceil();
    let end = area.size();
    let end = Point::new(end.x.into(), end.y.into());
    let end = editor.view.to_page(end);
    let stroke = Stroke::new(1.0, theme.canvas_text.gamma_multiply(0.15));
    for x in start.x as i64..=end.x as i64 {
        let x = position(ui, editor, Point::new(x as f64, 0.0)).x;
        ui.painter().vline(x, area.y_range(), stroke);
    }
    for y in start.y as i64..=end.y as i64 {
        let y = position(ui, editor, Point::new(0.0, y as f64)).y;
        ui.painter().hline(area.x_range(), y, stroke);
    }
}

/// Columns and rows are areas, and a grid has lines.
fn layout_guides(ui: &Ui, theme: &Theme, editor: &Editor) {
    let color = theme.canvas_guide.gamma_multiply(0.1);
    for (item, guide) in editor.guided_frames() {
        let Size { width, height } = item.size;
        let place = |x, y| position(ui, editor, item.transform * Point::new(x, y));
        let area = |x: (f64, f64), y: (f64, f64)| {
            let corners = [(x.0, y.0), (x.1, y.0), (x.1, y.1), (x.0, y.1)];
            let corners = corners.map(|(x, y)| place(x, y)).to_vec();
            ui.painter()
                .add(Shape::convex_polygon(corners, color, Stroke::NONE));
        };
        match guide.kind {
            GuideKind::Columns(tracks) => {
                let spans = tracks.spans(width).into_iter();
                spans.for_each(|span| area(span, (0.0, height)));
            }
            GuideKind::Rows(tracks) => {
                let spans = tracks.spans(height).into_iter();
                spans.for_each(|span| area((0.0, width), span));
            }
            // Closer lines would only be an area.
            GuideKind::Grid(step) if step * editor.view.zoom() < 4.0 => {}
            GuideKind::Grid(_) => {
                let stroke = Stroke::new(1.0, theme.canvas_guide.gamma_multiply(0.25));
                let [x, y] = guide.lines(item.size);
                for x in x {
                    let line = [place(x, 0.0), place(x, height)];
                    ui.painter().line_segment(line, stroke);
                }
                for y in y {
                    let line = [place(0.0, y), place(width, y)];
                    ui.painter().line_segment(line, stroke);
                }
            }
        }
    }
}

fn gradient(ui: &Ui, theme: &Theme, handles: &GradientHandles) {
    let place = |point: Point| ui.max_rect().min + vec2(point.x as f32, point.y as f32);
    let (start, end) = (place(handles.line.p0), place(handles.line.p1));
    let width = handles.width.map(place);
    let painter = ui.painter();
    // A dark line below a light one is visible on every color.
    let (dark, light) = (theme.surface_app, theme.text_primary);
    for (width_of_line, color) in [(3.0, dark), (1.0, light)] {
        let stroke = Stroke::new(width_of_line, color);
        painter.line_segment([start, end], stroke);
        if let Some(width) = width {
            painter.line_segment([start, width], stroke);
        }
    }
    for point in [Some(start), Some(end), width].into_iter().flatten() {
        painter.circle(point, HANDLE_SIZE / 2.0, light, Stroke::new(1.0, dark));
    }
    for (index, (point, color)) in handles.stops.iter().enumerate() {
        let rect = Rect::from_center_size(place(*point), Vec2::splat(1.5 * HANDLE_SIZE));
        let ring = match index == handles.selected {
            true => Stroke::new(3.0, theme.canvas_selection),
            false => Stroke::new(2.0, light),
        };
        let fill = color32(color.with_alpha(1.0));
        painter.rect(rect, CornerRadius::same(2), fill, ring, StrokeKind::Outside);
    }
}

/// Where a connector ends or could end.
fn dot(ui: &Ui, theme: &Theme, editor: &Editor, at: Point, is_active: bool) {
    let line = theme.canvas_selection;
    let (size, fill) = match is_active {
        true => (1.5 * HANDLE_SIZE, line),
        false => (HANDLE_SIZE, theme.canvas_handle),
    };
    let center = position(ui, editor, at);
    let stroke = Stroke::new(1.0, line);
    ui.painter().circle(center, size / 2.0, fill, stroke);
}

/// An outline around every selected layer.
fn selected(ui: &Ui, theme: &Theme, editor: &Editor) {
    for item in editor.selected_items() {
        let node = editor.document().node(item.node);
        if node.is_some_and(|node| node.connector().is_some()) {
            let line = item.transform * &item.path;
            curve(ui, editor, &line, Stroke::new(1.0, theme.canvas_selection));
        } else {
            outline(ui, theme, editor, item.transform, item.size, 1.0);
        }
    }
}

/// Layers that an agent has just changed.
pub fn highlight(ui: &Ui, theme: &Theme, editor: &Editor, layers: &[NodeId]) {
    for item in layers.iter().filter_map(|id| editor.scene().item(*id)) {
        outline(ui, theme, editor, item.transform, item.size, 3.0);
    }
}

/// Our colors are independent of the user interface library.
pub fn color32(color: Color) -> Color32 {
    let part = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color32::from_rgba_unmultiplied(
        part(color.red),
        part(color.green),
        part(color.blue),
        part(color.alpha),
    )
}

/// The reverse of `color32`.
pub fn color(color: Color32) -> Color {
    let [red, green, blue, alpha] = color
        .to_srgba_unmultiplied()
        .map(|part| f32::from(part) / 255.0);
    Color {
        red,
        green,
        blue,
        alpha,
        variable: None,
    }
}

pub fn modifiers(ui: &Ui) -> Modifiers {
    ui.input(|input| Modifiers {
        shift: input.modifiers.shift,
        alt: input.modifiers.alt,
        ctrl: input.modifiers.ctrl,
    })
}

/// The editor counts from the top left corner of the canvas.
pub fn canvas_point(ui: &Ui, pointer: Pos2) -> Point {
    let point = pointer - ui.max_rect().min;
    Point::new(point.x.into(), point.y.into())
}

/// Converts a point of the page into a point of the window.
pub fn position(ui: &Ui, editor: &Editor, page: Point) -> Pos2 {
    let point = editor.view.to_screen(page);
    ui.max_rect().min + vec2(point.x as f32, point.y as f32)
}

fn outline(ui: &Ui, theme: &Theme, editor: &Editor, transform: Affine, size: Size, width: f32) {
    let PageRect { x0, y0, x1, y1 } = size.to_rect();
    let corners = [(x0, y0), (x1, y0), (x1, y1), (x0, y1), (x0, y0)]
        .map(|corner| position(ui, editor, transform * Point::from(corner)));
    let stroke = Stroke::new(width, theme.canvas_selection);
    ui.painter().line(corners.to_vec(), stroke);
}

fn handles(ui: &Ui, theme: &Theme, editor: &Editor, area: &SelectionBox) {
    let steps = [0.0, 0.5, 1.0];
    for (x, y) in steps.into_iter().flat_map(|x| steps.map(|y| (x, y))) {
        let is_end = y == 0.0 && x != 0.5;
        if (x, y) == (0.5, 0.5) || (area.is_line && !is_end) {
            continue;
        }
        let place = Point::new(x * area.size.width, y * area.size.height);
        let center = position(ui, editor, area.transform * place);
        ui.painter().rect(
            Rect::from_center_size(center, Vec2::splat(HANDLE_SIZE)),
            CornerRadius::ZERO,
            theme.canvas_handle,
            Stroke::new(1.0, theme.canvas_selection),
            StrokeKind::Inside,
        );
    }
}

fn guide(ui: &Ui, theme: &Theme, editor: &Editor, line: Line) -> [Pos2; 2] {
    let ends = [line.p0, line.p1].map(|end| position(ui, editor, end));
    let stroke = Stroke::new(1.0, theme.canvas_guide);
    ui.painter().line_segment(ends, stroke);
    ends
}

/// A line with its length beside it, either horizontal or vertical.
fn measure(ui: &Ui, theme: &Theme, editor: &Editor, line: Line) {
    let ends = guide(ui, theme, editor, line);
    let is_horizontal = line.p0.y == line.p1.y;
    let (cap, beside) = match is_horizontal {
        true => (vec2(0.0, 3.0), Align2::CENTER_TOP),
        false => (vec2(3.0, 0.0), Align2::LEFT_CENTER),
    };
    let stroke = Stroke::new(1.0, theme.canvas_guide);
    for end in ends {
        ui.painter().line_segment([end - cap, end + cap], stroke);
    }
    let place = ends[0].lerp(ends[1], 0.5) + cap * 2.0;
    let text = number(line.length());
    label(ui, theme, &text, place, beside, theme.canvas_guide);
}

fn size_label(ui: &Ui, theme: &Theme, editor: &Editor, area: &SelectionBox) {
    let mut text = number(area.size.width);
    if !area.is_line {
        text = format!("{text} × {}", number(area.size.height));
    }
    let bounds = area.transform.transform_rect_bbox(area.size.to_rect());
    let below = position(ui, editor, Point::new(bounds.center().x, bounds.y1));
    let place = below + vec2(0.0, space::S);
    label(
        ui,
        theme,
        &text,
        place,
        Align2::CENTER_TOP,
        theme.canvas_selection,
    );
}

/// Text on a background of this color. `align` says which part of it is at `place`.
fn label(ui: &Ui, theme: &Theme, text: &str, place: Pos2, align: Align2, color: Color32) {
    let text_color = match color == theme.canvas_guide {
        true => theme.canvas_handle,
        false => theme.canvas_on_selection,
    };
    let font = fonts::semibold(fonts::size::LABEL);
    let text = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font, text_color);
    let rect = align.anchor_size(place, text.size() + 2.0 * vec2(space::XS, space::XXS));
    ui.painter().rect_filled(rect, radius::CONTROL, color);
    let place = pos2(rect.left() + space::XS, rect.top() + space::XXS);
    ui.painter().galley(place, text, text_color);
}

/// At most two digits after the point, and none if they are zero.
pub fn number(value: f64) -> String {
    ((value * 100.0).round() / 100.0).to_string()
}

/// Windows has no pointer for turning. `at` is where the pointer is, and `angle` is shown
/// beside it.
pub fn turning_pointer(ui: &Ui, theme: &Theme, at: Pos2, angle: Option<f64>) {
    ui.ctx().set_cursor_icon(CursorIcon::None);
    let line = Stroke::new(1.0, theme.canvas_selection);
    let radius = fonts::size::ICON * 0.75;
    ui.painter().circle(at, radius, theme.canvas_handle, line);
    let icon = char::from(Icon::RotateCw).to_string();
    let font = fonts::icon_font(fonts::size::ICON);
    let color = theme.canvas_text;
    ui.painter()
        .text(at, Align2::CENTER_CENTER, icon, font, color);
    if let Some(angle) = angle {
        let text = format!("{}°", number(angle));
        let place = at + vec2(radius + space::XS, 0.0);
        label(
            ui,
            theme,
            &text,
            place,
            Align2::LEFT_CENTER,
            theme.canvas_selection,
        );
    }
}
