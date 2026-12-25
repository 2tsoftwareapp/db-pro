use super::*;

#[test]
fn reads_every_part_of_a_postgres_index() {
    let index = parse_index(
        "orders_recent",
        "CREATE UNIQUE INDEX orders_recent ON public.orders USING btree (customer_id, lower(\"On\") DESC) \
         INCLUDE (total) WITH (fillfactor='70') WHERE (status = ' WHERE '::text)",
    )
    .expect("index");
    assert_eq!(index.method, "btree");
    assert_eq!(index.keys, "customer_id, lower(\"On\") DESC");
    assert!(index.unique);
    assert_eq!(index.options, "INCLUDE (total) WITH (fillfactor='70')");
    assert_eq!(index.predicate.as_deref(), Some("status = ' WHERE '::text"));
}

#[test]
fn reads_a_sqlite_index_without_an_access_method() {
    let index = parse_index("i", "create index i on \"odd (name)\"(a, b collate nocase);").expect("index");
    assert_eq!(index.method, "btree");
    assert_eq!(index.keys, "a, b collate nocase");
    assert!(!index.unique);
    assert_eq!(index.predicate, None);
}

#[test]
fn an_index_named_unique_is_not_a_unique_index() {
    let index = parse_index("u", "CREATE INDEX \"unique\" ON t USING gin (a)").expect("index");
    assert!(!index.unique);
}

#[test]
fn a_check_keeps_only_the_redundant_parentheses_out() {
    let check = parse_constraint(
        "c",
        ConstraintKind::Check,
        "CHECK (((a > 0) AND (b > 0))) NO INHERIT NOT VALID",
    )
    .expect("check");
    assert_eq!(check.expression, "(a > 0) AND (b > 0)");
    assert_eq!(check.options, "NO INHERIT");
}

#[test]
fn a_unique_key_keeps_its_modifier_and_included_columns() {
    let key = parse_constraint(
        "k",
        ConstraintKind::Unique,
        "UNIQUE NULLS NOT DISTINCT (\"a\"\"b\", c) INCLUDE (d) DEFERRABLE INITIALLY DEFERRED",
    )
    .expect("key");
    assert_eq!(key.columns, ["a\"b", "c"]);
    assert_eq!(key.modifier, "NULLS NOT DISTINCT");
    assert_eq!(key.options, "INCLUDE (d)");
}

#[test]
fn an_exclusion_constraint_keeps_its_method_and_predicate() {
    let exclude = parse_constraint(
        "e",
        ConstraintKind::Exclude,
        "EXCLUDE USING gist (room WITH =, during WITH &&) WHERE ((active))",
    )
    .expect("exclude");
    assert_eq!(exclude.expression, "USING gist (room WITH =, during WITH &&)");
    assert_eq!(exclude.options, "WHERE ((active))");
}

#[test]
fn reads_every_part_of_a_postgres_trigger() {
    let trigger = parse_trigger(
        "audit",
        "CREATE TRIGGER audit AFTER INSERT OR UPDATE OF status, total ON public.orders REFERENCING NEW TABLE AS fresh \
         FOR EACH ROW WHEN ((old.status IS DISTINCT FROM new.status)) EXECUTE FUNCTION audit.log('for', 'on')",
    )
    .expect("trigger");
    assert_eq!(trigger.timing, "AFTER");
    assert_eq!(trigger.events, "INSERT OR UPDATE OF status, total");
    assert!(trigger.for_each_row);
    assert_eq!(
        trigger.condition.as_deref(),
        Some("old.status IS DISTINCT FROM new.status")
    );
    assert_eq!(trigger.action, "audit.log('for', 'on')");
    assert_eq!(trigger.options, "REFERENCING NEW TABLE AS fresh");
}

#[test]
fn a_statement_trigger_is_not_a_row_trigger() {
    let trigger = parse_trigger(
        "t",
        "CREATE TRIGGER t BEFORE TRUNCATE ON s.t FOR EACH STATEMENT EXECUTE FUNCTION f()",
    )
    .expect("trigger");
    assert!(!trigger.for_each_row);
}

#[test]
fn reads_a_sqlite_trigger_body() {
    let trigger = parse_trigger(
        "touch",
        "CREATE TRIGGER IF NOT EXISTS main.\"touch it\" INSERT ON notes WHEN new.a > 0 \
         BEGIN UPDATE notes SET b = 1; SELECT 1; END;",
    )
    .expect("trigger");
    assert_eq!(trigger.timing, "BEFORE");
    assert_eq!(trigger.events, "INSERT");
    assert!(trigger.for_each_row);
    assert_eq!(trigger.condition.as_deref(), Some("new.a > 0"));
    assert_eq!(trigger.action, "UPDATE notes SET b = 1; SELECT 1;");
}

#[test]
fn a_constraint_trigger_is_left_to_the_server_text() {
    let definition = "CREATE CONSTRAINT TRIGGER t AFTER INSERT ON s.t DEFERRABLE INITIALLY DEFERRED \
                      FOR EACH ROW EXECUTE FUNCTION f()";
    assert_eq!(parse_trigger("t", definition), None);
}

#[test]
fn commas_inside_quotes_and_calls_do_not_split_a_list() {
    assert_eq!(
        split_top_level("a, f(b, c), ',', d[1,2]"),
        ["a", "f(b, c)", "','", "d[1,2]"]
    );
    assert!(split_top_level("  ").is_empty());
}
