use std::collections::BTreeSet;

use super::super::diff::{compute_diff, preflight, RowDiffState};
use super::super::model::SnapshotRecord;
use super::*;

fn rec(name: &str, rows: Vec<Vec<Option<&str>>>) -> SnapshotRecord {
    SnapshotRecord {
        name: name.to_owned(),
        created_at: "2026-12-26T00:00:00Z".to_owned(),
        source_label: "qa-staging".to_owned(),
        key_columns: vec!["id".to_owned()],
        columns: vec!["id".to_owned(), "customer_ref".to_owned(), "notes".to_owned()],
        rows: rows
            .into_iter()
            .map(|row| row.into_iter().map(|cell| cell.map(str::to_owned)).collect())
            .collect(),
        row_limit: 500,
        truncated: false,
    }
}

#[test]
fn unmasked_fields_stay_raw_everything_else_is_redacted() {
    let expected = rec("expected", vec![vec![Some("1"), Some("cust_041"), Some("secret note")]]);
    let actual = rec(
        "actual",
        vec![vec![Some("1"), Some("cust_041"), Some("different note")]],
    );
    let flight = preflight(&expected, &actual);
    let diffs = compute_diff(&expected, &actual, &flight);
    let mut unmasked = BTreeSet::new();
    unmasked.insert("notes".to_owned());
    let options = EvidenceOptions {
        unmasked_columns: &unmasked,
        tester_note: "QA batch 04",
        include_matched: false,
    };
    let evidence = build_evidence(&expected, &actual, &flight, &diffs, &options);
    let row = &evidence["rows"][0];
    let fields = row["fields"].as_array().expect("fields array");
    let customer_ref = fields
        .iter()
        .find(|f| f["column"] == "customer_ref")
        .expect("customer_ref");
    assert_eq!(customer_ref["expected"], "***", "non-key field is masked by default");
    let notes = fields.iter().find(|f| f["column"] == "notes").expect("notes");
    assert_eq!(notes["expected"], "secret note", "explicitly unmasked field stays raw");
    assert_eq!(notes["actual"], "different note");
    assert_eq!(evidence["provenance"]["unmasked_fields"][0], "notes");
    assert_eq!(evidence["provenance"]["credentials_excluded"], true);
    assert_eq!(
        row["key"], "***",
        "key column is masked by default, same as any other field"
    );
}

#[test]
fn key_stays_raw_only_once_every_key_column_is_explicitly_unmasked() {
    let expected = rec("expected", vec![vec![Some("1"), Some("cust_041"), Some("note")]]);
    let actual = rec("actual", vec![vec![Some("1"), Some("cust_041"), Some("note")]]);
    let flight = preflight(&expected, &actual);
    let diffs = compute_diff(&expected, &actual, &flight);
    let mut unmasked = BTreeSet::new();
    unmasked.insert("id".to_owned());
    let options = EvidenceOptions {
        unmasked_columns: &unmasked,
        tester_note: "",
        include_matched: true,
    };
    let evidence = build_evidence(&expected, &actual, &flight, &diffs, &options);
    assert_eq!(
        evidence["rows"][0]["key"], "1",
        "key is shown raw once its one key column is unmasked"
    );
}

#[test]
fn composite_key_stays_masked_until_every_one_of_its_columns_is_unmasked() {
    let mut expected = rec("expected", vec![vec![Some("1"), Some("cust_041"), Some("note")]]);
    expected.key_columns = vec!["id".to_owned(), "customer_ref".to_owned()];
    let mut actual = rec("actual", vec![vec![Some("1"), Some("cust_041"), Some("note")]]);
    actual.key_columns = expected.key_columns.clone();
    let flight = preflight(&expected, &actual);
    let diffs = compute_diff(&expected, &actual, &flight);

    let mut only_one = BTreeSet::new();
    only_one.insert("id".to_owned());
    let partial = EvidenceOptions {
        unmasked_columns: &only_one,
        tester_note: "",
        include_matched: true,
    };
    let evidence = build_evidence(&expected, &actual, &flight, &diffs, &partial);
    assert_eq!(
        evidence["rows"][0]["key"], "***",
        "one unmasked key column is not enough to reveal a composite key"
    );

    let mut both = BTreeSet::new();
    both.insert("id".to_owned());
    both.insert("customer_ref".to_owned());
    let full = EvidenceOptions {
        unmasked_columns: &both,
        tester_note: "",
        include_matched: true,
    };
    let evidence = build_evidence(&expected, &actual, &flight, &diffs, &full);
    assert!(
        evidence["rows"][0]["key"].as_str().unwrap().contains('1'),
        "every key column unmasked reveals the composite key"
    );
}

#[test]
fn matched_rows_are_excluded_unless_asked_for() {
    let expected = rec("expected", vec![vec![Some("1"), Some("cust_041"), Some("same")]]);
    let actual = rec("actual", vec![vec![Some("1"), Some("cust_041"), Some("same")]]);
    let flight = preflight(&expected, &actual);
    let diffs = compute_diff(&expected, &actual, &flight);
    assert_eq!(diffs[0].state, RowDiffState::Matched);
    let unmasked = BTreeSet::new();
    let excluding = EvidenceOptions {
        unmasked_columns: &unmasked,
        tester_note: "",
        include_matched: false,
    };
    let evidence = build_evidence(&expected, &actual, &flight, &diffs, &excluding);
    assert_eq!(evidence["rows"].as_array().unwrap().len(), 0);
    assert_eq!(evidence["summary"]["matched"], 1);

    let including = EvidenceOptions {
        unmasked_columns: &unmasked,
        tester_note: "",
        include_matched: true,
    };
    let evidence = build_evidence(&expected, &actual, &flight, &diffs, &including);
    assert_eq!(evidence["rows"].as_array().unwrap().len(), 1);
}

#[test]
fn null_value_stays_json_null_even_when_unmasked() {
    let expected = rec("expected", vec![vec![Some("1"), Some("cust_041"), None]]);
    let actual = rec("actual", vec![vec![Some("1"), Some("cust_041"), Some("x")]]);
    let flight = preflight(&expected, &actual);
    let diffs = compute_diff(&expected, &actual, &flight);
    let mut unmasked = BTreeSet::new();
    unmasked.insert("notes".to_owned());
    let options = EvidenceOptions {
        unmasked_columns: &unmasked,
        tester_note: "",
        include_matched: false,
    };
    let evidence = build_evidence(&expected, &actual, &flight, &diffs, &options);
    let fields = evidence["rows"][0]["fields"].as_array().unwrap();
    let notes = fields.iter().find(|f| f["column"] == "notes").unwrap();
    assert!(notes["expected"].is_null());
    assert_eq!(notes["actual"], "x");
}
