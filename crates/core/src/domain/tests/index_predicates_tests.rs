use super::*;

#[test]
fn scan_aliases_are_resolved_and_self_join_recommendations_are_unique() {
    let sql = "SELECT * FROM orders a JOIN orders b ON a.customer=b.customer";
    assert!(sqlite_scan_candidates(sql, &["other"]).is_empty());
    let keys = sqlite_scan_candidates(sql, &["a", "b"]);
    assert_eq!(keys.len(), 1);
    assert_eq!(keys[0].table, "orders");
    assert_eq!(keys[0].columns, ["customer"]);
}

#[test]
fn avoids_partial_predicates_for_disjunctions_or_nested_scopes() {
    let keys = candidates(
        "SELECT * FROM jobs WHERE state=1 OR archived IS NULL",
        DriverType::Postgres,
    );
    assert!(keys[0].null_filter.is_none());
    assert!(candidates(
        "SELECT * FROM jobs WHERE id IN (SELECT id FROM users)",
        DriverType::Postgres
    )
    .is_empty());
}
