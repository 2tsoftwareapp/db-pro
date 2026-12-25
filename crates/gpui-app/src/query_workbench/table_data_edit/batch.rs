//! New rows typed, pasted or generated as a JSON array.

use std::collections::BTreeMap;

use db_pro_protocol::{UiCell, UiTableColumn, UiTableInfo};
use gpui_kit::component::input::{InputEvent, TextareaState};
use gpui_kit::{App, AppContext as _, Context, Entity, Subscription, Window};
use serde_json::value::RawValue;

use super::super::QueryWorkbench;
use super::insertion::InsertChange;
use super::panel::{batch_column, PanelForm, RowPanel};
use super::row_form::parse_column_value;
use super::TableDataEdit;

pub(in crate::query_workbench) const GENERATED_ROW_COUNTS: [usize; 4] = [5, 10, 25, 50];
/// Every row is a statement of its own; larger loads belong in the import.
const MAX_BATCH_ROWS: usize = 1_000;

/// Values stay as written, so long numbers do not lose digits on the way.
pub(super) type JsonRow = BTreeMap<String, Box<RawValue>>;

pub(in crate::query_workbench) struct BatchForm {
    pub(in crate::query_workbench) input: Entity<TextareaState>,
    /// Rows to ask the AI provider for.
    pub(in crate::query_workbench) count: usize,
    /// How many rows the text holds, or what is wrong with it. `None` while it is empty.
    pub(in crate::query_workbench) checked: Option<Result<usize, String>>,
    _typed: Subscription,
}

impl BatchForm {
    fn new(columns: &[UiTableColumn], window: &mut Window, cx: &mut Context<QueryWorkbench>) -> Self {
        let hint = example_row(columns);
        let input = cx.new(|cx| TextareaState::new(window, cx).placeholder(hint));
        let typed = cx.subscribe(&input, |workbench, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                workbench.check_batch_rows(cx);
                cx.notify();
            }
        });
        Self {
            input,
            count: GENERATED_ROW_COUNTS[0],
            checked: None,
            _typed: typed,
        }
    }

    pub(super) fn text(&self, cx: &App) -> String {
        self.input.read(cx).value().to_string()
    }

    pub(super) fn focus(&self, window: &mut Window, cx: &mut App) {
        self.input.update(cx, |input, cx| input.focus(window, cx));
    }

    pub(super) fn set_text(&mut self, text: String, window: &mut Window, cx: &mut App) {
        self.input.update(cx, |input, cx| input.set_value(text, window, cx));
    }

    pub(in crate::query_workbench) fn check(&mut self, columns: &[UiTableColumn], cx: &App) {
        let text = self.text(cx);
        self.checked = (!text.trim().is_empty()).then(|| parse_batch(&text, columns).map(|rows| rows.len()));
    }
}

/// `[{"customer_id": …, "status": …}]`, the shape the text has to have.
fn example_row(columns: &[UiTableColumn]) -> String {
    let names: Vec<String> = columns
        .iter()
        .filter(|column| batch_column(column))
        .take(3)
        .map(|column| format!("\"{}\": …", column.name))
        .collect();
    format!("[{{{}}}]", names.join(", "))
}

pub(super) fn json_rows(text: &str) -> Result<Vec<JsonRow>, String> {
    serde_json::from_str(text).map_err(|error| format!("Expected a JSON array of objects: {error}"))
}

pub(super) fn cell_from_json(value: &RawValue, column: &UiTableColumn) -> Result<UiCell, String> {
    let (name, text) = (&column.name, value.get().trim());
    let is_json = column.data_type.to_ascii_lowercase().contains("json");
    let parsed = if text == "null" {
        return if column.nullable {
            Ok(UiCell::Null)
        } else {
            Err(format!("{name} is NOT NULL"))
        };
    } else if is_json {
        parse_column_value(text, column)
    } else if text.starts_with('"') {
        serde_json::from_str::<String>(text)
            .map_err(|error| error.to_string())
            .and_then(|text| parse_column_value(&text, column))
    } else if text.starts_with(['{', '[']) {
        Err(format!("a {} column cannot hold an object or a list", column.data_type))
    } else {
        parse_column_value(text, column)
    };
    parsed.map_err(|error| format!("{name}: {error}"))
}

/// Checks every row against the table; the first problem names its row.
pub(super) fn parse_batch(text: &str, columns: &[UiTableColumn]) -> Result<Vec<InsertChange>, String> {
    let rows = json_rows(text)?;
    if rows.is_empty() {
        return Err("The list has no rows".to_owned());
    }
    if rows.len() > MAX_BATCH_ROWS {
        return Err(format!(
            "{} rows are too many for one batch; the limit is {MAX_BATCH_ROWS}",
            rows.len()
        ));
    }
    rows.iter()
        .enumerate()
        .map(|(index, row)| parse_row(row, columns).map_err(|error| format!("Row {}: {error}", index + 1)))
        .collect()
}

fn parse_row(row: &JsonRow, columns: &[UiTableColumn]) -> Result<InsertChange, String> {
    if let Some(unknown) = row
        .keys()
        .find(|name| columns.iter().all(|column| column.name != **name))
    {
        return Err(format!("the table has no column {unknown}"));
    }
    let mut change = InsertChange::default();
    for column in columns {
        let name = &column.name;
        let is_filled_in = column.is_identity || column.is_generated;
        match row.get(name) {
            Some(_) if is_filled_in => return Err(format!("{name} is filled in by the database; leave it out")),
            Some(value) => change.push(column, cell_from_json(value, column)?),
            None if is_filled_in || column.nullable || column.default.is_some() => {}
            None => return Err(format!("{name} is required")),
        }
    }
    if change.columns.is_empty() {
        return Err("give at least one value".to_owned());
    }
    Ok(change)
}

/// One row per line, with the keys in the order of the table.
pub(super) fn format_batch(rows: &[JsonRow], columns: &[UiTableColumn]) -> String {
    let position = |name: &String| columns.iter().position(|column| column.name == *name);
    let lines: Vec<String> = rows
        .iter()
        .map(|row| {
            let mut entries: Vec<_> = row.iter().collect();
            entries.sort_by_key(|(name, _)| position(name).unwrap_or(usize::MAX));
            let entries: Vec<String> = entries
                .into_iter()
                .map(|(name, value)| format!("{}: {}", serde_json::Value::from(name.as_str()), value.get()))
                .collect();
            format!("  {{{}}}", entries.join(", "))
        })
        .collect();
    format!("[\n{}\n]", lines.join(",\n"))
}

impl TableDataEdit {
    pub(in crate::query_workbench) fn open_batch_form(
        &mut self,
        columns: &[UiTableColumn],
        window: &mut Window,
        cx: &mut Context<QueryWorkbench>,
    ) {
        if !self.has_open_draft() {
            let form = BatchForm::new(columns, window, cx);
            self.open_panel(RowPanel::new(PanelForm::Batch(form), window, cx), window, cx);
        }
    }

    pub(in crate::query_workbench) fn batch_form_mut(&mut self) -> Option<&mut BatchForm> {
        match &mut self.panel.as_mut()?.form {
            PanelForm::Batch(form) => Some(form),
            PanelForm::Row(_) => None,
        }
    }

    pub(super) fn stage_batch(&mut self, info: &UiTableInfo, cx: &App) -> Result<(), String> {
        let form = self.batch_form_mut().ok_or_else(|| "The form was closed".to_owned())?;
        let rows = parse_batch(&form.text(cx), &info.columns)?;
        self.add_inserts(rows);
        Ok(())
    }
}

#[cfg(test)]
#[path = "../tests/table_data_edit_batch_tests.rs"]
mod tests;
