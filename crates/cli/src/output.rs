use std::io::Write;

use db_pro_core::domain::query::{CellValue, QueryResult};

#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
#[value(rename_all = "lowercase")]
pub enum OutputFormat {
    Table,
    Json,
    Csv,
}

/// Renders a query result to stdout in the requested format. Each format writes the full
/// result set in one pass; none of them load more than what `QueryResult` already holds.
pub fn render_query_result(result: &QueryResult, format: OutputFormat) -> std::io::Result<()> {
    match format {
        OutputFormat::Table => render_table(result),
        OutputFormat::Json => render_json(result),
        OutputFormat::Csv => render_csv(result),
    }
}

fn render_json(result: &QueryResult) -> std::io::Result<()> {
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
    println!("{json}");
    Ok(())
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

fn render_csv(result: &QueryResult) -> std::io::Result<()> {
    let mut writer = csv::Writer::from_writer(std::io::stdout());
    writer.write_record(result.columns.iter().map(|column| column.name.as_str()))?;
    for row in &result.rows {
        writer.write_record(row.0.iter().map(cell_display))?;
    }
    writer.flush()
}

fn render_table(result: &QueryResult) -> std::io::Result<()> {
    let headers: Vec<&str> = result.columns.iter().map(|column| column.name.as_str()).collect();
    let rows: Vec<Vec<String>> = result
        .rows
        .iter()
        .map(|row| row.0.iter().map(cell_display).collect())
        .collect();

    let mut widths: Vec<usize> = headers.iter().map(|header| header.len()).collect();
    for row in &rows {
        for (index, cell) in row.iter().enumerate() {
            widths[index] = widths[index].max(cell.len());
        }
    }

    let mut stdout = std::io::stdout().lock();
    write_table_row(&mut stdout, &headers, &widths)?;
    let separator: Vec<String> = widths.iter().map(|width| "-".repeat(*width)).collect();
    write_table_row(
        &mut stdout,
        &separator.iter().map(String::as_str).collect::<Vec<_>>(),
        &widths,
    )?;
    for row in &rows {
        let cells: Vec<&str> = row.iter().map(String::as_str).collect();
        write_table_row(&mut stdout, &cells, &widths)?;
    }
    writeln!(
        stdout,
        "({} row{})",
        result.row_count,
        if result.row_count == 1 { "" } else { "s" }
    )
}

fn write_table_row(stdout: &mut impl Write, cells: &[&str], widths: &[usize]) -> std::io::Result<()> {
    let line = cells
        .iter()
        .zip(widths)
        .map(|(cell, width)| format!("{cell:<width$}", width = width))
        .collect::<Vec<_>>()
        .join("  ");
    writeln!(stdout, "{}", line.trim_end())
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
