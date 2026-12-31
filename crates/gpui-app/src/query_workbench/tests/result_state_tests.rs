use super::*;

#[test]
fn statement_summary_uses_verb_and_table_and_truncates() {
    assert_eq!(statement_summary("SELECT id FROM users"), "SELECT users");
    assert_eq!(
        statement_summary("-- copied from staging\n/* from old */ SELECT id FROM users"),
        "SELECT users"
    );
    assert_eq!(
        statement_summary("UPDATE very_long_customer_table_name SET active = 1"),
        "UPDATE very_long_customer_t…"
    );
}

#[test]
fn pinned_results_are_capped_and_removable() {
    let mut pins = Vec::new();
    for id in 0..MAX_PINNED_RESULTS {
        pin_result(&mut pins, id).expect("room for each of five results");
    }
    assert_eq!(pin_result(&mut pins, 5), Err(5));
    assert_eq!(remove_pinned(&mut pins, 2), Some(2));
    assert_eq!(pins, [0, 1, 3, 4]);
}

#[test]
fn message_log_records_row_counts_duration_and_query_origin_error_location() {
    use db_pro_protocol::{UiQueryError, UiQueryExecutionOutput, UiStatementOutput};

    let sql = "UPDATE users SET name = 1";
    let origin = super::super::query_origin::QueryOrigin::from_buffer(sql, 0..sql.len());
    let output = UiQueryExecutionOutput {
        statements: vec![UiStatementOutput {
            statement_index: 0,
            result_set: None,
            affected_rows: Some(0),
            duration_ms: 7,
            message: Some("NOTICE: row was skipped".into()),
            error: Some(UiQueryError {
                code: "syntax_error".into(),
                message: "bad token".into(),
                position: Some(8),
                detail: None,
                hint: None,
                sqlstate: None,
            }),
        }],
        total_duration_ms: 7,
    };

    let messages = build_messages(sql, DriverType::Postgres, &output, 1234, &origin);
    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0].row_summary.as_deref(), Some("0 affected"));
    assert_eq!(messages[0].duration_ms, 7);
    assert_eq!(messages[0].server_messages, ["NOTICE: row was skipped"]);
    assert_eq!(messages[0].error.as_deref(), Some("bad token (line 1, column 8)"));
}

#[test]
fn the_error_panel_log_does_not_repeat_the_query_failure_prefix() {
    let mut message = QueryMessage::note(MessageTag::Error, Some(2), "SELECT".into(), 0);
    message.error = Some("QUERY_FAILED: query failed: no such table: ordes".into());
    assert_eq!(message.text(), "§2 SELECT failed: no such table: ordes");
}

#[test]
fn result_names_use_the_outer_table_and_only_outer_joins() {
    for (sql, expected) in [
        ("SELECT * FROM customers", Some("customers")),
        (
            "select * from public.\"Customer Orders\" c left join items i on true",
            Some("Customer Orders (+)"),
        ),
        (
            "SELECT 'FROM fake JOIN x', (SELECT 1 FROM other) FROM customers /* JOIN */",
            Some("customers"),
        ),
        (
            "WITH totals AS (SELECT * FROM orders) SELECT * FROM customers",
            Some("customers"),
        ),
        ("SELECT * FROM (SELECT * FROM hidden) d", None),
        ("SELECT * FROM generate_series(1, 2)", None),
        ("SELECT 'from orders'", None),
        ("UPDATE users SET a = 1 RETURNING *", Some("users")),
    ] {
        assert_eq!(result_name(sql, DriverType::Postgres).as_deref(), expected, "{sql}");
    }
}

#[test]
fn long_unicode_table_names_are_safe_in_the_message_log_and_pins() {
    let sql = "SELECT * FROM abcd客户客户客户客户客户x";
    assert_eq!(statement_summary(sql), "SELECT abcd客户客户客户客户客户x");
    assert_eq!(
        result_name(sql, DriverType::Postgres).as_deref(),
        Some("abcd客户客户客户客户客户x")
    );
}
