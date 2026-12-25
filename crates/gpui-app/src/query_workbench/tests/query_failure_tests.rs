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
