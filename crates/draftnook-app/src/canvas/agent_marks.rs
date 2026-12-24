//! Shows which layers an agent has changed. A dashed line and a sign, so that nobody
//! confuses it with the selection, also without seeing colors.

use draftnook_doc::NodeId;
use draftnook_doc::kurbo::{Affine, Point, Rect as PageRect, Size};
use draftnook_editor::Editor;
use draftnook_ui::tokens::{Theme, radius, space};
use draftnook_ui::{Icon, fonts};
use eframe::egui::{Align2, Pos2, Rect, Shape, Stroke, Ui, Vec2, pos2, vec2};

use super::overlay::position;

const DASH: f32 = 5.0;
const GAP: f32 = 4.0;
/// More lines would only be confusing, so then there is one around all of them.
const MAX_MARKS: usize = 20;
/// The size label below the selection.
const LABEL_HEIGHT: f32 = 24.0;

pub fn show(ui: &Ui, theme: &Theme, editor: &Editor, layers: &[NodeId]) {
    // Only those on this page.
    let items = layers.iter().filter_map(|id| editor.scene().item(*id));
    let items: Vec<_> = items.collect();
    let bounds = |transform: Affine, size: Size| transform.transform_rect_bbox(size.to_rect());
    let all = items.iter().map(|item| bounds(item.transform, item.size));
    let Some(all) = all.reduce(|all, other| all.union(other)) else {
        return;
    };
    if items.len() <= MAX_MARKS {
        for item in &items {
            outline(
                ui,
                theme,
                corners(ui, editor, item.transform, item.size.to_rect()),
            );
        }
    } else {
        outline(ui, theme, corners(ui, editor, Affine::IDENTITY, all));
    }
    let [min, _, max, _] = corners(ui, editor, Affine::IDENTITY, all);
    let marked = Rect::from_min_max(min, max);
    let area = ui.max_rect();
    if !marked.intersects(area) {
        return;
    }
    let selected = editor
        .selection_box()
        .map(|selected| bounds(selected.transform, selected.size));
    let selected = selected.map(|selected| {
        let [min, _, max, _] = corners(ui, editor, Affine::IDENTITY, selected);
        Rect::from_min_max(min, max)
    });
    sign(ui, theme, area, marked, selected);
}

fn corners(ui: &Ui, editor: &Editor, transform: Affine, rect: PageRect) -> [Pos2; 4] {
    let PageRect { x0, y0, x1, y1 } = rect;
    [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
        .map(|corner| position(ui, editor, transform * Point::from(corner)))
}

fn outline(ui: &Ui, theme: &Theme, corners: [Pos2; 4]) {
    let stroke = Stroke::new(1.5, theme.canvas_selection);
    let area = ui.max_rect().expand(DASH);
    for index in 0..4 {
        // Without this, a large layer would have millions of dashes that nobody sees.
        if let Some(line) = visible_part(area, corners[index], corners[(index + 1) % 4]) {
            ui.painter()
                .extend(Shape::dashed_line(&line, stroke, DASH, GAP));
        }
    }
}

/// The part of a line inside of the area.
fn visible_part(area: Rect, start: Pos2, end: Pos2) -> Option<[Pos2; 2]> {
    let way = end - start;
    let (mut from, mut to) = (0.0_f32, 1.0_f32);
    for (start, way, min, max) in [
        (start.x, way.x, area.min.x, area.max.x),
        (start.y, way.y, area.min.y, area.max.y),
    ] {
        if way == 0.0 {
            if start < min || start > max {
                return None;
            }
            continue;
        }
        let ends = [(min - start) / way, (max - start) / way];
        from = from.max(ends[0].min(ends[1]));
        to = to.min(ends[0].max(ends[1]));
    }
    (from < to).then(|| [start + way * from, start + way * to])
}

/// Below the marked layers, or further below if the selection has its size label there.
fn sign(ui: &Ui, theme: &Theme, area: Rect, marked: Rect, selected: Option<Rect>) {
    let color = theme.canvas_on_selection;
    let font = fonts::semibold(fonts::size::LABEL);
    let text = "Changed by an agent".to_owned();
    let text = ui.painter().layout_no_wrap(text, font, color);
    let icon = fonts::size::BODY;
    let size = text.size() + vec2(icon + space::XS, 0.0) + 2.0 * vec2(space::S, space::XS);
    let rect = Rect::from_min_size(place(area, marked, selected, size), size);
    ui.painter()
        .rect_filled(rect, radius::CONTROL, theme.canvas_selection);
    let start = rect.left_center() + vec2(space::S, 0.0);
    ui.painter().text(
        start,
        Align2::LEFT_CENTER,
        char::from(Icon::Bot),
        fonts::icon_font(icon),
        color,
    );
    let place = pos2(start.x + icon + space::XS, rect.top() + space::XS);
    ui.painter().galley(place, text, color);
}

fn place(area: Rect, marked: Rect, selected: Option<Rect>, size: Vec2) -> Pos2 {
    let mut place = marked.left_bottom() + vec2(0.0, space::S);
    if let Some(selected) = selected {
        let label = Rect::from_center_size(
            selected.center_bottom() + vec2(0.0, space::S + LABEL_HEIGHT / 2.0),
            vec2(size.x, LABEL_HEIGHT),
        );
        if label.intersects(Rect::from_min_size(place, size)) {
            place.y = label.bottom() + space::XS;
        }
    }
    let last = (area.max - size - Vec2::splat(space::S)).max(area.min);
    place.clamp(area.min, last)
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: Rect = Rect {
        min: pos2(0.0, 0.0),
        max: pos2(100.0, 100.0),
    };

    #[test]
    fn only_the_visible_part_of_a_line_has_dashes() {
        let part = |start, end| visible_part(AREA, start, end);
        let inside = [pos2(10.0, 10.0), pos2(90.0, 20.0)];
        assert_eq!(part(inside[0], inside[1]), Some(inside));
        let long = part(pos2(-1e6, 50.0), pos2(1e6, 50.0)).unwrap();
        assert!((long[1].x - long[0].x - 100.0).abs() < 1.0);
        assert_eq!(part(pos2(-10.0, 120.0), pos2(200.0, 120.0)), None);
        assert_eq!(part(pos2(-30.0, 10.0), pos2(10.0, -30.0)), None);
    }

    #[test]
    fn the_sign_avoids_the_size_label_and_stays_visible() {
        let size = vec2(40.0, 20.0);
        let marked = Rect::from_min_max(pos2(10.0, 10.0), pos2(50.0, 30.0));
        let free = place(AREA, marked, None, size);
        assert_eq!(free, pos2(10.0, 38.0));
        assert!(place(AREA, marked, Some(marked), size).y > free.y + LABEL_HEIGHT);
        let large = Rect::from_min_max(pos2(-50.0, -50.0), pos2(500.0, 500.0));
        let sign = Rect::from_min_size(place(AREA, large, None, size), size);
        assert!(AREA.contains_rect(sign));
    }
}
