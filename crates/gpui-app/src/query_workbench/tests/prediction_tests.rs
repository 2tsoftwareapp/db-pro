use super::*;

#[test]
fn suggestion_does_not_repeat_the_typed_text() {
    assert_eq!(without_typed_prefix("select * fr", "from users"), "om users");
    assert_eq!(without_typed_prefix("select ", "id from t"), "id from t");
    // A match inside a longer word is not a typed prefix.
    assert_eq!(without_typed_prefix("select ab", "b from t"), "b from t");
}

#[test]
fn context_stays_inside_the_current_statement() {
    let document = "select 1; select ế from t";
    let context = build_context(document, document.len(), "main", "SQLite", None);
    assert_eq!(context.current_statement, "select ế from t");
    assert!(context.referenced_tables.is_empty());
    assert_eq!(tail("aế", 2), "");
    assert_eq!(head("ếa", 1), "");
    assert_eq!(floor_boundary("aế", 2), 1);
    assert_eq!(floor_boundary("a", 9), 1);
}
