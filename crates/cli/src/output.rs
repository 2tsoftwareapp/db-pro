use std::io::{ErrorKind, StdoutLock, Write};
use std::process::ExitCode;

use db_pro_core::domain::query::{CellValue, QueryResult};
use unicode_width::UnicodeWidthStr;

use crate::exit_code::CliExitCode;

#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
#[value(rename_all = "lowercase")]
pub enum OutputFormat {
    Table,
    Json,
    Csv,
}

/// Runs `write` against stdout and turns its outcome into the process exit code.
pub fn write_stdout(write: impl FnOnce(&mut StdoutLock<'static>) -> std::io::Result<()>) -> ExitCode {
    let mut stdout = std::io::stdout().lock();
    exit_code_for_write(write(&mut stdout).and_then(|()| stdout.flush()))
}

/// A closed pipe (`db-pro ... | head`) means the reader has what it wanted, not a failure.
pub fn exit_code_for_write(outcome: std::io::Result<()>) -> ExitCode {
    match outcome {
        Ok(()) => CliExitCode::Success.into(),
        Err(error) if error.kind() == ErrorKind::BrokenPipe => CliExitCode::Success.into(),
        Err(error) => {
            eprintln!("error: failed to write output: {error}");
            CliExitCode::Internal.into()
        }
    }
}

/// Renders a query result in the requested format. Each format writes the full result set in
/// one pass; none of them load more than what `QueryResult` already holds.
pub fn render_query_result(out: &mut impl Write, result: &QueryResult, format: OutputFormat) -> std::io::Result<()> {
    match format {
        OutputFormat::Table => render_table(out, result),
        OutputFormat::Json => render_json(out, result),
        OutputFormat::Csv => render_csv(out, result),
    }
}

fn render_json(out: &mut impl Write, result: &QueryResult) -> std::io::Result<()> {
    let rows: Vec<serde_json::Value> = result
        .rows
        .iter()
        .map(|row| {
            let object = result
                .columns
                .iter()
                .zip(&row.0)
                .map(|(column, cell)| (column.name.clone(), cell_to_json(cell)))
                .collect::<serde_json::Map<_, _>>();
            serde_json::Value::Object(object)
        })
        .collect();
    let json = serde_json::to_string_pretty(&rows).map_err(std::io::Error::other)?;
    writeln!(out, "{json}")
}

fn cell_to_json(cell: &CellValue) -> serde_json::Value {
    match cell {
        CellValue::Null => serde_json::Value::Null,
        CellValue::Bool(value) => serde_json::Value::Bool(*value),
        CellValue::Int64(value) => serde_json::Value::Number((*value).into()),
        CellValue::Float64(value) => serde_json::Number::from_f64(*value)
            .map(serde_json::Value::Number)
            .unwrap_or(serde_json::Value::Null),
        CellValue::Json(value) => value.clone(),
        CellValue::Bytes(value) => serde_json::Value::String(format!("\\x{}", hex_encode(value))),
        _ => serde_json::Value::String(cell_display(cell)),
    }
}

fn hex_encode(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn render_csv(out: &mut impl Write, result: &QueryResult) -> std::io::Result<()> {
    let mut writer = csv::Writer::from_writer(out);
    writer
        .write_record(result.columns.iter().map(|column| column.name.as_str()))
        .map_err(csv_io_error)?;
    for row in &result.rows {
        writer
            .write_record(row.0.iter().map(cell_display))
            .map_err(csv_io_error)?;
    }
    writer.flush()
}

/// `io::Error::from(csv::Error)` hides the underlying kind, which `BrokenPipe` handling needs.
fn csv_io_error(error: csv::Error) -> std::io::Error {
    if !error.is_io_error() {
        return std::io::Error::other(error);
    }
    match error.into_kind() {
        csv::ErrorKind::Io(error) => error,
        other => std::io::Error::other(format!("{other:?}")),
    }
}

fn render_table(out: &mut impl Write, result: &QueryResult) -> std::io::Result<()> {
    // DML and DDL return no columns; a header and separator would be two blank lines.
    if result.columns.is_empty() {
        return write_row_count(out, result.row_count);
    }
    let headers: Vec<String> = result.columns.iter().map(|column| one_line(&column.name)).collect();
    let headers: Vec<&str> = headers.iter().map(String::as_str).collect();
    let rows: Vec<Vec<String>> = result
        .rows
        .iter()
        .map(|row| row.0.iter().map(|cell| one_line(&cell_display(cell))).collect())
        .collect();

    let mut widths: Vec<usize> = headers.iter().map(|header| header.width()).collect();
    for row in &rows {
        for (index, cell) in row.iter().enumerate() {
            if let Some(width) = widths.get_mut(index) {
                *width = (*width).max(cell.width());
            }
        }
    }

    write_table_row(out, &headers, &widths)?;
    let separator: Vec<String> = widths.iter().map(|width| "-".repeat(*width)).collect();
    write_table_row(out, &separator.iter().map(String::as_str).collect::<Vec<_>>(), &widths)?;
    for row in &rows {
        let cells: Vec<&str> = row.iter().map(String::as_str).collect();
        write_table_row(out, &cells, &widths)?;
    }
    write_row_count(out, result.row_count)
}

/// A line break or tab inside a cell would break the column alignment of a table. Backslashes are
/// escaped too, so that a literal `\n` does not read as a line break.
fn one_line(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
        .replace('\t', "\\t")
}

fn write_row_count(out: &mut impl Write, row_count: u64) -> std::io::Result<()> {
    writeln!(out, "({row_count} row{})", if row_count == 1 { "" } else { "s" })
}

fn write_table_row(out: &mut impl Write, cells: &[&str], widths: &[usize]) -> std::io::Result<()> {
    let line = cells
        .iter()
        .zip(widths)
        .map(|(cell, width)| format!("{cell}{}", " ".repeat(width.saturating_sub(cell.width()))))
        .collect::<Vec<_>>()
        .join("  ");
    writeln!(out, "{}", line.trim_end())
}

/// Plain-text rendering shared by the table and CSV formats; JSON keeps native types instead.
fn cell_display(cell: &CellValue) -> String {
    match cell {
        CellValue::Null => String::new(),
        CellValue::Bool(value) => value.to_string(),
        CellValue::Int64(value) => value.to_string(),
        CellValue::Float64(value) => value.to_string(),
        CellValue::Decimal(value)
        | CellValue::Text(value)
        | CellValue::Uuid(value)
        | CellValue::DateTime(value)
        | CellValue::Timestamp(value)
        | CellValue::TimestampTz(value)
        | CellValue::TimeTz(value)
        | CellValue::Date(value)
        | CellValue::Time(value)
        | CellValue::Interval(value)
        | CellValue::Inet(value) => value.clone(),
        CellValue::Bytes(value) => format!("\\x{}", hex_encode(value)),
        CellValue::Json(value) => value.to_string(),
    }
}

#[cfg(test)]
#[path = "tests/output_tests.rs"]
mod tests;
