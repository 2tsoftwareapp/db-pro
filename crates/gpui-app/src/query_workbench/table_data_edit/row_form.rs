//! One value per column, for a new row or for every row that is being updated.

use db_pro_protocol::{UiCell, UiTableColumn};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{App, AppContext as _, Context, Entity, Subscription, Window};

use super::super::QueryWorkbench;
use super::{values, RowKey};

pub(in crate::query_workbench) struct RowForm {
    pub(super) purpose: RowFormPurpose,
    pub(super) fields: Vec<RowField>,
}

/// What staging the form does.
#[derive(Clone, PartialEq, Eq)]
pub(super) enum RowFormPurpose {
    Insert,
    /// Changes these rows. They are named by key, because the page can be read again meanwhile.
    Update(Vec<RowKey>),
}

pub(in crate::query_workbench) struct RowField {
    pub(in crate::query_workbench) column: UiTableColumn,
    pub(in crate::query_workbench) input: Entity<InputState>,
    pub(in crate::query_workbench) mode: FieldMode,
    _typed: Subscription,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::query_workbench) enum FieldMode {
    Value,
    Null,
    /// A new row leaves the value to the database.
    Default,
    /// An updated row stays as it is.
    Keep,
}

impl FieldMode {
    pub(in crate::query_workbench) fn label(self) -> &'static str {
        match self {
            Self::Value => "Value",
            Self::Null => "NULL",
            Self::Default => "Default",
            Self::Keep => "Keep",
        }
    }
}

/// The modes a click steps through.
pub(super) fn field_modes(column: &UiTableColumn, is_update: bool) -> Vec<FieldMode> {
    let mut modes = Vec::with_capacity(3);
    if is_update {
        modes.push(FieldMode::Keep);
    }
    modes.push(FieldMode::Value);
    if column.nullable {
        modes.push(FieldMode::Null);
    }
    if !is_update && column.default.is_some() {
        modes.push(FieldMode::Default);
    }
    modes
}

fn first_mode(column: &UiTableColumn, is_update: bool) -> FieldMode {
    if is_update {
        FieldMode::Keep
    } else if column.default.is_some() {
        FieldMode::Default
    } else if column.nullable {
        FieldMode::Null
    } else {
        FieldMode::Value
    }
}

/// Turns typed text into a value of the column.
pub(super) fn parse_column_value(raw: &str, column: &UiTableColumn) -> Result<UiCell, String> {
    if !column.enum_labels.is_empty() {
        return values::enum_value(raw.trim(), &column.enum_labels);
    }
    if !values::supports(&column.data_type) {
        return Err(format!("{} values cannot be entered here yet", column.data_type));
    }
    values::parse_update_value(raw, &column.data_type)
}

/// An empty field was most likely forgotten, which is all there is to say about it.
fn value_problem(name: &str, text: &str, error: &str) -> String {
    if text.trim().is_empty() {
        format!("{name} needs a value")
    } else {
        format!("{name}: {error}")
    }
}

impl RowField {
    pub(in crate::query_workbench) fn text(&self, cx: &App) -> String {
        self.input.read(cx).value().to_string()
    }

    /// The value to write, or `None` when the column is left out of the statement.
    pub(super) fn value(&self, cx: &App) -> Result<Option<UiCell>, String> {
        let name = &self.column.name;
        match self.mode {
            FieldMode::Default | FieldMode::Keep => Ok(None),
            FieldMode::Null if self.column.nullable => Ok(Some(UiCell::Null)),
            FieldMode::Null => Err(format!("{name} is NOT NULL")),
            FieldMode::Value => {
                let text = self.text(cx);
                parse_column_value(&text, &self.column)
                    .map(Some)
                    .map_err(|error| value_problem(name, &text, &error))
            }
        }
    }

    pub(super) fn set_cell(&mut self, cell: &UiCell, window: &mut Window, cx: &mut App) -> Result<(), String> {
        let text = values::editor_text(cell)?;
        self.mode = if *cell == UiCell::Null {
            FieldMode::Null
        } else {
            FieldMode::Value
        };
        self.input.update(cx, |input, cx| input.set_value(text, window, cx));
        Ok(())
    }
}

impl RowForm {
    /// `columns` come with the hint shown while their field is empty.
    pub(super) fn new(
        purpose: RowFormPurpose,
        columns: Vec<(UiTableColumn, String)>,
        window: &mut Window,
        cx: &mut Context<QueryWorkbench>,
    ) -> Self {
        let is_update = matches!(purpose, RowFormPurpose::Update(_));
        let fields = columns
            .into_iter()
            .enumerate()
            .map(|(index, (column, hint))| {
                let input = cx.new(|cx| InputState::new(window, cx).placeholder(hint));
                let typed = cx.subscribe(&input, move |workbench, input, event: &InputEvent, cx| {
                    if matches!(event, InputEvent::Change) && !input.read(cx).value().is_empty() {
                        workbench.use_typed_field_value(index, &input);
                        cx.notify();
                    }
                });
                RowField {
                    mode: first_mode(&column, is_update),
                    column,
                    input,
                    _typed: typed,
                }
            })
            .collect();
        Self { purpose, fields }
    }

    pub(in crate::query_workbench) fn fields(&self) -> &[RowField] {
        &self.fields
    }

    /// How many existing rows the form changes; `None` for a new row.
    pub(in crate::query_workbench) fn update_count(&self) -> Option<usize> {
        match &self.purpose {
            RowFormPurpose::Insert => None,
            RowFormPurpose::Update(keys) => Some(keys.len()),
        }
    }

    /// The changed rows by key, at most `limit` of them.
    pub(in crate::query_workbench) fn row_labels(&self, limit: usize) -> Vec<String> {
        match &self.purpose {
            RowFormPurpose::Insert => Vec::new(),
            RowFormPurpose::Update(keys) => keys.iter().take(limit).map(RowKey::label).collect(),
        }
    }

    /// Whether any column would be written.
    pub(in crate::query_workbench) fn can_stage(&self) -> bool {
        self.fields
            .iter()
            .any(|field| matches!(field.mode, FieldMode::Value | FieldMode::Null))
    }

    pub(super) fn cycle_mode(&mut self, index: usize) {
        let is_update = matches!(self.purpose, RowFormPurpose::Update(_));
        let Some(field) = self.fields.get_mut(index) else {
            return;
        };
        let modes = field_modes(&field.column, is_update);
        let current = modes.iter().position(|mode| *mode == field.mode).unwrap_or(0);
        field.mode = modes[(current + 1) % modes.len()];
    }
}

#[cfg(test)]
#[path = "../tests/table_data_edit_row_form_tests.rs"]
mod tests;
