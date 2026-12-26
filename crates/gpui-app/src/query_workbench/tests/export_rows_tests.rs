use std::collections::BTreeSet;

use db_pro_protocol::{UiColumn, MAX_CELL_TEXT_BYTES};

use super::*;

fn result(rows: usize) -> UiQueryResult {
    UiQueryResult {
        columns: vec![UiColumn {
            name: "id".into(),
            data_type: "int8".into(),
            nullable: false,
        }],
        rows: (0..rows).map(|row| vec![UiCell::Number(row.to_string())]).collect(),
        row_count: rows as u64,
        duration_ms: 1,
    }
}

fn rows(result: &UiQueryResult) -> ExportRows<'_> {
    ExportRows {
        result,
        order: None,
        matching: None,
        selected: Vec::new(),
        explicit: false,
        total: None,
        complete: Err("not now"),
    }
}

#[test]
fn a_filter_adds_the_matching_scope() {
    let result = result(4);
    let mut rows = rows(&result);
    assert_eq!(
        rows.scopes(),
        [ExportScope::Selected, ExportScope::Loaded, ExportScope::Complete]
    );
    rows.matching = Some(&[2, 0]);
    assert!(rows.scopes().contains(&ExportScope::Matching));
    assert_eq!(rows.count(ExportScope::Matching), Some(2));
    assert_eq!(rows.indices(ExportScope::Matching).collect::<Vec<_>>(), [2, 0]);
}

#[test]
fn loaded_rows_ignore_the_filter_and_keep_the_order_on_screen() {
    let result = result(3);
    let rows = ExportRows {
        order: Some(&[2, 1, 0]),
        matching: Some(&[1]),
        ..rows(&result)
    };
    assert_eq!(rows.count(ExportScope::Loaded), Some(3));
    assert_eq!(rows.indices(ExportScope::Loaded).collect::<Vec<_>>(), [2, 1, 0]);
}

#[test]
fn a_scope_without_rows_says_why() {
    let result = result(3);
    let mut rows = rows(&result);
    assert!(rows.blocker(ExportScope::Selected).is_some());
    assert_eq!(rows.blocker(ExportScope::Loaded), None);
    assert_eq!(rows.blocker(ExportScope::Complete), Some("not now"));
    rows.selected = vec![1];
    assert_eq!(rows.blocker(ExportScope::Selected), None);
    rows.matching = Some(&[]);
    assert!(rows.blocker(ExportScope::Matching).is_some());
}

#[test]
fn an_empty_result_can_still_be_exported_as_loaded() {
    let result = result(0);
    let rows = rows(&result);
    assert_eq!(rows.blocker(ExportScope::Loaded), None);
    assert_eq!(rows.describe(ExportScope::Loaded), "0 loaded rows");
}

#[test]
fn shortened_values_are_found_only_in_the_rows_of_the_scope() {
    let mut result = result(2);
    result.rows[1][0] = UiCell::Text(format!("{}…", "x".repeat(MAX_CELL_TEXT_BYTES)));
    let mut rows = rows(&result);
    rows.selected = vec![0];
    assert!(!rows.has_shortened_values(ExportScope::Selected));
    assert!(rows.has_shortened_values(ExportScope::Loaded));
}

#[test]
fn picked_rows_are_written_as_shown() {
    let picked = BTreeSet::from([0, 1, 3]);
    assert_eq!(in_screen_order(&picked, None, 4), [0, 1, 3]);
    assert_eq!(in_screen_order(&picked, None, 2), [0, 1]);
    assert_eq!(in_screen_order(&picked, Some(&[3, 2, 0]), 4), [3, 0]);
}

#[test]
fn counts_read_as_words() {
    assert_eq!(rows_label(1), "1 row");
    assert_eq!(rows_label(14_820), "14,820 rows");
}
