use db_pro_runtime::DbErrorDto;

/// Process exit codes for `db-pro`. Stable across releases: scripts and CI pipelines match
/// on these, not on message text.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CliExitCode {
    Success = 0,
    /// Argument parsing, I/O, or a condition the CLI itself detected (e.g. no connection
    /// matched the given name or id).
    Usage = 1,
    /// The target database could not be reached or authenticated against.
    ConnectionError = 2,
    /// The database rejected the statement itself (syntax, permission, constraint, ...).
    SqlError = 3,
    /// The statement was valid but blocked by a safety policy (read-only connection, or a
    /// mutating statement on a Production connection without `--allow-write`).
    PolicyBlocked = 4,
    /// Unexpected internal failure (runtime/service construction, serialization, ...).
    Internal = 5,
}

impl From<CliExitCode> for std::process::ExitCode {
    fn from(code: CliExitCode) -> Self {
        std::process::ExitCode::from(code as u8)
    }
}

/// Classifies a runtime error DTO into one of the CLI's stable exit codes, using the same
/// `DbErrorDto::code` strings the GUI already relies on, so the CLI and GUI never disagree
/// about what kind of failure happened.
pub fn exit_code_for(error: &DbErrorDto) -> CliExitCode {
    match error.code.as_str() {
        "DB_AUTH_FAILED"
        | "DB_CONNECTION_REFUSED"
        | "DB_CONNECTION_FAILED"
        | "DB_CONNECTION_LOST"
        | "DB_CONNECTION_LOST_IN_FLIGHT"
        | "DB_CONNECTION_TIMEOUT"
        | "DB_DATABASE_NOT_FOUND"
        | "DB_SSL_ERROR" => CliExitCode::ConnectionError,
        "QUERY_SYNTAX_ERROR"
        | "QUERY_PERMISSION_DENIED"
        | "QUERY_TIMEOUT"
        | "QUERY_FAILED"
        | "CONSTRAINT_VIOLATION"
        | "DATA_FAILED"
        | "SCHEMA_FAILED"
        | "INTROSPECTION_FAILED" => CliExitCode::SqlError,
        "VALIDATION_ERROR" | "READ_ONLY_VIOLATION" | "CONFLICT" | "OPERATION_UNSUPPORTED" => CliExitCode::PolicyBlocked,
        "NOT_FOUND" => CliExitCode::Usage,
        _ => CliExitCode::Internal,
    }
}

pub fn report(error: &DbErrorDto) -> std::process::ExitCode {
    eprintln!("error: {}", error.message);
    exit_code_for(error).into()
}

#[cfg(test)]
#[path = "tests/exit_code_tests.rs"]
mod tests;
