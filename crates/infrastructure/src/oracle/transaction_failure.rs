use super::connector::OracleConnector;
use super::schema_session::OracleSessionConnection;
use db_pro_core::domain::connection::ConnectionHandle;
use db_pro_core::domain::error::DbError;
use db_pro_core::ports::{
    TransactionFailure, TransactionFailureOutcome, TransactionFailurePhase, TransactionStatementResult,
};
use std::time::Duration;

pub(super) struct FailureContext<'a> {
    connector: &'a OracleConnector,
    handle: &'a ConnectionHandle,
    session: &'a mut OracleSessionConnection,
    timeout: Duration,
}

impl<'a> FailureContext<'a> {
    pub(super) fn new(
        connector: &'a OracleConnector,
        handle: &'a ConnectionHandle,
        session: &'a mut OracleSessionConnection,
        timeout: Duration,
    ) -> Self {
        Self {
            connector,
            handle,
            session,
            timeout,
        }
    }

    pub(super) async fn rollback(
        &mut self,
        phase: TransactionFailurePhase,
        statement_index: usize,
        results: Vec<TransactionStatementResult>,
        error: DbError,
    ) -> TransactionFailure {
        match tokio::time::timeout(self.timeout, self.session.connection.rollback()).await {
            Ok(Ok(())) => failure(
                phase,
                statement_index,
                TransactionFailureOutcome::RolledBack,
                results,
                error,
            ),
            _ => self.unknown(phase, statement_index, results, error).await,
        }
    }

    pub(super) async fn unknown(
        &mut self,
        phase: TransactionFailurePhase,
        statement_index: usize,
        results: Vec<TransactionStatementResult>,
        error: DbError,
    ) -> TransactionFailure {
        self.connector
            .discard_and_close(self.handle, self.session, self.timeout)
            .await;
        failure(
            phase,
            statement_index,
            TransactionFailureOutcome::Unknown,
            results,
            error,
        )
    }
}

pub(super) fn failure(
    phase: TransactionFailurePhase,
    statement_index: usize,
    outcome: TransactionFailureOutcome,
    results: Vec<TransactionStatementResult>,
    error: DbError,
) -> TransactionFailure {
    TransactionFailure {
        phase,
        statement_index,
        outcome,
        results,
        error,
    }
}
