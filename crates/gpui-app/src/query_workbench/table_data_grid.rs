use std::collections::BTreeSet;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct GridSelection {
    anchor: Option<(usize, usize)>,
    cells: BTreeSet<(usize, usize)>,
    rows: BTreeSet<usize>,
    /// Rows ticked for a bulk action. Moving between cells leaves them alone.
    checked: BTreeSet<usize>,
}

impl GridSelection {
    pub(super) fn select_cell(&mut self, row: usize, column: usize, extend_over: Option<&[usize]>, additive: bool) {
        if let Some(columns) = extend_over {
            let anchor = self.anchor.unwrap_or((row, column));
            let Some(end) = columns.iter().position(|shown| *shown == column) else {
                return;
            };
            let start = columns.iter().position(|shown| *shown == anchor.1).unwrap_or(end);
            if !additive {
                self.cells.clear();
                self.rows.clear();
            }
            for row in anchor.0.min(row)..=anchor.0.max(row) {
                for &column in &columns[start.min(end)..=start.max(end)] {
                    self.cells.insert((row, column));
                }
            }
            self.anchor = Some(anchor);
        } else if additive {
            let cell = (row, column);
            if !self.cells.remove(&cell) {
                self.cells.insert(cell);
            }
            self.rows.clear();
            self.anchor.get_or_insert(cell);
        } else {
            self.anchor = Some((row, column));
            self.cells.clear();
            self.cells.insert((row, column));
            self.rows.clear();
        }
    }

    pub(super) fn select_row(&mut self, row: usize, column_count: usize, extend: bool, additive: bool) {
        if extend {
            let anchor_row = self.anchor.map_or(row, |(anchor, _)| anchor);
            if !additive {
                self.cells.clear();
                self.rows.clear();
            }
            self.rows.extend(anchor_row.min(row)..=anchor_row.max(row));
            self.anchor = Some((anchor_row, 0));
        } else if additive {
            if !self.rows.remove(&row) {
                self.rows.insert(row);
            }
            self.cells.clear();
            self.anchor.get_or_insert((row, 0));
        } else {
            self.anchor = Some((row, 0));
            self.cells.clear();
            self.rows.clear();
            self.rows.insert(row);
        }
        if column_count == 0 {
            self.rows.remove(&row);
        }
    }

    pub(super) fn select_all(&mut self, row_count: usize, column_count: usize) {
        self.anchor = Some((0, 0));
        self.rows.clear();
        self.cells.clear();
        self.checked.clear();
        for row in 0..row_count {
            for column in 0..column_count {
                self.cells.insert((row, column));
            }
        }
    }

    pub(super) fn select_visible_rows(&mut self, rows: &[usize], column_count: usize) {
        self.clear();
        for &row in rows {
            self.select_row(row, column_count, false, true);
        }
    }

    pub(super) fn clear(&mut self) {
        *self = Self::default();
    }

    pub(super) fn contains(&self, row: usize, column: usize) -> bool {
        self.cells.contains(&(row, column)) || self.rows.contains(&row)
    }

    pub(super) fn checked(&self) -> &BTreeSet<usize> {
        &self.checked
    }

    /// How many of these rows are ticked. A filter can hide other ticked rows.
    pub(super) fn checked_among(&self, rows: impl IntoIterator<Item = usize>) -> usize {
        rows.into_iter().filter(|row| self.checked.contains(row)).count()
    }

    pub(super) fn set_checked(&mut self, rows: impl IntoIterator<Item = usize>) {
        self.checked = rows.into_iter().collect();
    }

    pub(super) fn toggle_checked(&mut self, row: usize) {
        if !self.checked.remove(&row) {
            self.checked.insert(row);
        }
    }

    /// The rows a bulk action is about: the ticked ones, otherwise those with a selected cell.
    pub(super) fn target_rows(&self) -> Vec<usize> {
        self.picked_rows().into_iter().collect()
    }

    pub(super) fn rows(&self) -> &BTreeSet<usize> {
        &self.rows
    }

    /// Rows with at least one selected cell.
    pub(super) fn touched_rows(&self) -> BTreeSet<usize> {
        self.rows
            .iter()
            .copied()
            .chain(self.cells.iter().map(|(row, _)| *row))
            .collect()
    }

    /// The rows an export of "Selected rows" is about: the ticked ones, otherwise those with a
    /// selected cell. Mirrors `target_rows`, as a set for callers that need one.
    pub(super) fn picked_rows(&self) -> BTreeSet<usize> {
        if !self.checked.is_empty() {
            return self.checked.clone();
        }
        self.touched_rows()
    }

    pub(super) fn coordinates(&self, column_count: usize) -> Vec<(usize, usize)> {
        let mut cells = self.cells.clone();
        for row in &self.rows {
            cells.extend((0..column_count).map(|column| (*row, column)));
        }
        cells.into_iter().collect()
    }

    pub(super) fn is_empty(&self) -> bool {
        self.cells.is_empty() && self.rows.is_empty()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct RecordNavigation {
    row: usize,
    total: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CellMove {
    Up,
    Down,
    Left,
    Right,
    Next,
    Previous,
}

fn navigate_cell(
    row: usize,
    column: usize,
    row_count: usize,
    column_count: usize,
    movement: CellMove,
) -> Option<(usize, usize)> {
    if row_count == 0 || column_count == 0 || row >= row_count || column >= column_count {
        return None;
    }
    match movement {
        CellMove::Up => row.checked_sub(1).map(|row| (row, column)),
        CellMove::Down => (row + 1 < row_count).then_some((row + 1, column)),
        CellMove::Left => column.checked_sub(1).map(|column| (row, column)),
        CellMove::Right => (column + 1 < column_count).then_some((row, column + 1)),
        CellMove::Next if column + 1 < column_count => Some((row, column + 1)),
        CellMove::Next if row + 1 < row_count => Some((row + 1, 0)),
        CellMove::Next => None,
        CellMove::Previous if column > 0 => Some((row, column - 1)),
        CellMove::Previous if row > 0 => Some((row - 1, column_count - 1)),
        CellMove::Previous => None,
    }
}

/// Moves between the rows and columns on screen, given by their positions in the loaded rows.
pub(super) fn navigate_shown(
    (row, column): (usize, usize),
    rows: &[usize],
    columns: &[usize],
    movement: CellMove,
) -> Option<(usize, usize)> {
    let row = rows.iter().position(|shown| *shown == row)?;
    let column = columns.iter().position(|shown| *shown == column)?;
    let (row, column) = navigate_cell(row, column, rows.len(), columns.len(), movement)?;
    Some((rows[row], columns[column]))
}

impl RecordNavigation {
    pub(super) fn new(row: usize, total: usize) -> Self {
        Self {
            row: row.min(total.saturating_sub(1)),
            total,
        }
    }

    pub(super) fn row(self) -> usize {
        self.row
    }

    pub(super) fn label(self) -> String {
        if self.total == 0 {
            "Row 0 of 0".to_owned()
        } else {
            format!("Row {} of {}", self.row + 1, self.total)
        }
    }

    pub(super) fn first(self) -> Option<usize> {
        (self.total > 0).then_some(0)
    }

    pub(super) fn previous(self) -> Option<usize> {
        (self.row > 0).then(|| self.row - 1)
    }

    pub(super) fn next(self) -> Option<usize> {
        (self.row + 1 < self.total).then_some(self.row + 1)
    }

    pub(super) fn last(self) -> Option<usize> {
        self.total.checked_sub(1)
    }
}

pub(super) fn encode_tsv(rows: &[Vec<String>]) -> String {
    rows.iter()
        .map(|row| row.iter().map(|cell| quote_tsv(cell)).collect::<Vec<_>>().join("\t"))
        .collect::<Vec<_>>()
        .join("\n")
}

fn quote_tsv(cell: &str) -> String {
    if cell.contains(['\t', '\n', '\r', '"']) {
        format!("\"{}\"", cell.replace('"', "\"\""))
    } else {
        cell.to_owned()
    }
}

pub(super) fn parse_tsv(input: &str) -> Vec<Vec<String>> {
    if input.is_empty() {
        return Vec::new();
    }
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut cell = String::new();
    let mut chars = input.chars().peekable();
    let mut quoted = false;
    let mut ended_with_newline = false;

    while let Some(ch) = chars.next() {
        ended_with_newline = false;
        match ch {
            '"' if quoted && chars.peek() == Some(&'"') => {
                chars.next();
                cell.push('"');
            }
            '"' if quoted => quoted = false,
            '"' if cell.is_empty() => quoted = true,
            '\t' if !quoted => row.push(std::mem::take(&mut cell)),
            '\n' if !quoted => {
                row.push(std::mem::take(&mut cell));
                rows.push(std::mem::take(&mut row));
                ended_with_newline = true;
            }
            '\r' if !quoted && chars.peek() == Some(&'\n') => {}
            _ => cell.push(ch),
        }
    }

    if !ended_with_newline || !row.is_empty() || !cell.is_empty() {
        row.push(cell);
        rows.push(row);
    }
    rows
}

#[cfg(test)]
#[path = "tests/table_data_grid_tests.rs"]
mod tests;
