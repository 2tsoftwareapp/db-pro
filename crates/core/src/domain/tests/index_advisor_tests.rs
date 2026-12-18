use super::*;
use serde_json::json;

#[test]
fn groups_literals_binds_and_comments_but_preserves_quoted_names() {
    let a = fingerprint("SELECT * FROM orders WHERE id=42 AND name='A' -- sample");
    assert_eq!(a, fingerprint(" select * from orders where id = $1 and name=$2;"));
    assert_ne!(a, fingerprint("select * from \"Orders\" where id=1 and name='a'"));
}

#[test]
fn rejects_scripts_writes_and_non_select_plans() {
    for sql in [
        "select 1; delete from orders",
        "delete from orders",
        "EXPLAIN ANALYZE SELECT 1",
        "select 1 into t",
    ] {
        assert!(validate_select(sql, DriverType::Postgres).is_err());
    }
}

#[test]
fn traverses_nested_runtime_findings_and_ignores_small_filters() {
    let plan = json!([{"Plan":{"Node Type":"Nested Loop","Plan Rows":2,"Actual Rows":200,
        "Plans":[{"Node Type":"Sort","Sort Method":"external merge","Plans":[
        {"Node Type":"Seq Scan","Relation Name":"orders","Plan Rows":30000,
         "Rows Removed by Filter":9900,"Actual Rows":100}]}]}}]);
    let findings = postgres_plan(&plan).unwrap().findings.join(" ");
    for expected in ["Sequential scan", "disk", "Nested Loop", "99%"] {
        assert!(findings.contains(expected), "{findings}");
    }
    let small = json!({"Plan":{"Node Type":"Seq Scan","Actual Rows":3,"Rows Removed by Filter":2}});
    assert!(!postgres_plan(&small)
        .unwrap()
        .findings
        .join(" ")
        .contains("Filter removed"));
    assert!(postgres_plan(&json!([])).is_err());
}

#[test]
fn proposes_ordered_keys_partial_and_covering_without_repeating_columns() {
    let sql =
        "SELECT name FROM public.orders WHERE customer_id=$1 AND deleted_at IS NULL ORDER BY created, customer_id";
    let keys = candidates(sql, DriverType::Postgres);
    assert_eq!(keys.len(), 1);
    let key = &keys[0];
    assert_eq!(key.columns, ["customer_id", "created"]);
    assert_eq!(key.include, ["name"]);
    assert_eq!(key.null_filter.as_deref(), Some("deleted_at"));
    assert!(key
        .create_sql(DriverType::Postgres)
        .unwrap()
        .contains(r#"ON "public"."orders" ("customer_id", "created") INCLUDE ("name") WHERE "deleted_at" IS NULL"#));
    assert!(key.covered_by(&["customer_id".into(), "created".into(), "id".into()]));
    assert!(!key.covered_by(&["created".into(), "customer_id".into()]));
}

#[test]
fn separates_join_aliases_and_rejects_ambiguous_columns() {
    let keys = candidates(
        "SELECT * FROM users u JOIN orders o ON o.uid=u.id WHERE o.state=1 AND id=3",
        DriverType::Postgres,
    );
    assert_eq!(keys.len(), 2);
    assert_eq!(keys[0].columns, ["id"]);
    assert_eq!(keys[1].columns, ["uid", "state"]);
}

#[test]
fn quotes_every_identifier_and_requires_confirmation_to_preview_drop() {
    let key = candidates(r#"SELECT * FROM "a""b" WHERE "x""y"=1"#, DriverType::Postgres).remove(0);
    let ddl = key.create_sql(DriverType::Postgres).unwrap();
    assert!(ddl.starts_with("CREATE INDEX CONCURRENTLY "));
    assert!(ddl.contains(r#"ON "a""b" ("x""y")"#));
    assert!(key.create_sql(DriverType::Mysql).is_err());
    let cleanup = Cleanup {
        schema: "a\"b".into(),
        name: "x\"; DROP TABLE t;--".into(),
        bytes: 10,
        reasons: vec!["Unused".into()],
    };
    assert!(cleanup.drop_preview(false).is_err());
    assert_eq!(
        cleanup.drop_preview(true).unwrap(),
        r#"DROP INDEX CONCURRENTLY "a""b"."x""; DROP TABLE t;--";"#
    );
}

#[test]
fn what_if_reports_regressions_and_falls_back_without_comparable_costs() {
    let evaluation = Evaluation::new(Some(200.), Some(50.));
    assert_eq!(evaluation.confidence, Confidence::HypoPg);
    assert_eq!(evaluation.cost_reduction_pct, Some(75.));
    assert_eq!(Evaluation::new(Some(100.), Some(120.)).cost_reduction_pct, Some(-20.));
    for costs in [(Some(0.), Some(50.)), (Some(2.), None)] {
        assert_eq!(Evaluation::new(costs.0, costs.1).confidence, Confidence::HeuristicLow);
    }
}

#[test]
fn workload_ranks_aggregated_reads_calls_and_weighted_mean() {
    let row = |query: &str, calls, total, reads| StatStatement {
        query: query.into(),
        calls,
        total_time_ms: total,
        mean_time_ms: total / calls as f64,
        shared_blks_read: reads,
        ..Default::default()
    };
    let rows = [
        row("select 1", 1, 10., 2),
        row("select 2", 9, 90., 2),
        row("select x", 2, 60., 5),
    ];
    for sort in [StatStatementSort::TotalTime, StatStatementSort::Calls] {
        let ranked = rank_workload(&rows, sort);
        assert_eq!(ranked.len(), 2);
        assert_eq!(ranked[0].mean_time_ms, 10.);
    }
    for sort in [StatStatementSort::SharedReads, StatStatementSort::MeanTime] {
        assert_eq!(rank_workload(&rows, sort)[0].query, "select x");
    }
}
