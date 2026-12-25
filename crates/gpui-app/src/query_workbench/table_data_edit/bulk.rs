//! Changing and deleting several loaded rows at once.

use db_pro_protocol::{UiCell, UiQueryResult, UiTableColumn, UiTableInfo};
use gpui_kit::{App, Context, Window};

use super::super::QueryWorkbench;
use super::panel::{PanelForm, RowPanel};
use super::row_form::{RowForm, RowFormPurpose};
use super::{identity::row_key, values, RowKey, TableDataEdit};

impl TableDataEdit {
    pub(in crate::query_workbench) fn open_update_form(
        &mut self,
        (result, info): (&UiQueryResult, &UiTableInfo),
        rows: &[usize],
        window: &mut Window,
        cx: &mut Context<QueryWorkbench>,
    ) -> Result<(), String> {
        if self.has_open_draft() {
            return Err("Finish the current edit first".to_owned());
        }
        let keys = self.updatable_keys(result, info, rows)?;
        let columns: Vec<_> = info
            .columns
            .iter()
            .filter(|column| is_updatable(column))
            .map(|column| {
                (
                    column.clone(),
                    self.current_values_hint(result, (rows, &keys), &column.name),
                )
            })
            .collect();
        if columns.is_empty() {
            return Err("This table has no column that can be changed here".to_owned());
        }
        let form = RowForm::new(RowFormPurpose::Update(keys), columns, window, cx);
        self.open_panel(RowPanel::new(PanelForm::Row(form), window, cx), window, cx);
        Ok(())
    }

    fn updatable_keys(
        &self,
        result: &UiQueryResult,
        info: &UiTableInfo,
        rows: &[usize],
    ) -> Result<Vec<RowKey>, String> {
        let keys = rows
            .iter()
            .map(|row| row_key(result, info, *row))
            .collect::<Result<Vec<_>, _>>()?;
        if keys.is_empty() {
            return Err("Select at least one row first".to_owned());
        }
        match keys.iter().find(|key| self.is_key_delete_staged(key)) {
            Some(key) => Err(format!("{} is staged for deletion. Undo that first", key.label())),
            None => Ok(keys),
        }
    }

    /// What the rows hold now: the value they share, or how many different ones there are.
    fn current_values_hint(&self, result: &UiQueryResult, (rows, keys): (&[usize], &[RowKey]), name: &str) -> String {
        let Some(index) = result.columns.iter().position(|column| column.name == name) else {
            return String::new();
        };
        let mut distinct: Vec<UiCell> = Vec::new();
        for (row, key) in rows.iter().zip(keys) {
            let loaded = || result.rows.get(*row).and_then(|cells| cells.get(index)).cloned();
            if let Some(value) = self.staged_value(key, name).or_else(loaded) {
                if !distinct.contains(&value) {
                    distinct.push(value);
                }
            }
        }
        match distinct.as_slice() {
            [] => String::new(),
            [value] => values::format_cell_preview(value),
            many => format!("{} different values", many.len()),
        }
    }

    pub(super) fn stage_row_updates(
        &mut self,
        result: &UiQueryResult,
        info: &UiTableInfo,
        cx: &App,
    ) -> Result<(), String> {
        let form = self.row_form().ok_or_else(|| "The form was closed".to_owned())?;
        let RowFormPurpose::Update(keys) = form.purpose.clone() else {
            return Err("The form does not change existing rows".to_owned());
        };
        let mut changes = Vec::new();
        for field in &form.fields {
            if let Some(value) = field.value(cx)? {
                changes.push((field.column.name.clone(), value));
            }
        }
        if changes.is_empty() {
            return Err("Change at least one column".to_owned());
        }
        self.stage_values_for_rows((result, info), &keys, &changes)
    }

    /// Stages the same values for every given row, or for none of them.
    pub(super) fn stage_values_for_rows(
        &mut self,
        (result, info): (&UiQueryResult, &UiTableInfo),
        keys: &[RowKey],
        changes: &[(String, UiCell)],
    ) -> Result<(), String> {
        let loaded: Vec<_> = (0..result.rows.len())
            .map(|row| row_key(result, info, row).ok())
            .collect();
        let staged_before = self.staged.clone();
        for key in keys {
            let staged = loaded
                .iter()
                .position(|loaded| loaded.as_ref() == Some(key))
                .ok_or_else(|| "this row is not on the loaded page anymore".to_owned())
                .and_then(|row| self.stage_row_values((result, info), row, changes));
            if let Err(error) = staged {
                self.staged = staged_before;
                return Err(format!("{}: {error}", key.label()));
            }
        }
        Ok(())
    }

    fn stage_row_values(
        &mut self,
        (result, info): (&UiQueryResult, &UiTableInfo),
        row: usize,
        changes: &[(String, UiCell)],
    ) -> Result<(), String> {
        for (name, value) in changes {
            let column = result
                .columns
                .iter()
                .position(|column| column.name == *name)
                .ok_or_else(|| format!("{name} is not loaded"))?;
            self.stage_cell_value(result, info, row, column, value.clone())?;
        }
        Ok(())
    }

    /// Stages the rows for deletion. When all of them already are, takes that back.
    pub(in crate::query_workbench) fn toggle_rows_delete(
        &mut self,
        result: &UiQueryResult,
        info: &UiTableInfo,
        rows: &[usize],
    ) -> Result<(), String> {
        let keys = rows
            .iter()
            .map(|row| row_key(result, info, *row))
            .collect::<Result<Vec<_>, _>>()?;
        if keys.iter().all(|key| self.is_key_delete_staged(key)) {
            self.staged_deletes.retain(|key| !keys.contains(key));
        } else {
            if let Some(edited) = self.staged.iter().find(|change| keys.contains(&change.key)) {
                return Err(format!(
                    "Discard the staged cell edits of {} before staging its deletion",
                    edited.key.label()
                ));
            }
            for key in keys {
                if !self.staged_deletes.contains(&key) {
                    self.staged_deletes.push(key);
                }
            }
        }
        self.close_delete_confirmation();
        self.error = None;
        Ok(())
    }
}

fn is_updatable(column: &UiTableColumn) -> bool {
    !column.is_primary_key
        && !column.is_identity
        && !column.is_generated
        && (!column.enum_labels.is_empty() || values::supports(&column.data_type))
}

#[cfg(test)]
#[path = "../tests/table_data_edit_bulk_tests.rs"]
mod tests;
