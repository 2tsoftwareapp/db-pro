//! Keyed diff between two snapshots, and the preflight that must pass before
//! a diff is trusted.

use super::model::SnapshotRecord;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RowDiffState {
    Changed,
    OnlyExpected,
    OnlyActual,
    Matched,
}

impl RowDiffState {
    pub(super) const ALL: [Self; 4] = [Self::Changed, Self::OnlyExpected, Self::OnlyActual, Self::Matched];

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Changed => "Changed",
            Self::OnlyExpected => "Unpaired · Expected only",
            Self::OnlyActual => "Unpaired · Actual only",
            Self::Matched => "Matched",
        }
    }
}

#[derive(Debug, Clone)]
pub(super) struct FieldDiff {
    pub(super) column: String,
    pub(super) expected: Option<String>,
    pub(super) actual: Option<String>,
    pub(super) changed: bool,
}

#[derive(Debug, Clone)]
pub(super) struct RowDiff {
    pub(super) key: String,
    pub(super) state: RowDiffState,
    pub(super) fields: Vec<FieldDiff>,
}

#[derive(Debug, Clone, Default)]
pub(super) struct ComparisonPreflight {
    pub(super) shared_columns: Vec<String>,
    pub(super) expected_only_columns: Vec<String>,
    pub(super) actual_only_columns: Vec<String>,
    pub(super) blockers: Vec<String>,
    pub(super) warnings: Vec<String>,
}

impl ComparisonPreflight {
    pub(super) fn is_blocked(&self) -> bool {
        !self.blockers.is_empty()
    }
}

/// Everything that must be true before rows are compared: both keys valid
/// (non-NULL, unique — see [`SnapshotRecord::validate_key`]), the same key
/// columns chosen on both sides, and at least one shared column to compare.
/// Nothing here claims equality or completeness beyond what was loaded —
/// truncation on either side only ever demotes to a warning, never silently
/// drops rows from the blocker check.
pub(super) fn preflight(expected: &SnapshotRecord, actual: &SnapshotRecord) -> ComparisonPreflight {
    let mut out = ComparisonPreflight::default();
    push_key_blockers(expected, actual, &mut out);
    split_columns(expected, actual, &mut out);
    push_truncation_warnings(expected, actual, &mut out);
    out
}

fn push_key_blockers(expected: &SnapshotRecord, actual: &SnapshotRecord, out: &mut ComparisonPreflight) {
    if expected.key_columns != actual.key_columns {
        out.blockers.push(format!(
            "Key columns differ: Expected uses ({}), Actual uses ({}). Re-capture with the same key.",
            expected.key_columns.join(", "),
            actual.key_columns.join(", ")
        ));
    } else if expected.key_columns.is_empty() {
        out.blockers
            .push("No key column was chosen on either snapshot.".to_owned());
    }
    if !expected.is_key_valid() {
        out.blockers
            .push("Expected has a duplicate or NULL key value; comparison is blocked until resolved.".to_owned());
    }
    if !actual.is_key_valid() {
        out.blockers
            .push("Actual has a duplicate or NULL key value; comparison is blocked until resolved.".to_owned());
    }
}

/// Buckets columns into shared vs. side-only, and blocks only when there is
/// nothing left to compare — a column unique to one side is a warning, not a
/// reason to refuse the whole comparison.
fn split_columns(expected: &SnapshotRecord, actual: &SnapshotRecord, out: &mut ComparisonPreflight) {
    for column in &expected.columns {
        if actual.columns.contains(column) {
            out.shared_columns.push(column.clone());
        } else {
            out.expected_only_columns.push(column.clone());
        }
    }
    for column in &actual.columns {
        if !expected.columns.contains(column) {
            out.actual_only_columns.push(column.clone());
        }
    }
    if out.shared_columns.is_empty() {
        out.blockers
            .push("Expected and Actual share no columns to compare.".to_owned());
    }
    if !out.expected_only_columns.is_empty() {
        out.warnings.push(format!(
            "Columns only in Expected (not compared): {}",
            out.expected_only_columns.join(", ")
        ));
    }
    if !out.actual_only_columns.is_empty() {
        out.warnings.push(format!(
            "Columns only in Actual (not compared): {}",
            out.actual_only_columns.join(", ")
        ));
    }
}

fn push_truncation_warnings(expected: &SnapshotRecord, actual: &SnapshotRecord, out: &mut ComparisonPreflight) {
    if expected.truncated {
        out.warnings.push(format!(
            "Expected is truncated at {} rows; unloaded rows are unknown, not absent.",
            expected.rows.len()
        ));
    }
    if actual.truncated {
        out.warnings.push(format!(
            "Actual is truncated at {} rows; unloaded rows are unknown, not absent.",
            actual.rows.len()
        ));
    }
    if expected.truncated || actual.truncated {
        out.warnings
            .push("No overall equality, completeness, or absence conclusion is possible.".to_owned());
    }
}

/// Compares every row observed on either side, keyed by `preflight.shared_columns`
/// minus the key columns. Unpaired rows are reported as "only Expected" / "only
/// Actual", never silently dropped or treated as "removed"/"added" — an unloaded
/// row elsewhere is unknown, not absent (see `preflight`'s truncation warning).
pub(super) fn compute_diff(
    expected: &SnapshotRecord,
    actual: &SnapshotRecord,
    preflight: &ComparisonPreflight,
) -> Vec<RowDiff> {
    let compare_columns: Vec<&String> = preflight
        .shared_columns
        .iter()
        .filter(|c| !expected.key_columns.contains(c))
        .collect();
    let expected_keys = expected.key_indexes();
    let actual_keys = actual.key_indexes();
    let expected_column_indexes = first_column_indexes(expected);
    let actual_column_indexes = first_column_indexes(actual);

    let mut expected_by_key: std::collections::BTreeMap<String, &Vec<Option<String>>> = Default::default();
    for row in &expected.rows {
        if let Some(key) = expected.key_value(row, &expected_keys) {
            expected_by_key.insert(key, row);
        }
    }
    let mut actual_by_key: std::collections::BTreeMap<String, &Vec<Option<String>>> = Default::default();
    for row in &actual.rows {
        if let Some(key) = actual.key_value(row, &actual_keys) {
            actual_by_key.insert(key, row);
        }
    }

    let mut keys: Vec<&String> = expected_by_key.keys().chain(actual_by_key.keys()).collect();
    keys.sort();
    keys.dedup();

    keys.into_iter()
        .map(|key| {
            let expected_row = expected_by_key.get(key);
            let actual_row = actual_by_key.get(key);
            let fields: Vec<FieldDiff> = compare_columns
                .iter()
                .map(|column| {
                    let expected_value = expected_row.and_then(|row| cell(row, &expected_column_indexes, column));
                    let actual_value = actual_row.and_then(|row| cell(row, &actual_column_indexes, column));
                    FieldDiff {
                        column: (*column).clone(),
                        changed: expected_row.is_some() && actual_row.is_some() && expected_value != actual_value,
                        expected: expected_value,
                        actual: actual_value,
                    }
                })
                .collect();
            let state = match (expected_row, actual_row) {
                (Some(_), None) => RowDiffState::OnlyExpected,
                (None, Some(_)) => RowDiffState::OnlyActual,
                (Some(_), Some(_)) if fields.iter().any(|f| f.changed) => RowDiffState::Changed,
                _ => RowDiffState::Matched,
            };
            RowDiff {
                key: key.clone(),
                state,
                fields,
            }
        })
        .collect()
}

fn first_column_indexes(record: &SnapshotRecord) -> std::collections::HashMap<&str, usize> {
    let mut indexes = std::collections::HashMap::with_capacity(record.columns.len());
    for (index, column) in record.columns.iter().enumerate() {
        indexes.entry(column.as_str()).or_insert(index);
    }
    indexes
}

fn cell(
    row: &[Option<String>],
    column_indexes: &std::collections::HashMap<&str, usize>,
    column: &str,
) -> Option<String> {
    row.get(*column_indexes.get(column)?)?.clone()
}

#[cfg(test)]
#[path = "tests/diff_tests.rs"]
mod tests;
