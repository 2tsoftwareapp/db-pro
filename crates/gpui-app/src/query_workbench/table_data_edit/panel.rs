//! The panel beside the grid that adds or changes rows, and its AI suggestions.

use db_pro_core::domain::table_fill::{TableFillColumn, TableFillRequest};
use db_pro_protocol::{RequestId, UiCell, UiQueryResult, UiTableColumn, UiTableInfo};
use gpui_kit::component::input::InputState;
use gpui_kit::{App, AppContext as _, Context, Entity, Window};

use super::super::QueryWorkbench;
use super::batch::{cell_from_json, format_batch, json_rows, BatchForm};
use super::row_form::{FieldMode, RowForm, RowFormPurpose};
use super::values::editor_text;
use super::{identity::row_key, TableDataEdit};

/// Loaded rows sent to the AI provider when the person allows it.
pub(in crate::query_workbench) const EXAMPLE_ROWS: usize = 5;
/// Longer values say little more about how a column is used.
const EXAMPLE_CHARS: usize = 200;

pub(in crate::query_workbench) enum PanelForm {
    Row(RowForm),
    Batch(BatchForm),
}

pub(in crate::query_workbench) struct RowPanel {
    pub(in crate::query_workbench) form: PanelForm,
    pub(in crate::query_workbench) fill: FillState,
}

pub(in crate::query_workbench) struct FillState {
    pub(in crate::query_workbench) instructions: Entity<InputState>,
    pub(in crate::query_workbench) sends_rows: bool,
    /// Waits for the person to allow sending anything to the provider.
    pub(in crate::query_workbench) asking: Option<FillTarget>,
    pub(in crate::query_workbench) pending: Option<PendingFill>,
    pub(in crate::query_workbench) error: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::query_workbench) enum FillTarget {
    /// Every field without a value yet.
    EmptyFields,
    Field(String),
    Batch,
}

pub(in crate::query_workbench) struct PendingFill {
    pub(in crate::query_workbench) request_id: RequestId,
    pub(in crate::query_workbench) target: FillTarget,
    /// What the filled fields held when the request was sent.
    before: Vec<(String, FieldMode, String)>,
    batch_before: String,
    /// The suggested rows, until the next render puts them into the form.
    pub(in crate::query_workbench) answer: Option<String>,
}

impl RowPanel {
    pub(super) fn new(form: PanelForm, window: &mut Window, cx: &mut Context<QueryWorkbench>) -> Self {
        let instructions = cx.new(|cx| InputState::new(window, cx).placeholder("Describe the values (optional)"));
        Self {
            form,
            fill: FillState {
                instructions,
                sends_rows: false,
                asking: None,
                pending: None,
                error: None,
            },
        }
    }
}

impl RowForm {
    /// The columns a request is about. Columns with a default keep it unless asked for by name.
    fn wanted(&self, target: &FillTarget, cx: &App) -> Vec<&UiTableColumn> {
        self.fields
            .iter()
            .filter(|field| match target {
                FillTarget::Field(name) => field.column.name == *name,
                FillTarget::EmptyFields => match field.mode {
                    FieldMode::Null => !numbers_itself(&field.column),
                    FieldMode::Value => field.text(cx).is_empty(),
                    FieldMode::Default | FieldMode::Keep => false,
                },
                FillTarget::Batch => false,
            })
            .map(|field| &field.column)
            .collect()
    }

    fn given(&self, wanted: &[&UiTableColumn], cx: &App) -> Vec<(String, String)> {
        self.fields
            .iter()
            .filter(|field| field.mode == FieldMode::Value && !wanted.contains(&&field.column))
            .map(|field| (field.column.name.clone(), field.text(cx)))
            .filter(|(_, text)| !text.is_empty())
            .collect()
    }
}

fn fill_column(column: &UiTableColumn, info: &UiTableInfo) -> TableFillColumn {
    let references = info.foreign_keys.iter().find_map(|key| {
        let position = key.from_columns.iter().position(|name| *name == column.name)?;
        let target = key.to_columns.get(position)?;
        Some(format!("{}.{}({target})", key.to_schema, key.to_table))
    });
    TableFillColumn {
        name: column.name.clone(),
        data_type: column.data_type.clone(),
        nullable: column.nullable,
        allowed_values: column.enum_labels.clone(),
        references,
    }
}

/// The given rows as text, without binary and cut-off values.
fn example_rows(result: &UiQueryResult, rows: &[usize]) -> Vec<Vec<(String, String)>> {
    rows.iter()
        .take(EXAMPLE_ROWS)
        .filter_map(|row| result.rows.get(*row))
        .map(|cells| {
            let named = result.columns.iter().zip(cells);
            named
                .filter(|(_, cell)| !matches!(cell, UiCell::Null | UiCell::Bytes(_)) && !cell.is_truncated())
                .filter_map(|(column, cell)| {
                    let text = editor_text(cell).ok()?.chars().take(EXAMPLE_CHARS).collect();
                    Some((column.name.clone(), text))
                })
                .collect()
        })
        .collect()
}

impl TableDataEdit {
    /// Opens the panel with the keyboard in it, so Escape and Save work from the start.
    pub(super) fn open_panel(&mut self, panel: RowPanel, window: &mut Window, cx: &mut App) {
        match &panel.form {
            PanelForm::Batch(batch) => batch.focus(window, cx),
            PanelForm::Row(form) => {
                let first = form
                    .fields
                    .first()
                    .map_or(&panel.fill.instructions, |field| &field.input);
                first.update(cx, |input, cx| input.focus(window, cx));
            }
        }
        self.error = None;
        self.panel = Some(panel);
    }

    pub(in crate::query_workbench) fn panel(&self) -> Option<&RowPanel> {
        self.panel.as_ref()
    }

    pub(in crate::query_workbench) fn panel_mut(&mut self) -> Option<&mut RowPanel> {
        self.panel.as_mut()
    }

    pub(super) fn row_form(&self) -> Option<&RowForm> {
        match &self.panel.as_ref()?.form {
            PanelForm::Row(form) => Some(form),
            PanelForm::Batch(_) => None,
        }
    }

    fn row_form_mut(&mut self) -> Option<&mut RowForm> {
        match &mut self.panel.as_mut()?.form {
            PanelForm::Row(form) => Some(form),
            PanelForm::Batch(_) => None,
        }
    }

    /// Closes the panel; returns the AI request nobody waits for anymore.
    pub(in crate::query_workbench) fn close_panel(&mut self) -> Option<RequestId> {
        let panel = self.panel.take()?;
        self.return_focus = true;
        self.error = None;
        panel.fill.pending.map(|pending| pending.request_id)
    }

    /// Typing into a field means that value, not the column's default.
    pub(in crate::query_workbench) fn use_typed_field_value(&mut self, index: usize, input: &Entity<InputState>) {
        let field = self.row_form_mut().and_then(|form| form.fields.get_mut(index));
        if let Some(field) = field.filter(|field| field.input == *input) {
            field.mode = FieldMode::Value;
        }
    }

    pub(in crate::query_workbench) fn cycle_field_mode(&mut self, index: usize) {
        if let Some(form) = self.row_form_mut() {
            form.cycle_mode(index);
        }
    }

    /// Stages what the panel holds, all of it or nothing.
    pub(in crate::query_workbench) fn stage_panel(
        &mut self,
        result: &UiQueryResult,
        info: &UiTableInfo,
        cx: &App,
    ) -> Result<(), String> {
        let is_update = self.row_form().map(|form| form.update_count().is_some());
        match is_update {
            Some(true) => self.stage_row_updates(result, info, cx),
            Some(false) => self.stage_new_row(cx),
            None => self.stage_batch(info, cx),
        }
    }

    /// Describes the wanted values, and remembers what they would replace.
    pub(in crate::query_workbench) fn build_fill(
        &self,
        target: &FillTarget,
        info: &UiTableInfo,
        result: Option<&UiQueryResult>,
        cx: &App,
    ) -> Result<TableFillRequest, String> {
        let panel = self.panel.as_ref().ok_or_else(|| "The form was closed".to_owned())?;
        let (wanted, given, rows, examples) = match &panel.form {
            PanelForm::Row(form) => {
                let wanted = form.wanted(target, cx);
                let given = form.given(&wanted, cx);
                (wanted, given, 1, self.example_positions(form, result, info))
            }
            PanelForm::Batch(batch) => {
                let columns = info.columns.iter();
                let wanted = columns.filter(|column| batch_column(column)).collect();
                (wanted, Vec::new(), batch.count, (0..EXAMPLE_ROWS).collect())
            }
        };
        if wanted.is_empty() {
            return Err("Every field has a value or a default. Use the button beside a field to replace it".to_owned());
        }
        let examples = result
            .filter(|_| panel.fill.sends_rows)
            .map_or_else(Vec::new, |result| example_rows(result, &examples));
        Ok(TableFillRequest {
            driver: String::new(),
            table: format!("{}.{}", info.schema, info.name),
            rows,
            columns: wanted.into_iter().map(|column| fill_column(column, info)).collect(),
            checks: info
                .check_constraints
                .iter()
                .map(|check| check.definition.clone())
                .collect(),
            given,
            examples,
            instructions: panel.fill.instructions.read(cx).value().trim().to_owned(),
        })
    }

    /// The rows being changed, or the first loaded ones for a new row.
    fn example_positions(&self, form: &RowForm, result: Option<&UiQueryResult>, info: &UiTableInfo) -> Vec<usize> {
        let RowFormPurpose::Update(keys) = &form.purpose else {
            return (0..EXAMPLE_ROWS).collect();
        };
        let Some(result) = result else {
            return Vec::new();
        };
        (0..result.rows.len())
            .filter(|row| row_key(result, info, *row).is_ok_and(|key| keys.contains(&key)))
            .take(EXAMPLE_ROWS)
            .collect()
    }

    pub(in crate::query_workbench) fn fill_sent(&mut self, request_id: RequestId, target: FillTarget, cx: &App) {
        let Some(panel) = &mut self.panel else {
            return;
        };
        let (before, batch_before) = match &panel.form {
            PanelForm::Row(form) => {
                let wanted = form.wanted(&target, cx);
                let fields = form.fields.iter().filter(|field| wanted.contains(&&field.column));
                let before = fields.map(|field| (field.column.name.clone(), field.mode, field.text(cx)));
                (before.collect(), String::new())
            }
            PanelForm::Batch(batch) => (Vec::new(), batch.text(cx)),
        };
        panel.fill.error = None;
        panel.fill.pending = Some(PendingFill {
            request_id,
            target,
            before,
            batch_before,
            answer: None,
        });
    }

    /// Puts suggested values into the form. Fields edited meanwhile keep what was typed.
    pub(in crate::query_workbench) fn apply_fill_answer(
        &mut self,
        columns: &[UiTableColumn],
        window: &mut Window,
        cx: &mut App,
    ) {
        let Some(panel) = &mut self.panel else {
            return;
        };
        let Some(pending) = panel.fill.pending.take_if(|pending| pending.answer.is_some()) else {
            return;
        };
        let rows_json = pending.answer.as_deref().unwrap_or_default();
        let received = match &mut panel.form {
            PanelForm::Row(form) => fill_fields(form, &pending.before, rows_json, (window, cx)),
            PanelForm::Batch(batch) if batch.text(cx) != pending.batch_before => Err(
                "The rows were edited while the suggestion was on its way. Generate again to replace them".to_owned(),
            ),
            PanelForm::Batch(batch) => json_rows(rows_json).map(|rows| {
                batch.set_text(format_batch(&rows, columns), window, cx);
                batch.check(columns, cx);
            }),
        };
        panel.fill.error = received.err();
    }
}

/// Columns a generated row may set: the database numbers and computes the others itself.
pub(super) fn batch_column(column: &UiTableColumn) -> bool {
    !column.is_identity && !column.is_generated && !numbers_itself(column)
}

/// A key with a default, or SQLite's `INTEGER PRIMARY KEY`, which takes the next number for NULL.
fn numbers_itself(column: &UiTableColumn) -> bool {
    let is_row_id = column.nullable && column.data_type.eq_ignore_ascii_case("integer");
    column.is_primary_key && (column.default.is_some() || is_row_id)
}

fn fill_fields(
    form: &mut RowForm,
    before: &[(String, FieldMode, String)],
    rows_json: &str,
    (window, cx): (&mut Window, &mut App),
) -> Result<(), String> {
    let rows = json_rows(rows_json)?;
    let row = rows
        .first()
        .ok_or_else(|| "The AI provider suggested no values".to_owned())?;
    let mut problems = Vec::new();
    for (name, mode, text) in before {
        let Some(field) = form.fields.iter_mut().find(|field| field.column.name == *name) else {
            continue;
        };
        if field.mode != *mode || field.text(cx) != *text {
            continue;
        }
        let set = match row.get(name) {
            None => Err(format!("{name}: no value was suggested")),
            Some(value) => cell_from_json(value, &field.column).and_then(|cell| field.set_cell(&cell, window, cx)),
        };
        problems.extend(set.err());
    }
    if problems.is_empty() {
        Ok(())
    } else {
        Err(format!("Some suggestions do not fit. {}", problems.join("; ")))
    }
}

#[cfg(test)]
#[path = "../tests/table_data_edit_panel_tests.rs"]
mod tests;
