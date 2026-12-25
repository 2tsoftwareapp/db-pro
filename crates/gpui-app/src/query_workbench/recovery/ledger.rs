//! What the open transaction of a tab did so far, statement by statement.

use db_pro_core::domain::{
    connection::DriverType,
    safety::{classify_script_safety_for_driver, StatementSafety},
    transaction_control::{savepoint_control, transaction_control, SavepointControl, TransactionControl},
};

use crate::query_workbench::result_state::statement_summary;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum StepOutcome {
    /// Ran inside the transaction; nothing of it is saved before `COMMIT`.
    Applied {
        affected: Option<u64>,
    },
    /// `reference` is the SQLSTATE, or the app's code without one.
    Failed {
        reference: String,
    },
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TransactionStep {
    pub(crate) number: usize,
    pub(crate) sql: String,
    pub(crate) outcome: StepOutcome,
    pub(crate) writes: bool,
}

impl TransactionStep {
    pub(crate) fn summary(&self) -> String {
        statement_summary(&self.sql)
    }

    /// Work that a rollback throws away.
    pub(crate) fn is_uncommitted_write(&self) -> bool {
        self.writes && matches!(self.outcome, StepOutcome::Applied { .. })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Savepoint {
    name: String,
    /// Steps that ran before it, itself included.
    keeps: usize,
}

/// Empty while the tab has no transaction.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct TransactionLedger {
    /// The server refuses everything but a rollback.
    failed: bool,
    steps: Vec<TransactionStep>,
    savepoints: Vec<Savepoint>,
}

impl TransactionLedger {
    pub(crate) fn steps(&self) -> &[TransactionStep] {
        &self.steps
    }

    pub(crate) fn has_failed(&self) -> bool {
        self.failed
    }

    pub(crate) fn mark_failed(&mut self, failed: bool) {
        self.failed = failed;
    }

    pub(crate) fn clear(&mut self) {
        *self = Self::default();
    }

    /// Savepoints that can still be returned to, newest first.
    pub(crate) fn savepoints(&self) -> impl Iterator<Item = &str> {
        self.savepoints.iter().rev().map(|savepoint| savepoint.name.as_str())
    }

    /// Uncommitted writes that a rollback discards; with a savepoint, only the later ones.
    pub(crate) fn discarded_by_rollback(&self, savepoint: Option<&str>) -> Vec<&TransactionStep> {
        let keeps = savepoint
            .and_then(|name| self.position(name))
            .map_or(0, |index| self.savepoints[index].keeps);
        self.steps
            .iter()
            .skip(keeps)
            .filter(|step| step.is_uncommitted_write())
            .collect()
    }

    pub(crate) fn uncommitted_writes(&self) -> usize {
        self.steps.iter().filter(|step| step.is_uncommitted_write()).count()
    }

    fn position(&self, name: &str) -> Option<usize> {
        self.savepoints
            .iter()
            .rposition(|savepoint| savepoint.name.eq_ignore_ascii_case(name))
    }

    /// Follows one executed statement. `open` says whether a transaction was open
    /// before it; the result says whether one is open after it.
    pub(crate) fn record(&mut self, sql: &str, outcome: StepOutcome, open: bool, driver: DriverType) -> bool {
        let succeeded = matches!(outcome, StepOutcome::Applied { .. });
        match transaction_control(sql) {
            Some(TransactionControl::Commit | TransactionControl::Rollback) if succeeded => {
                self.clear();
                return false;
            }
            Some(TransactionControl::Begin) if succeeded && !open => {
                self.clear();
                self.push(sql, outcome, driver);
                return true;
            }
            _ => {}
        }
        if !open {
            return false;
        }
        match savepoint_control(sql).filter(|_| succeeded) {
            Some(SavepointControl::Create(name)) => {
                self.push(sql, outcome, driver);
                self.savepoints.push(Savepoint {
                    name,
                    keeps: self.steps.len(),
                });
            }
            Some(SavepointControl::Release(name)) => {
                self.push(sql, outcome, driver);
                if let Some(index) = self.position(&name) {
                    self.savepoints.truncate(index);
                }
            }
            Some(SavepointControl::RollbackTo(name)) => {
                self.failed = false;
                if let Some(index) = self.position(&name) {
                    self.steps.truncate(self.savepoints[index].keeps);
                    self.savepoints.truncate(index + 1);
                }
            }
            None => self.push(sql, outcome, driver),
        }
        true
    }

    fn push(&mut self, sql: &str, outcome: StepOutcome, driver: DriverType) {
        let writes = transaction_control(sql).is_none()
            && savepoint_control(sql).is_none()
            && classify_script_safety_for_driver(sql, driver) != Some(StatementSafety::Read);
        self.steps.push(TransactionStep {
            number: self.steps.last().map_or(1, |step| step.number + 1),
            sql: sql.to_owned(),
            outcome,
            writes,
        });
    }
}

#[cfg(test)]
#[path = "../tests/recovery_ledger_tests.rs"]
mod tests;
