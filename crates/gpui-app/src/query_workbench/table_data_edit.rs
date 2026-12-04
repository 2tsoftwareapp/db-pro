use db_pro_protocol::{RequestId, UiCell, UiQueryResult, UiTableInfo, UiTableMutation};
use gpui_kit::component::input::{InputState, TextareaState};
use gpui_kit::{App, AppContext as _, Context, Entity, Window};

use super::QueryWorkbench;

mod deletion;
mod identity;
pub(in crate::query_workbench) mod insertion;
mod values;
use identity::{editable_column, row_key};
use insertion::{InsertChange, InsertRowForm};

#[derive(Clone, PartialEq, Eq)]
struct RowKey {
    columns: Vec<String>,
    values: Vec<UiCell>,
    data_types: Vec<String>,
}

#[derive(Clone)]
struct CellChange {
    column: String,
    data_type: String,
    original: UiCell,
    value: UiCell,
}

struct RowChange {
    key: RowKey,
    cells: Vec<CellChange>,
}

enum CellEditor {
    Text(Entity<InputState>),
    Binary(Entity<TextareaState>),
}

pub(super) struct TableDataEdit {
    selected_cell: Option<(usize, usize)>,
    editing_cell: Option<(usize, usize)>,
    editor: Option<CellEditor>,
    staged: Vec<RowChange>,
    staged_deletes: Vec<RowKey>,
    staged_inserts: Vec<InsertChange>,
    insert_form: Option<InsertRowForm>,
    delete_confirmation_open: bool,
    pub(super) apply_request: Option<RequestId>,
    pub(super) outcome_unknown: bool,
    pub(super) refreshed_after_unknown: bool,
    pub(super) conflict_requires_discard: bool,
    pub(super) error: Option<String>,
}

impl TableDataEdit {
    pub(super) fn new() -> Self {
        Self {
            selected_cell: None,
            editing_cell: None,
            editor: None,
            staged: Vec::new(),
            staged_deletes: Vec::new(),
            staged_inserts: Vec::new(),
            insert_form: None,
            delete_confirmation_open: false,
            apply_request: None,
            outcome_unknown: false,
            refreshed_after_unknown: false,
            conflict_requires_discard: false,
            error: None,
        }
    }

    pub(super) fn selected_cell(&self) -> Option<(usize, usize)> {
        self.selected_cell
    }

    pub(super) fn editing_cell(&self) -> Option<(usize, usize)> {
        self.editing_cell
    }

    pub(super) fn input_editor(&self) -> Option<&Entity<InputState>> {
        match self.editor.as_ref() {
            Some(CellEditor::Text(editor)) => Some(editor),
            _ => None,
        }
    }

    pub(super) fn binary_editor(&self) -> Option<&Entity<TextareaState>> {
        match self.editor.as_ref() {
            Some(CellEditor::Binary(editor)) => Some(editor),
            _ => None,
        }
    }

    pub(super) fn staged_count(&self) -> usize {
        self.staged_cell_count() + self.staged_delete_count() + self.staged_insert_count()
    }

    pub(super) fn has_open_draft(&self) -> bool {
        self.editing_cell.is_some() || self.insert_form.is_some()
    }

    pub(super) fn staged_cell_count(&self) -> usize {
        self.staged.iter().map(|row| row.cells.len()).sum()
    }

    pub(super) fn is_pending(&self) -> bool {
        self.apply_request.is_some()
    }

    pub(super) fn select_cell(&mut self, row: usize, column: usize) {
        self.selected_cell = Some((row, column));
    }

    pub(super) fn begin_edit(&mut self, row: usize, column: usize) {
        self.selected_cell = Some((row, column));
        self.editing_cell = Some((row, column));
        self.editor = None;
        self.error = None;
    }

    pub(super) fn prepare_editor(
        &mut self,
        result: &UiQueryResult,
        info: Option<&UiTableInfo>,
        window: &mut Window,
        cx: &mut Context<QueryWorkbench>,
    ) {
        let Some((row, column)) = self.editing_cell else {
            return;
        };
        if self.editor.is_some() {
            return;
        }
        let Some(info) = info else {
            self.error = Some("Table structure is still loading".to_owned());
            return;
        };
        let column_info = match editable_column(result, info, row, column) {
            Ok(column_info) => column_info,
            Err(error) => {
                self.error = Some(error);
                self.editing_cell = None;
                return;
            }
        };
        let binary = values::is_binary_type(&column_info.data_type);
        let Some(original) = result.rows.get(row).and_then(|cells| cells.get(column)) else {
            self.error = Some("The selected cell is no longer available".to_owned());
            self.editing_cell = None;
            return;
        };
        if original.is_truncated() {
            self.error = Some("This value is truncated for display and cannot be edited safely".to_owned());
            self.editing_cell = None;
            return;
        }
        let value = row_key(result, info, row)
            .ok()
            .and_then(|key| self.staged_value(&key, result.columns[column].name.as_str()))
            .unwrap_or_else(|| original.clone());
        if !values::supports(&column_info.data_type) {
            self.error = Some(format!("Editing {} values is not supported yet", column_info.data_type));
            self.editing_cell = None;
            return;
        }
        let raw = match values::editor_text(&value) {
            Ok(raw) => raw,
            Err(error) => {
                self.error = Some(error);
                self.editing_cell = None;
                return;
            }
        };
        let editor = if binary {
            let editor = cx.new(|cx| {
                TextareaState::new(window, cx)
                    .auto_grow(3, 10)
                    .placeholder("Hex bytes (00ff)")
            });
            editor.update(cx, |input, cx| input.set_value(raw, window, cx));
            CellEditor::Binary(editor)
        } else {
            let editor = cx.new(|cx| InputState::new(window, cx).placeholder("Enter value"));
            editor.update(cx, |input, cx| input.set_value(raw, window, cx));
            CellEditor::Text(editor)
        };
        self.editor = Some(editor);
    }

    pub(super) fn editor_value(&self, cx: &App) -> Option<String> {
        match self.editor.as_ref()? {
            CellEditor::Text(editor) => Some(editor.read(cx).value().to_string()),
            CellEditor::Binary(editor) => Some(editor.read(cx).value().to_string()),
        }
    }

    pub(super) fn cancel_edit(&mut self) {
        self.editing_cell = None;
        self.editor = None;
        self.error = None;
    }

    pub(super) fn stage_edit(
        &mut self,
        result: &UiQueryResult,
        info: &UiTableInfo,
        row: usize,
        column: usize,
        raw: &str,
    ) -> Result<(), String> {
        let column_info = editable_column(result, info, row, column)?;
        let value = values::parse_update_value(raw, &column_info.data_type)?;
        self.stage_cell_value(result, info, row, column, value)
    }

    pub(super) fn stage_null(
        &mut self,
        result: &UiQueryResult,
        info: &UiTableInfo,
        row: usize,
        column: usize,
    ) -> Result<(), String> {
        let column_info = editable_column(result, info, row, column)?;
        if !column_info.nullable {
            return Err(format!("{} is NOT NULL", column_info.name));
        }
        self.stage_cell_value(result, info, row, column, UiCell::Null)
    }

    fn stage_cell_value(
        &mut self,
        result: &UiQueryResult,
        info: &UiTableInfo,
        row: usize,
        column: usize,
        value: UiCell,
    ) -> Result<(), String> {
        let column_info = editable_column(result, info, row, column)?;
        let original = result
            .rows
            .get(row)
            .and_then(|cells| cells.get(column))
            .filter(|cell| !cell.is_truncated())
            .cloned()
            .ok_or_else(|| "The selected cell is unavailable or truncated".to_owned())?;
        let key = row_key(result, info, row)?;
        if self.is_key_delete_staged(&key) {
            return Err("This row is staged for deletion. Undo the deletion before editing it".to_owned());
        }
        self.stage_value(
            key,
            CellChange {
                column: column_info.name.clone(),
                data_type: column_info.data_type.clone(),
                original,
                value,
            },
        );
        self.cancel_edit();
        Ok(())
    }

    fn stage_value(&mut self, key: RowKey, change: CellChange) {
        let CellChange {
            column,
            data_type,
            original,
            value,
        } = change;
        let Some(row) = self.staged.iter_mut().find(|row| row.key == key) else {
            if value != original {
                self.staged.push(RowChange {
                    key,
                    cells: vec![CellChange {
                        column,
                        data_type,
                        original,
                        value,
                    }],
                });
            }
            return;
        };
        if let Some(index) = row.cells.iter().position(|cell| cell.column == column) {
            if value == row.cells[index].original {
                row.cells.remove(index);
            } else {
                row.cells[index].value = value;
            }
        } else if value != original {
            row.cells.push(CellChange {
                column,
                data_type,
                original,
                value,
            });
        }
        self.staged.retain(|row| !row.cells.is_empty());
    }

    fn staged_value(&self, key: &RowKey, column: &str) -> Option<UiCell> {
        self.staged
            .iter()
            .find(|row| row.key == *key)?
            .cells
            .iter()
            .find(|cell| cell.column == column)
            .map(|cell| cell.value.clone())
    }

    pub(super) fn overlay(&self, result: &mut UiQueryResult, info: &UiTableInfo) {
        if self.outcome_unknown {
            return;
        }
        let keys: Vec<_> = (0..result.rows.len())
            .map(|row_index| row_key(result, info, row_index).ok())
            .collect();
        for (row_index, key) in keys.into_iter().enumerate() {
            let Some(key) = key else {
                continue;
            };
            let Some(change) = self.staged.iter().find(|change| change.key == key) else {
                continue;
            };
            for cell in &change.cells {
                let Some(column_index) = result.columns.iter().position(|column| column.name == cell.column) else {
                    continue;
                };
                if let Some(value) = result.rows.get_mut(row_index).and_then(|row| row.get_mut(column_index)) {
                    *value = cell.value.clone();
                }
            }
        }
    }

    pub(super) fn mutations(&self) -> Vec<UiTableMutation> {
        let mut mutations = self
            .staged
            .iter()
            .map(|row| UiTableMutation::Update {
                columns: row.cells.iter().map(|cell| cell.column.clone()).collect(),
                data_types: row.cells.iter().map(|cell| cell.data_type.clone()).collect(),
                values: row.cells.iter().map(|cell| cell.value.clone()).collect(),
                original_values: row.cells.iter().map(|cell| cell.original.clone()).collect(),
                pk_columns: row.key.columns.clone(),
                pk_values: row.key.values.clone(),
                pk_data_types: row.key.data_types.clone(),
            })
            .collect::<Vec<_>>();
        mutations.extend(self.delete_mutations());
        mutations.extend(self.insert_mutations());
        mutations
    }

    pub(super) fn clear(&mut self) {
        self.staged.clear();
        self.clear_deletes();
        self.clear_inserts();
        self.outcome_unknown = false;
        self.refreshed_after_unknown = false;
        self.conflict_requires_discard = false;
        self.apply_request = None;
        self.error = None;
        self.cancel_edit();
    }

    pub(super) fn reset_selection(&mut self) {
        self.selected_cell = None;
        self.cancel_edit();
    }
}
