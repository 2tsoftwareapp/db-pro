//! Writes the rows of an export task to its file.

use std::path::Path;

use db_pro_protocol::{UiCell, UiQueryExecutionOutput, UiQueryResult};

use crate::query_workbench::export::delimited;
use crate::server_admin::audit_export::write_file_atomically;

/// The most rows an export writes. The query asks for one more to tell when the table is longer.
pub(super) const EXPORT_ROWS: u32 = 1_000;

/// An array of objects; a repeated column name gets a number so no value is lost.
fn json(result: &UiQueryResult) -> Result<String, String> {
    let mut keys: Vec<String> = Vec::new();
    for column in &result.columns {
        let mut key = column.name.clone();
        let mut copy = 2;
        while keys.contains(&key) {
            key = format!("{}_{copy}", column.name);
            copy += 1;
        }
        keys.push(key);
    }
    let rows = result
        .rows
        .iter()
        .map(|row| {
            keys.iter()
                .cloned()
                .zip(row.iter().map(|cell| {
                    match cell {
                        UiCell::Null => serde_json::Value::Null,
                        UiCell::Boolean(value) => (*value).into(),
                        // Kept as text unless it round-trips, so no digit is rounded away.
                        UiCell::Number(value) => value
                            .parse::<serde_json::Number>()
                            .ok()
                            .filter(|number| number.to_string() == *value)
                            .map_or_else(|| value.clone().into(), serde_json::Value::Number),
                        UiCell::Text(value) | UiCell::Json(value) | UiCell::Bytes(value) => value.clone().into(),
                    }
                }))
                .collect::<serde_json::Map<_, _>>()
        })
        .collect::<Vec<_>>();
    serde_json::to_string_pretty(&rows).map_err(|error| format!("Could not encode the rows: {error}"))
}

pub(super) fn write(path: &Path, format: &str, output: &UiQueryExecutionOutput) -> Result<String, String> {
    if let Some(error) = output.statements.iter().find_map(|statement| statement.error.as_ref()) {
        return Err(error.message.clone());
    }
    let result = output
        .statements
        .iter()
        .find_map(|statement| statement.result_set.as_ref())
        .ok_or("The export query returned no result set.")?;
    let cut = result.rows.len() > EXPORT_ROWS as usize;
    let capped;
    let result = if cut {
        capped = UiQueryResult {
            columns: result.columns.clone(),
            rows: result.rows[..EXPORT_ROWS as usize].to_vec(),
            row_count: u64::from(EXPORT_ROWS),
            duration_ms: result.duration_ms,
        };
        &capped
    } else {
        result
    };
    let body = match format {
        "json" => json(result)?,
        "tsv" => delimited(result, '\t'),
        _ => delimited(result, ','),
    };
    path.parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| write_file_atomically(path, body.as_bytes()))
        .map_err(|error| format!("The export file was not written: {error}"))?;
    let note = if cut {
        format!(" — only the first {EXPORT_ROWS} rows; the table has more")
    } else {
        String::new()
    };
    Ok(format!(
        "Exported {} rows to {}{note}",
        result.rows.len(),
        path.display()
    ))
}
