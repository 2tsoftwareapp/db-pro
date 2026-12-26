use super::super::fixture::orders;
use super::*;

fn value(table: &TableProperties, section: TableSection, label: &str) -> Option<String> {
    let facts = facts(table, section);
    facts
        .into_iter()
        .find(|fact| fact.label == label)
        .map(|fact| fact.value)
}

#[test]
fn unknown_facts_are_left_out() {
    let table = orders();
    assert_eq!(value(&table, TableSection::Columns, "Owner").as_deref(), Some("shop"));
    assert_eq!(value(&table, TableSection::Columns, "Tablespace"), None);
    // The data size is missing, so the pair is not shown.
    assert_eq!(value(&table, TableSection::Columns, "Data / index size"), None);
}

#[test]
fn an_unused_unique_index_is_not_a_problem() {
    let table = orders();
    assert_eq!(
        value(&table, TableSection::Indexes, "Health").as_deref(),
        Some("1 unused")
    );
    assert_eq!(
        value(&table, TableSection::Indexes, "Index scans").as_deref(),
        Some("0")
    );
}

#[test]
fn a_table_that_was_never_analyzed_says_so() {
    let mut table = orders();
    assert_eq!(value(&table, TableSection::Statistics, "Last analyze"), None);
    table.overview.changes_since_analyze = Some(3);
    assert_eq!(
        value(&table, TableSection::Statistics, "Last analyze").as_deref(),
        Some("Never")
    );
}

#[test]
fn permissions_need_an_engine_with_roles() {
    let mut table = orders();
    assert_eq!(
        value(&table, TableSection::Permissions, "Role grants").as_deref(),
        Some("1 direct · 1 inherited")
    );
    table.access = None;
    assert_eq!(facts(&table, TableSection::Permissions).len(), 1);
}
