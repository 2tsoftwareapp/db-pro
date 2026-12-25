use super::*;

fn parse(sql: &str) -> WriteTarget {
    parse_write_target(sql, DriverType::Postgres).unwrap_or_else(|| panic!("no target in {sql}"))
}

fn key(sql: &str) -> Option<Vec<(String, String)>> {
    parse(sql).row_key(&["id".to_owned()])
}

fn id(value: &str) -> Option<Vec<(String, String)>> {
    Some(vec![("id".to_owned(), value.to_owned())])
}

#[test]
fn update_names_its_table_values_and_row() {
    let target = parse(
        "-- finish it\nUPDATE public.Orders AS o SET status = 'it''s done', total = -4.50, at = now(), note = NULL\nWHERE o.id = 10482;",
    );
    assert_eq!(
        (target.schema.as_deref(), target.table.as_str()),
        (Some("public"), "orders")
    );
    let value = |text: &str| WriteValue::Literal(text.to_owned());
    assert_eq!(
        target.assignments,
        [
            ("status".to_owned(), value("it's done")),
            ("total".to_owned(), value("-4.50")),
            ("at".to_owned(), WriteValue::Expression("now()".to_owned())),
            ("note".to_owned(), WriteValue::Null),
        ]
    );
    assert_eq!(target.row_key(&["id".to_owned()]), id("10482"));
}

#[test]
fn only_a_literal_primary_key_names_one_row() {
    assert_eq!(key("UPDATE t SET a = 1 WHERE a = 2 AND id = 7 RETURNING *"), id("7"));
    assert_eq!(key("DELETE FROM t WHERE id = 'x'"), id("x"));
    for sql in [
        "UPDATE t SET a = 1",
        "UPDATE t SET a = 1 WHERE a = 2",
        "UPDATE t SET a = 1 WHERE id = 7 OR a = 2",
        "UPDATE t SET a = 1 WHERE id > 7",
        "UPDATE t SET a = 1 WHERE id = 7 + 1",
        "UPDATE t SET a = 1 WHERE id = other_column",
        "UPDATE t SET a = 1 WHERE id = $1",
        "UPDATE t SET a = 1 WHERE NOT id = 7",
        "UPDATE t SET a = 1 WHERE id IN (7)",
        "UPDATE t SET a = 1 WHERE id = (SELECT 7)",
        "UPDATE t SET a = 1 FROM other WHERE id = 7",
        "UPDATE t SET id = 8 WHERE id = 7",
        "DELETE FROM t USING other WHERE id = 7",
        "DELETE FROM t",
    ] {
        assert_eq!(key(sql), None, "{sql}");
    }
}

#[test]
fn a_composite_key_needs_every_column() {
    let primary_key = ["order_id".to_owned(), "line".to_owned()];
    let full = parse("DELETE FROM lines WHERE order_id = 1 AND line = 2");
    assert_eq!(full.row_key(&primary_key).map(|key| key.len()), Some(2));
    let partial = parse("DELETE FROM lines WHERE order_id = 1");
    assert_eq!(partial.row_key(&primary_key), None);
    assert_eq!(partial.row_key(&[]), None);
}

#[test]
fn insert_names_its_row_only_when_the_key_is_written() {
    assert_eq!(key("INSERT INTO t (id, name) VALUES (5, 'a')"), id("5"));
    assert_eq!(key("INSERT INTO t (name) VALUES ('a')"), None);
    assert_eq!(key("INSERT INTO t (id) VALUES (5), (6)"), None);
    assert_eq!(key("INSERT INTO t VALUES (5)"), None);
    assert_eq!(key("INSERT INTO t (id) SELECT 5"), None);

    assert!(!parse("INSERT INTO t (id) VALUES (5) RETURNING id").may_keep_existing_row);
    assert!(parse("INSERT INTO t (id) VALUES (5) ON CONFLICT DO NOTHING").may_keep_existing_row);
}

#[test]
fn names_keep_the_spelling_the_server_stores() {
    assert_eq!(parse("DELETE FROM \"My \"\"Table\"").table, "My \"Table");
    let mysql = parse_write_target("DELETE FROM `Orders` WHERE id = 1", DriverType::Mysql).unwrap();
    assert_eq!(mysql.table, "Orders");
    assert_eq!(
        parse_write_target("DELETE FROM a.b.c", DriverType::Postgres),
        None,
        "a third part names another database"
    );
}

#[test]
fn other_statements_have_no_target() {
    for sql in [
        "",
        "SELECT 1",
        "COMMIT",
        "TRUNCATE t",
        "WITH x AS (SELECT 1) UPDATE t SET a = 1",
    ] {
        assert_eq!(parse_write_target(sql, DriverType::Postgres), None, "{sql}");
    }
}

#[test]
fn a_backslash_is_not_guessed() {
    let target = parse_write_target(r"UPDATE t SET a = 'x\'' WHERE id = 1", DriverType::Mysql).unwrap();
    assert!(matches!(target.assignments[0].1, WriteValue::Expression(_)));
}
