use super::*;
use crate::{
    error::from_rusqlite as db,
    meta::change_journal::JournalStore,
    sqlite::{connector::SqliteDialect, journal},
};
use db_pro_core::application::connection_service::connecting_id;
use db_pro_core::domain::{
    change_journal::{export, ChangeCommand, ChangeEvent, ChangeJournalEntry, JournalPolicy},
    connection::{ConnectionConfig, DriverType},
    safety::{classify_statement_safety_for_driver, split_statements_for_driver, ProductionGuard, StatementSafety},
};
use std::cell::RefCell;
use std::path::Path;

#[derive(Default)]
pub(crate) struct Session {
    store: Option<JournalStore>,
    production: Option<RefCell<ProductionGuard>>,
    readonly: bool,
    threshold: u32,
}

impl Session {
    pub(crate) fn new(config: &ConnectionConfig, path: Option<&Path>) -> Result<Self, DbError> {
        let policy = JournalPolicy::from_tags(&config.tags)?;
        let threshold = policy.row_threshold;
        let store = path.zip(connecting_id()).map(|(path, id)| JournalStore {
            path: path.to_owned(),
            id,
            policy,
        });
        Ok(Self {
            store,
            production: config.is_production().then(RefCell::default),
            readonly: config.readonly,
            threshold,
        })
    }

    fn writable(&self) -> Result<(), DbError> {
        if self.readonly {
            return Err(DbError::QueryFailed("Connection is read-only".into()));
        }
        if let Some(guard) = &self.production {
            guard.borrow().require_unlocked()?;
        }
        Ok(())
    }

    fn check(&self, sql: &str) -> Result<(), DbError> {
        if let Some(guard) = &self.production {
            guard.borrow().check(DriverType::SQLite, sql)?;
            if classify_statement_safety_for_driver(sql, DriverType::SQLite) != Some(StatementSafety::Read) {
                self.writable()?;
                if journal::target(sql, DriverType::SQLite).is_none() {
                    return Err(DbError::Unsupported(
                        "Production requires a single, identifiable table write".into(),
                    ));
                }
            }
        }
        Ok(())
    }

    fn check_count(&self, rows: u64) -> Result<(), DbError> {
        if self.production.is_some() && rows > u64::from(self.threshold) {
            return Err(DbError::Validation(format!(
                "Production write affects {rows} rows. Preview and type the table name to confirm."
            )));
        }
        Ok(())
    }

    pub(super) fn check_batch(&self, count: usize) -> Result<(), DbError> {
        self.check_count(count as u64)
    }

    pub(super) fn save(&self, entries: &[ChangeJournalEntry]) -> Result<(), DbError> {
        if let Some(store) = &self.store {
            store
                .append(entries)
                .map_err(|e| DbError::Internal(format!("Database committed but journal persistence failed: {e}")))?;
        }
        Ok(())
    }

    pub(super) fn observe<T>(
        &self,
        conn: &rusqlite::Connection,
        sql: &str,
        entries: &mut Vec<ChangeJournalEntry>,
        run: impl FnOnce() -> Result<T, DbError>,
    ) -> Result<T, DbError> {
        self.check(sql)?;
        let result = journal::capture(conn, self.store.as_ref(), sql, entries, run)?;
        if self.production.is_some() && journal::target(sql, DriverType::SQLite).is_some() {
            self.check_count(conn.changes())?;
        }
        Ok(result)
    }
}

impl SqliteActor {
    pub(super) fn single<T>(&self, sql: &str, run: impl FnOnce() -> Result<T, DbError>) -> Result<T, DbError> {
        let session = &self.session;
        if session.store.is_none() && session.production.is_none() {
            return run();
        }
        session.check(sql)?;
        if !self.conn.is_autocommit() || journal::target(sql, DriverType::SQLite).is_none() {
            return run();
        }
        let tx = self.conn.unchecked_transaction().map_err(db)?;
        let mut entries = vec![];
        let result = session.observe(&tx, sql, &mut entries, run)?;
        tx.commit().map_err(db)?;
        session.save(&entries)?;
        Ok(result)
    }

    pub(super) fn change(&self, cmd: ChangeCommand) -> Result<ChangeEvent, DbError> {
        if matches!(
            cmd,
            ChangeCommand::Unlock
                | ChangeCommand::Lock
                | ChangeCommand::PreviewWrite(_)
                | ChangeCommand::ConfirmWrite { .. }
        ) {
            return self.production_action(cmd);
        }
        let session = &self.session;
        let store = session
            .store
            .as_ref()
            .ok_or_else(|| DbError::Unsupported("Journal requires a saved connection".into()))?;
        match cmd {
            ChangeCommand::List => Ok(ChangeEvent::Entries(store.entries(None)?)),
            ChangeCommand::Export(format) => Ok(ChangeEvent::Exported(export(&store.entries(None)?, format)?)),
            ChangeCommand::PreviewUndo(id) => {
                let (sql, _) = store.entry(id)?.inverse(&SqliteDialect)?;
                Ok(ChangeEvent::UndoPlan { id, sql })
            }
            ChangeCommand::Undo(id) => {
                session.writable()?;
                journal::undo(&self.conn, store, id)?;
                Ok(ChangeEvent::Entries(store.entries(None)?))
            }
            _ => Err(DbError::Validation("Unknown journal command".into())),
        }
    }

    fn confirm_write(
        &self,
        guard: &RefCell<ProductionGuard>,
        preview: uuid::Uuid,
        table: &str,
    ) -> Result<ChangeEvent, DbError> {
        let (sql, expected) = guard.borrow_mut().confirm(preview, table)?;
        let (verb, target) =
            journal::target(&sql, DriverType::SQLite).ok_or_else(|| DbError::Validation("Invalid preview".into()))?;
        let tx = self.conn.unchecked_transaction().map_err(db)?;
        let mut entries = vec![];
        let rows = journal::capture(&tx, self.session.store.as_ref(), &sql, &mut entries, || {
            execute_guarded(&tx, &sql, &verb, &target)
        })?;
        if rows != expected {
            return Err(DbError::Conflict("Row count changed. Preview again.".into()));
        }
        guard.borrow().require_unlocked()?;
        tx.commit().map_err(db)?;
        self.session.save(&entries)?;
        Ok(ChangeEvent::Executed(rows))
    }

    fn production_action(&self, cmd: ChangeCommand) -> Result<ChangeEvent, DbError> {
        if self.session.readonly {
            return Err(DbError::QueryFailed("Connection is permanently read-only".into()));
        }
        let guard = self
            .session
            .production
            .as_ref()
            .ok_or_else(|| DbError::Validation("Not a Production connection".into()))?;
        match cmd {
            ChangeCommand::Unlock => Ok(ChangeEvent::LockChanged(Some(
                guard.borrow_mut().unlock_for_minutes(10),
            ))),
            ChangeCommand::Lock => {
                guard.borrow_mut().lock();
                Ok(ChangeEvent::LockChanged(None))
            }
            ChangeCommand::PreviewWrite(sql) => {
                guard.borrow().require_unlocked()?;
                let statements = split_statements_for_driver(&sql, DriverType::SQLite);
                if statements.len() != 1 {
                    return Err(DbError::Validation("Preview one write at a time".into()));
                }
                let (verb, table) = journal::target(&sql, DriverType::SQLite).ok_or_else(|| {
                    DbError::Unsupported("Preview requires INSERT, UPDATE, DELETE or DROP TABLE".into())
                })?;
                let tx = self.conn.unchecked_transaction().map_err(db)?;
                let rows = execute_guarded(&tx, &sql, &verb, &table)?;
                tx.rollback().map_err(db)?;
                guard.borrow_mut().preview(sql, table, rows, self.session.threshold)
            }
            ChangeCommand::ConfirmWrite { preview, table } => self.confirm_write(guard, preview, &table),
            _ => Err(DbError::Validation("Unknown production action".into())),
        }
    }
}

fn execute_guarded(conn: &rusqlite::Connection, sql: &str, verb: &str, table: &str) -> Result<u64, DbError> {
    if verb == "DROP" {
        use db_pro_core::ports::SqlDialect;
        let count: i64 = conn
            .query_row(
                &format!("SELECT COUNT(*) FROM main.{}", SqliteDialect.quote_identifier(table)),
                [],
                |row| row.get(0),
            )
            .map_err(db)?;
        conn.execute(sql, []).map_err(db)?;
        return Ok(count as u64);
    }
    let affected = conn.execute(sql, []).map_err(db)?;
    if affected == 0 {
        return Err(DbError::Conflict("No rows affected".into()));
    }
    Ok(affected as u64)
}
