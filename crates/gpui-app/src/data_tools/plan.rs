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

/// Rejects a ragged CSV instead of silently padding or truncating a row.
pub(super) fn validate_widths(columns: &[String], rows: &[Vec<String>]) -> Result<(), String> {
    let width = columns.len();
    for (index, row) in rows.iter().enumerate() {
        if row.len() != width {
            return Err(format!("row {} has {} cells, expected {width}", index + 1, row.len()));
        }
    }
    Ok(())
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

/// One source column of the import wizard's mapping step: the auto-matched
/// target (by case-insensitive name), a sample value from the first data
/// row, and whether the user excluded it from the write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct MappingEntry {
    pub(super) source: String,
    pub(super) sample: String,
    pub(super) matched_target: Option<String>,
    pub(super) ignored: bool,
}

/// Mapping-row status shown in the wizard's "Mapping & Validation" step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum MappingStatus {
    Mapped,
    Ignored,
    /// The sample value cannot cast to the target column's type.
    TypeError(String),
    /// The sample value is empty and the target column is `NOT NULL`.
    NullError(String),
    /// Another non-ignored source column already maps to the same target,
    /// which would otherwise produce a duplicate column name in the
    /// generated `INSERT` and silently drop one of the two values.
    DuplicateTarget(String),
}

/// Auto-matches each source column to a same-named target column; an
/// unmatched column starts ignored since there is nowhere to write it.
pub(super) fn build_mapping(
    columns: &[String],
    sample_row: Option<&[String]>,
    detail: &UiTableSummary,
) -> Vec<MappingEntry> {
    columns
        .iter()
        .enumerate()
        .map(|(index, source)| {
            let sample = sample_row.and_then(|row| row.get(index)).cloned().unwrap_or_default();
            let matched_target = detail
                .columns
                .iter()
                .find(|column| column.name.eq_ignore_ascii_case(source))
                .map(|column| column.name.clone());
            let ignored = matched_target.is_none();
            MappingEntry {
                source: source.clone(),
                sample,
                matched_target,
                ignored,
            }
        })
        .collect()
}

/// Validates every mapping row at once, so a duplicate target can be
/// detected across entries (a single row's `mapping_status` has no way to
/// see whether another row already claims the same target column).
pub(super) fn mapping_statuses(mapping: &[MappingEntry], detail: &UiTableSummary) -> Vec<MappingStatus> {
    let mut target_counts: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    for entry in mapping {
        if !entry.ignored {
            if let Some(target) = &entry.matched_target {
                *target_counts.entry(target.as_str()).or_default() += 1;
            }
        }
    }
    mapping
        .iter()
        .map(|entry| {
            if !entry.ignored {
                if let Some(target) = &entry.matched_target {
                    if target_counts.get(target.as_str()).copied().unwrap_or(0) > 1 {
                        return MappingStatus::DuplicateTarget(format!("another column also maps to {target}"));
                    }
                }
            }
            mapping_status(entry, detail)
        })
        .collect()
}

/// Validates one mapping row's sample value against its target column, for
/// the inline status badge and the "N errors blocking" gate. Duplicate
/// targets across rows are not detected here — use `mapping_statuses` for
/// that, since it requires seeing every row at once.
pub(super) fn mapping_status(entry: &MappingEntry, detail: &UiTableSummary) -> MappingStatus {
    if entry.ignored {
        return MappingStatus::Ignored;
    }
    let Some(target) = &entry.matched_target else {
        return MappingStatus::Ignored;
    };
    let Some(column) = detail.columns.iter().find(|column| &column.name == target) else {
        return MappingStatus::TypeError("target column no longer exists".to_owned());
    };
    let value = entry.sample.trim();
    // An explicit `NULL` token always means NULL. A plain empty string is
    // only a NULL stand-in for non-text columns: `build_import_insert_sql`
    // writes it as `''` for everything else, which a NOT NULL text column
    // accepts just fine.
    let is_null_token = entry.sample == "NULL";
    let is_empty_non_text = value.is_empty() && !is_text_like(&column.data_type);
    if is_null_token || is_empty_non_text {
        if !column.nullable {
            let found = if is_null_token { "NULL" } else { "empty" };
            return MappingStatus::NullError(format!("{} is NOT NULL but the sample row is {found}", column.name));
        }
        return MappingStatus::Mapped;
    }
    if value.is_empty() {
        // Empty string into a text column: valid regardless of nullability.
        return MappingStatus::Mapped;
    }
    if let Some(reason) = type_mismatch(&column.data_type, value) {
        return MappingStatus::TypeError(reason);
    }
    MappingStatus::Mapped
}

fn is_text_like(data_type: &str) -> bool {
    let base = base_type_token(data_type);
    base.contains("char") || base.contains("text") || base.contains("clob")
}

const INTEGER_TYPE_TOKENS: &[&str] = &[
    "tinyint",
    "mediumint",
    "smallint",
    "integer",
    "int",
    "int2",
    "int4",
    "int8",
    "bigint",
    "serial",
    "bigserial",
    "smallserial",
];

const FLOATING_TYPE_TOKENS: &[&str] = &[
    "numeric",
    "decimal",
    "real",
    "double precision",
    "double",
    "float",
    "float4",
    "float8",
];

/// The declared type with any `(precision, scale)` suffix and surrounding
/// whitespace stripped, lowercased — e.g. `"NUMERIC(10,2)"` -> `"numeric"`.
fn base_type_token(data_type: &str) -> String {
    data_type
        .split('(')
        .next()
        .unwrap_or(data_type)
        .trim()
        .to_ascii_lowercase()
}

/// Loose, best-effort type check from a CSV text sample — not a substitute
/// for the database's own cast errors, only an early, in-UI warning. Matches
/// whole type tokens (after stripping any `(precision, scale)`), not bare
/// substrings: `lowered.contains("int")` previously misfired on `interval`
/// and `point`, which both contain "int" as a substring but are not numeric.
fn type_mismatch(data_type: &str, value: &str) -> Option<String> {
    let lowered = base_type_token(data_type);
    let is_unsigned = data_type.to_ascii_lowercase().contains("unsigned");
    let base = lowered
        .trim_end_matches(" zerofill")
        .trim_end_matches(" unsigned")
        .trim_end_matches(" signed");
    if INTEGER_TYPE_TOKENS.contains(&base) {
        // `BIGINT UNSIGNED` holds values above `i64::MAX`.
        let parsed = if is_unsigned {
            value.parse::<u64>().is_ok()
        } else {
            value.parse::<i64>().is_ok()
        };
        if !parsed {
            return Some(format!("\"{value}\" is not an integer for {data_type}"));
        }
    } else if FLOATING_TYPE_TOKENS.contains(&base) {
        match value.parse::<f64>() {
            Ok(parsed) if parsed.is_finite() => {
                if is_unsigned && parsed < 0.0 {
                    return Some(format!("\"{value}\" is negative, which {data_type} does not allow"));
                }
            }
            _ => return Some(format!("\"{value}\" is not a number for {data_type}")),
        }
    } else if base.contains("bool") {
        if !matches!(
            value.to_ascii_lowercase().as_str(),
            "true" | "false" | "t" | "f" | "0" | "1" | "yes" | "no"
        ) {
            return Some(format!("\"{value}\" is not a boolean for {data_type}"));
        }
    } else if base.contains("uuid") && !looks_like_uuid(value) {
        return Some(format!("\"{value}\" is not a UUID for {data_type}"));
    }
    None
}

fn looks_like_uuid(value: &str) -> bool {
    let parts: Vec<&str> = value.split('-').collect();
    parts.len() == 5
        && [8usize, 4, 4, 4, 12]
            .iter()
            .zip(&parts)
            .all(|(len, part)| part.len() == *len && part.chars().all(|ch| ch.is_ascii_hexdigit()))
}

/// Keeps only the mapped (non-ignored) columns, in source order, projecting
/// every data row down to the same columns so SQL target list and row values
/// always line up.
pub(super) fn project_mapped_rows(mapping: &[MappingEntry], rows: &[Vec<String>]) -> (Vec<String>, Vec<Vec<String>>) {
    let mapped_indices: Vec<usize> = mapping
        .iter()
        .enumerate()
        .filter(|(_, entry)| !entry.ignored && entry.matched_target.is_some())
        .map(|(index, _)| index)
        .collect();
    let targets = mapped_indices
        .iter()
        .filter_map(|&index| mapping[index].matched_target.clone())
        .collect();
    let projected = rows
        .iter()
        .map(|row| {
            mapped_indices
                .iter()
                .map(|&index| row.get(index).cloned().unwrap_or_default())
                .collect()
        })
        .collect();
    (targets, projected)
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
