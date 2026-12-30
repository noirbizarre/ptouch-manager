//! Tables: rows, columns and cells that may cover several of them.
//!
//! Every position of the grid is covered by exactly one cell. The operations
//! keep it so, which the engine requires to draw the table.

use serde::{Deserialize, Serialize};

use super::{Align, FontSize, Length, Text};

/// The most rows, or columns, the engine draws.
pub(crate) const MAX_TRACKS: usize = 64;
/// The narrowest a row or column is made by hand.
const MIN_TRACK: Length = Length::from_um(1_000);
/// The blank between the lines of a cell and its text.
pub(crate) const CELL_PADDING: Length = Length::from_um(300);
/// Thick enough to print as more than a row of dots at 180 dpi.
const NEW_OUTER: Length = Length::from_um(350);
const NEW_INNER: Length = Length::from_um(250);

/// The two directions of a grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Axis {
    Row,
    Column,
}

impl Axis {
    fn other(self) -> Self {
        match self {
            Self::Row => Self::Column,
            Self::Column => Self::Row,
        }
    }
}

/// The row and column a cell starts on.
pub(crate) type Position = (usize, usize);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Cell {
    pub(crate) row: usize,
    pub(crate) column: usize,
    /// How many rows and columns it covers.
    pub(crate) rows: usize,
    pub(crate) columns: usize,
    /// Newlines separate lines.
    #[serde(default)]
    pub(crate) text: String,
}

impl Cell {
    fn empty(row: usize, column: usize) -> Self {
        Self {
            row,
            column,
            rows: 1,
            columns: 1,
            text: String::new(),
        }
    }

    pub(crate) fn position(&self) -> Position {
        (self.row, self.column)
    }

    /// Where it starts and how far it goes along `axis`.
    fn along(&self, axis: Axis) -> (usize, usize) {
        match axis {
            Axis::Row => (self.row, self.rows),
            Axis::Column => (self.column, self.columns),
        }
    }

    fn set_along(&mut self, axis: Axis, start: usize, span: usize) {
        match axis {
            Axis::Row => (self.row, self.rows) = (start, span),
            Axis::Column => (self.column, self.columns) = (start, span),
        }
    }

    fn covers(&self, row: usize, column: usize) -> bool {
        (self.row..self.row + self.rows).contains(&row)
            && (self.column..self.column + self.columns).contains(&column)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Table {
    /// The heights of the rows and widths of the columns, as shares of the box
    /// of the table: resizing the table resizes them all.
    rows: Vec<Length>,
    columns: Vec<Length>,
    cells: Vec<Cell>,
    /// The thickness of the border and of the lines between cells. Zero draws
    /// none.
    pub(crate) outer: Length,
    pub(crate) inner: Length,
    /// A font family name. Empty means the system's sans serif.
    #[serde(default)]
    pub(crate) font: String,
    /// `None` uses the largest size with which every text fits its cell.
    #[serde(default)]
    pub(crate) size: Option<FontSize>,
    #[serde(default)]
    pub(crate) bold: bool,
    #[serde(default)]
    pub(crate) italic: bool,
    #[serde(default)]
    pub(crate) underline: bool,
    #[serde(default)]
    pub(crate) align: Align,
}

impl Table {
    pub(crate) fn new(rows: usize, columns: usize) -> Self {
        let cells = (0..rows)
            .flat_map(|row| (0..columns).map(move |column| Cell::empty(row, column)))
            .collect();
        Self {
            rows: vec![MIN_TRACK; rows],
            columns: vec![MIN_TRACK; columns],
            cells,
            outer: NEW_OUTER,
            inner: NEW_INNER,
            font: String::new(),
            size: None,
            bold: false,
            italic: false,
            underline: false,
            align: Align::Center,
        }
    }

    fn tracks(&self, axis: Axis) -> &[Length] {
        match axis {
            Axis::Row => &self.rows,
            Axis::Column => &self.columns,
        }
    }

    fn tracks_mut(&mut self, axis: Axis) -> &mut Vec<Length> {
        match axis {
            Axis::Row => &mut self.rows,
            Axis::Column => &mut self.columns,
        }
    }

    pub(crate) fn count(&self, axis: Axis) -> usize {
        self.tracks(axis).len()
    }

    pub(crate) fn cells(&self) -> &[Cell] {
        &self.cells
    }

    /// Whether the cells cover the grid exactly once, as a file may not.
    pub(crate) fn is_sound(&self) -> bool {
        let (rows, columns) = (self.rows.len(), self.columns.len());
        let within = |count| (1..=MAX_TRACKS).contains(&count);
        if !within(rows) || !within(columns) {
            return false;
        }
        let inside = self.cells.iter().all(|cell| {
            cell.rows > 0
                && cell.columns > 0
                && cell.row.saturating_add(cell.rows) <= rows
                && cell.column.saturating_add(cell.columns) <= columns
        });
        inside
            && (0..rows).all(|row| {
                (0..columns)
                    .all(|column| self.cells.iter().filter(|c| c.covers(row, column)).count() == 1)
            })
    }

    fn index_at(&self, row: usize, column: usize) -> Option<usize> {
        self.cells.iter().position(|cell| cell.covers(row, column))
    }

    /// The cell covering a position of the grid.
    pub(crate) fn cell_at(&self, row: usize, column: usize) -> Option<&Cell> {
        self.cells.get(self.index_at(row, column)?)
    }

    pub(crate) fn set_cell_text(&mut self, (row, column): Position, text: String) {
        if let Some(index) = self.index_at(row, column) {
            self.cells[index].text = text;
        }
    }

    /// The cell after or before this one, row by row.
    pub(crate) fn next(&self, from: Position, forward: bool) -> Option<Position> {
        let mut positions: Vec<_> = self.cells.iter().map(Cell::position).collect();
        positions.sort_unstable();
        if forward {
            positions.into_iter().find(|at| *at > from)
        } else {
            positions.into_iter().rev().find(|at| *at < from)
        }
    }

    /// The text of a cell, with the style of the table.
    pub(crate) fn styled(&self, content: &str) -> Text {
        Text {
            content: content.to_owned(),
            font: self.font.clone(),
            size: self.size,
            bold: self.bold,
            italic: self.italic,
            underline: self.underline,
            align: self.align,
        }
    }

    /// The size of each row or column in a table that is `total` long.
    pub(crate) fn sizes(&self, axis: Axis, total: Length) -> Vec<Length> {
        let edges = self.edges(axis, total);
        edges.windows(2).map(|pair| pair[1] - pair[0]).collect()
    }

    /// Where each line across `axis` is, both sides of the table included.
    pub(crate) fn edges(&self, axis: Axis, total: Length) -> Vec<Length> {
        let tracks = self.tracks(axis);
        let whole: i64 = tracks.iter().map(|track| track.um()).sum::<i64>().max(1);
        let mut sum = 0;
        std::iter::once(0)
            .chain(tracks.iter().map(|track| {
                sum += track.um();
                sum
            }))
            // From the sum, so that rounding does not accumulate.
            .map(|at| {
                Length::from_um((at as i128 * i128::from(total.um()) / i128::from(whole)) as i64)
            })
            .collect()
    }

    /// Where a cell is in a table of this size, from its top left corner.
    pub(crate) fn cell_bounds(
        &self,
        cell: &Cell,
        width: Length,
        height: Length,
    ) -> (Length, Length, Length, Length) {
        let (across, down) = (
            self.edges(Axis::Column, width),
            self.edges(Axis::Row, height),
        );
        let at = |edges: &[Length], index: usize| edges[index.min(edges.len() - 1)];
        let (left, top) = (at(&across, cell.column), at(&down, cell.row));
        (
            left,
            top,
            at(&across, cell.column + cell.columns) - left,
            at(&down, cell.row + cell.rows) - top,
        )
    }

    /// The space left for the text of a cell, inside its lines and padding.
    pub(crate) fn text_room(&self, cell: &Cell, width: Length, height: Length) -> (Length, Length) {
        let (_, _, across, down) = self.cell_bounds(cell, width, height);
        // The border is drawn inside the box, a line between cells on its edge.
        let line = |outer: bool| {
            if outer { self.outer } else { self.inner.half() }
        };
        let inset = |axis: Axis| {
            let (start, span) = cell.along(axis);
            line(start == 0) + line(start + span == self.count(axis)) + CELL_PADDING + CELL_PADDING
        };
        (
            (across - inset(Axis::Column)).max(Length::ZERO),
            (down - inset(Axis::Row)).max(Length::ZERO),
        )
    }

    /// Set one row or column of a table that is `total` long to `size`: the
    /// others keep theirs, and the new total is returned.
    pub(crate) fn resize_track(
        &mut self,
        axis: Axis,
        index: usize,
        size: Length,
        total: Length,
    ) -> Length {
        let mut sizes = self.sizes(axis, total);
        let Some(track) = sizes.get_mut(index) else {
            return total;
        };
        *track = size.max(MIN_TRACK);
        let total = sizes.iter().fold(Length::ZERO, |sum, size| sum + *size);
        *self.tracks_mut(axis) = sizes;
        total
    }

    /// Move the line before the row or column `index` by `delta`, taking from
    /// one side what the other gets.
    pub(crate) fn move_line(&mut self, axis: Axis, index: usize, delta: Length, total: Length) {
        let mut sizes = self.sizes(axis, total);
        if index == 0 || index >= sizes.len() {
            return;
        }
        let (before, after) = (sizes[index - 1], sizes[index]);
        // A track already smaller than the minimum is not forced to grow.
        let lowest = MIN_TRACK.min(before) - before;
        let highest = after - MIN_TRACK.min(after);
        let delta = delta.max(lowest).min(highest);
        sizes[index - 1] = before + delta;
        sizes[index] = after - delta;
        *self.tracks_mut(axis) = sizes;
    }

    /// Give every row, or column, the same size.
    pub(crate) fn equalize(&mut self, axis: Axis) {
        let tracks = self.tracks_mut(axis);
        tracks.iter_mut().for_each(|track| *track = MIN_TRACK);
    }

    /// Insert an empty row or column before `at`, in a table that is `total`
    /// long, taking the size of its neighbour. The new total is at most `limit`,
    /// unless the table was already longer: the others then shrink.
    pub(crate) fn insert(&mut self, axis: Axis, at: usize, total: Length, limit: Length) -> Length {
        let count = self.count(axis);
        if count >= MAX_TRACKS || at > count {
            return total;
        }
        let mut sizes = self.sizes(axis, total);
        let size = sizes[at.min(count - 1)];
        sizes.insert(at, size);
        *self.tracks_mut(axis) = sizes;
        for cell in &mut self.cells {
            let (start, span) = cell.along(axis);
            if start >= at {
                cell.set_along(axis, start + 1, span);
            } else if start + span > at {
                cell.set_along(axis, start, span + 1);
            }
        }
        self.fill_gaps();
        (total + size).min(limit.max(total))
    }

    /// Remove a row or column of a table that is `total` long, and return what
    /// is left of it. The last one stays.
    pub(crate) fn remove(&mut self, axis: Axis, at: usize, total: Length) -> Length {
        if self.count(axis) <= 1 || at >= self.count(axis) {
            return total;
        }
        let mut sizes = self.sizes(axis, total);
        let removed = sizes.remove(at);
        *self.tracks_mut(axis) = sizes;
        self.cells.retain_mut(|cell| {
            let (start, span) = cell.along(axis);
            if start > at {
                cell.set_along(axis, start - 1, span);
            } else if start + span > at {
                if span == 1 {
                    return false;
                }
                cell.set_along(axis, start, span - 1);
            }
            true
        });
        total - removed
    }

    /// Whether [`Table::merge`] can join a cell with its neighbour.
    pub(crate) fn can_merge(&self, position: Position, axis: Axis) -> bool {
        self.neighbours(position, axis).is_some()
    }

    /// The cells that follow this one along `axis` and fill exactly its side.
    fn neighbours(
        &self,
        (row, column): Position,
        axis: Axis,
    ) -> Option<(usize, Vec<usize>, usize)> {
        let index = self.index_at(row, column)?;
        let cell = &self.cells[index];
        let (start, span) = cell.along(axis);
        let (side, width) = cell.along(axis.other());
        let next = start + span;
        let mut found = Vec::new();
        let mut covered = 0;
        let mut length = None;
        for (other_index, other) in self.cells.iter().enumerate() {
            let (other_start, other_span) = other.along(axis);
            let (other_side, other_width) = other.along(axis.other());
            let beside =
                other_start == next && other_side < side + width && other_side + other_width > side;
            if !beside {
                continue;
            }
            // Sticking out of the side, or of another depth than the others,
            // they would not make a rectangle.
            if other_side < side
                || other_side + other_width > side + width
                || *length.get_or_insert(other_span) != other_span
            {
                return None;
            }
            covered += other_width;
            found.push(other_index);
        }
        (covered == width).then(|| (index, found, length.unwrap_or(0)))
    }

    /// Join a cell with those on its right, or below it. Their texts are put
    /// together.
    pub(crate) fn merge(&mut self, position: Position, axis: Axis) {
        let Some((index, neighbours, length)) = self.neighbours(position, axis) else {
            return;
        };
        let mut texts = vec![self.cells[index].text.clone()];
        texts.extend(
            neighbours
                .iter()
                .map(|other| self.cells[*other].text.clone()),
        );
        texts.retain(|text| !text.is_empty());
        let cell = &mut self.cells[index];
        let (start, span) = cell.along(axis);
        cell.set_along(axis, start, span + length);
        cell.text = texts.join(" ");
        let mut current = 0;
        self.cells.retain(|_| {
            let keep = !neighbours.contains(&current);
            current += 1;
            keep
        });
    }

    /// Give back its rows and columns to a merged cell. The text stays in the
    /// first one.
    pub(crate) fn split(&mut self, (row, column): Position) {
        if let Some(index) = self.index_at(row, column) {
            self.cells[index].rows = 1;
            self.cells[index].columns = 1;
            self.fill_gaps();
        }
    }

    /// Put an empty cell wherever there is none.
    fn fill_gaps(&mut self) {
        for row in 0..self.rows.len() {
            for column in 0..self.columns.len() {
                if self.index_at(row, column).is_none() {
                    self.cells.push(Cell::empty(row, column));
                }
            }
        }
        self.cells.sort_by_key(Cell::position);
    }
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    fn mm(value: f64) -> Length {
        Length::from_mm(value)
    }

    /// A table whose cells are named after where they start.
    fn named(rows: usize, columns: usize) -> Table {
        let mut table = Table::new(rows, columns);
        for row in 0..rows {
            for column in 0..columns {
                table.set_cell_text((row, column), format!("{row}{column}"));
            }
        }
        table
    }

    /// The texts of the grid, one row a line, a covered position repeating its
    /// cell.
    fn grid(table: &Table) -> String {
        assert!(table.is_sound(), "{table:?}");
        (0..table.count(Axis::Row))
            .map(|row| {
                (0..table.count(Axis::Column))
                    .map(|column| table.cell_at(row, column).expect("covered").text.clone())
                    .map(|text| if text.is_empty() { "-".into() } else { text })
                    .collect::<Vec<_>>()
                    .join("|")
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[rstest]
    #[case::a_row_first(Axis::Row, 0, "-|-\n00|01\n10|11")]
    #[case::a_column_between(Axis::Column, 1, "00|-|01\n10|-|11")]
    #[case::a_column_last(Axis::Column, 2, "00|01|-\n10|11|-")]
    fn an_empty_row_or_column_is_inserted(
        #[case] axis: Axis,
        #[case] at: usize,
        #[case] expected: &str,
    ) {
        let mut table = named(2, 2);

        table.insert(axis, at, mm(10.0), mm(100.0));

        assert_eq!(grid(&table), expected);
    }

    #[rstest]
    #[case::while_there_is_room(mm(100.0), mm(30.0))]
    #[case::up_to_the_room(mm(25.0), mm(25.0))]
    #[case::not_past_its_size(mm(5.0), mm(20.0))]
    fn a_table_grows_with_a_new_column(#[case] limit: Length, #[case] expected: Length) {
        let mut table = Table::new(1, 2);

        assert_eq!(table.insert(Axis::Column, 2, mm(20.0), limit), expected);
    }

    #[rstest]
    #[case::the_first_row(Axis::Row, 0, "10|11|12")]
    #[case::a_column_between(Axis::Column, 1, "00|02\n10|12")]
    fn a_row_or_column_is_removed(#[case] axis: Axis, #[case] at: usize, #[case] expected: &str) {
        let mut table = named(2, 3);

        table.remove(axis, at, mm(30.0));

        assert_eq!(grid(&table), expected);
    }

    #[test]
    fn the_last_row_stays() {
        let mut table = named(1, 2);

        assert_eq!(table.remove(Axis::Row, 0, mm(8.0)), mm(8.0));
        assert_eq!(table.count(Axis::Row), 1);
    }

    #[test]
    fn merged_cells_stay_whole_through_insertions_and_removals() {
        let mut table = named(2, 3);
        table.merge((0, 0), Axis::Column);
        assert_eq!(grid(&table), "00 01|00 01|02\n10|11|12");

        table.insert(Axis::Column, 1, mm(30.0), mm(100.0));
        assert_eq!(grid(&table), "00 01|00 01|00 01|02\n10|-|11|12");

        // The first column of the merged cell goes, not its text.
        table.remove(Axis::Column, 0, mm(40.0));
        assert_eq!(grid(&table), "00 01|00 01|02\n-|11|12");

        table.split((0, 1));
        assert_eq!(grid(&table), "00 01|-|02\n-|11|12");
    }

    #[test]
    fn cells_merge_down_and_across_into_a_rectangle() {
        let mut table = named(2, 2);
        table.merge((0, 0), Axis::Row);
        // The two cells beside it are together as high as it is.

        table.merge((0, 0), Axis::Column);

        assert_eq!(table.cells().len(), 1);
        assert_eq!(table.cells()[0].text, "00 10 01 11");
        assert!(!table.can_merge((0, 0), Axis::Column));
    }

    #[test]
    fn a_cell_sticking_out_cannot_be_joined() {
        let mut table = named(2, 2);
        table.merge((0, 1), Axis::Row);

        assert!(!table.can_merge((0, 0), Axis::Column));
    }

    #[test]
    fn the_tracks_share_the_size_of_the_table() {
        let mut table = Table::new(1, 3);
        assert_eq!(table.sizes(Axis::Column, mm(30.0)), [mm(10.0); 3]);

        assert_eq!(
            table.resize_track(Axis::Column, 0, mm(4.0), mm(30.0)),
            mm(24.0)
        );
        assert_eq!(
            table.sizes(Axis::Column, mm(24.0)),
            [mm(4.0), mm(10.0), mm(10.0)]
        );
        // Twice as wide, every column is.
        assert_eq!(table.sizes(Axis::Column, mm(48.0))[0], mm(8.0));

        table.equalize(Axis::Column);
        assert_eq!(table.sizes(Axis::Column, mm(24.0)), [mm(8.0); 3]);
    }

    #[rstest]
    #[case::to_the_right(mm(3.0), [mm(13.0), mm(7.0)])]
    #[case::not_over_the_next(mm(30.0), [mm(19.0), mm(1.0)])]
    #[case::nor_the_previous(mm(-30.0), [mm(1.0), mm(19.0)])]
    fn a_line_moves_between_its_neighbours(#[case] delta: Length, #[case] expected: [Length; 2]) {
        let mut table = Table::new(1, 2);

        table.move_line(Axis::Column, 1, delta, mm(20.0));

        assert_eq!(table.sizes(Axis::Column, mm(20.0)), expected);
    }

    #[test]
    fn the_cells_are_walked_row_by_row() {
        let mut table = named(2, 2);
        table.merge((0, 0), Axis::Column);

        assert_eq!(table.next((0, 0), true), Some((1, 0)));
        assert_eq!(table.next((1, 0), false), Some((0, 0)));
        assert_eq!(table.next((1, 1), true), None);
    }

    #[test]
    fn overlapping_cells_are_not_sound() {
        let mut table = Table::new(1, 2);
        table.cells[0].columns = 2;

        assert!(!table.is_sound());
    }
}
