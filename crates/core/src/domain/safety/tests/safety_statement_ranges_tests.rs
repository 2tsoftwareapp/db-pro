use crate::domain::safety::statement_ranges_for_driver;
use crate::domain::{
    connection::DriverType,
    safety::{split_statements_for_driver, statement_range_at_byte_offset},
};

#[test]
fn statement_at_cursor_uses_utf8_byte_offsets_and_preceding_blank_gap() {
    let sql = "SELECT 'café';\n\nSELECT 2";
    let second = sql.find("SELECT 2").unwrap();
    assert_eq!(
        statement_range_at_byte_offset(sql, DriverType::Postgres, second),
        Some(second..sql.len())
    );
    assert_eq!(
        statement_range_at_byte_offset(sql, DriverType::Postgres, second - 1),
        Some(0..14)
    );
}

#[test]
fn comment_only_gap_has_no_statement_at_cursor() {
    let sql = "SELECT 1;\n-- explanation\nSELECT 2;";
    let comment = sql.find("explanation").unwrap();
    assert_eq!(statement_range_at_byte_offset(sql, DriverType::Postgres, comment), None);
}

#[test]
fn postgres_lexer_handles_nested_comments_dollar_quotes_and_escape_strings() {
    let sql = "SELECT $$β;$$; /* outer /* inner; */ end */ SELECT E'it''s;ok'; SELECT 3";
    assert_eq!(split_statements_for_driver(sql, DriverType::Postgres).len(), 3);
}

#[test]
fn sqlite_lexer_handles_backticks_brackets_and_non_nested_comments() {
    let sql = "SELECT `a;b`, [c;d]; SELECT 1 /* outer /* inner */; SELECT 2";
    let statements = split_statements_for_driver(sql, DriverType::SQLite);
    assert_eq!(statements.len(), 3);
    assert!(statements[2].contains("SELECT 2"));
}

#[test]
fn mysql_lexer_handles_backticks_hash_comments_and_non_nested_comments() {
    let sql = "SELECT `a;b`; # note; here\nSELECT 2; SELECT 1 /* outer /* inner */; SELECT 3";
    assert_eq!(split_statements_for_driver(sql, DriverType::Mysql).len(), 4);
    assert_eq!(
        split_statements_for_driver("SELECT $x$; SELECT 2", DriverType::Mysql).len(),
        2
    );
}

#[test]
fn oracle_lexer_handles_q_quotes_and_slash_terminated_plsql() {
    let sql = "SELECT q'[a;b]', q'{c;d}', q'(e;f)', q'<g;h>', q'!i;j!';\nCREATE OR REPLACE PROCEDURE p AS BEGIN x := 1; x := 2; END;\n/\nSELECT 3";
    let statements = split_statements_for_driver(sql, DriverType::Oracle);
    assert_eq!(statements.len(), 3);
    assert!(statements[1].contains("x := 2; END;"));
}

#[test]
fn sql_server_lexer_handles_brackets_and_nested_comments() {
    let sql = "SELECT [a;b]; /* outer /* inner; */ end */ SELECT 2; SELECT 3";
    assert_eq!(split_statements_for_driver(sql, DriverType::SqlServer).len(), 3);
}

#[test]
fn empty_and_comment_only_fragments_are_skipped_and_final_statement_is_kept() {
    let sql = "; -- only a comment\n /* only a block */ ; SELECT 1";
    assert_eq!(split_statements_for_driver(sql, DriverType::Postgres), ["SELECT 1"]);
}

#[test]
fn all_statement_ranges_line_up_with_the_executed_split() {
    let sql = "-- first\nSELECT 1;\n\n;/* gap */;  UPDATE t SET a = ';' ;\n-- tail";
    let ranges = statement_ranges_for_driver(sql, DriverType::Postgres);
    let texts = ranges.iter().map(|range| &sql[range.clone()]).collect::<Vec<_>>();
    assert_eq!(texts, ["SELECT 1", "UPDATE t SET a = ';'"]);
    assert_eq!(
        crate::domain::safety::split_statements_for_driver(sql, DriverType::Postgres).len(),
        ranges.len()
    );
}
