//! Recognize a transaction-control statement the editor can pin to one connection.
//!
//! Only forms that open, close, or roll back the whole transaction are recognized.
//! `COMMIT AND CHAIN` and `ROLLBACK TO SAVEPOINT` stay unrecognized so the caller
//! keeps the connection and the open-transaction flag.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransactionControl {
    Begin,
    Commit,
    Rollback,
}

/// `Some` when `sql` is a single transaction-control statement.
pub fn transaction_control(sql: &str) -> Option<TransactionControl> {
    let words = control_words(sql);
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    match words.as_slice() {
        ["begin"] | ["begin", "work"] | ["begin", "transaction"] | ["start", "transaction"] => {
            Some(TransactionControl::Begin)
        }
        ["commit"]
        | ["commit", "work"]
        | ["commit", "transaction"]
        | ["end"]
        | ["end", "work"]
        | ["end", "transaction"] => Some(TransactionControl::Commit),
        ["rollback"] | ["rollback", "work"] | ["rollback", "transaction"] | ["abort"] | ["abort", "work"] => {
            Some(TransactionControl::Rollback)
        }
        ["begin", _, ..] | ["start", "transaction", _, ..] => Some(TransactionControl::Begin),
        _ => None,
    }
}

/// Statements that only manage the transaction or its savepoints. They resolve no
/// object names, so nothing has to be set up around them.
pub fn manages_transaction_only(sql: &str) -> bool {
    matches!(
        control_words(sql).first().map(String::as_str),
        Some("commit" | "end" | "rollback" | "abort" | "savepoint" | "release")
    )
}

/// Statements an engine still accepts after a failure aborted the transaction:
/// `ROLLBACK` and `ROLLBACK TO SAVEPOINT`.
pub fn recovers_failed_transaction(sql: &str) -> bool {
    matches!(
        control_words(sql).first().map(String::as_str),
        Some("rollback" | "abort")
    )
}

/// A statement that marks, keeps or returns to a point inside a transaction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SavepointControl {
    Create(String),
    Release(String),
    RollbackTo(String),
}

/// `Some` when `sql` is a single savepoint statement. SQL Server spells them
/// `SAVE TRANSACTION name` and `ROLLBACK TRANSACTION name`.
pub fn savepoint_control(sql: &str) -> Option<SavepointControl> {
    let names: Vec<&str> = sql
        .trim()
        .trim_end_matches(';')
        .split_whitespace()
        .map(|word| word.trim_matches(';'))
        .filter(|word| !word.is_empty())
        .collect();
    let name = (*names.last()?).to_owned();
    let words = control_words(sql);
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    match words.as_slice() {
        ["savepoint", _] | ["save", "tran" | "transaction", _] => Some(SavepointControl::Create(name)),
        ["release", "savepoint", _] => Some(SavepointControl::Release(name)),
        ["release", other] if *other != "savepoint" => Some(SavepointControl::Release(name)),
        ["rollback", "to", "savepoint", _] | ["rollback", "work" | "transaction", "to", "savepoint", _] => {
            Some(SavepointControl::RollbackTo(name))
        }
        ["rollback", "to", other] | ["rollback", "work" | "transaction", "to", other] if *other != "savepoint" => {
            Some(SavepointControl::RollbackTo(name))
        }
        ["rollback", "tran" | "transaction", other] if !matches!(*other, "to" | "and") => {
            Some(SavepointControl::RollbackTo(name))
        }
        _ => None,
    }
}

/// What the database says about the transaction a session holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionTransaction {
    /// The session has no open transaction.
    NotOpen,
    /// Open and usable.
    Open,
    /// Open, but a failed statement made it refuse everything except a rollback.
    Failed,
    /// The provider cannot tell, or did not answer.
    Unknown,
}

fn control_words(sql: &str) -> Vec<String> {
    sql.trim()
        .trim_end_matches(';')
        .split_whitespace()
        .map(|word| word.trim_matches(';').to_ascii_lowercase())
        .filter(|word| !word.is_empty())
        .collect()
}

#[cfg(test)]
#[path = "tests/transaction_control_tests.rs"]
mod tests;
