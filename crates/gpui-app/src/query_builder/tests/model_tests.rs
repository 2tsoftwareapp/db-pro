use super::*;

fn draft_with_table() -> QueryDraft {
    QueryDraft {
        table: Some(BuilderTable {
            schema: "public".to_owned(),
            name: "orders".to_owned(),
            alias: "o".to_owned(),
        }),
        select_star: false,
        columns: vec![BuilderColumn {
            table_alias: "o".to_owned(),
            column: "id".to_owned(),
            alias: None,
            aggregate: None,
        }],
        ..QueryDraft::default()
    }
}

#[test]
fn generate_sql_binds_filter_values_as_postgres_placeholders() {
    let mut draft = draft_with_table();
    draft.predicates.push(BuilderPredicate {
        left_alias: "o".to_owned(),
        left_column: "status".to_owned(),
        op: "=".to_owned(),
        value: "processing".to_owned(),
        is_null_check: false,
    });

    let dialect = DriverDialect::from_name("PostgreSQL");
    let sql = draft.generate_sql(&dialect).expect("sql");

    assert!(sql.contains("WHERE \"o\".\"status\" = $1"));
    assert!(
        !sql.contains("processing"),
        "the example value must not be inlined: {sql}"
    );
}

#[test]
fn generate_sql_uses_question_mark_placeholders_for_sqlite() {
    let mut draft = draft_with_table();
    draft.predicates.push(BuilderPredicate {
        left_alias: "o".to_owned(),
        left_column: "status".to_owned(),
        op: "=".to_owned(),
        value: "processing".to_owned(),
        is_null_check: false,
    });

    let dialect = DriverDialect::from_name("SQLite");
    let sql = draft.generate_sql(&dialect).expect("sql");

    assert!(sql.contains("WHERE \"o\".\"status\" = ?"));
}

#[test]
fn generate_sql_does_not_number_null_check_predicates() {
    let mut draft = draft_with_table();
    draft.predicates.push(BuilderPredicate {
        left_alias: "o".to_owned(),
        left_column: "deleted_at".to_owned(),
        op: "IS NULL".to_owned(),
        value: String::new(),
        is_null_check: true,
    });
    draft.predicates.push(BuilderPredicate {
        left_alias: "o".to_owned(),
        left_column: "status".to_owned(),
        op: "=".to_owned(),
        value: "processing".to_owned(),
        is_null_check: false,
    });

    let dialect = DriverDialect::from_name("PostgreSQL");
    let sql = draft.generate_sql(&dialect).expect("sql");

    assert!(sql.contains("\"o\".\"deleted_at\" IS NULL"));
    assert!(
        sql.contains("\"o\".\"status\" = $1"),
        "the only bindable filter gets $1: {sql}"
    );
}

#[test]
fn generate_sql_joins_predicates_with_the_group_combinator() {
    let mut draft = draft_with_table();
    draft.predicates.push(BuilderPredicate {
        left_alias: "o".to_owned(),
        left_column: "status".to_owned(),
        op: "=".to_owned(),
        value: "processing".to_owned(),
        is_null_check: false,
    });
    draft.predicates.push(BuilderPredicate {
        left_alias: "o".to_owned(),
        left_column: "created_at".to_owned(),
        op: ">=".to_owned(),
        value: "2026-01-01".to_owned(),
        is_null_check: false,
    });
    draft.predicate_combinator = Combinator::Or;

    let dialect = DriverDialect::from_name("PostgreSQL");
    let sql = draft.generate_sql(&dialect).expect("sql");

    assert!(sql.contains("$1 OR \"o\".\"created_at\" >= $2"), "got: {sql}");
}

#[test]
fn parameter_slots_skip_null_checks_and_number_in_sql_order() {
    let mut draft = draft_with_table();
    draft.predicates.push(BuilderPredicate {
        left_alias: "o".to_owned(),
        left_column: "deleted_at".to_owned(),
        op: "IS NULL".to_owned(),
        value: String::new(),
        is_null_check: true,
    });
    draft.predicates.push(BuilderPredicate {
        left_alias: "o".to_owned(),
        left_column: "status".to_owned(),
        op: "=".to_owned(),
        value: "processing".to_owned(),
        is_null_check: false,
    });
    draft.predicates.push(BuilderPredicate {
        left_alias: "o".to_owned(),
        left_column: "created_at".to_owned(),
        op: ">=".to_owned(),
        value: "2026-01-01".to_owned(),
        is_null_check: false,
    });

    let slots = draft.parameter_slots();

    assert_eq!(slots.len(), 2);
    assert_eq!(slots[0].index, 1);
    assert_eq!(slots[0].column, "status");
    assert_eq!(slots[0].example_value, "processing");
    assert_eq!(slots[1].index, 2);
    assert_eq!(slots[1].column, "created_at");
}

#[test]
fn combinator_toggled_round_trips() {
    assert_eq!(Combinator::And.toggled(), Combinator::Or);
    assert_eq!(Combinator::Or.toggled(), Combinator::And);
}
