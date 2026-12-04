//! Pure plan building, CSV parsing and export rendering. No GPUI types here.

use db_pro_core::domain::synthetic_data::{
    generate_rows, infer_generator, qualify_table, quote_ident, render_insert_sql, ColumnSpec, SyntheticPlan,
};
use db_pro_protocol::{UiCell, UiQueryResult, UiTableSummary};

use super::MAX_WRITE_ROWS;

/// Port of `crates/app/src/tools/synthetic_data.rs::build_plan` — same
/// inference, same FK key pools, same validation order.
pub(super) fn build_synthetic_plan(
    table_selection: &str,
    row_count_input: &str,
    seed_input: &str,
    null_pct_input: &str,
    table_details: &[UiTableSummary],
) -> Result<SyntheticPlan, String> {
    if table_selection.is_empty() {
        return Err("select a table".into());
    }
    let (schema, name) = split_qualified(table_selection);
    let detail = table_details
        .iter()
        .find(|table| table.name == name && (schema.is_empty() || table.schema == schema))
        .ok_or_else(|| "table metadata not loaded".to_owned())?;
    let row_count: u64 = row_count_input
        .trim()
        .parse()
        .map_err(|_| "invalid row count".to_owned())?;
    let seed: u64 = seed_input.trim().parse().map_err(|_| "invalid seed".to_owned())?;
    let null_rate_pct: u8 = null_pct_input.trim().parse().map_err(|_| "invalid null %".to_owned())?;
    let mut columns: Vec<ColumnSpec> = detail
        .columns
        .iter()
        .map(|column| ColumnSpec {
            name: column.name.clone(),
            data_type: column.data_type.clone(),
            nullable: column.nullable,
            is_primary_key: column.is_primary_key,
            generator: infer_generator(&column.data_type),
            fk_values: Vec::new(),
        })
        .collect();

    // Keep FK seed values deterministic and bounded for preview/export.
    for foreign_key in &detail.foreign_keys {
        for from_column in &foreign_key.from_columns {
            if let Some(column) = columns.iter_mut().find(|column| column.name == *from_column) {
                let pool_len = usize::try_from(row_count.clamp(1, 50)).map_err(|_| "invalid row count".to_owned())?;
                column.fk_values = (1..=pool_len).map(|index| index.to_string()).collect();
            }
        }
    }

    Ok(SyntheticPlan {
        schema: detail.schema.clone(),
        table: detail.name.clone(),
        columns,
        row_count,
        seed,
        null_rate_pct,
    })
}

/// INSERT script for a synthetic seed, capped like the egui export (≤ 500 rows).
pub(super) fn build_synthetic_insert_sql(plan: &SyntheticPlan) -> Result<(String, usize), String> {
    let count =
        usize::try_from(plan.row_count.min(MAX_WRITE_ROWS as u64)).map_err(|_| "invalid row count".to_owned())?;
    let rows = generate_rows(plan, count)?;
    let script = render_insert_sql(plan, &rows)?;
    // The runtime wraps a mutating batch itself and refuses explicit transaction control.
    let script = script.replacen("\nBEGIN;\n", "\n", 1);
    let sql = script.strip_suffix("COMMIT;\n").unwrap_or(&script).to_owned();
    Ok((sql, count))
}

pub(super) fn split_qualified(selection: &str) -> (String, String) {
    match selection.split_once('.') {
        Some((schema, table)) => (schema.trim().to_owned(), table.trim().to_owned()),
        None => (String::new(), selection.trim().to_owned()),
    }
}

/// RFC-4180-ish CSV parser: quoted fields, escaped `""`, CRLF or LF endings.
/// Returns rows of raw cell strings; width consistency is validated by callers.
pub(super) fn parse_csv(input: &str) -> Result<Vec<Vec<String>>, String> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut chars = input.chars().peekable();
    let mut pending_record_end = false;

    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    in_quotes = false;
                    pending_record_end = true;
                }
            } else {
                field.push(ch);
            }
            continue;
        }
        match ch {
            '"' if field.is_empty() => in_quotes = true,
            ',' => {
                row.push(std::mem::take(&mut field));
                pending_record_end = false;
            }
            '\n' => {
                row.push(std::mem::take(&mut field));
                rows.push(std::mem::take(&mut row));
                pending_record_end = false;
            }
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                row.push(std::mem::take(&mut field));
                rows.push(std::mem::take(&mut row));
                pending_record_end = false;
            }
            _ => {
                field.push(ch);
                pending_record_end = true;
            }
        }
    }
    if in_quotes {
        return Err("unterminated quoted CSV field".to_owned());
    }
    if pending_record_end || !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    Ok(rows)
}

/// Resolve import columns: the header row when present, otherwise the target
/// table's column order from introspected metadata.
pub(super) fn resolve_import_columns(
    header: bool,
    rows: &[Vec<String>],
    schema: &str,
    table: &str,
    table_details: &[UiTableSummary],
) -> Result<(Vec<String>, usize), String> {
    if rows.is_empty() {
        return Err("no CSV rows parsed".to_owned());
    }
    if header {
        let columns = rows[0].iter().map(|name| name.trim().to_owned()).collect::<Vec<_>>();
        if columns.iter().any(|name| name.is_empty()) {
            return Err("CSV header contains an empty column name".to_owned());
        }
        return Ok((columns, 1));
    }
    let detail = table_details
        .iter()
        .find(|detail| detail.name == table && (schema.is_empty() || detail.schema == schema))
        .ok_or_else(|| "table metadata not loaded — load the schema or use a header row".to_owned())?;
    if detail.columns.is_empty() {
        return Err("target table has no columns in metadata".to_owned());
    }
    Ok((detail.columns.iter().map(|column| column.name.clone()).collect(), 0))
}

/// INSERT script for parsed CSV rows. Values are bound as quoted text
/// literals except the exact token `NULL`; PostgreSQL and SQLite coerce
/// unknown-type literals to the column type, and every identifier is quoted.
pub(super) fn build_import_insert_sql(
    schema: &str,
    table: &str,
    columns: &[String],
    rows: &[Vec<String>],
) -> Result<String, String> {
    if schema.is_empty() && table.is_empty() {
        return Err("enter a target table".to_owned());
    }
    if columns.is_empty() {
        return Err("no columns resolved".to_owned());
    }
    if rows.is_empty() {
        return Err("no data rows to import".to_owned());
    }
    let width = columns.len();
    let cols = columns
        .iter()
        .map(|name| quote_ident(name))
        .collect::<Vec<_>>()
        .join(", ");
    let qualified = qualify_table(schema, table);
    let mut out = String::new();
    out.push_str(&format!("-- csv import rows={}\n", rows.len()));
    for row in rows {
        if row.len() != width {
            return Err(format!("row width mismatch: expected {width}, got {}", row.len()));
        }
        let values = row
            .iter()
            .map(|value| {
                if value == "NULL" {
                    "NULL".to_owned()
                } else {
                    format!("'{}'", value.replace('\'', "''"))
                }
            })
            .collect::<Vec<_>>()
            .join(", ");
        out.push_str(&format!("INSERT INTO {qualified} ({cols}) VALUES ({values});\n"));
    }
    Ok(out)
}

/// Render a query result as CSV (header + rows) or JSONL. Cells the runtime
/// elided for transport are reported through `transport_truncated` so the UI
/// can warn instead of silently writing partial values.
pub(super) fn render_export(result: &UiQueryResult, csv: bool) -> (String, bool) {
    let mut transport_truncated = false;
    for row in &result.rows {
        if row.iter().any(UiCell::is_truncated) {
            transport_truncated = true;
            break;
        }
    }
    let text = if csv {
        render_csv_text(result)
    } else {
        render_jsonl_text(result)
    };
    (text, transport_truncated)
}

fn render_csv_text(result: &UiQueryResult) -> String {
    let mut out = String::new();
    out.push_str(
        &result
            .columns
            .iter()
            .map(|column| csv_field(&column.name))
            .collect::<Vec<_>>()
            .join(","),
    );
    out.push('\n');
    for row in &result.rows {
        out.push_str(
            &row.iter()
                .map(|cell| csv_field(&cell_text(cell)))
                .collect::<Vec<_>>()
                .join(","),
        );
        out.push('\n');
    }
    out
}

fn render_jsonl_text(result: &UiQueryResult) -> String {
    let mut out = String::new();
    for row in &result.rows {
        let fields = result
            .columns
            .iter()
            .zip(row.iter())
            .map(|(column, cell)| format!("{}:{}", json_string(&column.name), json_value(cell)))
            .collect::<Vec<_>>()
            .join(",");
        out.push_str(&format!("{{{fields}}}\n"));
    }
    out
}

fn cell_text(cell: &UiCell) -> String {
    match cell {
        UiCell::Null => String::new(),
        UiCell::Boolean(value) => value.to_string(),
        UiCell::Number(value) | UiCell::Text(value) | UiCell::Json(value) | UiCell::Bytes(value) => value.clone(),
    }
}

fn csv_field(value: &str) -> String {
    // Spreadsheets would otherwise evaluate a database value as a formula.
    let guarded = db_pro_core::application::delimited_transfer::guard_csv_field(value);
    let value = guarded.as_ref();
    if value.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_owned()
    }
}

fn json_value(cell: &UiCell) -> String {
    match cell {
        UiCell::Null => "null".to_owned(),
        UiCell::Boolean(value) => value.to_string(),
        UiCell::Number(value) => value.clone(),
        UiCell::Text(value) | UiCell::Json(value) | UiCell::Bytes(value) => json_string(value),
    }
}

fn json_string(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            ch if (ch as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", ch as u32)),
            ch => out.push(ch),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
#[path = "tests/plan_tests.rs"]
mod tests;
