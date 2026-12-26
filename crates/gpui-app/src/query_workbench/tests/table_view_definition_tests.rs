use super::*;

#[test]
fn preview_sql_wraps_the_body_with_a_limit_and_alias() {
    let wrapped = wrap_preview_sql("SELECT id FROM orders");
    assert_eq!(
        wrapped,
        "SELECT * FROM (\nSELECT id FROM orders\n) AS view_preview LIMIT 50"
    );
}
