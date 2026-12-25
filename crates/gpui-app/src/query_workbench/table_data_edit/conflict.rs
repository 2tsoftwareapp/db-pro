//! A staged change the database refused because its row had changed.
//!
//! The whole batch was rolled back. The row is read again so its current values
//! can be compared with the staged ones before anything is sent a second time.

use db_pro_protocol::{
    RequestId, UiCell, UiCompareOperator, UiConditionColumn, UiQueryResult, UiRowCondition, UiTableInfo,
};

use super::{identity::row_key, RowKey, TableDataEdit};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::query_workbench) enum LiveRow {
    Loading(RequestId),
    Failed(String),
    /// Nobody can edit it anymore: the row was deleted.
    Missing,
    Found(Vec<(String, UiCell)>),
}

pub(in crate::query_workbench) struct StagedConflict {
    key: RowKey,
    is_delete: bool,
    pub(in crate::query_workbench) live: LiveRow,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::query_workbench) struct ConflictCell {
    pub(in crate::query_workbench) column: String,
    pub(in crate::query_workbench) original: UiCell,
    pub(in crate::query_workbench) current: Option<UiCell>,
    pub(in crate::query_workbench) pending: UiCell,
}

impl ConflictCell {
    /// Whether this cell is one the other writer changed.
    pub(in crate::query_workbench) fn changed(&self) -> bool {
        self.current.as_ref().is_some_and(|current| *current != self.original)
    }
}

impl StagedConflict {
    pub(super) fn is_for(&self, key: &RowKey) -> bool {
        self.key == *key
    }

    pub(in crate::query_workbench) fn row_label(&self) -> String {
        self.key.label()
    }

    pub(in crate::query_workbench) fn is_delete(&self) -> bool {
        self.is_delete
    }

    pub(in crate::query_workbench) fn request(&self) -> Option<RequestId> {
        match self.live {
            LiveRow::Loading(request_id) => Some(request_id),
            _ => None,
        }
    }

    /// Finds the conflicting row by its primary key.
    pub(in crate::query_workbench) fn row_condition(&self) -> Result<UiRowCondition, String> {
        self.key
            .columns
            .iter()
            .zip(&self.key.values)
            .zip(&self.key.data_types)
            .map(|((name, value), data_type)| {
                let value = match value {
                    UiCell::Boolean(value) => value.to_string(),
                    UiCell::Number(value) | UiCell::Text(value) => value.clone(),
                    UiCell::Null | UiCell::Json(_) | UiCell::Bytes(_) => {
                        return Err(format!("A row with this kind of {name} key cannot be read again here"));
                    }
                };
                Ok(UiRowCondition::Compare {
                    column: UiConditionColumn {
                        name: name.clone(),
                        data_type: data_type.clone(),
                    },
                    operator: UiCompareOperator::Equals,
                    value,
                })
            })
            .collect::<Result<Vec<_>, _>>()
            .map(UiRowCondition::All)
    }

    pub(in crate::query_workbench) fn receive(&mut self, result: &UiQueryResult) {
        self.live = match result.rows.first() {
            None => LiveRow::Missing,
            Some(row) => LiveRow::Found(
                result
                    .columns
                    .iter()
                    .map(|column| column.name.clone())
                    .zip(row.iter().cloned())
                    .collect(),
            ),
        };
    }

    fn current(&self, column: &str) -> Option<UiCell> {
        match &self.live {
            LiveRow::Found(cells) => cells
                .iter()
                .find(|(name, _)| name == column)
                .map(|(_, value)| value.clone()),
            _ => None,
        }
    }
}

impl TableDataEdit {
    pub(in crate::query_workbench) fn conflict(&self) -> Option<&StagedConflict> {
        self.conflict.as_ref()
    }

    pub(in crate::query_workbench) fn conflict_mut(&mut self) -> Option<&mut StagedConflict> {
        self.conflict.as_mut()
    }

    /// Marks the row of a refused mutation; false when the mutation has no existing row.
    pub(in crate::query_workbench) fn mark_conflict(&mut self, mutation_index: usize) -> bool {
        let updated = self.staged.get(mutation_index).map(|change| (&change.key, false));
        let deleted = || {
            let index = mutation_index.checked_sub(self.staged.len())?;
            Some((self.staged_deletes.get(index)?, true))
        };
        self.conflict = updated.or_else(deleted).map(|(key, is_delete)| StagedConflict {
            key: key.clone(),
            is_delete,
            live: LiveRow::Failed("The current row has not been read yet".to_owned()),
        });
        self.conflict.is_some()
    }

    /// The staged cells of the conflicting row next to their current values.
    pub(in crate::query_workbench) fn conflict_cells(&self) -> Vec<ConflictCell> {
        let Some(conflict) = &self.conflict else {
            return Vec::new();
        };
        self.staged
            .iter()
            .filter(|change| conflict.is_for(&change.key))
            .flat_map(|change| &change.cells)
            .map(|cell| ConflictCell {
                column: cell.column.clone(),
                original: cell.original.clone(),
                current: conflict.current(&cell.column),
                pending: cell.value.clone(),
            })
            .collect()
    }

    /// Gives up the staged values the other writer already replaced. Staged cells
    /// of the same row that nobody else touched stay, unless the row is gone.
    pub(in crate::query_workbench) fn keep_database_values(&mut self) {
        let contested = self.contested_columns();
        let Some(conflict) = self.conflict.take() else {
            return;
        };
        let row_is_gone = conflict.live == LiveRow::Missing;
        if let Some(change) = self.staged.iter_mut().find(|change| conflict.is_for(&change.key)) {
            change
                .cells
                .retain(|cell| !row_is_gone && !contested.contains(&cell.column));
        }
        self.staged.retain(|change| !change.cells.is_empty());
        if conflict.is_delete {
            self.staged_deletes.retain(|key| !conflict.is_for(key));
        }
        self.finish_conflict();
    }

    /// Keeps the staged values, now guarded by the current database values.
    pub(in crate::query_workbench) fn restage_conflict(&mut self) {
        if !matches!(
            self.conflict.as_ref().map(|conflict| &conflict.live),
            Some(LiveRow::Found(_))
        ) {
            return;
        }
        let Some(conflict) = self.conflict.take() else {
            return;
        };
        if let Some(change) = self.staged.iter_mut().find(|change| conflict.is_for(&change.key)) {
            for cell in &mut change.cells {
                if let Some(current) = conflict.current(&cell.column) {
                    cell.original = current;
                }
            }
            change.cells.retain(|cell| cell.value != cell.original);
        }
        self.staged.retain(|change| !change.cells.is_empty());
        self.finish_conflict();
    }

    /// Writes the values just read into the loaded page, so the grid shows them.
    pub(in crate::query_workbench) fn show_live_row(&self, result: &mut UiQueryResult, info: &UiTableInfo) {
        let Some(conflict) = &self.conflict else {
            return;
        };
        let position =
            (0..result.rows.len()).find(|row| row_key(result, info, *row).is_ok_and(|key| conflict.is_for(&key)));
        let Some(row) = position else {
            return;
        };
        for (index, column) in result.columns.iter().enumerate() {
            if let (Some(current), Some(cell)) = (conflict.current(&column.name), result.rows[row].get_mut(index)) {
                *cell = current;
            }
        }
    }

    fn contested_columns(&self) -> Vec<String> {
        let cells = self.conflict_cells();
        let any_changed = cells.iter().any(ConflictCell::changed);
        cells
            .into_iter()
            .filter(|cell| !any_changed || cell.changed())
            .map(|cell| cell.column)
            .collect()
    }

    fn finish_conflict(&mut self) {
        self.error = None;
        self.return_focus = true;
        if self.staged_count() == 0 {
            self.review_open = false;
        }
    }
}

#[cfg(test)]
#[path = "../tests/table_data_edit_conflict_tests.rs"]
mod tests;
