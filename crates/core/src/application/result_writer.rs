//! Row-by-row result export.
//!
//! One writer renders every [`ExportFormat`], so a preview, an export of loaded rows and an
//! export streamed from the database produce the same bytes. Only Excel keeps rows in memory.

use std::io::Write;

use crate::application::delimited_transfer::DelimitedSafety;
use crate::application::driver_dialect::DriverDialect;
use crate::application::parquet_sink::ParquetSink;
use crate::application::result_export::{
    cell_to_json_value, escape_delimited_field_with, format_cell_copy_field, format_cell_delimited_with_null,
    format_cell_markdown, format_cell_sql_literal, qualified_sql_name, unique_column_keys, write_excel_cell,
    write_excel_header, ExportCell, ExportColumn, ExportFormat, ExportNullMode,
};
use crate::domain::connection::DriverType;
use crate::domain::error::DbError;
use crate::domain::query::CellValue;
use crate::ports::SqlDialect;

const SQL_INSERT_BATCH: u64 = 50;
/// Rows an `.xlsx` sheet can hold below its header.
pub const EXCEL_MAX_ROWS: u64 = 1_048_575;

/// Separator of a delimited export.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ExportDelimiter {
    #[default]
    Comma,
    Semicolon,
    Tab,
}

impl ExportDelimiter {
    pub const ALL: [Self; 3] = [Self::Comma, Self::Semicolon, Self::Tab];

    pub fn separator(self) -> char {
        match self {
            Self::Comma => ',',
            Self::Semicolon => ';',
            Self::Tab => '\t',
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Comma => "Comma (,)",
            Self::Semicolon => "Semicolon (;)",
            Self::Tab => "Tab",
        }
    }
}

/// Everything that decides how rows become bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportSettings {
    pub format: ExportFormat,
    /// Used by [`ExportFormat::Csv`]; TSV is always tab separated.
    pub delimiter: ExportDelimiter,
    /// Column names as the first line of a delimited file or an Excel sheet.
    pub header: bool,
    pub null_mode: ExportNullMode,
    pub safety: DelimitedSafety,
    /// Target of the SQL formats; an empty schema leaves the table unqualified.
    pub schema: String,
    pub table: String,
    pub driver: DriverType,
}

impl ExportSettings {
    pub fn new(format: ExportFormat, table: impl Into<String>, driver: DriverType) -> Self {
        Self {
            format,
            delimiter: ExportDelimiter::default(),
            header: true,
            null_mode: ExportNullMode::default(),
            safety: DelimitedSafety::ExcelSafe,
            schema: String::new(),
            table: table.into(),
            driver,
        }
    }

    fn separator(&self) -> char {
        match self.format {
            ExportFormat::Tsv => '\t',
            _ => self.delimiter.separator(),
        }
    }

    pub fn extension(&self) -> &'static str {
        match (self.format, self.delimiter) {
            (ExportFormat::Csv, ExportDelimiter::Tab) => ExportFormat::Tsv.extension(),
            (format, _) => format.extension(),
        }
    }
}

/// Writes one result set in the chosen format.
pub struct ResultWriter<W: Write + Send> {
    /// `None` only while [`ExportFormat::Parquet`] holds it inside `parquet` instead.
    out: Option<W>,
    settings: ExportSettings,
    columns: Vec<String>,
    /// Unique object keys, JSON and NDJSON only.
    keys: Vec<String>,
    /// `INSERT INTO … VALUES`, SQL INSERT only.
    insert_prefix: String,
    workbook: Option<rust_xlsxwriter::Workbook>,
    parquet: Option<ParquetSink<W>>,
    rows: u64,
}

impl<W: Write + Send> ResultWriter<W> {
    /// Writes whatever the format puts before its first row.
    pub fn begin(out: W, columns: &[ExportColumn<'_>], settings: ExportSettings) -> Result<Self, DbError> {
        let mut writer = Self {
            out: Some(out),
            columns: columns.iter().map(|column| column.name.to_owned()).collect(),
            keys: Vec::new(),
            insert_prefix: String::new(),
            workbook: None,
            parquet: None,
            rows: 0,
            settings,
        };
        match writer.settings.format {
            ExportFormat::Csv | ExportFormat::Tsv => writer.begin_delimited()?,
            ExportFormat::Json | ExportFormat::Ndjson => writer.keys = unique_column_keys(columns),
            ExportFormat::Parquet => {
                let out = writer
                    .out
                    .take()
                    .ok_or_else(|| DbError::Internal("export sink is missing".into()))?;
                writer.parquet = Some(ParquetSink::begin(out, columns)?);
            }
            ExportFormat::Excel => writer.begin_excel()?,
            ExportFormat::Markdown => writer.begin_markdown()?,
            ExportFormat::SqlInsert => {
                writer.insert_prefix = format!(
                    "INSERT INTO {} ({}) VALUES\n",
                    writer.sql_target(),
                    writer.sql_columns()
                );
            }
            ExportFormat::SqlCopy => {
                let line = format!("COPY {} ({}) FROM stdin;\n", writer.sql_target(), writer.sql_columns());
                writer.put(&line)?;
            }
        }
        Ok(writer)
    }

    pub fn rows(&self) -> u64 {
        self.rows
    }

    pub fn row(&mut self, cells: &[ExportCell<'_>]) -> Result<(), DbError> {
        match self.settings.format {
            ExportFormat::Csv | ExportFormat::Tsv => {
                let line = self.joined(cells, &self.settings.separator().to_string(), |cell| {
                    format_cell_delimited_with_null(
                        cell,
                        self.settings.separator(),
                        self.settings.safety,
                        self.settings.null_mode.null_text(),
                    )
                });
                self.put(&line)?;
                self.put("\n")?;
            }
            ExportFormat::Json => self.json_row(cells)?,
            ExportFormat::Ndjson => self.ndjson_row(cells)?,
            ExportFormat::Parquet => self
                .parquet
                .as_mut()
                .ok_or_else(|| DbError::Internal("Parquet export was not started".into()))?
                .row(cells)?,
            ExportFormat::Excel => self.excel_row(cells)?,
            ExportFormat::Markdown => {
                if !self.columns.is_empty() {
                    let line = self.joined(cells, " | ", format_cell_markdown);
                    self.put(&format!("| {line} |\n"))?;
                }
            }
            ExportFormat::SqlInsert => self.insert_row(cells)?,
            ExportFormat::SqlCopy => {
                let line = self.joined(cells, "\t", format_cell_copy_field);
                self.put(&line)?;
                self.put("\n")?;
            }
        }
        self.rows += 1;
        Ok(())
    }

    /// Writes whatever the format puts after its last row and hands the output back.
    pub fn finish(mut self) -> Result<W, DbError> {
        match self.settings.format {
            ExportFormat::Csv | ExportFormat::Tsv | ExportFormat::Markdown | ExportFormat::Ndjson => {}
            ExportFormat::Json => self.put(if self.rows == 0 { "[]" } else { "\n]" })?,
            ExportFormat::Parquet => self.finish_parquet()?,
            ExportFormat::Excel => self.finish_excel()?,
            ExportFormat::SqlInsert => self.finish_sql_insert()?,
            ExportFormat::SqlCopy => self.put("\\.\n")?,
        }
        let mut out = self
            .out
            .take()
            .ok_or_else(|| DbError::Internal("export sink is missing".into()))?;
        out.flush().map_err(write_error)?;
        Ok(out)
    }

    fn finish_parquet(&mut self) -> Result<(), DbError> {
        let sink = self
            .parquet
            .take()
            .ok_or_else(|| DbError::Internal("Parquet export was not started".into()))?;
        self.out = Some(sink.finish()?);
        Ok(())
    }

    fn finish_excel(&mut self) -> Result<(), DbError> {
        let Some(mut workbook) = self.workbook.take() else {
            return Ok(());
        };
        let bytes = workbook
            .save_to_buffer()
            .map_err(|error| DbError::Internal(format!("excel save failed: {error}")))?;
        self.out_mut()?.write_all(&bytes).map_err(write_error)
    }

    fn finish_sql_insert(&mut self) -> Result<(), DbError> {
        if self.rows > 0 && !self.columns.is_empty() {
            self.put(";\n\n")?;
        }
        Ok(())
    }

    fn out_mut(&mut self) -> Result<&mut W, DbError> {
        self.out
            .as_mut()
            .ok_or_else(|| DbError::Internal("export sink is missing".into()))
    }

    fn put(&mut self, text: &str) -> Result<(), DbError> {
        self.out_mut()?.write_all(text.as_bytes()).map_err(write_error)
    }

    fn ndjson_row(&mut self, cells: &[ExportCell<'_>]) -> Result<(), DbError> {
        let object: serde_json::Map<String, serde_json::Value> = self
            .keys
            .iter()
            .enumerate()
            .map(|(index, key)| {
                let value = cell_to_json_value(cells.get(index).unwrap_or(&ExportCell::Null));
                (key.clone(), value)
            })
            .collect();
        let text = serde_json::to_string(&object)
            .map_err(|error| DbError::Internal(format!("NDJSON row could not be written: {error}")))?;
        self.put(&text)?;
        self.put("\n")
    }

    /// One rendered value per column; a short row is padded with NULL.
    fn joined(&self, cells: &[ExportCell<'_>], separator: &str, render: impl Fn(&ExportCell<'_>) -> String) -> String {
        (0..self.columns.len())
            .map(|index| render(cells.get(index).unwrap_or(&ExportCell::Null)))
            .collect::<Vec<_>>()
            .join(separator)
    }

    fn sql_target(&self) -> String {
        qualified_sql_name(
            self.settings.driver.display_name(),
            &self.settings.schema,
            &self.settings.table,
        )
    }

    fn sql_columns(&self) -> String {
        let dialect = DriverDialect::new(self.settings.driver);
        self.columns
            .iter()
            .map(|name| dialect.quote_identifier(name))
            .collect::<Vec<_>>()
            .join(", ")
    }

    fn begin_delimited(&mut self) -> Result<(), DbError> {
        if !self.settings.header {
            return Ok(());
        }
        let separator = self.settings.separator();
        let header = self
            .columns
            .iter()
            .map(|name| escape_delimited_field_with(name, separator, self.settings.safety))
            .collect::<Vec<_>>()
            .join(&separator.to_string());
        self.put(&header)?;
        self.put("\n")
    }

    fn begin_markdown(&mut self) -> Result<(), DbError> {
        if self.columns.is_empty() {
            return Ok(());
        }
        let names = self
            .columns
            .iter()
            .map(|name| format_cell_markdown(&ExportCell::Text(name)))
            .collect::<Vec<_>>()
            .join(" | ");
        let rule = vec!["---"; self.columns.len()].join(" | ");
        self.put(&format!("| {names} |\n| {rule} |\n"))
    }

    fn begin_excel(&mut self) -> Result<(), DbError> {
        let mut workbook = rust_xlsxwriter::Workbook::new();
        let worksheet = workbook.add_worksheet();
        if self.settings.header {
            write_excel_header(worksheet, &self.columns)?;
        }
        self.workbook = Some(workbook);
        Ok(())
    }

    fn json_row(&mut self, cells: &[ExportCell<'_>]) -> Result<(), DbError> {
        let object: serde_json::Map<String, serde_json::Value> = self
            .keys
            .iter()
            .enumerate()
            .map(|(index, key)| {
                let value = cell_to_json_value(cells.get(index).unwrap_or(&ExportCell::Null));
                (key.clone(), value)
            })
            .collect();
        let text = serde_json::to_string_pretty(&object)
            .map_err(|error| DbError::Internal(format!("JSON row could not be written: {error}")))?;
        self.put(if self.rows == 0 { "[\n  " } else { ",\n  " })?;
        // Line breaks inside values are escaped, so every one here separates JSON tokens.
        self.put(&text.replace('\n', "\n  "))
    }

    fn excel_row(&mut self, cells: &[ExportCell<'_>]) -> Result<(), DbError> {
        if self.rows >= EXCEL_MAX_ROWS {
            return Err(DbError::Validation(format!(
                "An Excel sheet holds at most {EXCEL_MAX_ROWS} rows. Choose CSV or JSON for this result."
            )));
        }
        let first_row = u64::from(self.settings.header);
        let row = u32::try_from(self.rows + first_row)
            .map_err(|_| DbError::Validation("Excel export has too many rows".to_owned()))?;
        let worksheet = self
            .workbook
            .as_mut()
            .ok_or_else(|| DbError::Internal("excel workbook is not open".to_owned()))?
            .worksheet_from_index(0)
            .map_err(|error| DbError::Internal(format!("excel sheet is missing: {error}")))?;
        for (index, cell) in cells.iter().take(self.columns.len()).enumerate() {
            write_excel_cell(worksheet, row, index, cell)?;
        }
        Ok(())
    }

    fn insert_row(&mut self, cells: &[ExportCell<'_>]) -> Result<(), DbError> {
        if self.columns.is_empty() {
            return Ok(());
        }
        let values = self.joined(cells, ", ", |cell| format_cell_sql_literal(cell, self.settings.driver));
        if self.rows.is_multiple_of(SQL_INSERT_BATCH) {
            if self.rows > 0 {
                self.put(";\n\n")?;
            }
            let prefix = self.insert_prefix.clone();
            self.put(&prefix)?;
        } else {
            self.put(",\n")?;
        }
        self.put(&format!("  ({values})"))
    }
}

/// Owned text of a database value that has no text of its own.
pub enum ExportValue<'a> {
    Borrowed(ExportCell<'a>),
    Number(String),
    Json(String),
    Bytes(String),
}

impl<'a> ExportValue<'a> {
    pub fn as_cell(&self) -> ExportCell<'_> {
        match self {
            Self::Borrowed(cell) => *cell,
            Self::Number(value) => ExportCell::Number(value),
            Self::Json(value) => ExportCell::Json(value),
            Self::Bytes(value) => ExportCell::Bytes(value),
        }
    }
}

impl<'a> From<&'a CellValue> for ExportValue<'a> {
    fn from(value: &'a CellValue) -> Self {
        match value {
            CellValue::Null => Self::Borrowed(ExportCell::Null),
            CellValue::Bool(value) => Self::Borrowed(ExportCell::Bool(*value)),
            CellValue::Int64(value) => Self::Number(value.to_string()),
            CellValue::Float64(value) => Self::Number(value.to_string()),
            CellValue::Decimal(value) => Self::Borrowed(ExportCell::Number(value)),
            CellValue::Text(value)
            | CellValue::Uuid(value)
            | CellValue::DateTime(value)
            | CellValue::Timestamp(value)
            | CellValue::TimestampTz(value)
            | CellValue::TimeTz(value)
            | CellValue::Date(value)
            | CellValue::Time(value)
            | CellValue::Interval(value)
            | CellValue::Inet(value) => Self::Borrowed(ExportCell::Text(value)),
            CellValue::Bytes(value) => Self::Bytes(format!("\\x{}", hex::encode(value))),
            CellValue::Json(value) => Self::Json(value.to_string()),
        }
    }
}

fn write_error(error: std::io::Error) -> DbError {
    DbError::Internal(format!("Could not write the export: {error}"))
}

#[cfg(test)]
#[path = "tests/result_writer_tests.rs"]
mod tests;
