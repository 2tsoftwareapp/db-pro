//! The staged changes as a list a person can check and take back one by one.

use db_pro_protocol::{UiCell, UiQueryResult, UiTableInfo};

use super::{identity::row_key, values::format_cell_preview, RowKey, TableDataEdit};

/// Where one staged change lives. Valid until the staged changes change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::query_workbench) enum StagedRef {
    Cell { row: usize, cell: usize },
    Delete(usize),
    Insert(usize),
}

impl StagedRef {
    pub(in crate::query_workbench) fn verb(self) -> &'static str {
        match self {
            Self::Cell { .. } => "Update",
            Self::Insert(_) => "Insert",
            Self::Delete(_) => "Delete",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::query_workbench) struct StagedEntry {
    pub(in crate::query_workbench) target: StagedRef,
    /// Position of the change's row in `TableDataEdit::mutations`.
    pub(in crate::query_workbench) mutation_index: usize,
    pub(in crate::query_workbench) row_label: String,
    pub(in crate::query_workbench) column: Option<String>,
    pub(in crate::query_workbench) before: Option<String>,
    pub(in crate::query_workbench) after: Option<String>,
}

impl StagedEntry {
    pub(in crate::query_workbench) fn title(&self) -> String {
        match &self.column {
            Some(column) => format!("{} · {column}", self.row_label),
            None => self.row_label.clone(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::query_workbench) enum RowState {
    Clean,
    Modified,
    Deleted,
    Conflict,
}

impl RowKey {
    pub(super) fn label(&self) -> String {
        self.columns
            .iter()
            .zip(&self.values)
            .map(|(column, value)| format!("{column} = {}", format_cell_preview(value)))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

impl TableDataEdit {
    /// Staged changes in the order of `mutations`, one entry per cell.
    pub(in crate::query_workbench) fn staged_entries(&self) -> Vec<StagedEntry> {
        let mut entries = Vec::with_capacity(self.staged_count());
        for (row_index, row) in self.staged.iter().enumerate() {
            entries.extend(row.cells.iter().enumerate().map(|(cell_index, cell)| StagedEntry {
                target: StagedRef::Cell {
                    row: row_index,
                    cell: cell_index,
                },
                mutation_index: row_index,
                row_label: row.key.label(),
                column: Some(cell.column.clone()),
                before: Some(format_cell_preview(&cell.original)),
                after: Some(format_cell_preview(&cell.value)),
            }));
        }
        let deletes_start = self.staged.len();
        entries.extend(self.staged_deletes.iter().enumerate().map(|(index, key)| StagedEntry {
            target: StagedRef::Delete(index),
            mutation_index: deletes_start + index,
            row_label: key.label(),
            column: None,
            before: None,
            after: None,
        }));
        let inserts_start = deletes_start + self.staged_deletes.len();
        entries.extend(
            self.staged_inserts
                .iter()
                .enumerate()
                .map(|(index, insert)| StagedEntry {
                    target: StagedRef::Insert(index),
                    mutation_index: inserts_start + index,
                    row_label: "New row".to_owned(),
                    column: None,
                    before: None,
                    after: Some(insert.summary()),
                }),
        );
        entries
    }

    pub(in crate::query_workbench) fn revert(&mut self, target: StagedRef) {
        match target {
            StagedRef::Cell { row, cell } => {
                if let Some(change) = self.staged.get_mut(row).filter(|change| cell < change.cells.len()) {
                    change.cells.remove(cell);
                }
                self.staged.retain(|row| !row.cells.is_empty());
            }
            StagedRef::Delete(index) if index < self.staged_deletes.len() => {
                self.staged_deletes.remove(index);
            }
            StagedRef::Insert(index) if index < self.staged_inserts.len() => {
                self.staged_inserts.remove(index);
            }
            StagedRef::Delete(_) | StagedRef::Insert(_) => {}
        }
        self.after_revert();
    }

    /// Takes back every staged change of one loaded row.
    pub(in crate::query_workbench) fn revert_row(&mut self, result: &UiQueryResult, info: &UiTableInfo, row: usize) {
        let Ok(key) = row_key(result, info, row) else {
            return;
        };
        self.staged.retain(|change| change.key != key);
        self.staged_deletes.retain(|staged| *staged != key);
        self.after_revert();
    }

    fn after_revert(&mut self) {
        self.delete_confirmation_open = false;
        self.error = None;
        self.return_focus = true;
        if self.staged_count() == 0 {
            self.review_open = false;
        }
    }

    pub(in crate::query_workbench) fn row_state(
        &self,
        result: &UiQueryResult,
        info: &UiTableInfo,
        row: usize,
    ) -> RowState {
        let Ok(key) = row_key(result, info, row) else {
            return RowState::Clean;
        };
        if self.conflict.as_ref().is_some_and(|conflict| conflict.is_for(&key)) {
            RowState::Conflict
        } else if self.is_key_delete_staged(&key) {
            RowState::Deleted
        } else if self.staged.iter().any(|change| change.key == key) {
            RowState::Modified
        } else {
            RowState::Clean
        }
    }

    /// The loaded value and the staged one, when this cell has a staged edit.
    pub(in crate::query_workbench) fn staged_cell(
        &self,
        result: &UiQueryResult,
        info: &UiTableInfo,
        (row, column): (usize, usize),
    ) -> Option<(StagedRef, &UiCell, &UiCell)> {
        let name = &result.columns.get(column)?.name;
        let key = row_key(result, info, row).ok()?;
        let row_index = self.staged.iter().position(|change| change.key == key)?;
        let cells = &self.staged[row_index].cells;
        let cell_index = cells.iter().position(|cell| cell.column == *name)?;
        let target = StagedRef::Cell {
            row: row_index,
            cell: cell_index,
        };
        Some((target, &cells[cell_index].original, &cells[cell_index].value))
    }

    /// `2 updates, 1 insert, 1 delete`; cells count as updates.
    pub(in crate::query_workbench) fn staged_summary(&self) -> String {
        [
            (self.staged_cell_count(), "update"),
            (self.staged_insert_count(), "insert"),
            (self.staged_delete_count(), "delete"),
        ]
        .into_iter()
        .filter(|(count, _)| *count > 0)
        .map(|(count, noun)| format!("{count} {noun}{}", if count == 1 { "" } else { "s" }))
        .collect::<Vec<_>>()
        .join(", ")
    }
}

#[cfg(test)]
#[path = "../tests/table_data_edit_review_tests.rs"]
mod tests;
