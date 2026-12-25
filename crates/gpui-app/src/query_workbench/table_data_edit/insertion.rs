use db_pro_protocol::{UiCell, UiQueryResult, UiTableColumn, UiTableInfo, UiTableMutation};
use gpui_kit::{App, Context, Window};

use super::super::QueryWorkbench;
use super::panel::{PanelForm, RowPanel};
use super::row_form::{parse_column_value, FieldMode, RowForm, RowFormPurpose};
use super::{values, TableDataEdit};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct InsertChange {
    pub(super) columns: Vec<String>,
    pub(super) data_types: Vec<String>,
    pub(super) values: Vec<UiCell>,
}

impl InsertChange {
    pub(super) fn push(&mut self, column: &UiTableColumn, value: UiCell) {
        self.columns.push(column.name.clone());
        self.data_types.push(column.data_type.clone());
        self.values.push(value);
    }

    /// The columns that get a value; the rest take their defaults.
    pub(super) fn summary(&self) -> String {
        self.columns
            .iter()
            .zip(&self.values)
            .map(|(column, value)| format!("{column} = {}", values::format_cell_preview(value)))
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// The new row as the grid shows it; `None` is a value the database fills in.
    pub(super) fn preview_row(&self, columns: &[db_pro_protocol::UiColumn]) -> Vec<Option<UiCell>> {
        let mut row = vec![None; columns.len()];
        for (name, value) in self.columns.iter().zip(self.values.iter()) {
            if let Some(index) = columns.iter().position(|column| column.name == *name) {
                row[index] = Some(value.clone());
            }
        }
        row
    }
}

fn insert_form(columns: &[UiTableColumn], window: &mut Window, cx: &mut Context<QueryWorkbench>) -> RowForm {
    let columns = columns
        .iter()
        .filter(|column| !column.is_identity && !column.is_generated)
        .map(|column| (column.clone(), column_hint(column)))
        .collect();
    RowForm::new(RowFormPurpose::Insert, columns, window, cx)
}

fn column_hint(column: &UiTableColumn) -> String {
    if !column.enum_labels.is_empty() {
        return column.enum_labels.join(", ");
    }
    let without_default = if column.nullable {
        "NULL"
    } else if parse_column_value("", column).is_ok() {
        "Empty text"
    } else {
        "Required"
    };
    column.default.clone().unwrap_or_else(|| without_default.to_owned())
}

impl TableDataEdit {
    pub(in crate::query_workbench) fn open_duplicate_form(
        &mut self,
        row: usize,
        result: &UiQueryResult,
        info: &UiTableInfo,
        window: &mut Window,
        cx: &mut Context<QueryWorkbench>,
    ) -> Result<(), String> {
        if self.has_open_draft() {
            return Err("Finish the current edit before duplicating a row".to_owned());
        }
        let source = result
            .rows
            .get(row)
            .ok_or_else(|| "The selected row is no longer available".to_owned())?;
        let mut form = insert_form(&info.columns, window, cx);
        for field in &mut form.fields {
            let name = field.column.name.clone();
            if field.column.is_primary_key {
                field.mode = if field.column.default.is_some() {
                    FieldMode::Default
                } else {
                    FieldMode::Value
                };
                continue;
            }
            let index = result
                .columns
                .iter()
                .position(|column| column.name == name)
                .ok_or_else(|| format!("Column {name} is missing from the loaded row"))?;
            let cell = source
                .get(index)
                .ok_or_else(|| format!("Column {name} has no row value"))?;
            if cell.is_truncated() {
                return Err(format!("{name} is loaded only in part and cannot be copied"));
            }
            // The copy keeps the source's own values, also where the column has a default.
            field.set_cell(cell, window, cx)?;
        }
        self.open_panel(RowPanel::new(PanelForm::Row(form), window, cx), window, cx);
        Ok(())
    }

    pub(in crate::query_workbench) fn staged_insert_rows(
        &self,
        columns: &[db_pro_protocol::UiColumn],
    ) -> Vec<Vec<Option<UiCell>>> {
        self.staged_inserts
            .iter()
            .map(|insert| insert.preview_row(columns))
            .collect()
    }

    pub(in crate::query_workbench) fn stage_capture_insert(&mut self, columns: &[UiTableColumn], values: &[UiCell]) {
        if columns.len() != values.len() {
            return;
        }
        let mut change = InsertChange::default();
        for (column, value) in columns.iter().zip(values) {
            change.push(column, value.clone());
        }
        self.staged_inserts.push(change);
    }

    pub(in crate::query_workbench) fn open_insert_form(
        &mut self,
        columns: &[UiTableColumn],
        window: &mut Window,
        cx: &mut Context<QueryWorkbench>,
    ) {
        if !self.has_open_draft() {
            let form = insert_form(columns, window, cx);
            self.open_panel(RowPanel::new(PanelForm::Row(form), window, cx), window, cx);
        }
    }

    pub(super) fn stage_new_row(&mut self, cx: &App) -> Result<(), String> {
        let form = self.row_form().ok_or_else(|| "The new row form is closed".to_owned())?;
        let mut change = InsertChange::default();
        for field in &form.fields {
            if let Some(value) = field.value(cx)? {
                change.push(&field.column, value);
            }
        }
        if change.columns.is_empty() {
            return Err("Provide at least one value; default-only inserts are not supported yet".to_owned());
        }
        self.add_inserts(vec![change]);
        Ok(())
    }

    pub(super) fn add_inserts(&mut self, rows: Vec<InsertChange>) {
        self.staged_inserts.extend(rows);
        self.insert_staged = true;
    }

    pub(in crate::query_workbench) fn staged_insert_count(&self) -> usize {
        self.staged_inserts.len()
    }

    pub(super) fn insert_mutations(&self) -> Vec<UiTableMutation> {
        self.staged_inserts
            .iter()
            .map(|change| UiTableMutation::Insert {
                columns: change.columns.clone(),
                data_types: change.data_types.clone(),
                values: change.values.clone(),
            })
            .collect()
    }
}

#[cfg(test)]
#[path = "../tests/table_data_edit_insertion_tests.rs"]
mod tests;
