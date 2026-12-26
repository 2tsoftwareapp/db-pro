//! Local-only evidence export: a masked, provenance-stamped report of a
//! snapshot comparison. Nothing here sends data anywhere — it only ever
//! writes a file the caller chose.

use std::collections::BTreeSet;
use std::path::Path;

use serde_json::{json, Value};

use db_pro_core::domain::masking::{mask_cell, ColumnMask, MaskRule};

use super::diff::{ComparisonPreflight, RowDiff, RowDiffState};
use super::model::SnapshotRecord;

pub(super) struct EvidenceOptions<'a> {
    /// Columns that stay unmasked. Everything else sharable is masked by
    /// default — the reviewer must opt in to seeing raw values, not opt out.
    pub(super) unmasked_columns: &'a BTreeSet<String>,
    pub(super) tester_note: &'a str,
    pub(super) include_matched: bool,
}

fn mask_value(column: &str, value: &Option<String>, options: &EvidenceOptions) -> Value {
    if options.unmasked_columns.contains(column) {
        return value.clone().map_or(Value::Null, Value::String);
    }
    let rule = ColumnMask {
        column: column.to_owned(),
        rule: MaskRule::Redact,
        replacement: String::new(),
        keep_prefix: 0,
        keep_suffix: 0,
    };
    match value {
        None => Value::Null,
        Some(raw) => Value::String(mask_cell(Some(raw.as_str()), &rule, false, "")),
    }
}

/// The key is a single joined string, not a per-column value, so it can only
/// be shown raw or fully redacted — never partially. It is shown raw only
/// when every column that makes it up has been explicitly unmasked; masking
/// everything by default must not leak a sensitive key (e.g. an email used
/// as the comparison key) just because it is not one of the diffed fields.
fn mask_key(key: &str, key_columns: &[String], options: &EvidenceOptions) -> Value {
    if !key_columns.is_empty()
        && key_columns
            .iter()
            .all(|column| options.unmasked_columns.contains(column))
    {
        Value::String(key.to_owned())
    } else {
        Value::String("***".to_owned())
    }
}

fn state_label(state: RowDiffState) -> &'static str {
    match state {
        RowDiffState::Changed => "changed",
        RowDiffState::OnlyExpected => "only_expected",
        RowDiffState::OnlyActual => "only_actual",
        RowDiffState::Matched => "matched",
    }
}

/// Builds the evidence document. Unmasked columns are listed explicitly in
/// `provenance.unmasked_fields` so a reviewer never has to guess what was
/// held back — the same spirit as the Export screen's write-error reporting.
pub(super) fn build_evidence(
    expected: &SnapshotRecord,
    actual: &SnapshotRecord,
    preflight: &ComparisonPreflight,
    diffs: &[RowDiff],
    options: &EvidenceOptions,
) -> Value {
    let rows: Vec<Value> = diffs
        .iter()
        .filter(|row| options.include_matched || row.state != RowDiffState::Matched)
        .map(|row| {
            json!({
                "key": mask_key(&row.key, &expected.key_columns, options),
                "state": state_label(row.state),
                "fields": row.fields.iter().map(|field| json!({
                    "column": field.column,
                    "expected": mask_value(&field.column, &field.expected, options),
                    "actual": mask_value(&field.column, &field.actual, options),
                    "changed": field.changed,
                })).collect::<Vec<_>>(),
            })
        })
        .collect();
    let counts = |state: RowDiffState| diffs.iter().filter(|row| row.state == state).count();
    json!({
        "provenance": {
            "expected": { "name": expected.name, "source": expected.source_label, "captured_at": expected.created_at },
            "actual": { "name": actual.name, "source": actual.source_label, "captured_at": actual.created_at },
            "key_columns": expected.key_columns,
            "unmasked_fields": options.unmasked_columns.iter().collect::<Vec<_>>(),
            "credentials_excluded": true,
        },
        "warnings": preflight.warnings,
        "summary": {
            "matched": counts(RowDiffState::Matched),
            "changed": counts(RowDiffState::Changed),
            "only_expected": counts(RowDiffState::OnlyExpected),
            "only_actual": counts(RowDiffState::OnlyActual),
            "rows_included": rows.len(),
            "matched_included": options.include_matched,
        },
        "tester_note": options.tester_note,
        "rows": rows,
    })
}

pub(super) fn write_evidence(path: &Path, evidence: &Value) -> Result<(), String> {
    let json = serde_json::to_string_pretty(evidence).map_err(|error| format!("serialize evidence: {error}"))?;
    std::fs::write(path, json).map_err(|error| format!("write {}: {error}", path.display()))
}

#[cfg(test)]
#[path = "tests/evidence_tests.rs"]
mod tests;
