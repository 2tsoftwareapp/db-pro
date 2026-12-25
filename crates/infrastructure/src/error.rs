use db_pro_core::domain::error::{ConstraintType, ConstraintViolationDetails, DbError, StatementErrorDetails};

// cc-scan:allow DEEP_NESTING — nesting mirrors structure depth
pub fn from_sqlx(err: sqlx::Error) -> DbError {
    match err {
        sqlx::Error::PoolTimedOut => DbError::ConnectionTimeout("connection pool timed out".into()),
        sqlx::Error::PoolClosed => DbError::ConnectionFailed("connection pool is closed".into()),
        sqlx::Error::Database(ref db_err) => {
            let details = statement_details(db_err.as_ref());
            let message = details.message.clone();
            if let Some(code) = db_err.code() {
                let code_str = code.as_ref();
                // Authentication errors (SQLSTATE 28xxx)
                if code_str == "28P01" || code_str == "28000" || code_str == "28004" {
                    return DbError::AuthFailed(message);
                }
                // Connection exceptions (SQLSTATE 08xxx)
                if code_str.starts_with("08") {
                    return DbError::ConnectionRefused(message);
                }
                // Syntax errors (SQLSTATE 42xxx)
                if code_str.starts_with("42") {
                    // Permission denied (SQLSTATE 42501) — check before generic syntax
                    if code_str == "42501" {
                        return DbError::PermissionDenied(message);
                    }
                    return DbError::QuerySyntaxReported(Box::new(details));
                }
                // Constraint violations (SQLSTATE 23xxx)
                if let Some(ct) = constraint_type_from_sqlstate(code_str) {
                    return DbError::ConstraintViolation {
                        details: Box::new(ConstraintViolationDetails {
                            constraint_type: ct,
                            constraint: db_err.constraint().unwrap_or_default().to_string(),
                            table: db_err.table().unwrap_or_default().to_string(),
                            column: None,
                            message,
                        }),
                    };
                }
                // Database not found (SQLSTATE 3D000)
                if code_str == "3D000" {
                    return DbError::DatabaseNotFound(db_err.message().into());
                }
            }
            DbError::QueryFailedReported(Box::new(details))
        }
        sqlx::Error::Io(e) => DbError::Io(e.to_string()),
        sqlx::Error::RowNotFound => DbError::NotFound("row not found".into()),
        other => DbError::Internal(other.to_string()),
    }
}

fn statement_details(error: &dyn sqlx::error::DatabaseError) -> StatementErrorDetails {
    let pg = error.as_error().downcast_ref::<sqlx::postgres::PgDatabaseError>();
    let position = pg.and_then(|error| match error.position() {
        Some(sqlx::postgres::PgErrorPosition::Original(position)) => Some(position),
        Some(sqlx::postgres::PgErrorPosition::Internal { .. }) | None => None,
    });
    // PL/pgSQL failures put the frame trace in the `Where` field and extra
    // context in `Detail`; dropping them left the Messages pane with only the
    // top-line message (#252). They are appended to the single failure payload
    // string the UI already renders — the structured severity/code fields stay
    // owned by the variant mapping above.
    // Driver limitation (verified against sqlx 0.8.6): server `NOTICE`/`WARNING`/
    // `INFO` messages arrive only as `NoticeResponse` frames that sqlx routes to
    // the `sqlx::postgres::notice` log target — no query-level API surfaces them,
    // so NOTICEs are not yet part of this payload.
    let mut message = error.message().to_owned();
    if let Some(pg) = pg {
        if let Some(detail) = pg.detail() {
            if !detail.trim().is_empty() {
                message.push_str("\nDETAIL: ");
                message.push_str(detail);
            }
        }
        if let Some(frame) = pg.r#where() {
            if !frame.trim().is_empty() {
                message.push_str("\nCONTEXT: ");
                message.push_str(frame);
            }
        }
    }
    StatementErrorDetails {
        message,
        position,
        sqlstate: error.code().map(|code| code.into_owned()),
        hint: pg
            .and_then(|pg| pg.hint())
            .filter(|hint| !hint.trim().is_empty())
            .map(str::to_owned),
    }
}

fn constraint_type_from_sqlstate(code: &str) -> Option<ConstraintType> {
    match code {
        "23505" => Some(ConstraintType::Unique),
        "23503" => Some(ConstraintType::ForeignKey),
        "23502" => Some(ConstraintType::NotNull),
        "23514" => Some(ConstraintType::Check),
        _ => None,
    }
}

// cc-scan:allow DEEP_NESTING — nesting mirrors structure depth
pub fn from_rusqlite(err: rusqlite::Error) -> DbError {
    match err {
        rusqlite::Error::QueryReturnedNoRows => DbError::NotFound("no rows returned".into()),
        rusqlite::Error::SqliteFailure(ref ffi, ref msg) => {
            let message = msg.clone().unwrap_or_else(|| err.to_string());
            match ffi.code {
                rusqlite::ErrorCode::CannotOpen => DbError::ConnectionFailed(message),
                rusqlite::ErrorCode::OperationInterrupted => DbError::QueryCancelled,
                rusqlite::ErrorCode::ConstraintViolation => {
                    let constraint_type = match ffi.extended_code {
                        rusqlite::ffi::SQLITE_CONSTRAINT_PRIMARYKEY => ConstraintType::PrimaryKey,
                        rusqlite::ffi::SQLITE_CONSTRAINT_UNIQUE => ConstraintType::Unique,
                        rusqlite::ffi::SQLITE_CONSTRAINT_FOREIGNKEY => ConstraintType::ForeignKey,
                        rusqlite::ffi::SQLITE_CONSTRAINT_NOTNULL => ConstraintType::NotNull,
                        rusqlite::ffi::SQLITE_CONSTRAINT_CHECK => ConstraintType::Check,
                        code => ConstraintType::Other(code),
                    };
                    DbError::ConstraintViolation {
                        details: Box::new(ConstraintViolationDetails {
                            constraint_type,
                            constraint: String::new(),
                            table: String::new(),
                            column: None,
                            message,
                        }),
                    }
                }
                _ => DbError::QueryFailed(message),
            }
        }
        // SQLite reports a statement it could not prepare with a byte offset.
        rusqlite::Error::SqlInputError { msg, sql, offset, .. } => {
            DbError::QuerySyntaxReported(Box::new(StatementErrorDetails {
                message: msg,
                position: character_position(&sql, offset),
                ..Default::default()
            }))
        }
        other => DbError::Internal(other.to_string()),
    }
}

/// One-based character position of a byte offset, the unit PostgreSQL uses.
fn character_position(sql: &str, offset: i32) -> Option<usize> {
    let offset = usize::try_from(offset).ok()?;
    sql.get(..offset).map(|before| before.chars().count() + 1)
}

pub fn from_keyring(err: keyring::Error) -> DbError {
    DbError::EncryptionFailed(err.to_string())
}

#[cfg(test)]
#[path = "tests/error_tests.rs"]
mod tests;
