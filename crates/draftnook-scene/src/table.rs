//! The lines and the texts of a table.

use draftnook_doc::Table;
use draftnook_doc::kurbo::{BezPath, Rect, Shape, Size};
use draftnook_text::Fonts;

use crate::TOLERANCE;

const PADDING: f64 = 10.0;

/// The area for the text of each cell.
pub(crate) fn cells(table: &Table, width: f64, fonts: &Fonts) -> Vec<Rect> {
    let mut top = 0.0;
    let mut areas = vec![];
    let column = width / table.columns() as f64;
    let heights = row_heights(table, width, fonts);
    for height in heights {
        for index in 0..table.columns() {
            let left = column * index as f64;
            let cell = Rect::new(left, top, left + column, top + height);
            areas.push(cell.inset(-PADDING));
        }
        top += height;
    }
    areas
}

/// Every row is as high as its longest text needs.
pub(crate) fn row_heights(table: &Table, width: f64, fonts: &Fonts) -> Vec<f64> {
    let room = width / table.columns() as f64 - 2.0 * PADDING;
    let rows = table.cells().chunks(table.columns()).map(|row| {
        let texts = row.iter();
        let heights = texts.map(|text| {
            fonts
                .layout(text, Size::new(room.max(1.0), 0.0))
                .size
                .height
        });
        heights.fold(0.0, f64::max).ceil() + 2.0 * PADDING
    });
    rows.collect()
}

/// The border and the lines between the cells.
pub(crate) fn path(table: &Table, size: Size, fonts: &Fonts) -> BezPath {
    let mut path = size.to_rect().to_path(TOLERANCE);
    let columns = table.columns();
    for index in 1..columns {
        let x = size.width * index as f64 / columns as f64;
        path.move_to((x, 0.0));
        path.line_to((x, size.height));
    }
    let mut y = 0.0;
    let heights = row_heights(table, size.width, fonts);
    for height in &heights[..heights.len().saturating_sub(1)] {
        y += height;
        path.move_to((0.0, y));
        path.line_to((size.width, y));
    }
    path
}
