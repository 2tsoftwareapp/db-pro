use std::collections::HashMap;

use crate::application::delimited_transfer::{guard_csv_field_with, DelimitedSafety};
use crate::application::driver_dialect::{driver_type_from_name, DriverDialect};
use crate::domain::connection::DriverType;
use crate::domain::error::DbError;
use crate::ports::SqlDialect;

/// PostgreSQL `COPY` sentinel used to distinguish NULL from empty strings.
pub const NULL_SENTINEL: &str = "\\N";

/// Export formats supported for query result and table grid exports.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ExportFormat {
    #[default]
    Csv,
    Tsv,
    Json,
    Excel,
    Markdown,
    SqlInsert,
    SqlCopy,
}

impl ExportFormat {
    pub const ALL: [Self; 7] = [
        Self::Csv,
        Self::Tsv,
        Self::Json,
        Self::Excel,
        Self::Markdown,
        Self::SqlInsert,
        Self::SqlCopy,
    ];

    pub fn offered(copy_supported: bool) -> impl Iterator<Item = Self> {
        Self::ALL
            .into_iter()
            .filter(move |format| copy_supported || *format != Self::SqlCopy)
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::Csv => "csv",
            Self::Tsv => "tsv",
            Self::Json => "json",
            Self::Excel => "xlsx",
            Self::Markdown => "md",
            Self::SqlInsert | Self::SqlCopy => "sql",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Csv => "CSV",
            Self::Tsv => "TSV",
            Self::Json => "JSON",
            Self::Excel => "Excel (.xlsx)",
            Self::Markdown => "Markdown",
            Self::SqlInsert => "SQL INSERT",
            Self::SqlCopy => "PostgreSQL COPY",
        }
    }

    pub fn mime_type(self) -> &'static str {
        match self {
            Self::Csv => "text/csv",
            Self::Tsv => "text/tab-separated-values",
            Self::Json => "application/json",
            Self::Excel => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
            Self::Markdown => "text/markdown",
            Self::SqlInsert | Self::SqlCopy => "application/sql",
        }
    }
}

/// How NULL cells are serialized in delimited exports (CSV/TSV).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ExportNullMode {
    #[default]
    PostgresSentinel,
    EmptyString,
}

impl ExportNullMode {
    pub fn null_text(self) -> &'static str {
        match self {
            Self::PostgresSentinel => NULL_SENTINEL,
            Self::EmptyString => "",
        }
    }
}

/// Protocol-neutral column metadata for result export.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExportColumn<'a> {
    pub name: &'a str,
    pub data_type: &'a str,
    pub nullable: bool,
}

/// Protocol-neutral cell value for result export and clipboard formatting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportCell<'a> {
    Null,
    Bool(bool),
    Number(&'a str),
    Text(&'a str),
    Json(&'a str),
    Bytes(&'a str),
}

/// Options controlling [`export_result`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExportOptions<'a> {
    pub format: ExportFormat,
    pub null_mode: ExportNullMode,
    pub table_name: &'a str,
    pub schema_name: Option<&'a str>,
    pub driver: &'a str,
}

impl<'a> ExportOptions<'a> {
    pub fn new(format: ExportFormat, table_name: &'a str, driver: &'a str) -> Self {
        Self {
            format,
            null_mode: ExportNullMode::PostgresSentinel,
            table_name,
            schema_name: None,
            driver,
        }
    }
}

/// Export rows in any [`ExportFormat`] into raw bytes ready for writing to disk.
pub fn export_result<'a, R: AsRef<[ExportCell<'a>]>>(
    columns: &[ExportColumn<'a>],
    rows: &[R],
    options: &ExportOptions<'_>,
) -> Result<Vec<u8>, DbError> {
    match options.format {
        ExportFormat::Csv => {
            Ok(format_result_delimited_with_null(columns, rows, ",", options.null_mode.null_text()).into_bytes())
        }
        ExportFormat::Tsv => {
            Ok(format_result_delimited_with_null(columns, rows, "\t", options.null_mode.null_text()).into_bytes())
        }
        ExportFormat::Json => Ok(format_result_json(columns, rows).into_bytes()),
        ExportFormat::Excel => format_result_excel(columns, rows),
        ExportFormat::Markdown => Ok(format_result_markdown(columns, rows).into_bytes()),
        ExportFormat::SqlInsert => Ok(format_result_sql_insert_qualified(
            columns,
            rows,
            SqlInsertTarget {
                schema: options.schema_name.unwrap_or(""),
                table: options.table_name,
                driver: options.driver,
            },
        )
        .into_bytes()),
        ExportFormat::SqlCopy => Ok(format_result_copy(columns, rows, options.table_name, options.driver).into_bytes()),
    }
}

pub fn quote_sql_identifier(driver: &str, identifier: &str) -> String {
    DriverDialect::from_name(driver).quote_identifier(identifier)
}

pub fn qualified_sql_name(driver: &str, schema: &str, name: &str) -> String {
    let dialect = DriverDialect::from_name(driver);
    let quoted_name = dialect.quote_identifier(name);
    if schema.is_empty() {
        quoted_name
    } else {
        format!("{}.{}", dialect.quote_identifier(schema), quoted_name)
    }
}

fn is_finite_sql_number(value: &str) -> bool {
    value.parse::<f64>().is_ok_and(f64::is_finite)
}

pub fn format_cell_sql_literal(cell: &ExportCell<'_>, driver: DriverType) -> String {
    match cell {
        ExportCell::Null => "NULL".to_owned(),
        ExportCell::Bool(value) => match driver {
            DriverType::SqlServer => if *value { "1" } else { "0" }.to_owned(),
            _ => if *value { "TRUE" } else { "FALSE" }.to_owned(),
        },
        ExportCell::Number(value) if is_finite_sql_number(value) => (*value).to_owned(),
        ExportCell::Number(value) | ExportCell::Text(value) | ExportCell::Json(value) | ExportCell::Bytes(value) => {
            let escaped = match driver {
                DriverType::Mysql => value.replace('\\', "\\\\").replace('\'', "''"),
                _ => value.replace('\'', "''"),
            };
            format!("'{escaped}'")
        }
    }
}

pub fn escape_delimited_field(value: &str, delimiter: char) -> String {
    escape_delimited_field_with(value, delimiter, DelimitedSafety::ExcelSafe)
}

pub fn escape_delimited_field_with(value: &str, delimiter: char, safety: DelimitedSafety) -> String {
    let guarded = guard_csv_field_with(value, safety);
    if guarded.contains(delimiter) || guarded.contains('"') || guarded.contains('\n') || guarded.contains('\r') {
        format!("\"{}\"", guarded.replace('"', "\"\""))
    } else {
        guarded.into_owned()
    }
}

pub fn format_cell_delimited(cell: &ExportCell<'_>, delimiter: char) -> String {
    format_cell_delimited_with(cell, delimiter, DelimitedSafety::ExcelSafe)
}

pub fn format_cell_delimited_with(cell: &ExportCell<'_>, delimiter: char, safety: DelimitedSafety) -> String {
    format_cell_delimited_with_null(cell, delimiter, safety, NULL_SENTINEL)
}

pub fn format_cell_delimited_with_null(
    cell: &ExportCell<'_>,
    delimiter: char,
    safety: DelimitedSafety,
    null_text: &str,
) -> String {
    match cell {
        ExportCell::Null => null_text.to_owned(),
        ExportCell::Bool(value) => value.to_string(),
        ExportCell::Number(value) | ExportCell::Text(value) | ExportCell::Json(value) | ExportCell::Bytes(value) => {
            escape_delimited_field_with(value, delimiter, safety)
        }
    }
}

pub fn format_result_delimited<'a, R: AsRef<[ExportCell<'a>]>>(
    columns: &[ExportColumn<'a>],
    rows: &[R],
    delimiter: &str,
) -> String {
    format_result_delimited_with_null(columns, rows, delimiter, NULL_SENTINEL)
}

pub fn format_result_delimited_with_null<'a, R: AsRef<[ExportCell<'a>]>>(
    columns: &[ExportColumn<'a>],
    rows: &[R],
    delimiter: &str,
    null_text: &str,
) -> String {
    let separator = delimiter.chars().next().unwrap_or(',');
    let mut output = columns
        .iter()
        .map(|col| escape_delimited_field(col.name, separator))
        .collect::<Vec<_>>()
        .join(delimiter);
    output.push('\n');
    for row in rows {
        let cells = row.as_ref();
        let line = (0..columns.len())
            .map(|idx| {
                let cell = cells.get(idx).unwrap_or(&ExportCell::Null);
                format_cell_delimited_with_null(cell, separator, DelimitedSafety::ExcelSafe, null_text)
            })
            .collect::<Vec<_>>()
            .join(delimiter);
        output.push_str(&line);
        output.push('\n');
    }
    output
}

pub fn format_result_excel<'a, R: AsRef<[ExportCell<'a>]>>(
    columns: &[ExportColumn<'a>],
    rows: &[R],
) -> Result<Vec<u8>, DbError> {
    let mut workbook = rust_xlsxwriter::Workbook::new();
    let worksheet = workbook.add_worksheet();
    let header = rust_xlsxwriter::Format::new().set_bold();

    for (col_idx, column) in columns.iter().enumerate() {
        let col = excel_column_index(col_idx)?;
        worksheet
            .write_string_with_format(0, col, column.name, &header)
            .map_err(|error| DbError::Internal(format!("excel header write failed: {error}")))?;
    }
    for (row_idx, row) in rows.iter().enumerate() {
        let excel_row = excel_row_index(row_idx)?;
        for (col_idx, cell) in row.as_ref().iter().enumerate() {
            write_excel_cell(worksheet, excel_row, excel_column_index(col_idx)?, cell)?;
        }
    }

    workbook
        .save_to_buffer()
        .map_err(|error| DbError::Internal(format!("excel save failed: {error}")))
}

fn excel_column_index(index: usize) -> Result<u16, DbError> {
    u16::try_from(index).map_err(|_| DbError::Validation("Excel export has too many columns".to_owned()))
}

fn excel_row_index(index: usize) -> Result<u32, DbError> {
    index
        .checked_add(1)
        .and_then(|idx| u32::try_from(idx).ok())
        .ok_or_else(|| DbError::Validation("Excel export has too many rows".to_owned()))
}

fn write_excel_cell(
    worksheet: &mut rust_xlsxwriter::Worksheet,
    row: u32,
    column: u16,
    cell: &ExportCell<'_>,
) -> Result<(), DbError> {
    let written = match cell {
        ExportCell::Null => return Ok(()),
        ExportCell::Bool(value) => worksheet.write_boolean(row, column, *value).map(|_| ()),
        ExportCell::Number(value) => write_excel_number(worksheet, row, column, value),
        ExportCell::Text(value) | ExportCell::Json(value) | ExportCell::Bytes(value) => {
            worksheet.write_string(row, column, *value).map(|_| ())
        }
    };
    written.map_err(|error| DbError::Internal(format!("excel cell write failed: {error}")))
}

fn write_excel_number(
    worksheet: &mut rust_xlsxwriter::Worksheet,
    row: u32,
    column: u16,
    value: &str,
) -> Result<(), rust_xlsxwriter::XlsxError> {
    const EXACT_LIMIT: i64 = 1_i64 << 53;
    if let Ok(integer) = value.parse::<i64>() {
        if (-EXACT_LIMIT..=EXACT_LIMIT).contains(&integer) {
            return worksheet.write_number(row, column, integer as f64).map(|_| ());
        }
        return worksheet.write_string(row, column, value).map(|_| ());
    }
    if let Ok(number) = value.parse::<f64>() {
        if number.is_finite() {
            return worksheet.write_number(row, column, number).map(|_| ());
        }
    }
    worksheet.write_string(row, column, value).map(|_| ())
}

pub fn unique_json_keys(columns: &[ExportColumn<'_>]) -> Vec<String> {
    let mut seen: HashMap<&str, usize> = HashMap::new();
    columns
        .iter()
        .map(|column| {
            let count = seen.entry(column.name).or_insert(0);
            *count += 1;
            if *count == 1 {
                column.name.to_owned()
            } else {
                format!("{}_{}", column.name, count)
            }
        })
        .collect()
}

pub fn cell_to_json_value(cell: &ExportCell<'_>) -> serde_json::Value {
    const JSON_EXACT_INTEGER_LIMIT: i64 = 1 << 53;
    match cell {
        ExportCell::Null => serde_json::Value::Null,
        ExportCell::Bool(value) => serde_json::Value::Bool(*value),
        ExportCell::Number(value) => match value.parse::<i64>() {
            Ok(integer) if (-JSON_EXACT_INTEGER_LIMIT..=JSON_EXACT_INTEGER_LIMIT).contains(&integer) => {
                serde_json::Value::Number(integer.into())
            }
            _ => match value.parse::<f64>() {
                Ok(number) if number.is_finite() && number.to_string() == *value => {
                    serde_json::Number::from_f64(number)
                        .map(serde_json::Value::Number)
                        .unwrap_or_else(|| serde_json::Value::String((*value).to_owned()))
                }
                _ => serde_json::Value::String((*value).to_owned()),
            },
        },
        ExportCell::Text(value) | ExportCell::Bytes(value) => serde_json::Value::String((*value).to_owned()),
        ExportCell::Json(value) => {
            serde_json::from_str(value).unwrap_or_else(|_| serde_json::Value::String((*value).to_owned()))
        }
    }
}

pub fn format_result_json<'a, R: AsRef<[ExportCell<'a>]>>(columns: &[ExportColumn<'a>], rows: &[R]) -> String {
    let keys = unique_json_keys(columns);
    let array: Vec<serde_json::Map<String, serde_json::Value>> = rows
        .iter()
        .map(|row| {
            let cells = row.as_ref();
            let mut obj = serde_json::Map::new();
            for (col_idx, key) in keys.iter().enumerate() {
                let cell = cells.get(col_idx).unwrap_or(&ExportCell::Null);
                obj.insert(key.clone(), cell_to_json_value(cell));
            }
            obj
        })
        .collect();
    serde_json::to_string_pretty(&array).unwrap_or_else(|_| "[]".to_owned())
}

pub fn format_result_markdown<'a, R: AsRef<[ExportCell<'a>]>>(columns: &[ExportColumn<'a>], rows: &[R]) -> String {
    if columns.is_empty() {
        return String::new();
    }
    let mut output = String::from("|");
    for col in columns {
        output.push_str(&format!(" {} |", col.name.replace('|', "\\|")));
    }
    output.push_str("\n|");
    for _ in columns {
        output.push_str(" --- |");
    }
    output.push('\n');
    for row in rows {
        let cells = row.as_ref();
        output.push('|');
        for col_idx in 0..columns.len() {
            let text = match cells.get(col_idx).unwrap_or(&ExportCell::Null) {
                ExportCell::Null => "NULL".to_owned(),
                ExportCell::Bool(v) => v.to_string(),
                ExportCell::Number(v) | ExportCell::Text(v) | ExportCell::Json(v) | ExportCell::Bytes(v) => {
                    v.replace('|', "\\|").replace('\n', " ")
                }
            };
            output.push_str(&format!(" {text} |"));
        }
        output.push('\n');
    }
    output
}

/// Target table and dialect for qualified SQL `INSERT` exports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SqlInsertTarget<'a> {
    pub schema: &'a str,
    pub table: &'a str,
    pub driver: &'a str,
}

pub fn format_result_sql_insert<'a, R: AsRef<[ExportCell<'a>]>>(
    columns: &[ExportColumn<'a>],
    rows: &[R],
    table: &str,
    driver: &str,
) -> String {
    format_result_sql_insert_qualified(
        columns,
        rows,
        SqlInsertTarget {
            schema: "",
            table,
            driver,
        },
    )
}

pub fn format_result_sql_insert_qualified<'a, R: AsRef<[ExportCell<'a>]>>(
    columns: &[ExportColumn<'a>],
    rows: &[R],
    target: SqlInsertTarget<'_>,
) -> String {
    if columns.is_empty() {
        return String::new();
    }
    let dialect = DriverDialect::from_name(target.driver);
    let driver_type = driver_type_from_name(target.driver);
    let qualified_target = qualified_sql_name(target.driver, target.schema, target.table);
    let cols = columns
        .iter()
        .map(|col| dialect.quote_identifier(col.name))
        .collect::<Vec<_>>()
        .join(", ");

    let mut output = String::new();
    const BATCH: usize = 50;
    for chunk in rows.chunks(BATCH) {
        output.push_str(&format!("INSERT INTO {qualified_target} ({cols}) VALUES\n"));
        for (idx, row) in chunk.iter().enumerate() {
            let cells = row.as_ref();
            let values = (0..columns.len())
                .map(|col_idx| {
                    let cell = cells.get(col_idx).unwrap_or(&ExportCell::Null);
                    format_cell_sql_literal(cell, driver_type)
                })
                .collect::<Vec<_>>()
                .join(", ");
            output.push_str("  (");
            output.push_str(&values);
            output.push_str(if idx + 1 < chunk.len() { "),\n" } else { ");\n" });
        }
        output.push('\n');
    }
    output
}

pub fn format_result_copy<'a, R: AsRef<[ExportCell<'a>]>>(
    columns: &[ExportColumn<'a>],
    rows: &[R],
    table: &str,
    driver: &str,
) -> String {
    let dialect = DriverDialect::from_name(driver);
    let cols = columns
        .iter()
        .map(|col| dialect.quote_identifier(col.name))
        .collect::<Vec<_>>()
        .join(", ");
    let mut output = format!("COPY {} ({cols}) FROM stdin;\n", dialect.quote_identifier(table));
    for row in rows {
        let cells = row.as_ref();
        let line = (0..columns.len())
            .map(|col_idx| format_cell_copy_field(cells.get(col_idx).unwrap_or(&ExportCell::Null)))
            .collect::<Vec<_>>()
            .join("\t");
        output.push_str(&line);
        output.push('\n');
    }
    output.push_str("\\.\n");
    output
}

fn format_cell_copy_field(cell: &ExportCell<'_>) -> String {
    match cell {
        ExportCell::Null => NULL_SENTINEL.to_owned(),
        ExportCell::Bool(value) => if *value { "t" } else { "f" }.to_owned(),
        ExportCell::Number(value) => (*value).to_owned(),
        ExportCell::Text(value) | ExportCell::Json(value) | ExportCell::Bytes(value) => value
            .replace('\\', "\\\\")
            .replace('\t', "\\t")
            .replace('\n', "\\n")
            .replace('\r', "\\r"),
    }
}

/// Format a single cell for clipboard copy (`NULL` -> `\N`, preserving `""`).
pub fn format_clipboard_cell(cell: &ExportCell<'_>) -> String {
    match cell {
        ExportCell::Null => NULL_SENTINEL.to_owned(),
        ExportCell::Bool(value) => value.to_string(),
        ExportCell::Number(value) | ExportCell::Text(value) | ExportCell::Json(value) | ExportCell::Bytes(value) => {
            (*value).to_owned()
        }
    }
}

/// Format a single row as tab-delimited clipboard text.
pub fn format_clipboard_row(column_count: usize, row: &[ExportCell<'_>]) -> String {
    (0..column_count)
        .map(|idx| format_cell_delimited(row.get(idx).unwrap_or(&ExportCell::Null), '\t'))
        .collect::<Vec<_>>()
        .join("\t")
}

/// Format visible/selected rows as tab-delimited clipboard text.
pub fn format_clipboard_rows<'a, R: AsRef<[ExportCell<'a>]>>(column_count: usize, rows: &[R]) -> String {
    rows.iter()
        .map(|row| format_clipboard_row(column_count, row.as_ref()))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Format visible/selected rows with a tab-delimited header line for clipboard copy.
pub fn format_clipboard_rows_with_headers<'a, R: AsRef<[ExportCell<'a>]>>(
    columns: &[ExportColumn<'a>],
    rows: &[R],
) -> String {
    let header = columns
        .iter()
        .map(|col| escape_delimited_field(col.name, '\t'))
        .collect::<Vec<_>>()
        .join("\t");
    let mut lines = Vec::with_capacity(rows.len() + 1);
    lines.push(header);
    for row in rows {
        lines.push(format_clipboard_row(columns.len(), row.as_ref()));
    }
    lines.join("\n")
}

/// Format rows as raw RFC-4180 CSV for clipboard copy (no Excel formula prefixing).
pub fn format_clipboard_csv_rows<'a, R: AsRef<[ExportCell<'a>]>>(columns: &[ExportColumn<'a>], rows: &[R]) -> String {
    let header = columns
        .iter()
        .map(|col| escape_delimited_field_with(col.name, ',', DelimitedSafety::Raw))
        .collect::<Vec<_>>()
        .join(",");
    let mut lines = Vec::with_capacity(rows.len() + 1);
    lines.push(header);
    for row in rows {
        let cells = row.as_ref();
        let line = (0..columns.len())
            .map(|idx| {
                format_cell_delimited_with(cells.get(idx).unwrap_or(&ExportCell::Null), ',', DelimitedSafety::Raw)
            })
            .collect::<Vec<_>>()
            .join(",");
        lines.push(line);
    }
    lines.join("\n")
}

#[cfg(test)]
#[path = "tests/result_export_tests.rs"]
mod tests;
