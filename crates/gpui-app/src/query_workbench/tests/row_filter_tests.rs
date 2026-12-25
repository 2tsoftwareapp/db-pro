//! Tests for `../row_filter.rs`.
use super::*;

fn column(name: &str, data_type: &str) -> FilterColumn {
    FilterColumn {
        name: name.to_owned(),
        data_type: data_type.to_owned(),
        enum_labels: Vec::new(),
    }
}

pub(super) fn orders(driver: DriverType) -> FilterSchema {
    let mut status = column("status", "order_status");
    status.enum_labels = ["pending", "paid", "shipped"].map(str::to_owned).to_vec();
    FilterSchema {
        driver,
        columns: vec![
            column("id", "bigint"),
            status,
            column("is_priority", "boolean"),
            column("total", "numeric(10,2)"),
            column("created_at", "timestamp with time zone"),
            column("note", "character varying(80)"),
            column("metadata", "jsonb"),
            column("photo", "bytea"),
            column("Order", "text"),
        ],
    }
}

fn parse(text: &str) -> UiRowCondition {
    parse_where(&orders(DriverType::Postgres), text)
        .unwrap_or_else(|error| panic!("{text}: {}", error.message))
        .expect("a condition")
}

fn failure(text: &str) -> FilterError {
    match parse_where(&orders(DriverType::Postgres), text) {
        Err(error) => error,
        Ok(condition) => panic!("{text} was accepted as {condition:?}"),
    }
}

/// A compact rendering, so precedence is visible in the expected values.
fn shape(condition: &UiRowCondition) -> String {
    let join = |parts: &[UiRowCondition], separator: &str| {
        let parts: Vec<String> = parts.iter().map(shape).collect();
        format!("({})", parts.join(separator))
    };
    match condition {
        UiRowCondition::Compare {
            column,
            operator,
            value,
        } => format!("{} {operator:?} {value}", column.name),
        UiRowCondition::InList { column, values } => format!("{} in [{}]", column.name, values.join("|")),
        UiRowCondition::Like {
            column,
            pattern,
            case_insensitive,
        } => format!(
            "{} like{} {pattern}",
            column.name,
            if *case_insensitive { "*" } else { "" }
        ),
        UiRowCondition::IsNull(column) => format!("{} null", column.name),
        UiRowCondition::All(parts) => join(parts, " & "),
        UiRowCondition::Any(parts) => join(parts, " | "),
        UiRowCondition::Not(inner) => format!("!{}", shape(inner)),
    }
}

#[test]
fn an_empty_box_means_no_filter() {
    assert_eq!(parse_where(&orders(DriverType::Postgres), "  "), Ok(None));
}

#[test]
fn and_binds_tighter_than_or_and_parentheses_override_it() {
    assert_eq!(
        shape(&parse("id = 1 or id = 2 and total > 5")),
        "(id Equals 1 | (id Equals 2 & total GreaterThan 5))"
    );
    assert_eq!(
        shape(&parse("(id = 1 OR id = 2) AND NOT total > 5")),
        "((id Equals 1 | id Equals 2) & !total GreaterThan 5)"
    );
}

#[test]
fn every_supported_predicate_is_understood() {
    for (text, expected) in [
        ("status <> 'paid'", "status NotEquals paid"),
        ("status != 'paid'", "status NotEquals paid"),
        ("status IN ('paid', 'shipped')", "status in [paid|shipped]"),
        ("id NOT IN (1,-2)", "!id in [1|-2]"),
        (
            "total BETWEEN 1.5 AND 1e3 AND id = 1",
            "((total GreaterThanOrEqual 1.5 & total LessThanOrEqual 1e3) & id Equals 1)",
        ),
        ("note LIKE '50\\%%'", "note like 50\\%%"),
        ("note NOT ILIKE '%a%'", "!note like* %a%"),
        ("note = 'O''Brien'", "note Equals O'Brien"),
        ("note IS NOT NULL", "!note null"),
        ("metadata IS NULL", "metadata null"),
        ("is_priority", "is_priority Equals true"),
        ("NOT is_priority", "!is_priority Equals true"),
        ("is_priority = FALSE", "is_priority Equals false"),
        ("STATUS = 'paid'", "status Equals paid"),
        ("\"Order\" = 'x'", "Order Equals x"),
        ("created_at >= '2026-12-15'", "created_at GreaterThanOrEqual 2026-12-15"),
    ] {
        assert_eq!(shape(&parse(text)), expected, "{text}");
    }
}

#[test]
fn mistakes_are_explained_where_they_are() {
    for (text, message, near) in [
        ("stat = 1", "This table has no column \"stat\"", "stat"),
        ("status = paid", "Put text values in single quotes: 'paid'", "paid"),
        ("status = 'lost'", "'lost' is not a order_status value", "'lost'"),
        ("status = 'paid", "Missing closing '", "'paid"),
        ("id = 'x'", "id is a number column; 'x' is not a number", "'x'"),
        ("is_priority = 'maybe'", "is_priority is true or false", "'maybe'"),
        (
            "is_priority > true",
            "is_priority can only be compared with = or <>",
            ">",
        ),
        ("note = NULL", "Compare with NULL using IS NULL or IS NOT NULL", "NULL"),
        ("metadata = '{}'", "metadata holds JSON; use LIKE or IS NULL", "="),
        ("photo LIKE '%a%'", "photo holds binary data; use IS NULL", "LIKE"),
        ("id = 1 id = 2", "Join conditions with AND or OR", "id"),
        ("id = 1)", "This ) has no matching (", ")"),
        ("(id = 1", "Expected )", ""),
        ("id =", "Expected a value", ""),
        ("lower(note) = 'a'", "Functions are not supported in this box", "lower"),
        ("id.x = 1", "Use the column name without its table", "."),
        ("note LIKE 'a\\'", "A pattern cannot end with a single \\", "'a\\'"),
        ("id = 1; DROP TABLE orders", "Join conditions with AND or OR", ";"),
        ("id = 1 -- x", "Join conditions with AND or OR", "-"),
    ] {
        let error = failure(text);
        assert_eq!(error.message, message, "{text}");
        assert_eq!(&text[error.range], near, "{text}");
    }
}

#[test]
fn deep_nesting_is_refused_instead_of_overflowing() {
    let text = format!("{}id = 1{}", "(".repeat(5000), ")".repeat(5000));
    assert_eq!(failure(&text).message, "This filter is nested too deeply");
}

#[test]
fn postgres_only_syntax_is_refused_on_other_databases() {
    let sqlite = orders(DriverType::SQLite);
    for text in ["note ILIKE 'a%'", "status > 'paid'", "created_at > 'today'"] {
        assert!(parse_where(&sqlite, text).is_err(), "{text}");
        assert!(parse_where(&orders(DriverType::Postgres), text).is_ok(), "{text}");
    }
}

#[test]
fn a_name_differing_only_in_case_must_be_exact() {
    let mut schema = orders(DriverType::Postgres);
    schema.columns.push(column("NOTE", "text"));
    assert!(parse_where(&schema, "note = 'a'").is_ok());
    assert!(parse_where(&schema, "Note = 'a'").is_err());
}

#[test]
fn order_by_reads_directions_and_round_trips() {
    let schema = orders(DriverType::Postgres);
    let sorts = parse_order(&schema, "created_at desc, \"Order\", id ASC").expect("valid sort");
    assert_eq!(order_text(&sorts), "created_at DESC, \"Order\" ASC, id ASC");
    assert_eq!(parse_order(&schema, &order_text(&sorts)), Ok(sorts));
    assert_eq!(parse_order(&schema, ""), Ok(Vec::new()));
    for text in ["id, id", "id down", "id,", "nope", "id ASC total"] {
        assert!(parse_order(&schema, text).is_err(), "{text}");
    }
}

#[test]
fn a_cell_value_becomes_a_filter_that_parses_back() {
    let schema = orders(DriverType::Postgres);
    for (name, value, expected) in [
        ("note", Some("it's"), "note = 'it''s'"),
        ("id", Some("7"), "id = 7"),
        ("Order", Some("a"), "\"Order\" = 'a'"),
        ("note", None, "note IS NULL"),
    ] {
        let text = equals_text(schema.column(name, true).expect("column"), value);
        assert_eq!(text, expected);
        assert!(parse_where(&schema, &text).is_ok());
    }
}

#[test]
fn special_values_in_a_number_column_can_be_filtered() {
    let postgres = orders(DriverType::Postgres);
    let total = postgres.column("total", true).expect("column");
    for value in ["NaN", "Infinity", "-Infinity", "inf"] {
        let text = equals_text(total, Some(value));
        assert_eq!(text, format!("total = '{value}'"));
        assert!(parse_where(&postgres, &text).is_ok(), "{text}");
    }
    for refused in ["id = 'NaN'", "total = 'abc'", "total = '-NaN'", "total = '1e999'"] {
        assert!(parse_where(&postgres, refused).is_err(), "{refused}");
    }
    let sqlite = orders(DriverType::SQLite);
    let text = equals_text(sqlite.column("total", true).expect("column"), Some("n/a"));
    assert_eq!(text, "total = 'n/a'");
    assert!(parse_where(&sqlite, &text).is_ok());
    let padded = parse_where(&sqlite, "total = ' n/a '")
        .expect("valid")
        .expect("a condition");
    assert_eq!(shape(&padded), "total Equals  n/a ");
    assert!(parse_where(&orders(DriverType::Mysql), "total = 'NaN'").is_err());
}

#[test]
fn adding_a_predicate_keeps_the_meaning_of_an_or_filter() {
    let schema = orders(DriverType::Postgres);
    assert_eq!(with_predicate(&schema, "", "id = 1"), "id = 1");
    assert_eq!(with_predicate(&schema, "total > 5", "id = 1"), "total > 5 AND id = 1");
    assert_eq!(
        with_predicate(&schema, "id = 2 OR total > 5", "id = 1"),
        "(id = 2 OR total > 5) AND id = 1"
    );
}
