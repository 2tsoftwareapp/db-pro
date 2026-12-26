//! The Export button of a grid, and clipboard helpers over
//! `db_pro_core::application::result_export`.

use db_pro_core::application::delimited_transfer::guard_csv_field;
use db_pro_core::application::result_export::{
    format_clipboard_cell, format_clipboard_row, format_clipboard_rows, format_clipboard_rows_with_headers, ExportCell,
    ExportColumn,
};
pub(crate) use db_pro_core::application::result_export::{ExportFormat, ExportNullMode};
use db_pro_protocol::{UiCell, UiColumn, UiQueryResult};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, DropdownButton},
    menu::{PopupMenu, PopupMenuItem},
    Sizable as _,
};
use gpui_kit::{AnyElement, App, ClipboardItem, Context, IntoElement as _, WeakEntity};

use super::export_panel::ExportRequest;
use super::QueryWorkbench;

/// RFC 4180 with the shared spreadsheet formula guard; NULL becomes an empty field.
/// Preserved for existing callers such as `saved_tasks::export`.
fn csv_field(value: &str, delimiter: char) -> String {
    let guarded = guard_csv_field(value);
    if guarded.contains([delimiter, '"', '\n', '\r']) {
        format!("\"{}\"", guarded.replace('"', "\"\""))
    } else {
        guarded.into_owned()
    }
}

pub(crate) fn delimited(result: &UiQueryResult, delimiter: char) -> String {
    let separator = delimiter.to_string();
    let header = result.columns.iter().map(|column| csv_field(&column.name, delimiter));
    let mut output = header.collect::<Vec<_>>().join(&separator);
    output.push_str("\r\n");
    for row in &result.rows {
        let fields = row.iter().map(|cell| match cell {
            UiCell::Null => String::new(),
            UiCell::Boolean(value) => value.to_string(),
            UiCell::Number(value) | UiCell::Text(value) | UiCell::Json(value) | UiCell::Bytes(value) => {
                csv_field(value, delimiter)
            }
        });
        output.push_str(&fields.collect::<Vec<_>>().join(&separator));
        output.push_str("\r\n");
    }
    output
}

pub(crate) fn ui_columns_to_export_columns(columns: &[UiColumn]) -> Vec<ExportColumn<'_>> {
    columns
        .iter()
        .map(|col| ExportColumn {
            name: col.name.as_str(),
            data_type: col.data_type.as_str(),
            nullable: col.nullable,
        })
        .collect()
}

pub(crate) fn ui_cell_to_export_cell(cell: &UiCell) -> ExportCell<'_> {
    match cell {
        UiCell::Null => ExportCell::Null,
        UiCell::Boolean(value) => ExportCell::Bool(*value),
        UiCell::Number(value) => ExportCell::Number(value.as_str()),
        UiCell::Text(value) => ExportCell::Text(value.as_str()),
        UiCell::Json(value) => ExportCell::Json(value.as_str()),
        UiCell::Bytes(value) => ExportCell::Bytes(value.as_str()),
    }
}

pub(crate) fn ui_rows_to_export_rows(rows: &[Vec<UiCell>]) -> Vec<Vec<ExportCell<'_>>> {
    rows.iter()
        .map(|row| row.iter().map(ui_cell_to_export_cell).collect())
        .collect()
}

/// Format a single cell for clipboard copy (`NULL` -> `\N`, preserving `""`).
#[allow(dead_code)] // Wired in Wave 4B cell context menu.
pub(crate) fn format_copy_cell(cell: &UiCell) -> String {
    format_clipboard_cell(&ui_cell_to_export_cell(cell))
}

/// Format a single row as tab-delimited clipboard text.
#[allow(dead_code)] // Wired in Wave 4B row context menu.
pub(crate) fn format_copy_row(column_count: usize, row: &[UiCell]) -> String {
    let cells: Vec<ExportCell<'_>> = row.iter().map(ui_cell_to_export_cell).collect();
    format_clipboard_row(column_count, &cells)
}

/// Format visible/selected rows as tab-delimited clipboard text (optionally with headers).
pub(crate) fn format_copy_rows(columns: &[UiColumn], rows: &[Vec<UiCell>], include_headers: bool) -> String {
    let export_rows = ui_rows_to_export_rows(rows);
    if include_headers {
        let export_cols = ui_columns_to_export_columns(columns);
        format_clipboard_rows_with_headers(&export_cols, &export_rows)
    } else {
        format_clipboard_rows(columns.len(), &export_rows)
    }
}

#[allow(dead_code)] // Wired in Wave 4B cell context menu.
pub(crate) fn copy_cell_to_clipboard(cell: &UiCell, cx: &mut App) {
    cx.write_to_clipboard(ClipboardItem::new_string(format_copy_cell(cell)));
}

#[allow(dead_code)] // Wired in Wave 4B row context menu.
pub(crate) fn copy_row_to_clipboard(column_count: usize, row: &[UiCell], cx: &mut App) {
    cx.write_to_clipboard(ClipboardItem::new_string(format_copy_row(column_count, row)));
}

pub(crate) fn copy_visible_rows_to_clipboard(
    columns: &[UiColumn],
    rows: &[Vec<UiCell>],
    include_headers: bool,
    cx: &mut App,
) {
    cx.write_to_clipboard(ClipboardItem::new_string(format_copy_rows(
        columns,
        rows,
        include_headers,
    )));
}

pub(super) const WORKBENCH_EXPORT_FORMATS: [ExportFormat; 8] = [
    ExportFormat::Csv,
    ExportFormat::Tsv,
    ExportFormat::Json,
    ExportFormat::Ndjson,
    ExportFormat::Parquet,
    ExportFormat::Excel,
    ExportFormat::Markdown,
    ExportFormat::SqlInsert,
];

impl QueryWorkbench {
    fn active_result_set(&self) -> Option<&UiQueryResult> {
        let tab = self.active_tab();
        tab.output
            .as_ref()
            .and_then(|output| output.statements.get(tab.selected_statement))
            .and_then(|statement| statement.result_set.as_ref())
    }

    /// The Export button of a grid, with the formats behind its arrow. `extend` adds items of its own.
    pub(super) fn render_export_action(
        &self,
        extend: impl Fn(PopupMenu, &WeakEntity<Self>) -> PopupMenu + 'static,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let view = cx.entity().downgrade();
        DropdownButton::new("export-menu")
            .outline()
            .small()
            .button(
                Button::new("export-open")
                    .outline()
                    .small()
                    .icon(LucideIcon::Download)
                    .label("Export")
                    .tooltip("Choose the rows, format and file to export")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.open_export_panel(ExportRequest::default(), window, cx);
                    })),
            )
            .dropdown_menu(move |mut menu: PopupMenu, _, _| {
                for format in WORKBENCH_EXPORT_FORMATS {
                    let view = view.clone();
                    let label = format!("Export {}…", format.label());
                    menu = menu.item(PopupMenuItem::new(label).on_click(move |_, window, cx| {
                        let request = ExportRequest {
                            format: Some(format),
                            scope: None,
                        };
                        let _ = view.update(cx, |this, cx| this.open_export_panel(request, window, cx));
                    }));
                }
                extend(menu, &view)
            })
            .into_any_element()
    }

    pub(super) fn render_result_export_action(&self, cx: &mut Context<Self>) -> AnyElement {
        self.render_export_action(
            |menu, view| {
                let copy_item = |label: &'static str, include_headers: bool| {
                    let view = view.clone();
                    PopupMenuItem::new(label).on_click(move |_, _, cx| {
                        let _ = view.update(cx, |this, cx| this.copy_active_result_rows(include_headers, cx));
                    })
                };
                menu.separator()
                    .item(copy_item("Copy visible rows (TSV)", false))
                    .item(copy_item("Copy visible rows with headers", true))
            },
            cx,
        )
    }

    pub(crate) fn copy_active_result_rows(&mut self, include_headers: bool, cx: &mut Context<Self>) {
        let snapshot = self
            .active_tab()
            .result_table
            .as_ref()
            .and_then(|table| table.read(cx).delegate().visible_rows_snapshot())
            .or_else(|| {
                let result = self.active_result_set()?;
                let filter = self
                    .active_tab()
                    .result_filter
                    .read(cx)
                    .value()
                    .trim()
                    .to_ascii_lowercase();
                let rows = if filter.is_empty() {
                    result.rows.clone()
                } else {
                    result
                        .rows
                        .iter()
                        .filter(|row| super::results_view::row_matches_filter(row, &filter))
                        .cloned()
                        .collect()
                };
                Some((result.columns.clone(), rows))
            });
        let Some((columns, rows)) = snapshot else {
            return;
        };
        let row_count = rows.len();
        copy_visible_rows_to_clipboard(&columns, &rows, include_headers, cx);
        self.active_tab_mut().status = format!("Copied {row_count} row(s) to clipboard");
        cx.notify();
    }
}

#[cfg(test)]
#[path = "tests/export_tests.rs"]
mod tests;
