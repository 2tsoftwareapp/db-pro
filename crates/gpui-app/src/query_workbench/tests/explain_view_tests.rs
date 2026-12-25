//! Tests for `../explain_view.rs`.

use super::{
    calculate_row_skew, flame_bar_metrics, node_runtime_stat_text, node_stat_text, parse_explain_plan, plan_message,
    plan_totals, should_render_flame_bar, summarize_node_metrics, ExplainBarSeverity, ExplainViewMode,
};

#[test]
fn flame_bar_metrics_classify_normal_warning_and_hotspot_tiers() {
    let normal = flame_bar_metrics(10.0, 100.0, false);
    assert!((normal.percentage - 0.1).abs() < f32::EPSILON);
    assert_eq!(normal.severity, ExplainBarSeverity::Normal);

    let warning = flame_bar_metrics(30.0, 100.0, false);
    assert_eq!(warning.severity, ExplainBarSeverity::Warning);

    let hotspot = flame_bar_metrics(60.0, 100.0, false);
    assert_eq!(hotspot.severity, ExplainBarSeverity::Hotspot);

    // Explicit bottleneck flag promotes even small shares to Hotspot.
    let flagged = flame_bar_metrics(5.0, 100.0, true);
    assert_eq!(flagged.severity, ExplainBarSeverity::Hotspot);

    assert!(!should_render_flame_bar(0.005));
    assert!(should_render_flame_bar(0.02));
}

#[test]
fn row_skew_detects_over_and_under_estimates() {
    assert_eq!(calculate_row_skew(Some(100), 100), None);
    assert_eq!(calculate_row_skew(Some(10), 150), Some("15x rows skew".to_owned()));
    assert_eq!(calculate_row_skew(Some(1000), 10), Some("<0.1x rows skew".to_owned()));
    assert_eq!(calculate_row_skew(None, 42), None);
}

#[test]
fn stat_text_formats_cost_runtime_and_loops() {
    assert_eq!(node_stat_text(false, 42.5, 0.25, 120), "cost 42.5 (25%) · 120 rows");
    assert_eq!(
        node_runtime_stat_text(12.34, 0.5, 80, Some(1)),
        "12.34ms (50%) · 80 rows · 1 loop"
    );
    assert_eq!(
        node_runtime_stat_text(12.34, 0.5, 80, Some(4)),
        "12.34ms (50%) · 80 rows · 4 loops"
    );
}

#[test]
fn parse_explain_plan_supports_postgres_and_sqlite_json_and_rejects_plain_text() {
    assert_eq!(ExplainViewMode::default(), ExplainViewMode::Tree);

    let pg_json = r#"[{
      "Plan": {
        "Node Type": "Seq Scan",
        "Relation Name": "orders",
        "Startup Cost": 0.0,
        "Total Cost": 120.0,
        "Plan Rows": 100,
        "Actual Startup Time": 0.1,
        "Actual Total Time": 8.5,
        "Actual Rows": 2500,
        "Actual Loops": 2
      },
      "Planning Time": 0.2,
      "Execution Time": 17.0
    }]"#;

    let pg_plan = parse_explain_plan(pg_json).expect("valid postgres explain json");
    assert!(pg_plan.has_runtime_stats);
    let pg_metrics = summarize_node_metrics(&pg_plan.root, pg_plan.display_total_ms() as f32, true);
    assert_eq!(pg_metrics.actual_loops, Some(2));
    assert_eq!(pg_metrics.rows_actual, 5000);
    assert_eq!(pg_metrics.rows_planned, Some(200));
    assert_eq!(pg_metrics.skew_badge.as_deref(), Some("25x rows skew"));

    let sqlite_json = r#"[
      {"id": 2, "parent": 0, "detail": "SCAN orders USING INDEX idx_orders_user"}
    ]"#;
    let sqlite_plan = parse_explain_plan(sqlite_json).expect("valid sqlite explain json");
    assert!(!sqlite_plan.has_runtime_stats);
    assert_eq!(sqlite_plan.root.relation.as_deref(), Some("orders"));
    assert_eq!(sqlite_plan.root.index_name.as_deref(), Some("idx_orders_user"));

    assert!(parse_explain_plan("Seq Scan on orders  (cost=0.00..10.00 rows=100 width=8)").is_none());
}

#[test]
fn plan_line_reports_only_what_the_plan_contains() {
    let analyzed = parse_explain_plan(
        r#"[{"Plan": {"Node Type": "Index Scan", "Index Name": "idx_a", "Total Cost": 4.5,
            "Actual Total Time": 1.5, "Actual Rows": 3, "Actual Loops": 1,
            "Shared Hit Blocks": 128, "Shared Read Blocks": 0},
            "Planning Time": 0.42, "Execution Time": 13.78}]"#,
    )
    .unwrap();
    assert_eq!(
        plan_message(&analyzed, Some(1)),
        "§1 executed and explained; uses idx_a · Planning: 0.42 ms · Exec: 13.78 ms · Buffers: shared hit=128"
    );
    let sqlite = parse_explain_plan(r#"[{"id": 2, "parent": 0, "detail": "SCAN t"}]"#).unwrap();
    assert_eq!(plan_totals(&sqlite), "");
    assert_eq!(
        plan_message(&sqlite, None),
        "Statement explained; no index named in the plan"
    );
}
