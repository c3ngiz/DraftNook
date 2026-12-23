//! Tables on a board.

use serde::{Deserialize, Serialize};

use crate::{TextContent, TextSizing};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Table {
    /// All columns have the same width. The number of rows follows from the cells.
    columns: usize,
    /// Row by row.
    cells: Vec<TextContent>,
}

/// A change around one cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TableEdit {
    AddRow,
    AddColumn,
    MoveRowUp,
    MoveRowDown,
    MoveColumnLeft,
    MoveColumnRight,
    RemoveRow,
    RemoveColumn,
}

impl Table {
    pub const MAX_COLUMNS: usize = 50;
    const MAX_CELLS: usize = 5000;

    /// The first row has bold text, because it says what the columns contain.
    pub fn new(columns: usize, rows: usize) -> Self {
        let columns = columns.clamp(1, Self::MAX_COLUMNS);
        let cell = TextContent {
            sizing: TextSizing::AutoHeight,
            ..TextContent::new("")
        };
        let mut cells = vec![cell; columns * rows.max(1)];
        cells[..columns]
            .iter_mut()
            .for_each(|cell| cell.weight = 600);
        Self { columns, cells }
    }

    pub fn columns(&self) -> usize {
        self.columns
    }

    pub fn rows(&self) -> usize {
        self.cells.len() / self.columns
    }

    pub fn cells(&self) -> &[TextContent] {
        &self.cells
    }

    pub(crate) fn cells_mut(&mut self) -> &mut [TextContent] {
        &mut self.cells
    }

    pub(crate) fn is_valid(&self) -> bool {
        (1..=Self::MAX_COLUMNS).contains(&self.columns)
            && (1..=Self::MAX_CELLS).contains(&self.cells.len())
            && self.cells.len().is_multiple_of(self.columns)
    }

    /// Returns where the cell is afterwards, or the new cell beside it. `None` if the change
    /// is not possible.
    pub fn edit(&mut self, cell: usize, edit: TableEdit) -> Option<usize> {
        let (columns, rows) = (self.columns, self.rows());
        let (row, column) = (cell / columns, cell % columns);
        let other = |index: usize| index * columns + column;
        match edit {
            TableEdit::AddRow => {
                let start = (row + 1) * columns;
                let row = self.cells.get(row * columns..start)?.to_vec();
                self.cells.splice(start..start, row.iter().map(empty));
                Some(cell + columns)
            }
            TableEdit::AddColumn => {
                self.columns += 1;
                for row in (0..rows).rev() {
                    let old = row * columns + column;
                    let new = empty(self.cells.get(old)?);
                    self.cells.insert(old + 1, new);
                }
                Some(row * self.columns + column + 1)
            }
            TableEdit::MoveRowUp => self.swap_rows(row, row.checked_sub(1)?).map(other),
            TableEdit::MoveRowDown => self.swap_rows(row, row + 1).map(other),
            TableEdit::MoveColumnLeft => self.swap_columns(column, column.checked_sub(1)?),
            TableEdit::MoveColumnRight => self.swap_columns(column, column + 1),
            TableEdit::RemoveRow if rows > 1 => {
                self.cells.drain(row * columns..(row + 1) * columns);
                Some(other(row.min(rows - 2)))
            }
            TableEdit::RemoveColumn if columns > 1 => {
                let mut index = 0;
                self.cells.retain(|_| {
                    index += 1;
                    (index - 1) % columns != column
                });
                self.columns -= 1;
                Some(row * self.columns + column.min(self.columns - 1))
            }
            TableEdit::RemoveRow | TableEdit::RemoveColumn => None,
        }
        .map(|new| match edit {
            // Both work on whole columns, so the row of the cell is added here.
            TableEdit::MoveColumnLeft | TableEdit::MoveColumnRight => row * columns + new,
            _ => new,
        })
        .filter(|_| self.is_valid())
    }

    /// Returns the second one.
    fn swap_rows(&mut self, a: usize, b: usize) -> Option<usize> {
        if b >= self.rows() {
            return None;
        }
        for column in 0..self.columns {
            let cell = |row: usize| row * self.columns + column;
            self.cells.swap(cell(a), cell(b));
        }
        Some(b)
    }

    fn swap_columns(&mut self, a: usize, b: usize) -> Option<usize> {
        if b >= self.columns {
            return None;
        }
        for row in self.cells.chunks_mut(self.columns) {
            row.swap(a, b);
        }
        Some(b)
    }
}

/// With the same look, but without words.
fn empty(cell: &TextContent) -> TextContent {
    TextContent {
        text: String::new(),
        ..cell.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(table: &Table) -> String {
        let rows = table.cells.chunks(table.columns).map(|row| {
            let words = row.iter().map(|cell| match cell.text.as_str() {
                "" => ".",
                text => text,
            });
            words.collect::<String>()
        });
        rows.collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn rows_and_columns_can_be_changed() {
        for (cell, edit, expected, place) in [
            (1, TableEdit::AddRow, "abc ... def", Some(4)),
            (4, TableEdit::AddColumn, "ab.c de.f", Some(6)),
            (1, TableEdit::AddColumn, "ab.c de.f", Some(2)),
            (4, TableEdit::MoveRowUp, "def abc", Some(1)),
            (1, TableEdit::MoveRowDown, "def abc", Some(4)),
            (4, TableEdit::MoveColumnLeft, "bac edf", Some(3)),
            (4, TableEdit::MoveColumnRight, "acb dfe", Some(5)),
            (4, TableEdit::RemoveRow, "abc", Some(1)),
            (0, TableEdit::RemoveRow, "def", Some(0)),
            (5, TableEdit::RemoveColumn, "ab de", Some(3)),
            (0, TableEdit::RemoveColumn, "bc ef", Some(0)),
            (1, TableEdit::MoveRowUp, "abc def", None),
            (4, TableEdit::MoveRowDown, "abc def", None),
            (3, TableEdit::MoveColumnLeft, "abc def", None),
            (2, TableEdit::MoveColumnRight, "abc def", None),
        ] {
            let mut table = Table::new(3, 2);
            for (cell, word) in table.cells.iter_mut().zip(["a", "b", "c", "d", "e", "f"]) {
                word.clone_into(&mut cell.text);
            }
            assert_eq!(table.edit(cell, edit), place, "{edit:?}");
            assert_eq!(words(&table), expected, "{edit:?}");
        }
        assert_eq!(Table::new(1, 2).edit(0, TableEdit::RemoveColumn), None);
        assert_eq!(Table::new(2, 1).edit(0, TableEdit::RemoveRow), None);
    }
}
