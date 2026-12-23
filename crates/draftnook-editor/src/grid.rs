//! Changing the columns and rows of a grid.

use draftnook_doc::kurbo::Affine;
use draftnook_doc::{GridPlacement, MAX_TRACKS, NodeId, Op, Parent, Prop, Track};
use draftnook_scene::GridPlaces;

use crate::{Editor, Tool};

/// The height of a new row if there is no other one yet.
const NEW_ROW: f64 = 64.0;

/// The grid that shows its columns and rows on the canvas.
pub struct SelectedGrid {
    pub id: NodeId,
    /// Leads from the grid to the page.
    pub transform: Affine,
    pub places: GridPlaces,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    Columns,
    Rows,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TrackEdit {
    /// The new size is fixed.
    Resize(f64),
    Remove,
    /// Another one after the last.
    Add,
}

impl Editor {
    /// Only while nothing else happens on the canvas.
    pub fn selected_grid(&self) -> Option<SelectedGrid> {
        let [id] = self.selection[..] else {
            return None;
        };
        let is_busy =
            self.tool != Tool::Move || self.dev_mode || self.is_dragging() || self.is_typing();
        if is_busy || self.document.origin(id).is_some() || self.document.node(id)?.locked {
            return None;
        }
        let document = self.shown();
        Some(SelectedGrid {
            id,
            transform: document.to_page(Parent::Node(id)),
            places: draftnook_scene::grid_places(document, &self.fonts, id)?,
        })
    }

    /// The size setting of a column or row. Rows that only exist because of their content
    /// have none.
    pub fn track(&self, id: NodeId, axis: Axis, index: usize) -> Option<Track> {
        let grid = self.shown().node(id)?.auto_layout()?.grid.as_ref()?;
        let tracks = match axis {
            Axis::Columns => &grid.columns,
            Axis::Rows => &grid.rows,
        };
        tracks.get(index).copied()
    }

    /// The operations for a change of the track with this index.
    pub fn edit_track(&self, id: NodeId, axis: Axis, index: usize, edit: TrackEdit) -> Vec<Op> {
        self.track_ops(id, axis, index, edit).unwrap_or_default()
    }

    fn track_ops(&self, id: NodeId, axis: Axis, index: usize, edit: TrackEdit) -> Option<Vec<Op>> {
        let frame = self.document.node(id)?;
        let mut layout = frame.layout.clone()?;
        let grid = layout.grid.as_mut()?;
        let shown = self.grid_places(id)?;
        let tracks = match axis {
            Axis::Columns => &mut grid.columns,
            Axis::Rows => &mut grid.rows,
        };
        let mut ops = vec![];
        match edit {
            TrackEdit::Resize(size) => {
                fill_up(tracks, index + 1);
                tracks[index] = Track::Fixed(size.max(0.0));
            }
            TrackEdit::Add => {
                let last = tracks.last().copied();
                if axis == Axis::Rows {
                    fill_up(tracks, shown.rows.len());
                }
                tracks.push(last.unwrap_or(Track::Fixed(NEW_ROW)));
            }
            TrackEdit::Remove => {
                if index < tracks.len() {
                    tracks.remove(index);
                }
                for child in &frame.children {
                    let Some(old) = self.document.node(*child).and_then(|node| node.grid) else {
                        continue;
                    };
                    let new = without(old, axis, index as u16);
                    if new != old {
                        let prop = Prop::Grid(Some(new));
                        ops.push(Op::Set { node: *child, prop });
                    }
                }
            }
        }
        if grid.columns.is_empty() || grid.columns.len().max(grid.rows.len()) > MAX_TRACKS {
            return None;
        }
        let prop = Prop::Layout(Some(layout));
        ops.push(Op::Set { node: id, prop });
        Some(ops)
    }
}

/// Rows without a setting get one that looks the same.
fn fill_up(tracks: &mut Vec<Track>, count: usize) {
    let count = count.max(tracks.len());
    tracks.resize(count, Track::Hug);
}

/// The cells of a layer after this column or row is gone.
fn without(mut place: GridPlacement, axis: Axis, removed: u16) -> GridPlacement {
    let (start, span) = match axis {
        Axis::Columns => (&mut place.column, &mut place.column_span),
        Axis::Rows => (&mut place.row, &mut place.row_span),
    };
    if *start > removed {
        *start -= 1;
    } else if removed < *start + *span && *span > 1 {
        *span -= 1;
    }
    place
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Command;
    use draftnook_doc::kurbo::Rect;
    use draftnook_doc::{AutoLayout, Color, Direction, Document, Grid, Node};

    #[test]
    fn removing_a_column_moves_its_layers_and_can_be_undone() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let mut frame = Node::frame(page, "Grid", Rect::new(0.0, 0.0, 300.0, 100.0));
        frame.layout = Some(AutoLayout {
            grid: Some(Grid {
                columns: vec![Track::Fixed(100.0); 3],
                ..Grid::new()
            }),
            ..AutoLayout::new(Direction::Row)
        });
        let frame = document.add_node(frame).unwrap();
        let ids = [(0, 3), (1, 1), (2, 1)].map(|(column, column_span)| {
            let rect = Rect::new(0.0, 0.0, 20.0, 20.0);
            let mut node = Node::rectangle(Parent::Node(frame), "Item", rect, Color::hex(0));
            node.grid = Some(GridPlacement {
                column,
                row: 0,
                column_span,
                row_span: 1,
            });
            document.add_node(node).unwrap()
        });
        let mut editor = Editor::new(document);
        editor.selection = vec![frame];
        let before = editor.document.clone();
        let cells = |editor: &Editor| {
            ids.map(|id| {
                let place = editor.cells(id).unwrap();
                (place.column, place.column_span)
            })
        };
        editor.commit(editor.edit_track(frame, Axis::Columns, 1, TrackEdit::Remove));
        assert_eq!(cells(&editor), [(0, 2), (1, 1), (1, 1)]);
        assert_eq!(editor.selected_grid().unwrap().places.columns.len(), 2);
        editor.run(Command::Undo);
        assert_eq!(editor.document, before);

        // The only row has no setting yet.
        editor.commit(editor.edit_track(frame, Axis::Rows, 0, TrackEdit::Add));
        editor.commit(editor.edit_track(frame, Axis::Rows, 0, TrackEdit::Resize(30.0)));
        let rows = editor.selected_grid().unwrap().places.rows;
        assert_eq!(rows, [(0.0, 30.0), (30.0, 94.0)]);
        for _ in 0..3 {
            editor.commit(editor.edit_track(frame, Axis::Columns, 0, TrackEdit::Remove));
        }
        let left = editor.selected_grid().unwrap().places.columns.len();
        assert_eq!(left, 1, "the last column stays");
    }
}
