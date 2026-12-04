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
