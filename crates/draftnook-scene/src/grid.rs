//! Where the cells of a grid are, for everything that changes them on the canvas.

use draftnook_doc::kurbo::{Point, Rect};
use draftnook_doc::{Document, GridPlacement, NodeId, Parent};
use draftnook_text::Fonts;
use taffy::DetailedLayoutInfo;

use crate::layout::Tree;

/// All numbers count from the top left corner of the frame.
#[derive(Debug, Clone, PartialEq)]
pub struct GridPlaces {
    /// Where each column starts and ends.
    pub columns: Vec<(f64, f64)>,
    pub rows: Vec<(f64, f64)>,
    /// The cells of every layer, also of those that have no fixed place.
    pub items: Vec<(NodeId, GridPlacement)>,
}

impl GridPlaces {
    /// The column and the row at this point. Below the last row, this is a new one. A point
    /// in a gap belongs to the nearest cell.
    pub fn cell_at(&self, point: Point) -> (u16, u16) {
        let index = |spans: &[(f64, f64)], at: f64| {
            let middle = |pair: &&[(f64, f64)]| at >= f64::midpoint(pair[0].1, pair[1].0);
            spans.windows(2).take_while(middle).count()
        };
        let mut row = index(&self.rows, point.y);
        if self.rows.last().is_none_or(|last| point.y > last.1) {
            row = self.rows.len();
        }
        (index(&self.columns, point.x) as u16, row as u16)
    }

    /// The rectangle of these cells. `None` for rows that do not exist yet.
    pub fn area(&self, place: GridPlacement) -> Option<Rect> {
        let side = |spans: &[(f64, f64)], start: u16, count: u16| {
            let start = usize::from(start);
            let last = (start + usize::from(count))
                .min(spans.len())
                .checked_sub(1)?;
            Some((spans.get(start)?.0, spans.get(last)?.1))
        };
        let (x0, x1) = side(&self.columns, place.column, place.column_span)?;
        let (y0, y1) = side(&self.rows, place.row, place.row_span)?;
        Some(Rect::new(x0, y0, x1, y1))
    }
}

/// `document` is the result of `laid_out`. `None` if this layer is not a grid.
pub fn grid_places(document: &Document, fonts: &Fonts, id: NodeId) -> Option<GridPlaces> {
    document.node(id)?.auto_layout()?.grid.as_ref()?;
    // Layouts inside of each other are only right together.
    let mut root = id;
    while let Some(node) = document.node(root)
        && let Parent::Node(parent) = node.parent
        && document.layout_around(node).is_some()
    {
        root = parent;
    }
    let mut tree = Tree::new(fonts);
    tree.compute(document, root).ok()?;
    let taffy_id = |id| tree.nodes.iter().find(|(node, _)| *node == id);
    let DetailedLayoutInfo::Grid(info) = tree.taffy.detailed_layout_info(taffy_id(id)?.1) else {
        return None;
    };
    let spans = |lines: &[taffy::Line<f32>]| {
        let lines = lines.iter();
        lines
            .map(|line| (line.start.into(), line.end.into()))
            .collect()
    };
    let children = document.node(id)?.children.iter().copied();
    let children = children.filter(|id| taffy_id(*id).is_some());
    // taffy counts the lines between the cells, and starts with 1.
    let items = children.zip(&info.items).map(|(id, item)| {
        let placement = GridPlacement {
            column: item.column_start - 1,
            row: item.row_start - 1,
            column_span: item.column_end - item.column_start,
            row_span: item.row_end - item.row_start,
        };
        (id, placement)
    });
    Some(GridPlaces {
        columns: spans(&info.columns.positions),
        rows: spans(&info.rows.positions),
        items: items.collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::laid_out;
    use draftnook_doc::{AutoLayout, Color, Direction, Grid, Node, Op, Prop};

    #[test]
    fn layers_can_have_their_own_cells() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let mut frame = Node::frame(page, "Grid", Rect::new(0.0, 0.0, 200.0, 100.0));
        frame.layout = Some(AutoLayout {
            grid: Some(Grid::new()),
            ..AutoLayout::new(Direction::Row)
        });
        let frame = document.add_node(frame).unwrap();
        let place = |column, row, column_span, row_span| GridPlacement {
            column,
            row,
            column_span,
            row_span,
        };
        let ids = [
            None,
            Some(place(0, 0, 1, 1)),
            // Two layers in the same cell.
            Some(place(0, 0, 1, 1)),
            // Too wide, and it needs more rows.
            Some(place(1, 1, 5, 2)),
            None,
        ]
        .map(|grid| {
            let rect = Rect::new(0.0, 0.0, 20.0, 20.0);
            let node = Node::rectangle(Parent::Node(frame), "Item", rect, Color::hex(0));
            let id = document.add_node(node).unwrap();
            let prop = Prop::Grid(grid);
            document.apply(Op::Set { node: id, prop }).unwrap();
            id
        });
        let fonts = Fonts::new();
        let result = laid_out(&document, &fonts);
        let places = grid_places(&result, &fonts, frame).unwrap();
        assert_eq!(places.columns, [(0.0, 100.0), (100.0, 200.0)]);
        assert_eq!(places.rows.len(), 3);
        let expected = [
            place(1, 0, 1, 1),
            place(0, 0, 1, 1),
            place(0, 0, 1, 1),
            place(1, 1, 1, 2),
            place(0, 1, 1, 1),
        ];
        let items: Vec<_> = ids.into_iter().zip(expected).collect();
        assert_eq!(places.items, items);
        assert_eq!(places.cell_at(Point::new(150.0, 10.0)), (1, 0));
        assert_eq!(places.cell_at(Point::new(-5.0, 500.0)), (0, 3));
        let area = places.area(place(0, 0, 2, 1)).unwrap();
        assert_eq!((area.x0, area.x1), (0.0, 200.0));
        assert_eq!(grid_places(&result, &fonts, ids[0]), None);
    }
}
