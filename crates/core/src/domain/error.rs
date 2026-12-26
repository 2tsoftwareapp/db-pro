use serde::{Deserialize, Serialize};

use super::query::QueryError;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ErrorEnvelope {
    pub code: String,
    pub message_id: String,
    pub message: String,
    pub details: Option<serde_json::Value>,
    pub request_id: Option<String>,
    pub retryable: bool,
    pub operation_id: Option<String>,
}

impl From<&QueryError> for ErrorEnvelope {
    fn from(err: &QueryError) -> Self {
        let db_err = DbError::from(err.clone());
        let retryable = db_err.retryable();
        Self {
            code: db_err.code().into(),
            message_id: db_err.message_id().into(),
            message: err.to_string(),
            details: None,
            request_id: None,
            retryable,
            operation_id: None,
        }
    }
}

impl ErrorEnvelope {
    pub fn with_request_id(mut self, request_id: Option<String>) -> Self {
        self.request_id = request_id;
        self
    }

    pub fn with_operation_id(mut self, operation_id: Option<String>) -> Self {
        self.operation_id = operation_id;
        self
    }
}

/// Type of constraint that was violated.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConstraintType {
    Unique,
    PrimaryKey,
    ForeignKey,
    NotNull,
    Check,
    /// A provider-specific constraint without a dedicated category.
    Other(i32),
}

/// Owned payload of [`DbError::ConstraintViolation`].
///
/// Boxed at the variant so the multi-string error stays within clippy's
/// `result_large_err` size budget for `DbError`.
#[derive(Debug, Clone)]
pub struct ConstraintViolationDetails {
    pub constraint_type: ConstraintType,
    pub constraint: String,
    pub table: String,
    pub column: Option<String>,
    pub message: String,
    /// Five-character SQLSTATE, when the engine has one.
    pub sqlstate: Option<String>,
}

/// Owned payload of a failure the database reported for one statement.
///
/// Boxed at the variant for the same size budget as
/// [`ConstraintViolationDetails`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StatementErrorDetails {
    pub message: String,
    /// One-based character position inside the statement text.
    pub position: Option<usize>,
    /// Five-character SQLSTATE, when the engine has one.
    pub sqlstate: Option<String>,
    /// The engine's own suggestion. Never filled with text DB Pro made up.
    pub hint: Option<String>,
}

/// Code of [`DbError::ConnectionLost`].
pub const CONNECTION_LOST_CODE: &str = "DB_CONNECTION_LOST";
/// Code of [`DbError::ConnectionLostInFlight`].
pub const CONNECTION_LOST_IN_FLIGHT_CODE: &str = "DB_CONNECTION_LOST_IN_FLIGHT";

/// Unified error taxonomy for the entire application.
///
/// Every error that crosses a service or transport boundary must be converted
/// into this type. Raw driver errors (sqlx, rusqlite) must never leak past
/// the infrastructure layer.
#[derive(thiserror::Error, Debug)]
pub enum DbError {
    // ── Connection ──────────────────────────────────────────────
    #[error("authentication failed: {0}")]
    AuthFailed(String),

    #[error("connection refused: {0}")]
    ConnectionRefused(String),

    #[error("connection failed: {0}")]
    ConnectionFailed(String),

    /// The session ended and the database cannot have kept the statement: it was
    /// never sent, or its transaction was never committed.
    #[error("connection lost: {0}")]
    ConnectionLost(String),

    /// The session ended while a statement was in flight. The server may have
    /// finished it, so this must never be retried or reported as undone.
    #[error("connection lost before the server answered: {0}")]
    ConnectionLostInFlight(String),

    #[error("connection timeout: {0}")]
    ConnectionTimeout(String),

    #[error("database not found: {0}")]
    DatabaseNotFound(String),

    #[error("SSL error: {0}")]
    SslError(String),

    // ── Query ───────────────────────────────────────────────────
    #[error("query syntax error: {0}")]
    QuerySyntax(String),

    #[error("query syntax error: {}", .0.message)]
    QuerySyntaxReported(Box<StatementErrorDetails>),

    #[error("permission denied: {0}")]
    PermissionDenied(String),

    #[error("query timeout after {timeout_ms}ms")]
    QueryTimeout { timeout_ms: u64 },

    #[error("query cancelled")]
    QueryCancelled,

    #[error("query failed: {0}")]
    QueryFailed(String),

    #[error("query failed: {}", .0.message)]
    QueryFailedReported(Box<StatementErrorDetails>),

    // ── Schema / Introspection ──────────────────────────────────
    #[error("introspection failed: {0}")]
    IntrospectionFailed(String),

    #[error("schema operation failed: {0}")]
    SchemaFailed(String),

    #[error("unsupported operation: {0}")]
    Unsupported(String),

    // ── Data ────────────────────────────────────────────────────
    #[error("data operation failed: {0}")]
    DataFailed(String),

    #[error(
        "constraint violation ({constraint_type:?}) on {table}: {message}",
        constraint_type = .details.constraint_type,
        table = .details.table,
        message = .details.message
    )]
    ConstraintViolation { details: Box<ConstraintViolationDetails> },

    #[error("not found: {0}")]
    NotFound(String),

    #[error("conflict: {0}")]
    Conflict(String),

    // ── Validation ──────────────────────────────────────────────
    #[error("validation: {0}")]
    Validation(String),

    // ── Safety ──────────────────────────────────────────────────
    #[error("read-only violation: {0}")]
    ReadOnlyViolation(String),

    // ── Infrastructure ──────────────────────────────────────────
    #[error("io error: {0}")]
    Io(String),

    #[error("encryption failed: {0}")]
    EncryptionFailed(String),

    #[error("internal: {0}")]
    Internal(String),
}

impl DbError {
    /// Machine-readable error code for frontend consumption.
    /// Frontend should switch on this code, NOT on the message string.
    pub fn code(&self) -> &'static str {
        match self {
            Self::AuthFailed(_) => "DB_AUTH_FAILED",
            Self::ConnectionRefused(_) => "DB_CONNECTION_REFUSED",
            Self::ConnectionFailed(_) => "DB_CONNECTION_FAILED",
            Self::ConnectionLost(_) => CONNECTION_LOST_CODE,
            Self::ConnectionLostInFlight(_) => CONNECTION_LOST_IN_FLIGHT_CODE,
            Self::ConnectionTimeout(_) => "DB_CONNECTION_TIMEOUT",
            Self::DatabaseNotFound(_) => "DB_DATABASE_NOT_FOUND",
            Self::SslError(_) => "DB_SSL_ERROR",
            Self::QuerySyntax(_) | Self::QuerySyntaxReported(_) => "QUERY_SYNTAX_ERROR",
            Self::PermissionDenied(_) => "QUERY_PERMISSION_DENIED",
            Self::QueryTimeout { .. } => "QUERY_TIMEOUT",
            Self::QueryCancelled => "QUERY_CANCELLED",
            Self::QueryFailed(_) | Self::QueryFailedReported(_) => "QUERY_FAILED",
            Self::IntrospectionFailed(_) => "INTROSPECTION_FAILED",
            Self::SchemaFailed(_) => "SCHEMA_FAILED",
            Self::Unsupported(_) => "OPERATION_UNSUPPORTED",
            Self::DataFailed(_) => "DATA_FAILED",
            Self::ConstraintViolation { .. } => "CONSTRAINT_VIOLATION",
            Self::NotFound(_) => "NOT_FOUND",
            Self::Conflict(_) => "CONFLICT",
            Self::Validation(_) => "VALIDATION_ERROR",
            Self::ReadOnlyViolation(_) => "READ_ONLY_VIOLATION",
            Self::Io(_) => "IO_ERROR",
            Self::EncryptionFailed(_) => "ENCRYPTION_FAILED",
            Self::Internal(_) => "INTERNAL_ERROR",
        }
    }

    /// i18n message identifier for frontend localization.
    pub fn message_id(&self) -> &'static str {
        match self {
            Self::AuthFailed(_) => "error.db.auth_failed",
            Self::ConnectionRefused(_) => "error.db.connection_refused",
            Self::ConnectionFailed(_) => "error.db.connection_failed",
            Self::ConnectionLost(_) => "error.db.connection_lost",
            Self::ConnectionLostInFlight(_) => "error.db.connection_lost_in_flight",
            Self::ConnectionTimeout(_) => "error.db.connection_timeout",
            Self::DatabaseNotFound(_) => "error.db.database_not_found",
            Self::SslError(_) => "error.db.ssl_error",
            Self::QuerySyntax(_) | Self::QuerySyntaxReported(_) => "error.query.syntax",
            Self::PermissionDenied(_) => "error.query.permission",
            Self::QueryTimeout { .. } => "error.query.timeout",
            Self::QueryCancelled => "error.query.cancelled",
            Self::QueryFailed(_) | Self::QueryFailedReported(_) => "error.query.failed",
            Self::IntrospectionFailed(_) => "error.introspection.failed",
            Self::SchemaFailed(_) => "error.schema.failed",
            Self::Unsupported(_) => "error.operation.unsupported",
            Self::DataFailed(_) => "error.data.failed",
            Self::ConstraintViolation { .. } => "error.data.constraint_violation",
            Self::NotFound(_) => "error.not_found",
            Self::Conflict(_) => "error.data.conflict",
            Self::Validation(_) => "error.validation",
            Self::ReadOnlyViolation(_) => "error.safety.read_only",
            Self::Io(_) => "error.io",
            Self::EncryptionFailed(_) => "error.encryption.failed",
            Self::Internal(_) => "error.internal",
        }
    }

    /// Whether the operation can be retried.
    /// Frontend can use this to show a "Retry" button.
    pub fn retryable(&self) -> bool {
        matches!(
            self,
            Self::ConnectionRefused(_)
                | Self::ConnectionTimeout(_)
                | Self::QueryTimeout { .. }
                | Self::ConnectionLost(_)
                | Self::Io(_)
        )
    }

    /// Broad error category for grouping.
    pub fn category(&self) -> ErrorCategory {
        match self {
            Self::AuthFailed(_)
            | Self::ConnectionRefused(_)
            | Self::ConnectionFailed(_)
            | Self::ConnectionLost(_)
            | Self::ConnectionLostInFlight(_)
            | Self::ConnectionTimeout(_)
            | Self::DatabaseNotFound(_)
            | Self::SslError(_) => ErrorCategory::Connection,

            Self::QuerySyntax(_)
            | Self::QuerySyntaxReported(_)
            | Self::PermissionDenied(_)
            | Self::QueryTimeout { .. }
            | Self::QueryCancelled
            | Self::QueryFailed(_)
            | Self::QueryFailedReported(_) => ErrorCategory::Query,

            Self::IntrospectionFailed(_) | Self::SchemaFailed(_) | Self::Unsupported(_) => ErrorCategory::Schema,

            Self::DataFailed(_) | Self::ConstraintViolation { .. } | Self::NotFound(_) | Self::Conflict(_) => {
                ErrorCategory::Data
            }

            Self::Validation(_) => ErrorCategory::Validation,

            Self::ReadOnlyViolation(_) => ErrorCategory::Safety,

            Self::Io(_) | Self::EncryptionFailed(_) | Self::Internal(_) => ErrorCategory::Internal,
        }
    }

    fn statement_details(&self) -> Option<&StatementErrorDetails> {
        match self {
            Self::QuerySyntaxReported(details) | Self::QueryFailedReported(details) => Some(details),
            _ => None,
        }
    }

    pub fn position(&self) -> Option<usize> {
        self.statement_details().and_then(|details| details.position)
    }

    pub fn sqlstate(&self) -> Option<&str> {
        match self {
            Self::ConstraintViolation { details } => details.sqlstate.as_deref(),
            _ => self.statement_details().and_then(|details| details.sqlstate.as_deref()),
        }
    }

    /// The session behind this error is gone and cannot run anything else.
    pub fn is_connection_lost(&self) -> bool {
        matches!(self, Self::ConnectionLost(_) | Self::ConnectionLostInFlight(_))
    }

    pub fn hint(&self) -> Option<&str> {
        self.statement_details().and_then(|details| details.hint.as_deref())
    }
}

/// Broad error categories for frontend grouping/display.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ErrorCategory {
    Connection,
    Query,
    Schema,
    Data,
    Validation,
    Safety,
    Internal,
}

// ── Conversions ─────────────────────────────────────────────────

impl From<QueryError> for DbError {
    fn from(err: QueryError) -> Self {
        match err {
            QueryError::ConnectionNotFound { connection_id } => {
                DbError::ConnectionFailed(format!("connection {connection_id} is not active"))
            }
            QueryError::SyntaxError { line, message } => DbError::QuerySyntax(format!("line {line}: {message}")),
            QueryError::PermissionDenied { table } => DbError::PermissionDenied(format!("table {table}")),
            QueryError::Timeout { timeout_ms } => DbError::QueryTimeout { timeout_ms },
            QueryError::ConnectionLost => DbError::ConnectionLost("connection lost during query".into()),
            QueryError::MultiStatementDisabled => DbError::Validation("multi-statement execution is disabled".into()),
            QueryError::UnsupportedParameterType(t) => DbError::Unsupported(format!("parameter type: {t}")),
            QueryError::Validation(msg) => DbError::Validation(msg),
            QueryError::Internal(msg) => DbError::Internal(msg),
        }
    }
}

#[cfg(test)]
#[path = "tests/error_tests.rs"]
mod tests;
