//! Moving layers to other cells of a grid, and over several of them.

use draftnook_doc::kurbo::{Affine, Rect, Vec2};
use draftnook_doc::{GridPlacement, MAX_TRACKS, NodeId, Op, Parent, Prop, Sizing};
use draftnook_scene::GridPlaces;

use super::{Action, Gesture, Moving};
use crate::Editor;
use crate::resize::Handle;

/// How far below the last row a layer has to be dragged to reach a new one.
const NEW_ROW_DISTANCE: f64 = 12.0;

impl Editor {
    /// The columns, the rows and the cells of a grid. `None` for all other layers.
    pub fn grid_places(&self, id: NodeId) -> Option<GridPlaces> {
        draftnook_scene::grid_places(&self.document, &self.fonts, id)
    }

    /// The cells of a layer in a grid, also if it has no fixed place.
    pub fn cells(&self, id: NodeId) -> Option<GridPlacement> {
        let node = self.document.node(id)?;
        self.document.layout_around(node)?.grid.as_ref()?;
        let Parent::Node(grid) = node.parent else {
            return None;
        };
        let items = self.grid_places(grid)?.items;
        let item = items.into_iter().find(|(item, _)| *item == id);
        item.map(|(_, place)| place)
    }

    /// The cells under the dragged layers. The matrix leads from the grid to the page.
    pub fn drop_cells(&self) -> Vec<(Affine, Rect)> {
        let gesture = self.gesture.as_ref().filter(|gesture| gesture.moved);
        let Some((gesture, Action::Move(moving))) =
            gesture.map(|gesture| (gesture, &gesture.action))
        else {
            return vec![];
        };
        let Some((grid, cells)) = self.new_cells(gesture, moving) else {
            return vec![];
        };
        let frame = self.document.to_page(Parent::Node(grid));
        let Some(places) = self.grid_places(grid) else {
            return vec![];
        };
        let bottom = places.rows.last().map_or(0.0, |last| last.1);
        let areas = cells.into_iter().filter_map(|place| {
            places.area(place).or_else(|| {
                // The row does not exist yet, so a line shows where it will be.
                let first_row = GridPlacement { row: 0, ..place };
                let area = places.area(first_row)?;
                Some(Rect::new(area.x0, bottom, area.x1, bottom + 2.0))
            })
        });
        areas.map(|area| (frame, area)).collect()
    }

    /// The cells for each dragged layer, if the drag ends over a grid.
    pub(super) fn new_cells(
        &self,
        gesture: &Gesture,
        moving: &Moving,
    ) -> Option<(NodeId, Vec<GridPlacement>)> {
        let Parent::Node(grid) = self.insertion(gesture, moving)?.parent else {
            return None;
        };
        let places = self.grid_places(grid)?;
        let to_grid = self.document.to_page(Parent::Node(grid)).inverse();
        let cell = |screen| places.cell_at(to_grid * self.view.to_page(screen));
        let (now, start) = (cell(gesture.now), cell(gesture.start));
        let count = places.columns.len();
        let cells = moving.layers.iter().enumerate().map(|(index, id)| {
            let old = places.items.iter().find(|(item, _)| item == id);
            let place = if let Some((_, old)) = old {
                // It keeps its distance to the pointer.
                shifted(
                    *old,
                    count,
                    [(now.0, start.0), (now.1, start.1)].map(difference),
                )
            } else {
                let column = usize::from(now.0) + index;
                let own = self.document.node(*id).and_then(|node| node.grid);
                GridPlacement {
                    column: (column % count) as u16,
                    row: now.1 + (column / count) as u16,
                    column_span: own.map_or(1, |own| own.column_span),
                    row_span: own.map_or(1, |own| own.row_span),
                }
            };
            limited(place, count)
        });
        Some((grid, cells.collect()))
    }

    /// Adds the new cells to the operations of a drag.
    pub(super) fn with_cells(
        &self,
        gesture: &Gesture,
        moving: &Moving,
        mut ops: Vec<Op>,
    ) -> Vec<Op> {
        let Some((_, cells)) = self.new_cells(gesture, moving) else {
            return ops;
        };
        if gesture.modifiers.alt {
            let copies = ops.iter_mut().filter_map(|op| match op {
                Op::Insert { subtree, .. } => subtree.nodes.get_mut(&subtree.root),
                _ => None,
            });
            for (copy, place) in copies.zip(cells) {
                copy.grid = Some(place);
            }
            return ops;
        }
        for (id, place) in moving.layers.iter().zip(cells) {
            let prop = Prop::Grid(Some(place));
            ops.push(Op::Set { node: *id, prop });
        }
        ops
    }

    /// A layer that fills its cells is resized by covering more or fewer of them. Returns
    /// what is left of the handle for the size.
    pub(super) fn resize_cells(
        &self,
        gesture: &Gesture,
        handle: Handle,
        id: NodeId,
    ) -> Option<(Option<Handle>, Vec<Op>)> {
        let node = self.document.node(id)?;
        let old = self.cells(id)?;
        let Parent::Node(grid) = node.parent else {
            return None;
        };
        let is_filling = node.sizing.map(|sizing| sizing == Sizing::Fill);
        let (x, y) = (handle.x, handle.y);
        if !(is_filling[0] && x != 0 || is_filling[1] && y != 0) {
            return None;
        }
        let places = self.grid_places(grid)?;
        let to_grid = self.document.to_page(node.parent).inverse();
        let pointer = to_grid * self.view.to_page(gesture.now);
        let mut new = old;
        if is_filling[0] {
            let side = (old.column, old.column_span);
            (new.column, new.column_span) = covered(&places.columns, side, x, pointer.x);
        }
        if is_filling[1] {
            let side = (old.row, old.row_span);
            (new.row, new.row_span) = covered(&places.rows, side, y, pointer.y);
            let bottom = places.rows.last().map_or(0.0, |last| last.1);
            if y > 0 && pointer.y > bottom + NEW_ROW_DISTANCE {
                new.row_span += 1;
            }
        }
        let new = limited(new, places.columns.len());
        let prop = Prop::Grid(Some(new));
        let ops = match new == old {
            true => vec![],
            false => vec![Op::Set { node: id, prop }],
        };
        let rest = Handle {
            x: if is_filling[0] { 0 } else { x },
            y: if is_filling[1] { 0 } else { y },
        };
        let rest = ((rest.x, rest.y) != (0, 0)).then_some(rest);
        Some((rest, ops))
    }

    /// Moves layers with a fixed place by one cell. `None` if one has no such place.
    pub(super) fn nudge_cells(&self, distance: Vec2) -> Option<Vec<Op>> {
        let ids = self.top_selection();
        let ops = ids.into_iter().map(|id| {
            self.document.node(id)?.grid?;
            let old = self.cells(id)?;
            let Parent::Node(grid) = self.document.node(id)?.parent else {
                return None;
            };
            let columns = self.document.node(grid)?.auto_layout()?.grid.as_ref()?;
            let columns = columns.columns.len();
            let step = |distance: f64| {
                if distance == 0.0 {
                    0
                } else {
                    distance.signum() as i32
                }
            };
            let new = shifted(old, columns, [step(distance.x), step(distance.y)]);
            let prop = Prop::Grid(Some(limited(new, columns)));
            // At the edge, there is nothing to undo.
            Some((new != old).then_some(Op::Set { node: id, prop }))
        });
        let ops: Option<Vec<_>> = ops.collect();
        Some(ops?.into_iter().flatten().collect())
    }
}

fn difference((now, start): (u16, u16)) -> i32 {
    i32::from(now) - i32::from(start)
}

fn shifted(old: GridPlacement, columns: usize, [x, y]: [i32; 2]) -> GridPlacement {
    let last = (columns as i32 - i32::from(old.column_span)).max(0);
    GridPlacement {
        column: (i32::from(old.column) + x).clamp(0, last) as u16,
        row: (i32::from(old.row) + y).max(0) as u16,
        ..old
    }
}

fn limited(place: GridPlacement, columns: usize) -> GridPlacement {
    let rows = MAX_TRACKS as u16;
    let row = place.row.min(rows - 1);
    GridPlacement {
        row,
        row_span: place.row_span.min(rows - row),
        ..place.within(columns)
    }
}

/// The first cell and how many are covered after dragging one side, -1 for the start and 1
/// for the end. The side goes to the nearest edge.
fn covered(
    tracks: &[(f64, f64)],
    (start, count): (u16, u16),
    side: i8,
    pointer: f64,
) -> (u16, u16) {
    let end = start + count;
    let nearest = |edge: fn(&(f64, f64)) -> f64| {
        let distance = |(_, track): &(usize, &(f64, f64))| (edge(track) - pointer).abs();
        let tracks = tracks.iter().enumerate();
        let nearest = tracks.min_by(|a, b| distance(a).total_cmp(&distance(b)));
        nearest.map_or(0, |(index, _)| index as u16)
    };
    match side {
        -1 => {
            let start = nearest(|track| track.0).min(end - 1);
            (start, end - start)
        }
        1 => (start, nearest(|track| track.1).max(start) + 1 - start),
        _ => (start, count),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Command, Modifiers};
    use draftnook_doc::kurbo::Size;
    use draftnook_doc::{AutoLayout, Color, Direction, Document, Grid, Node, Track};

    /// Two columns of 100 and automatic rows, with three layers of 20 x 50 at (100, 100).
    fn example() -> (Editor, NodeId, [NodeId; 3]) {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let rect = Rect::new(100.0, 100.0, 300.0, 300.0);
        let mut frame = Node::frame(page, "Grid", rect);
        frame.layout = Some(AutoLayout {
            grid: Some(Grid {
                columns: vec![Track::Fixed(100.0); 2],
                ..Grid::new()
            }),
            ..AutoLayout::new(Direction::Row)
        });
        let frame = document.add_node(frame).unwrap();
        let ids = ["a", "b", "c"].map(|name| {
            let rect = Size::new(20.0, 50.0).to_rect();
            let node = Node::rectangle(Parent::Node(frame), name, rect, Color::hex(0));
            document.add_node(node).unwrap()
        });
        (Editor::new(document), frame, ids)
    }

    fn drag(editor: &mut Editor, from: (f64, f64), to: (f64, f64)) {
        editor.pointer_down(from.into(), Modifiers::NONE);
        editor.pointer_move(to.into(), Modifiers::NONE);
        editor.pointer_up();
    }

    fn cells(editor: &Editor, id: NodeId) -> (u16, u16, u16, u16) {
        let place = editor.cells(id).unwrap();
        let spans = (place.column_span, place.row_span);
        (place.column, place.row, spans.0, spans.1)
    }

    #[test]
    fn a_drag_ends_in_another_cell() {
        let (mut editor, _, [a, b, c]) = example();
        editor.selection = vec![a];
        drag(&mut editor, (110.0, 125.0), (210.0, 175.0));
        assert_eq!(cells(&editor, a), (1, 1, 1, 1));
        // The others fill the free cells.
        assert_eq!(cells(&editor, b), (0, 0, 1, 1));
        assert_eq!(cells(&editor, c), (1, 0, 1, 1));
        // Below everything, there is a new row.
        drag(&mut editor, (210.0, 175.0), (110.0, 280.0));
        assert_eq!(cells(&editor, a), (0, 2, 1, 1));
        for _ in 0..2 {
            editor.nudge(Vec2::new(1.0, 0.0));
            assert_eq!(cells(&editor, a), (1, 2, 1, 1));
        }
        for _ in 0..3 {
            editor.run(Command::Undo);
        }
        assert_eq!(cells(&editor, a), (0, 0, 1, 1));
    }

    #[test]
    fn a_filling_layer_is_resized_in_cells() {
        let (mut editor, _, [a, b, _]) = example();
        editor.selection = vec![a];
        let ops = editor.set_sizing(0, Sizing::Fill);
        editor.commit(ops);
        // The right side is at 200, and the bottom side still changes the height.
        drag(&mut editor, (199.0, 125.0), (280.0, 125.0));
        assert_eq!(cells(&editor, a), (0, 0, 2, 1));
        assert_eq!(cells(&editor, b), (0, 1, 1, 1));
        drag(&mut editor, (200.0, 149.0), (200.0, 169.0));
        let node = editor.document.node(a).unwrap();
        assert_eq!(node.size, Size::new(200.0, 70.0));
        assert_eq!(node.sizing[0], Sizing::Fill);
        assert_eq!(
            covered(&[(0.0, 9.0), (10.0, 19.0)], (0, 2), -1, 11.0),
            (1, 1)
        );
        assert_eq!(
            covered(&[(0.0, 9.0), (10.0, 19.0)], (1, 1), -1, 99.0),
            (1, 1)
        );
    }
}
