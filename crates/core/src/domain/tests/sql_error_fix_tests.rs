use super::*;

fn known(tables: &[&str], columns: &[&str]) -> KnownSqlNames {
    KnownSqlNames {
        tables: tables.iter().map(|name| (*name).to_owned()).collect(),
        columns: columns.iter().map(|name| (*name).to_owned()).collect(),
    }
}

fn report<'a>(
    statement: &'a str,
    driver: DriverType,
    at: Option<&str>,
    message: &'a str,
    hint: Option<&'a str>,
) -> SqlErrorReport<'a> {
    SqlErrorReport {
        statement,
        driver,
        position: at.map(|needle| statement[..statement.find(needle).unwrap()].chars().count() + 1),
        message,
        hint,
    }
}

fn applied(statement: &str, fix: &SqlErrorFix) -> String {
    let mut text = statement.to_owned();
    text.replace_range(fix.range.clone(), &fix.replacement);
    text
}

#[test]
fn server_hint_replaces_the_whole_column_path() {
    let sql = "SELECT 'é', c.nme FROM customers c";
    let fix = suggest_error_fix(
        &report(
            sql,
            DriverType::Postgres,
            Some("c.nme"),
            "column c.nme does not exist",
            Some("Perhaps you meant to reference the column \"c.name\"."),
        ),
        &KnownSqlNames::default(),
    )
    .unwrap();
    assert_eq!(fix.source, SqlFixSource::ServerHint);
    // `name` is a type word in the tokenizer, so it is quoted: always valid.
    assert!(matches!(
        applied(sql, &fix).as_str(),
        "SELECT 'é', c.name FROM customers c" | "SELECT 'é', c.\"name\" FROM customers c"
    ));
}

#[test]
fn server_hint_quotes_names_that_need_it() {
    let sql = "SELECT totl FROM orders";
    let fix = suggest_error_fix(
        &report(
            sql,
            DriverType::Postgres,
            Some("totl"),
            "column \"totl\" does not exist",
            Some("Perhaps you meant to reference the column \"orders.Total\"."),
        ),
        &KnownSqlNames::default(),
    )
    .unwrap();
    assert_eq!(applied(sql, &fix), "SELECT orders.\"Total\" FROM orders");
}

#[test]
fn a_hint_with_two_columns_or_a_dotted_name_is_not_a_fix() {
    let sql = "SELECT totl FROM orders";
    for hint in [
        "Perhaps you meant to reference the column \"a.total\" or the column \"b.total\".",
        "Perhaps you meant to reference the column \"my.table.total\".",
        "No function matches the given name and argument types.",
    ] {
        let report = report(
            sql,
            DriverType::Postgres,
            Some("totl"),
            "column \"totl\" does not exist",
            Some(hint),
        );
        assert_eq!(suggest_error_fix(&report, &known(&[], &["total"])), None, "{hint}");
    }
}

#[test]
fn table_alias_hint_replaces_only_the_qualifier() {
    let sql = "SELECT orders.total_cents FROM orders o";
    let fix = suggest_error_fix(
        &report(
            sql,
            DriverType::Postgres,
            Some("orders.total"),
            "invalid reference to FROM-clause entry for table \"orders\"",
            Some("Perhaps you meant to reference the table alias \"o\"."),
        ),
        &KnownSqlNames::default(),
    )
    .unwrap();
    assert_eq!(applied(sql, &fix), "SELECT o.total_cents FROM orders o");
}

#[test]
fn sqlite_unknown_column_uses_the_closest_schema_name() {
    let sql = "SELECT 'emial', o.emial FROM customers o";
    let fix = suggest_error_fix(
        &report(
            sql,
            DriverType::SQLite,
            None,
            "query syntax error: no such column: o.emial",
            None,
        ),
        &known(&[], &["email", "id"]),
    )
    .unwrap();
    assert_eq!(fix.source, SqlFixSource::SimilarName);
    assert_eq!(applied(sql, &fix), "SELECT 'emial', o.email FROM customers o");
}

#[test]
fn unknown_table_is_corrected_without_a_position() {
    let sql = "SELECT * FROM custmers";
    let fix = suggest_error_fix(
        &report(sql, DriverType::SQLite, None, "no such table: custmers", None),
        &known(&["customers", "orders"], &[]),
    )
    .unwrap();
    assert_eq!(applied(sql, &fix), "SELECT * FROM customers");
}

#[test]
fn uncertain_corrections_are_refused() {
    let sql = "SELECT cot FROM t WHERE cot = 1";
    let missing = "no such column: cot";
    // Two equally close names.
    let one = "SELECT cot FROM t";
    assert_eq!(
        suggest_error_fix(
            &report(one, DriverType::SQLite, None, missing, None),
            &known(&[], &["cat", "cost"])
        ),
        None
    );
    // The name occurs twice and the engine did not say where.
    assert_eq!(
        suggest_error_fix(
            &report(sql, DriverType::SQLite, None, missing, None),
            &known(&[], &["cost"])
        ),
        None
    );
    // Nothing close, and an error that is not about a name.
    assert_eq!(
        suggest_error_fix(
            &report(one, DriverType::SQLite, None, missing, None),
            &known(&[], &["address"])
        ),
        None
    );
    assert_eq!(
        suggest_error_fix(
            &report(one, DriverType::Postgres, Some("cot"), "division by zero", None),
            &known(&[], &["cost"])
        ),
        None
    );
}
