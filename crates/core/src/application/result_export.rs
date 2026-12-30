use std::collections::HashSet;

use crate::application::delimited_transfer::{guard_csv_field_with, DelimitedSafety};
use crate::application::driver_dialect::{driver_type_from_name, DriverDialect};
use crate::application::result_writer::{ExportSettings, ResultWriter};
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
    Ndjson,
    Parquet,
    Excel,
    Markdown,
    SqlInsert,
    SqlCopy,
}

impl ExportFormat {
    pub const ALL: [Self; 9] = [
        Self::Csv,
        Self::Tsv,
        Self::Json,
        Self::Ndjson,
        Self::Parquet,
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
            Self::Ndjson => "ndjson",
            Self::Parquet => "parquet",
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
            Self::Ndjson => "NDJSON",
            Self::Parquet => "Parquet",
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
            Self::Ndjson => "application/x-ndjson",
            Self::Parquet => "application/vnd.apache.parquet",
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
    let settings = ExportSettings {
        null_mode: options.null_mode,
        schema: options.schema_name.unwrap_or_default().to_owned(),
        ..ExportSettings::new(
            options.format,
            options.table_name,
            driver_type_from_name(options.driver),
        )
    };
    write_rows(columns, rows, settings)
}

/// Renders every row in memory with the writer that streamed exports use.
pub fn write_rows<'a, R: AsRef<[ExportCell<'a>]>>(
    columns: &[ExportColumn<'a>],
    rows: &[R],
    settings: ExportSettings,
) -> Result<Vec<u8>, DbError> {
    let mut writer = ResultWriter::begin(Vec::new(), columns, settings)?;
    for row in rows {
        writer.row(row.as_ref())?;
    }
    writer.finish()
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
        ExportCell::Bytes(value) => bytes_sql_literal(value, driver),
        ExportCell::Number(value) | ExportCell::Text(value) | ExportCell::Json(value) => {
            let escaped = match driver {
                DriverType::Mysql => value.replace('\\', "\\\\").replace('\'', "''"),
                _ => value.replace('\'', "''"),
            };
            format!("'{escaped}'")
        }
    }
}

/// Bytes arrive as `\x` followed by hex digits, which only PostgreSQL reads as binary.
fn bytes_sql_literal(value: &str, driver: DriverType) -> String {
    let hex = value
        .strip_prefix("\\x")
        .filter(|hex| hex.bytes().all(|byte| byte.is_ascii_hexdigit()));
    match (hex, driver) {
        (Some(hex), DriverType::SQLite | DriverType::Mysql) => format!("X'{hex}'"),
        (Some(hex), DriverType::SqlServer) => format!("0x{hex}"),
        (Some(hex), DriverType::Oracle) => format!("HEXTORAW('{hex}')"),
        _ => format!("'{}'", value.replace('\'', "''")),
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

pub(super) fn write_excel_header(worksheet: &mut rust_xlsxwriter::Worksheet, names: &[String]) -> Result<(), DbError> {
    let bold = rust_xlsxwriter::Format::new().set_bold();
    for (index, name) in names.iter().enumerate() {
        worksheet
            .write_string_with_format(0, excel_column_index(index)?, name, &bold)
            .map_err(|error| DbError::Internal(format!("excel header write failed: {error}")))?;
    }
    Ok(())
}

fn excel_column_index(index: usize) -> Result<u16, DbError> {
    u16::try_from(index).map_err(|_| DbError::Validation("Excel export has too many columns".to_owned()))
}

pub(super) fn write_excel_cell(
    worksheet: &mut rust_xlsxwriter::Worksheet,
    row: u32,
    column: usize,
    cell: &ExportCell<'_>,
) -> Result<(), DbError> {
    let column = excel_column_index(column)?;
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
    if let Some(number) = excel_number(value) {
        return worksheet.write_number(row, column, number).map(|_| ());
    }
    worksheet.write_string(row, column, value).map(|_| ())
}

fn excel_number(value: &str) -> Option<f64> {
    let number = value.parse::<f64>().ok()?;
    if !number.is_finite() || number.is_subnormal() {
        return None;
    }
    // Compare decimal values, never two floats that may have rounded the same way.
    // Excel preserves at most 15 significant decimal digits on a save.
    let decimal = if value.contains('.') && !value.contains(['e', 'E']) {
        value.trim_end_matches('0').trim_end_matches('.')
    } else {
        value
    };
    let digits = decimal
        .trim_start_matches(['-', '0', '.'])
        .bytes()
        .filter(u8::is_ascii_digit);
    (digits.count() <= 15 && number.to_string() == decimal).then_some(number)
}

pub fn unique_column_keys(columns: &[ExportColumn<'_>]) -> Vec<String> {
    let mut used: HashSet<String> = HashSet::new();
    columns
        .iter()
        .map(|column| {
            let mut key = column.name.to_owned();
            let mut suffix = 1;
            while !used.insert(key.clone()) {
                suffix += 1;
                key = format!("{}_{}", column.name, suffix);
            }
            key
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

pub(super) fn format_cell_markdown(cell: &ExportCell<'_>) -> String {
    match cell {
        ExportCell::Null => "NULL".to_owned(),
        ExportCell::Bool(value) => value.to_string(),
        ExportCell::Number(value) | ExportCell::Text(value) | ExportCell::Json(value) | ExportCell::Bytes(value) => {
            value.replace('|', "\\|").replace('\n', " ")
        }
    }
}

/// Target table and dialect for qualified SQL `INSERT` exports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SqlInsertTarget<'a> {
    pub schema: &'a str,
    pub table: &'a str,
    pub driver: &'a str,
}

pub fn format_result_sql_insert_qualified<'a, R: AsRef<[ExportCell<'a>]>>(
    columns: &[ExportColumn<'a>],
    rows: &[R],
    target: SqlInsertTarget<'_>,
) -> Result<String, DbError> {
    let settings = ExportSettings {
        schema: target.schema.to_owned(),
        ..ExportSettings::new(
            ExportFormat::SqlInsert,
            target.table,
            driver_type_from_name(target.driver),
        )
    };
    String::from_utf8(write_rows(columns, rows, settings)?)
        .map_err(|error| DbError::Internal(format!("SQL export is not UTF-8: {error}")))
}

pub(super) fn format_cell_copy_field(cell: &ExportCell<'_>) -> String {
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

/// Escape only literal backslash runs that would otherwise be read as NULL.
fn clipboard_text(mut value: String) -> String {
    if parse_clipboard_field(&value) != Some(value.as_str()) {
        value.insert(0, '\\');
    }
    value
}

/// Decode a grid clipboard field, keeping literal `\N` distinct from SQL NULL.
pub fn parse_clipboard_field(value: &str) -> Option<&str> {
    if value == NULL_SENTINEL {
        None
    } else if value.starts_with(r"\\") && value.trim_start_matches('\\') == "N" {
        Some(&value[1..])
    } else {
        Some(value)
    }
}

/// Format a single cell for clipboard copy (`NULL` -> `\N`, preserving `""`).
pub fn format_clipboard_cell(cell: &ExportCell<'_>) -> String {
    match cell {
        ExportCell::Null => NULL_SENTINEL.to_owned(),
        ExportCell::Bool(value) => value.to_string(),
        ExportCell::Number(value) | ExportCell::Text(value) | ExportCell::Json(value) | ExportCell::Bytes(value) => {
            clipboard_text((*value).to_owned())
        }
    }
}

/// Format a single row as tab-delimited clipboard text.
pub fn format_clipboard_row(column_count: usize, row: &[ExportCell<'_>]) -> String {
    if column_count == 1 && matches!(row.first(), Some(ExportCell::Text(""))) {
        return "\"\"".to_owned();
    }
    (0..column_count)
        .map(|idx| match row.get(idx).unwrap_or(&ExportCell::Null) {
            ExportCell::Null => NULL_SENTINEL.to_owned(),
            cell => clipboard_text(format_cell_delimited(cell, '\t')),
        })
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
        .map(|col| clipboard_text(escape_delimited_field(col.name, '\t')))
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
