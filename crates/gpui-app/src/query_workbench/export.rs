//! Multi-format result export (`CSV`, `TSV`, `JSON`, `Excel`, `Markdown`, `SQL INSERT`, `COPY`)
//! and clipboard helpers over `db_pro_core::application::result_export`.

use db_pro_core::application::delimited_transfer::guard_csv_field;
use db_pro_core::application::result_export::{
    export_result, format_clipboard_cell, format_clipboard_row, format_clipboard_rows,
    format_clipboard_rows_with_headers, ExportCell, ExportColumn, ExportOptions,
};
pub(crate) use db_pro_core::application::result_export::{ExportFormat, ExportNullMode};
use db_pro_protocol::{UiCell, UiColumn, UiQueryResult};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants, DropdownButton},
    menu::{PopupMenu, PopupMenuItem},
    Sizable as _,
};
use gpui_kit::{AnyElement, App, ClipboardItem, Context, IntoElement as _};

use super::QueryWorkbench;

#[derive(Debug, Clone, Copy)]
pub(crate) struct ExportTarget<'a> {
    pub(crate) table_name: &'a str,
    pub(crate) schema_name: Option<&'a str>,
    pub(crate) driver: &'a str,
    pub(crate) null_mode: ExportNullMode,
}

impl<'a> ExportTarget<'a> {
    #[allow(dead_code)] // Used by export_result_csv_dialog and Wave 4B callers.
    pub(crate) fn new(table_name: &'a str, driver: &'a str) -> Self {
        Self {
            table_name,
            schema_name: None,
            driver,
            null_mode: ExportNullMode::PostgresSentinel,
        }
    }
}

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

pub(crate) fn export_query_result(
    result: &UiQueryResult,
    format: ExportFormat,
    target: ExportTarget<'_>,
) -> Result<Vec<u8>, String> {
    let columns = ui_columns_to_export_columns(&result.columns);
    let rows = ui_rows_to_export_rows(&result.rows);
    let options = ExportOptions {
        format,
        null_mode: target.null_mode,
        table_name: target.table_name,
        schema_name: target.schema_name,
        driver: target.driver,
    };
    export_result(&columns, &rows, &options).map_err(|err| err.to_string())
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

pub(crate) fn export_result_dialog(
    result: &UiQueryResult,
    format: ExportFormat,
    target: ExportTarget<'_>,
    cx: &mut Context<QueryWorkbench>,
) {
    let entity = cx.entity();
    let bytes = match export_query_result(result, format, target) {
        Ok(bytes) => bytes,
        Err(error) => {
            cx.defer(move |cx| {
                entity.update(cx, |this, cx| {
                    this.active_tab_mut().error = Some(format!("Could not prepare export: {error}"));
                    cx.notify();
                });
            });
            return;
        }
    };
    let default_name = format!("{}.{}", sanitize_file_stem(target.table_name), format.extension());
    let filter_label = format.label().to_owned();
    let ext = format.extension().to_owned();
    cx.spawn(async move |this, cx| {
        let tab_id = this.read_with(cx, |this, _| this.active_tab().id.clone()).ok();
        let dialog = rfd::AsyncFileDialog::new()
            .set_title("Export loaded rows")
            .add_filter(&filter_label, &[ext.as_str()])
            .set_file_name(&default_name);
        let Some(file) = dialog.save_file().await else {
            return;
        };
        let written = file.write(&bytes).await;
        let _ = this.update(cx, |this, cx| {
            let tab = match tab_id.as_deref().and_then(|id| this.tab_index(id)) {
                Some(index) => &mut this.tabs[index],
                None => this.active_tab_mut(),
            };
            match written {
                Ok(()) => tab.status = format!("Exported {}", file.file_name()),
                Err(error) => tab.error = Some(format!("Could not export: {error}")),
            }
            cx.notify();
        });
    })
    .detach();
}

#[allow(dead_code)] // Preserved entry point for Wave 4B callers.
pub(crate) fn export_result_csv_dialog(result: &UiQueryResult, cx: &mut Context<QueryWorkbench>) {
    export_result_dialog(result, ExportFormat::Csv, ExportTarget::new("result", "postgres"), cx);
}

fn sanitize_file_stem(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
                ch
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.trim_matches('_').is_empty() {
        "result".to_owned()
    } else {
        cleaned
    }
}

pub(super) const WORKBENCH_EXPORT_FORMATS: [ExportFormat; 6] = [
    ExportFormat::Csv,
    ExportFormat::Tsv,
    ExportFormat::Json,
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

    fn export_selected_result(&mut self, cx: &mut Context<Self>) {
        self.export_selected_result_as(ExportFormat::Csv, cx);
    }

    pub(crate) fn export_selected_result_as(&mut self, format: ExportFormat, cx: &mut Context<Self>) {
        let Some(result) = self.active_result_set().cloned() else {
            return;
        };
        let driver = self.connection.driver.clone();
        let schema = self.active_tab().query_schema.selected(cx);
        let table = self
            .active_tab()
            .query_schema
            .selected_table(cx)
            .map_or_else(|| "result".to_owned(), |t| t.name.clone());
        let target = ExportTarget {
            table_name: &table,
            schema_name: schema.as_deref(),
            driver: &driver,
            null_mode: ExportNullMode::PostgresSentinel,
        };
        export_result_dialog(&result, format, target, cx);
    }

    pub(crate) fn export_table_preview_as(&mut self, format: ExportFormat, cx: &mut Context<Self>) {
        let Some(preview) = self.table_preview.as_ref() else {
            return;
        };
        let Some(result) = preview.result.clone() else {
            return;
        };
        let driver = self.connection.driver.clone();
        let schema = preview.schema.clone();
        let table = preview.table.clone();
        let target = ExportTarget {
            table_name: &table,
            schema_name: (!schema.is_empty()).then_some(schema.as_str()),
            driver: &driver,
            null_mode: ExportNullMode::PostgresSentinel,
        };
        export_result_dialog(&result, format, target, cx);
    }

    pub(super) fn render_preview_export_action(&self, cx: &mut Context<Self>) -> AnyElement {
        let view = cx.entity().downgrade();
        DropdownButton::new("export-preview-menu")
            .ghost()
            .small()
            .button(
                Button::new("export-preview-csv")
                    .ghost()
                    .small()
                    .icon(LucideIcon::Download)
                    .label("Export")
                    .tooltip("Export the loaded rows as CSV")
                    .on_click(cx.listener(|this, _, _, cx| this.export_table_preview_as(ExportFormat::Csv, cx))),
            )
            .dropdown_menu(move |mut menu: PopupMenu, _, _| {
                for format in WORKBENCH_EXPORT_FORMATS {
                    let view = view.clone();
                    menu = menu.item(PopupMenuItem::new(format!("Export {}", format.label())).on_click(
                        move |_, _, cx| {
                            let _ = view.update(cx, |this, cx| this.export_table_preview_as(format, cx));
                        },
                    ));
                }
                menu
            })
            .into_any_element()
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

    pub(super) fn render_export_action(&self, cx: &mut Context<Self>) -> AnyElement {
        let view = cx.entity().downgrade();
        DropdownButton::new("export-result-menu")
            .ghost()
            .small()
            .button(
                Button::new("export-result-csv")
                    .ghost()
                    .small()
                    .label("Export CSV")
                    .on_click(cx.listener(|this, _, _, cx| this.export_selected_result(cx))),
            )
            .dropdown_menu(move |mut menu: PopupMenu, _, _| {
                for format in WORKBENCH_EXPORT_FORMATS {
                    let view = view.clone();
                    menu = menu.item(PopupMenuItem::new(format!("Export {}", format.label())).on_click(
                        move |_, _, cx| {
                            let _ = view.update(cx, |this, cx| this.export_selected_result_as(format, cx));
                        },
                    ));
                }
                let copy_view = view.clone();
                let copy_headers_view = view.clone();
                menu.separator()
                    .item(PopupMenuItem::new("Copy visible rows (TSV)").on_click(move |_, _, cx| {
                        let _ = copy_view.update(cx, |this, cx| this.copy_active_result_rows(false, cx));
                    }))
                    .item(
                        PopupMenuItem::new("Copy visible rows with headers").on_click(move |_, _, cx| {
                            let _ = copy_headers_view.update(cx, |this, cx| this.copy_active_result_rows(true, cx));
                        }),
                    )
            })
            .into_any_element()
    }
}

#[cfg(test)]
#[path = "tests/export_tests.rs"]
mod tests;
