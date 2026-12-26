use super::*;

fn dto(code: &str) -> DbErrorDto {
    DbErrorDto {
        code: code.to_owned(),
        message: "boom".to_owned(),
        message_id: "error.test".to_owned(),
        retryable: false,
        position: None,
        server: None,
    }
}

#[test]
fn connection_failures_map_to_the_connection_exit_code() {
    for code in [
        "DB_AUTH_FAILED",
        "DB_CONNECTION_REFUSED",
        "DB_CONNECTION_FAILED",
        "DB_CONNECTION_LOST",
        "DB_CONNECTION_LOST_IN_FLIGHT",
        "DB_CONNECTION_TIMEOUT",
        "DB_DATABASE_NOT_FOUND",
        "DB_SSL_ERROR",
    ] {
        assert_eq!(exit_code_for(&dto(code)), CliExitCode::ConnectionError, "{code}");
    }
}

#[test]
fn sql_failures_map_to_the_sql_exit_code() {
    for code in [
        "QUERY_SYNTAX_ERROR",
        "QUERY_PERMISSION_DENIED",
        "QUERY_TIMEOUT",
        "QUERY_FAILED",
    ] {
        assert_eq!(exit_code_for(&dto(code)), CliExitCode::SqlError, "{code}");
    }
}

#[test]
fn policy_violations_map_to_the_policy_exit_code() {
    for code in ["VALIDATION_ERROR", "READ_ONLY_VIOLATION"] {
        assert_eq!(exit_code_for(&dto(code)), CliExitCode::PolicyBlocked, "{code}");
    }
}

#[test]
fn not_found_is_a_usage_error_not_an_internal_one() {
    assert_eq!(exit_code_for(&dto("NOT_FOUND")), CliExitCode::Usage);
}

#[test]
fn an_unrecognized_code_falls_back_to_internal_rather_than_a_misleading_category() {
    assert_eq!(exit_code_for(&dto("SOMETHING_NEW")), CliExitCode::Internal);
}
