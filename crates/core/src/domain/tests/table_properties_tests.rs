use super::*;

fn analyzed(rows: u64, changes: u64) -> TableOverview {
    TableOverview {
        last_analyze: Some("2026-12-25 08:00".into()),
        estimated_rows: Some(rows),
        changes_since_analyze: Some(changes),
        ..TableOverview::default()
    }
}

#[test]
fn statistics_are_stale_until_the_first_analyze() {
    assert!(TableOverview::default().statistics_are_stale());
}

#[test]
fn estimates_without_any_timestamps_are_not_called_stale() {
    let sqlite = TableOverview {
        estimated_rows: Some(10),
        ..TableOverview::default()
    };
    assert!(!sqlite.statistics_are_stale());
}

#[test]
fn statistics_go_stale_after_a_tenth_of_the_rows_changed() {
    assert!(!analyzed(1_000, 150).statistics_are_stale());
    assert!(analyzed(1_000, 151).statistics_are_stale());
}

#[test]
fn only_key_constraints_are_defined_by_columns() {
    let by_columns: Vec<_> = ConstraintKind::ALL
        .into_iter()
        .filter(|kind| kind.uses_columns())
        .collect();
    assert_eq!(by_columns, [ConstraintKind::Unique, ConstraintKind::PrimaryKey]);
}
