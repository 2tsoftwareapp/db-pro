use super::super::model::SnapshotRecord;
use super::*;

fn rec(name: &str, key: &[&str], columns: &[&str], rows: Vec<Vec<Option<&str>>>, truncated: bool) -> SnapshotRecord {
    SnapshotRecord {
        name: name.to_owned(),
        created_at: "2026-12-26T00:00:00Z".to_owned(),
        source_label: "qa".to_owned(),
        key_columns: key.iter().map(|s| (*s).to_owned()).collect(),
        columns: columns.iter().map(|s| (*s).to_owned()).collect(),
        rows: rows
            .into_iter()
            .map(|row| row.into_iter().map(|cell| cell.map(str::to_owned)).collect())
            .collect(),
        row_limit: 500,
        truncated,
    }
}

#[test]
fn preflight_blocks_on_invalid_key() {
    let expected = rec(
        "expected",
        &["id"],
        &["id", "status"],
        vec![vec![Some("1"), Some("a")], vec![Some("1"), Some("b")]],
        false,
    );
    let actual = rec(
        "actual",
        &["id"],
        &["id", "status"],
        vec![vec![Some("1"), Some("a")]],
        false,
    );
    let result = preflight(&expected, &actual);
    assert!(result.is_blocked());
    assert!(result.blockers.iter().any(|b| b.contains("Expected")));
}

#[test]
fn preflight_blocks_when_key_columns_differ() {
    let expected = rec(
        "expected",
        &["id"],
        &["id", "status"],
        vec![vec![Some("1"), Some("a")]],
        false,
    );
    let actual = rec(
        "actual",
        &["order_id"],
        &["order_id", "status"],
        vec![vec![Some("1"), Some("a")]],
        false,
    );
    let result = preflight(&expected, &actual);
    assert!(result.is_blocked());
}

#[test]
fn preflight_warns_but_does_not_block_on_truncation() {
    let expected = rec(
        "expected",
        &["id"],
        &["id", "status"],
        vec![vec![Some("1"), Some("a")]],
        true,
    );
    let actual = rec(
        "actual",
        &["id"],
        &["id", "status"],
        vec![vec![Some("1"), Some("a")]],
        false,
    );
    let result = preflight(&expected, &actual);
    assert!(!result.is_blocked());
    assert!(result.warnings.iter().any(|w| w.contains("truncated")));
    assert!(result.warnings.iter().any(|w| w.contains("No overall equality")));
}

#[test]
fn preflight_lists_columns_unique_to_each_side_as_a_warning_not_a_blocker() {
    let expected = rec(
        "expected",
        &["id"],
        &["id", "status", "notes"],
        vec![vec![Some("1"), Some("a"), Some("x")]],
        false,
    );
    let actual = rec(
        "actual",
        &["id"],
        &["id", "status", "total_cents"],
        vec![vec![Some("1"), Some("a"), Some("100")]],
        false,
    );
    let result = preflight(&expected, &actual);
    assert!(!result.is_blocked());
    assert_eq!(result.shared_columns, vec!["id".to_owned(), "status".to_owned()]);
    assert_eq!(result.expected_only_columns, vec!["notes".to_owned()]);
    assert_eq!(result.actual_only_columns, vec!["total_cents".to_owned()]);
}

#[test]
fn compute_diff_classifies_matched_changed_and_unpaired_rows() {
    let expected = rec(
        "expected",
        &["id"],
        &["id", "status"],
        vec![
            vec![Some("9001"), Some("processing")],
            vec![Some("9002"), Some("completed")],
            vec![Some("9003"), Some("pending")],
        ],
        false,
    );
    let actual = rec(
        "actual",
        &["id"],
        &["id", "status"],
        vec![
            vec![Some("9001"), Some("shipped")],
            vec![Some("9002"), Some("completed")],
            vec![Some("9004"), Some("refunded")],
        ],
        false,
    );
    let flight = preflight(&expected, &actual);
    assert!(!flight.is_blocked());
    let diffs = compute_diff(&expected, &actual, &flight);
    assert_eq!(diffs.len(), 4);
    let state_of = |key: &str| diffs.iter().find(|d| d.key == key).map(|d| d.state);
    assert_eq!(state_of("9001"), Some(RowDiffState::Changed));
    assert_eq!(state_of("9002"), Some(RowDiffState::Matched));
    assert_eq!(state_of("9003"), Some(RowDiffState::OnlyExpected));
    assert_eq!(state_of("9004"), Some(RowDiffState::OnlyActual));
}

#[test]
fn compute_diff_treats_null_and_empty_string_as_different() {
    let expected = rec(
        "expected",
        &["id"],
        &["id", "notes"],
        vec![vec![Some("1"), None]],
        false,
    );
    let actual = rec(
        "actual",
        &["id"],
        &["id", "notes"],
        vec![vec![Some("1"), Some("")]],
        false,
    );
    let flight = preflight(&expected, &actual);
    let diffs = compute_diff(&expected, &actual, &flight);
    assert_eq!(diffs.len(), 1);
    assert_eq!(diffs[0].state, RowDiffState::Changed);
    let field = diffs[0]
        .fields
        .iter()
        .find(|f| f.column == "notes")
        .expect("notes field");
    assert!(field.changed);
    assert_eq!(field.expected, None);
    assert_eq!(field.actual, Some(String::new()));
}

#[test]
fn compute_diff_uses_first_duplicate_column_and_keeps_missing_columns_empty() {
    let expected = rec(
        "expected",
        &["id"],
        &["id", "status", "status"],
        vec![vec![Some("1"), Some("expected-first"), Some("expected-second")]],
        false,
    );
    let actual = rec(
        "actual",
        &["id"],
        &["id", "status", "status"],
        vec![vec![Some("1"), Some("actual-first"), Some("actual-second")]],
        false,
    );
    let mut flight = preflight(&expected, &actual);
    flight.shared_columns.push("missing".to_owned());

    let diffs = compute_diff(&expected, &actual, &flight);

    assert_eq!(diffs.len(), 1);
    assert_eq!(diffs[0].fields.len(), 3);
    assert_eq!(diffs[0].fields[0].column, "status");
    assert_eq!(diffs[0].fields[0].expected.as_deref(), Some("expected-first"));
    assert_eq!(diffs[0].fields[0].actual.as_deref(), Some("actual-first"));
    assert_eq!(diffs[0].fields[1].expected.as_deref(), Some("expected-first"));
    assert_eq!(diffs[0].fields[1].actual.as_deref(), Some("actual-first"));
    assert_eq!(diffs[0].fields[2].column, "missing");
    assert_eq!(diffs[0].fields[2].expected, None);
    assert_eq!(diffs[0].fields[2].actual, None);
    assert!(!diffs[0].fields[2].changed);
}
