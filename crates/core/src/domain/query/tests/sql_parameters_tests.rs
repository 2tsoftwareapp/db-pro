use super::*;

fn names(sql: &str) -> Vec<String> {
    discover_sql_parameters_for_driver(sql, "PostgreSQL")
        .into_iter()
        .map(|parameter| parameter.name)
        .collect()
}

#[test]
fn a_postgres_cast_is_not_a_named_parameter() {
    assert_eq!(names("select $1::text, '1'::int, :id::uuid"), ["$1", ":id"]);
}

#[test]
fn a_braced_name_is_bound_in_every_dialect() {
    let sql = "SELECT * FROM t WHERE id = {{id}} AND note <> '{{literal}}' -- {{comment}}";
    let values = HashMap::from([("{{id}}".to_owned(), "7".to_owned())]);
    for (driver, placeholder) in [("postgresql", "$1"), ("mysql", "?"), ("sqlite", "?")] {
        let prepared = prepare_bound_sql(sql, &values, placeholder_style_for_driver(driver)).expect("bound");
        assert_eq!(prepared.sql, sql.replace("{{id}}", placeholder), "{driver}");
        assert_eq!(prepared.names, ["{{id}}"], "{driver}");
    }
}

#[test]
fn a_quoted_identifier_holds_no_parameters() {
    let sql = r#"SELECT "a:b?", `c:d?`, {not}, {{1}}, {{open} FROM t"#;
    assert!(discover_sql_parameters(sql).is_empty());
}

#[test]
fn an_unclosed_quoted_identifier_hides_the_rest_of_the_statement() {
    for sql in [
        r#"SELECT "a :b FROM t WHERE id = ?"#,
        "SELECT `a :b FROM t WHERE id = ?",
    ] {
        assert!(discover_sql_parameters(sql).is_empty(), "{sql}");
    }
}
