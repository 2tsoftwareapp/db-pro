use super::*;

fn statement(params: &[&str]) -> UiStatementPreview {
    UiStatementPreview {
        change_index: 0,
        sql: "UPDATE t SET a = $1 WHERE id = $2".to_owned(),
        params: params.iter().map(|value| (*value).to_owned()).collect(),
    }
}

#[test]
fn values_follow_the_statement_as_a_comment() {
    assert_eq!(
        statement_text(&statement(&["'x'", "7"])),
        "UPDATE t SET a = $1 WHERE id = $2; -- 1 = 'x', 2 = 7"
    );
    assert_eq!(statement_text(&statement(&[])), "UPDATE t SET a = $1 WHERE id = $2;");
}

#[test]
fn a_value_with_line_breaks_stays_inside_the_comment() {
    let text = statement_text(&statement(&["'a\nDROP TABLE t'"]));
    assert!(!text.contains('\n'));
}
