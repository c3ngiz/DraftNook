//! Changes the columns and rows of a selected grid, right beside it.

use draftnook_doc::Track;
use draftnook_doc::kurbo::Point;
use draftnook_editor::{Axis, Edit, Editor, SelectedGrid, TrackEdit};
use draftnook_ui::tokens::{Theme, radius, space};
use draftnook_ui::{Icon, fonts};
use eframe::egui::{
    Align2, CursorIcon, FontId, Pos2, Rect, Role, Sense, Ui, Vec2, WidgetInfo, vec2,
};

use crate::canvas::overlay::position;

/// Above the name of the frame.
const DISTANCE: f32 = 30.0;
const HEIGHT: f32 = 18.0;
/// Below this, a column has no room for its label.
const MIN_WIDTH: f32 = 28.0;
/// The part between two columns that changes their size.
const GRIP: Vec2 = Vec2::new(10.0, HEIGHT);

/// Returns the change of this frame. While the mouse drags, it is not final.
pub fn show(ui: &Ui, theme: &Theme, editor: &Editor) -> Option<Edit> {
    let grid = editor.selected_grid()?;
    let columns = side(ui, theme, editor, &grid, Axis::Columns);
    columns.or_else(|| side(ui, theme, editor, &grid, Axis::Rows))
}

fn side(ui: &Ui, theme: &Theme, editor: &Editor, grid: &SelectedGrid, axis: Axis) -> Option<Edit> {
    let tracks = match axis {
        Axis::Columns => &grid.places.columns,
        Axis::Rows => &grid.places.rows,
    };
    // Along the edge of the frame, and also right for a turned one.
    let on_edge = |at: f64| {
        let point = match axis {
            Axis::Columns => Point::new(at, 0.0),
            Axis::Rows => Point::new(0.0, at),
        };
        position(ui, editor, grid.transform * point)
    };
    let along = (on_edge(1.0) - on_edge(0.0)).normalized();
    let outside = match axis {
        Axis::Columns => along.rot90(),
        Axis::Rows => -along.rot90(),
    };
    let place = |at| on_edge(at) + outside * DISTANCE;
    let edit = |index, edit, done| {
        let ops = editor.edit_track(grid.id, axis, index, edit);
        Some(Edit { ops, done })
    };
    let one = match axis {
        Axis::Columns => "column",
        Axis::Rows => "row",
    };
    let mut result = None;
    for (index, (start, end)) in tracks.iter().copied().enumerate() {
        let id = ui.scope_id().with((one, index));
        let width = (on_edge(end) - on_edge(start)).length();
        if width >= MIN_WIDTH {
            let track = editor.track(grid.id, axis, index).unwrap_or(Track::Hug);
            let name = format!("Remove {one} {}", index + 1);
            let center = place(f64::midpoint(start, end));
            if tag(ui, theme, id, center, &track.to_string(), &name) {
                result = edit(index, TrackEdit::Remove, true);
            }
        }
        let rect = Rect::from_center_size(place(end), GRIP);
        let grip = ui.interact(rect, id.with("size"), Sense::DRAG);
        let color = match grip.hovered() || grip.dragged() {
            true => theme.canvas_text,
            false => theme.canvas_selection,
        };
        let across = outside * HEIGHT / 2.0;
        let line = [rect.center() - across, rect.center() + across];
        ui.painter().line_segment(line, (2.0, color));
        // The document is the one from before the drag, so the whole distance counts.
        if let Some(distance) = grip.total_drag_delta().filter(|_| grip.dragged())
            && let Some(old) = saved_size(editor, grid, axis, index)
        {
            let distance = f64::from(distance.dot(along)) / editor.view.zoom();
            let size = (old + distance).max(0.0).round();
            result = edit(index, TrackEdit::Resize(size), false);
        } else if grip.drag_stopped()
            && let Some((start, end)) = tracks.get(index)
            // A click without a movement changes nothing.
            && saved_size(editor, grid, axis, index) != Some(end - start)
        {
            result = edit(index, TrackEdit::Resize(end - start), true);
        }
        grip.on_hover_cursor(match axis {
            Axis::Columns => CursorIcon::ResizeHorizontal,
            Axis::Rows => CursorIcon::ResizeVertical,
        });
    }
    let end = tracks.last().map_or(0.0, |last| last.1);
    let center = place(end) + along * (space::L + HEIGHT / 2.0);
    let id = ui.scope_id().with((one, "add"));
    if tag(ui, theme, id, center, "", &format!("Add {one}")) {
        result = edit(0, TrackEdit::Add, true);
    }
    result
}

/// The size before a drag, when the document still has all of its tracks.
fn saved_size(editor: &Editor, grid: &SelectedGrid, axis: Axis, index: usize) -> Option<f64> {
    let places = editor.grid_places(grid.id)?;
    let tracks = match axis {
        Axis::Columns => places.columns,
        Axis::Rows => places.rows,
    };
    tracks.get(index).map(|(start, end)| end - start)
}

/// A small button. Without a text it adds something, and with one, it shows a cross while
/// the pointer is over it. Returns whether it was clicked.
fn tag(ui: &Ui, theme: &Theme, id: eframe::egui::Id, center: Pos2, text: &str, name: &str) -> bool {
    let font = fonts::regular(fonts::size::LABEL);
    let galley =
        ui.painter()
            .layout_no_wrap(text.to_owned(), font.clone(), theme.canvas_on_selection);
    let size = vec2((galley.size().x + 2.0 * space::XS).max(HEIGHT), HEIGHT);
    let rect = Rect::from_center_size(center, size);
    // Without the drag, the canvas below would start a gesture.
    let response = ui.interact(rect, id, Sense::CLICK | Sense::DRAG);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
    let fill = match response.hovered() {
        true => theme.canvas_text,
        false => theme.canvas_selection,
    };
    ui.painter().rect_filled(rect, radius::CONTROL, fill);
    let icon = match text {
        "" => Some(Icon::Plus),
        _ if response.hovered() => Some(Icon::X),
        _ => None,
    };
    let (text, font): (_, FontId) = match icon {
        Some(icon) => (
            char::from(icon).to_string(),
            fonts::icon_font(fonts::size::LABEL),
        ),
        None => (text.to_owned(), font),
    };
    ui.painter().text(
        center,
        Align2::CENTER_CENTER,
        text,
        font,
        theme.canvas_on_selection,
    );
    let clicked = response.clicked();
    response.on_hover_text(name);
    clicked
}
