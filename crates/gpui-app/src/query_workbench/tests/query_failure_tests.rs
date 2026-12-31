use super::super::statement_sections::statement_sections;
use super::*;

const SCRIPT: &str = "-- one\nSELECT 1;\n-- two\nSELECT nme\nFROM customers;";

fn origin() -> QueryOrigin {
    let sections = statement_sections(SCRIPT, Some(DriverType::Postgres));
    QueryOrigin::from_buffer(SCRIPT, 0..SCRIPT.len())
        .with_targets(&sections)
        .as_script()
}

fn error(position: usize) -> ReportedError {
    ReportedError {
        code: "QUERY_SYNTAX_ERROR".into(),
        message: "query syntax error: column \"nme\" does not exist\nDETAIL: more".into(),
        position: Some(position),
        sqlstate: Some("42703".into()),
        hint: Some("Perhaps you meant to reference the column \"customers.email\".".into()),
    }
}

fn failure(origin: &QueryOrigin, executed_sql: &str) -> StatementFailure {
    // The second statement is sent with its comment: "-- two\nSELECT nme…".
    let position = "-- two\nSELECT ".chars().count() + 1;
    StatementFailure::new(
        &FailureContext {
            driver: DriverType::Postgres,
            origin,
            statement_index: 1,
            executed_sql,
            elapsed: Duration::from_millis(3),
            text_version: 7,
        },
        error(position),
        &KnownSqlNames::default(),
    )
}

#[test]
fn a_script_error_points_into_the_editor() {
    let origin = origin();
    let failure = failure(&origin, SCRIPT);
    assert_eq!(failure.section, Some(2));
    assert_eq!(failure.location, Some((4, 8)));
    assert_eq!(failure.title(), "column \"nme\" does not exist");
    assert_eq!(failure.details(), Some("DETAIL: more"));
    assert_eq!(failure.reference(), "SQLSTATE 42703 · Ln 4, Col 8");
}

#[test]
fn the_fix_replaces_the_name_in_the_editor_text() {
    let origin = origin();
    let fix = failure(&origin, SCRIPT).fix.unwrap();
    let mut text = SCRIPT.to_owned();
    text.replace_range(fix.range, &fix.replacement);
    assert!(text.contains("SELECT customers.email\nFROM customers"), "{text}");
}

#[test]
fn rewritten_parameters_disable_the_fix() {
    let origin = origin();
    assert_eq!(failure(&origin, "something else").fix, None);
}

#[test]
fn the_prompt_carries_the_statement_and_the_hint() {
    let origin = origin();
    let prompt = failure(&origin, SCRIPT).ai_prompt("PostgreSQL");
    assert!(prompt.contains("SELECT nme\nFROM customers"));
    assert!(prompt.contains("HINT: Perhaps you meant"));
    assert!(!prompt.contains("SELECT 1"));
}

#[test]
fn engines_without_sqlstate_show_the_app_code() {
    let origin = origin();
    let mut failure = failure(&origin, SCRIPT);
    failure.error.sqlstate = None;
    failure.location = None;
    assert_eq!(failure.reference(), "QUERY_SYNTAX_ERROR");
}

fn missing_name(buffer: &str, message: &str, position: Option<usize>) -> StatementFailure {
    let start = buffer.find("SELECT").unwrap();
    let origin = QueryOrigin::from_buffer(buffer, start..buffer.len()).as_script();
    StatementFailure::new(
        &FailureContext {
            driver: if position.is_some() {
                DriverType::Postgres
            } else {
                DriverType::SQLite
            },
            origin: &origin,
            statement_index: 1,
            executed_sql: &origin.sql,
            elapsed: Duration::ZERO,
            text_version: 1,
        },
        ReportedError {
            message: message.into(),
            position,
            ..Default::default()
        },
        &KnownSqlNames::default(),
    )
}

#[test]
fn sqlite_marks_only_the_identifier_in_the_failed_statement_without_a_suggestion() {
    use gpui_kit::component::input::{Rope, RopeExt};
    let sql = "-- đợt 1\nSELECT ordes;\nSELECT '🚀 ordes' FROM ordes; -- ordes";
    let failure = missing_name(sql, "query failed: no such table: ordes", None);
    let range = failure.diagnostic.unwrap();
    assert_eq!(&sql[range.clone()], "ordes");
    let text = Rope::from(sql);
    let mark = editor_diagnostic_range(&text, range);
    assert_eq!(mark.start, lsp_types::Position::new(2, 22));
    assert_eq!(mark.end.character, 27);
    assert_eq!(text.position_to_offset(&mark.start), sql.find("ordes; --").unwrap());
}

#[test]
fn postgres_position_disambiguates_the_column_and_excludes_its_qualifier() {
    let sql = "SELECT 1; SELECT 'Đ🚀', a.nme, b.nme FROM a, b";
    let position = "SELECT 'Đ🚀', a.nme, ".chars().count() + 1;
    let failure = missing_name(sql, "column b.nme does not exist", Some(position));
    assert_eq!(
        failure.diagnostic,
        Some(sql.rfind("nme").unwrap()..sql.rfind("nme").unwrap() + 3)
    );
}

#[test]
fn ambiguous_absent_or_rewritten_names_have_no_diagnostic() {
    for sql in ["SELECT 1; SELECT nme, nme", "SELECT 1; SELECT 'nme', nme2"] {
        assert_eq!(missing_name(sql, "no such column: nme", None).diagnostic, None);
    }
    assert_eq!(failure(&origin(), "something else").diagnostic, None);
    assert_eq!(
        failure(&origin(), SCRIPT).diagnostic,
        Some(SCRIPT.find("nme").unwrap()..SCRIPT.find("nme").unwrap() + 3)
    );
}

#[test]
fn qualified_names_must_match_the_reported_path() {
    let sql = "SELECT 1; SELECT a.nme, b.nme FROM a, b";
    let mark = missing_name(sql, "no such column: b.nme", None).diagnostic;
    let start = sql.rfind("nme").unwrap();
    assert_eq!(mark, Some(start..start + 3));
    assert_eq!(missing_name(sql, "no such column: c.nme", None).diagnostic, None);
    assert_eq!(
        missing_name(sql, "column a.nme does not exist", Some(16)).diagnostic,
        None
    );
}

#[test]
fn nested_app_prefixes_leave_the_server_title_and_details_intact() {
    let mut failure = failure(&origin(), SCRIPT);
    failure.error.message = "query failed: query failed: bad token\nDETAIL: query failed: original".into();
    assert_eq!(failure.title(), "bad token");
    assert_eq!(failure.details(), Some("DETAIL: query failed: original"));
    let copy = failure.copy_text();
    assert!(copy.contains("SQLSTATE 42703") && copy.contains("HINT: Perhaps"));
}
