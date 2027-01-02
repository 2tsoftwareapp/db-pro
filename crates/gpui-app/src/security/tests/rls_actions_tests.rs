use super::*;

#[test]
fn dropping_a_listed_policy_targets_the_table_it_was_read_from() {
    let (sql, summary) = drop_policy_preview("public", "orders", "own_rows").expect("preview");
    assert!(sql.contains("\"public\".\"orders\""), "{sql}");
    assert_eq!(summary, "DROP POLICY own_rows on public.orders");
}
