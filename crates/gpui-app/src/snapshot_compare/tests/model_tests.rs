use std::io::Write as _;

use super::*;

fn record(key_columns: &[&str], columns: &[&str], rows: Vec<Vec<Option<&str>>>) -> SnapshotRecord {
    SnapshotRecord {
        name: "orders_sample".to_owned(),
        created_at: "2026-12-26T00:00:00Z".to_owned(),
        source_label: "qa-staging · orders".to_owned(),
        key_columns: key_columns.iter().map(|s| (*s).to_owned()).collect(),
        columns: columns.iter().map(|s| (*s).to_owned()).collect(),
        rows: rows
            .into_iter()
            .map(|row| row.into_iter().map(|cell| cell.map(str::to_owned)).collect())
            .collect(),
        row_limit: 500,
        truncated: false,
    }
}

#[test]
fn unique_non_null_key_has_no_issues() {
    let rec = record(
        &["id"],
        &["id", "status"],
        vec![vec![Some("1"), Some("shipped")], vec![Some("2"), Some("pending")]],
    );
    assert!(rec.validate_key().is_empty());
    assert!(rec.is_key_valid());
}

#[test]
fn duplicate_key_value_is_a_blocking_issue() {
    let rec = record(
        &["id"],
        &["id", "status"],
        vec![vec![Some("1"), Some("shipped")], vec![Some("1"), Some("pending")]],
    );
    let issues = rec.validate_key();
    assert_eq!(issues.len(), 1);
    assert!(matches!(&issues[0], KeyIssue::Duplicate { key, row_indexes } if key == "1" && row_indexes.len() == 2));
    assert!(!rec.is_key_valid());
}

#[test]
fn null_key_value_is_a_blocking_issue_and_never_matches_another_null() {
    let rec = record(
        &["id"],
        &["id", "status"],
        vec![vec![None, Some("shipped")], vec![None, Some("pending")]],
    );
    let issues = rec.validate_key();
    // Two NULL keys are two separate issues, never treated as a matching duplicate pair.
    assert_eq!(issues.len(), 2);
    assert!(issues.iter().all(|issue| matches!(issue, KeyIssue::Null { .. })));
    assert!(!rec.is_key_valid());
}

#[test]
fn composite_key_combines_columns() {
    let rec = record(
        &["customer_ref", "order_seq"],
        &["customer_ref", "order_seq", "status"],
        vec![
            vec![Some("cust_041"), Some("101"), Some("shipped")],
            vec![Some("cust_041"), Some("102"), Some("pending")],
        ],
    );
    assert!(rec.is_key_valid());
}

#[test]
fn key_column_missing_from_columns_is_never_valid() {
    // A snapshot whose key_columns references a column name that isn't in
    // `columns` (e.g. a hand-edited or stale snapshot JSON) must never read
    // as valid just because validate_key() has nothing to report.
    let rec = record(
        &["missing_column"],
        &["id", "status"],
        vec![vec![Some("1"), Some("shipped")]],
    );
    assert!(rec.validate_key().is_empty(), "no per-row issues to report");
    assert!(
        !rec.is_key_valid(),
        "but the key itself cannot be resolved, so it is invalid"
    );
}

#[test]
fn empty_string_key_is_valid_on_its_own() {
    // "" is a real (if odd) key value, not NULL — only `None` blocks the key.
    let rec = record(&["id"], &["id"], vec![vec![Some("")]]);
    assert!(rec.is_key_valid());
}

#[test]
fn empty_string_key_never_collides_with_a_null_key() {
    let rec = record(&["id"], &["id"], vec![vec![Some("")], vec![None]]);
    let issues = rec.validate_key();
    // The NULL row is its own blocking issue; "" must never be folded into it as a duplicate.
    assert_eq!(issues.len(), 1);
    assert!(matches!(&issues[0], KeyIssue::Null { row_index: 1 }));
    assert!(!issues.iter().any(|issue| matches!(issue, KeyIssue::Duplicate { .. })));
}

#[test]
fn import_csv_distinguishes_null_token_from_empty_string() {
    let file = tempfile_csv("id,notes\n1,NULL\n2,\n3,null\n");
    let imported = import_csv(file.as_path(), 10).expect("import");
    assert_eq!(imported.columns, vec!["id", "notes"]);
    assert_eq!(imported.rows[0][1], None, "literal NULL token imports as NULL");
    assert_eq!(
        imported.rows[1][1],
        Some(String::new()),
        "an empty cell is an empty string, not NULL"
    );
    assert_eq!(
        imported.rows[2][1], None,
        "the NULL token is matched case-insensitively"
    );
    assert!(!imported.truncated);
    let _ = std::fs::remove_file(file.as_path());
}

#[test]
fn import_csv_flags_truncation_at_the_row_limit() {
    let file = tempfile_csv("id\n1\n2\n3\n");
    let imported = import_csv(file.as_path(), 2).expect("import");
    assert_eq!(imported.rows.len(), 2);
    assert!(imported.truncated);
    let _ = std::fs::remove_file(file.as_path());
}

#[test]
fn save_then_load_round_trips_and_list_sees_it() {
    let dir = std::env::temp_dir().join(format!("db-pro-snapshot-test-{}-{}", std::process::id(), line!()));
    let rec = record(&["id"], &["id", "status"], vec![vec![Some("1"), Some("shipped")]]);
    let path = save_snapshot_in(&dir, &rec).expect("save");
    let loaded = load_snapshot(&path).expect("load");
    assert_eq!(loaded.name, rec.name);
    assert_eq!(loaded.rows, rec.rows);
    let listed = list_snapshots_in(&dir).expect("list");
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].name, rec.name);
    assert!(listed[0].key_valid);
    delete_snapshot(&path).expect("delete");
    let _ = std::fs::remove_dir_all(&dir);
}

struct TempCsv(PathBuf);

impl TempCsv {
    fn as_path(&self) -> &std::path::Path {
        &self.0
    }
}

fn tempfile_csv(contents: &str) -> TempCsv {
    let path = std::env::temp_dir().join(format!(
        "db-pro-snapshot-import-test-{}-{}.csv",
        std::process::id(),
        contents.len()
    ));
    let mut file = std::fs::File::create(&path).expect("create temp csv");
    file.write_all(contents.as_bytes()).expect("write temp csv");
    TempCsv(path)
}

/// Timing probe, not a pass/fail check. Run with `cargo test --release -- --ignored perf_ --nocapture`.
#[test]
#[ignore]
fn perf_import_csv() {
    for count in [10_000usize, 100_000] {
        let path = std::env::temp_dir().join(format!("db-pro-perf-{}-{count}.csv", std::process::id()));
        let mut body = String::from("id,name,total,status\n");
        for i in 0..count {
            body.push_str(&format!("{i},customer {i},{}.50,paid\n", i % 900));
        }
        std::fs::write(&path, body).expect("write csv");
        let start = std::time::Instant::now();
        std::hint::black_box(import_csv(&path, count).expect("import"));
        println!(
            "import {count} CSV rows (blocks the UI thread today): {:?}",
            start.elapsed()
        );
        std::fs::remove_file(&path).ok();
    }
}
