use db_pro_protocol::{UiCell, UiTableColumn, UiTableMutation};
use gpui_kit::component::input::InputState;
use gpui_kit::{App, AppContext as _, Context, Entity, Window};

use super::{TableDataEdit, values};

#[derive(Clone)]
pub(super) struct InsertChange {
    columns: Vec<String>,
    data_types: Vec<String>,
    values: Vec<UiCell>,
}

pub(in crate::query_workbench) struct InsertRowForm {
    fields: Vec<InsertField>,
}

struct InsertField {
    column: UiTableColumn,
    input: Entity<InputState>,
    mode: InsertValueMode,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum InsertValueMode {
    Value,
    Null,
    Default,
}

impl TableDataEdit {
    pub(in crate::query_workbench) fn open_insert_form(
        &mut self,
        columns: &[UiTableColumn],
        window: &mut Window,
        cx: &mut Context<super::QueryWorkbench>,
    ) {
        if self.insert_form.is_some() || self.editing_cell.is_some() {
            return;
        }
        self.error = None;
        self.insert_form = Some(InsertRowForm::new(columns, window, cx));
    }

    pub(in crate::query_workbench) fn insert_form(&self) -> Option<&InsertRowForm> {
        self.insert_form.as_ref()
    }

    pub(in crate::query_workbench) fn cancel_insert_form(&mut self) {
        self.insert_form = None;
        self.error = None;
    }

    pub(in crate::query_workbench) fn cycle_insert_field_mode(&mut self, index: usize) {
        let Some(field) = self.insert_form.as_mut().and_then(|form| form.fields.get_mut(index)) else {
            return;
        };
        let mut modes = vec![InsertValueMode::Value];
        if field.column.nullable {
            modes.push(InsertValueMode::Null);
        }
        if field.column.default.is_some() {
            modes.push(InsertValueMode::Default);
        }
        let current = modes.iter().position(|mode| *mode == field.mode).unwrap_or(0);
        field.mode = modes[(current + 1) % modes.len()];
    }

    pub(in crate::query_workbench) fn stage_insert(&mut self, cx: &App) -> Result<(), String> {
        let form = self
            .insert_form
            .as_ref()
            .ok_or_else(|| "The new row form is closed".to_owned())?;
        let mut change = InsertChange {
            columns: Vec::new(),
            data_types: Vec::new(),
            values: Vec::new(),
        };
        for field in &form.fields {
            let value = match field.mode {
                InsertValueMode::Default => continue,
                InsertValueMode::Null if field.column.nullable => UiCell::Null,
                InsertValueMode::Null => return Err(format!("{} is NOT NULL", field.column.name)),
                InsertValueMode::Value => {
                    if !values::supports(&field.column.data_type) {
                        return Err(format!(
                            "Inserting {} values is not supported yet",
                            field.column.data_type
                        ));
                    }
                    let raw = field.input.read(cx).value().to_string();
                    values::parse_update_value(&raw, &field.column.data_type)?
                }
            };
            change.columns.push(field.column.name.clone());
            change.data_types.push(field.column.data_type.clone());
            change.values.push(value);
        }
        if change.columns.is_empty() {
            return Err("Provide at least one value; default-only inserts are not supported yet".to_owned());
        }
        self.staged_inserts.push(change);
        self.insert_form = None;
        self.error = None;
        Ok(())
    }

    pub(in crate::query_workbench) fn staged_insert_count(&self) -> usize {
        self.staged_inserts.len()
    }

    pub(in crate::query_workbench) fn clear_inserts(&mut self) {
        self.staged_inserts.clear();
        self.insert_form = None;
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

impl InsertRowForm {
    fn new(columns: &[UiTableColumn], window: &mut Window, cx: &mut Context<super::QueryWorkbench>) -> Self {
        let fields = columns
            .iter()
            .filter(|column| !column.is_identity && !column.is_generated)
            .cloned()
            .map(|column| {
                let input = cx.new(|cx| InputState::new(window, cx).placeholder(format!("{} value", column.name)));
                let mode = if column.default.is_some() {
                    InsertValueMode::Default
                } else if column.nullable {
                    InsertValueMode::Null
                } else {
                    InsertValueMode::Value
                };
                InsertField { column, input, mode }
            })
            .collect();
        Self { fields }
    }

    pub(in crate::query_workbench) fn fields(
        &self,
    ) -> impl Iterator<Item = (&UiTableColumn, &Entity<InputState>, &'static str)> {
        self.fields.iter().map(|field| {
            let mode = match field.mode {
                InsertValueMode::Value => "Value",
                InsertValueMode::Null => "NULL",
                InsertValueMode::Default => "Default",
            };
            (&field.column, &field.input, mode)
        })
    }

    pub(in crate::query_workbench) fn is_empty(&self) -> bool {
        self.fields.is_empty()
    }

    pub(in crate::query_workbench) fn can_stage(&self) -> bool {
        self.fields.iter().any(|field| field.mode != InsertValueMode::Default)
    }
}
