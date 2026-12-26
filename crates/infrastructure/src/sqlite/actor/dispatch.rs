use super::*;
use db_pro_core::domain::transaction_control::SessionTransaction;

impl SqliteActor {
    // Keep command routing separate from the SQLite actor loop and its connection state.
    pub(super) fn dispatch_operation(
        &mut self,
        command: SqliteCommand,
        revocation: Option<ExecutionRevocation>,
    ) -> bool {
        let progress_active = match set_revocation_progress_handler(&mut self.conn, revocation.as_ref()) {
            Ok(active) => active,
            Err(error) => {
                command.respond_error(error);
                return true;
            }
        };
        self.dispatch_operation_inner(command, revocation.as_ref());
        if progress_active {
            if let Err(error) = clear_revocation_progress_handler(&mut self.conn) {
                tracing::error!(%error, "failed to clear SQLite revocation progress handler; stopping actor");
                return false;
            }
        }
        true
    }

    // Handler panics are converted to errors so a bad command does not strand later responders.
    fn dispatch_operation_inner(&self, command: SqliteCommand, revocation: Option<&ExecutionRevocation>) {
        match command {
            SqliteCommand::Change { command, responder } => {
                let _ = responder.send(dispatch_guarded(self, |actor| actor.change(command)));
            }
            SqliteCommand::Execute {
                sql,
                params,
                max_rows,
                responder,
            } => {
                let result = dispatch_guarded(self, |actor| {
                    actor.single(&sql, || actor.handle_execute(&sql, &params, max_rows))
                });
                let _ = responder.send(map_revoked_sqlite_error(result, revocation));
            }
            SqliteCommand::Stream {
                sql,
                params,
                sink,
                delivered,
                responder,
            } => {
                let result = dispatch_guarded(self, |actor| {
                    actor.single(&sql, || actor.handle_stream(&sql, &params, &sink, &delivered))
                });
                let _ = responder.send(map_revoked_sqlite_error(result, revocation));
            }
            SqliteCommand::Explain { sql, params, responder } => {
                let result = dispatch_guarded(self, |actor| actor.handle_explain(&sql, &params));
                let _ = responder.send(map_revoked_sqlite_error(result, revocation));
            }
            SqliteCommand::ExecuteStatementParam { sql, params, responder } => {
                let result = dispatch_guarded(self, |actor| {
                    actor.single(&sql, || actor.handle_execute_statement_param(&sql, &params))
                });
                let _ = responder.send(map_revoked_sqlite_error(result, revocation));
            }
            SqliteCommand::ExtractSubset { request, responder } => {
                let _ = responder.send(dispatch_guarded(self, |actor| {
                    super::super::subset_clone::extract(&actor.conn, *request)
                }));
            }
            SqliteCommand::Introspect { responder } => {
                let _ = responder.send(dispatch_guarded(self, Self::handle_introspect));
            }
            SqliteCommand::SessionTransaction { responder } => {
                let _ = responder.send(Ok(self.session_transaction_state()));
            }
            SqliteCommand::RawQuery { sql, params, responder } => {
                let _ = responder.send(dispatch_guarded(self, |actor| actor.handle_raw_query(&sql, &params)));
            }
            SqliteCommand::ExecuteStatement { sql, responder } => {
                let _ = responder.send(dispatch_guarded(self, |actor| actor.handle_execute_statement(&sql)));
            }
            SqliteCommand::ExecuteBatch { statements, responder } => {
                let _ = responder.send(dispatch_guarded(self, |actor| actor.handle_execute_batch(&statements)));
            }
            #[cfg(test)]
            command @ (SqliteCommand::Poison { .. } | SqliteCommand::BlockingGate { .. }) => {
                self.dispatch_test_operation(command);
            }
            SqliteCommand::Interrupt { .. }
            | SqliteCommand::ExecuteTransaction { .. }
            | SqliteCommand::ExecuteParameterizedTransaction { .. }
            | SqliteCommand::Shutdown => unreachable!("control and transaction commands are dispatched separately"),
        }
    }

    fn session_transaction_state(&self) -> SessionTransaction {
        if self.conn.is_autocommit() {
            SessionTransaction::NotOpen
        } else {
            SessionTransaction::Open
        }
    }

    #[cfg(test)]
    fn dispatch_test_operation(&self, command: SqliteCommand) {
        match command {
            SqliteCommand::Poison { responder } => {
                let _ = responder.send(dispatch_guarded(self, |_| {
                    panic!("poison command injected for panic-guard test")
                }));
            }
            SqliteCommand::BlockingGate {
                entered,
                release,
                responder,
            } => {
                let _ = responder.send(dispatch_guarded(self, move |_| {
                    let _ = entered.send(());
                    let _ = release.recv();
                    Ok(())
                }));
            }
            _ => unreachable!("only test commands are dispatched here"),
        }
    }
}
