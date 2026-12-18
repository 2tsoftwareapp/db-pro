//! Server transactions are owned by the provider. Journal writes use the local metadata DB.
use crate::{error::from_sqlx as db, meta::change_journal::JournalStore, mysql, postgres};
use db_pro_core::{
    application::{
        connection_service::connecting_id,
        sql_builder::{cell_to_param, qualify},
        table_data_service::{grid_target, GridTarget},
    },
    domain::{
        change_journal::{export, ChangeCommand, ChangeEvent, ChangeJournalEntry, JournalPolicy, Operation, RowImage},
        connection::{ConnectionConfig, DriverType},
        error::DbError,
        query::{ColumnMeta, QueryParam},
        safety::{classify_script_safety_for_driver, split_statements_for_driver, ProductionGuard, StatementSafety},
    },
    ports::{
        ParameterizedTransactionStatement, SqlDialect, TransactionFailure, TransactionFailureOutcome,
        TransactionFailurePhase,
    },
};
use sqlx::{Column, Row, TypeInfo};
use std::{
    path::Path,
    sync::{Arc, Mutex},
};
use uuid::Uuid;

#[derive(Clone, Default)]
pub(crate) struct ServerSession {
    store: Option<JournalStore>,
    guard: Option<Arc<Mutex<ProductionGuard>>>,
    readonly: bool,
    threshold: u32,
}

pub(crate) fn validation(error: DbError) -> TransactionFailure {
    TransactionFailure {
        phase: TransactionFailurePhase::Validation,
        statement_index: 0,
        outcome: TransactionFailureOutcome::NotStarted,
        results: vec![],
        error,
    }
}

impl ServerSession {
    pub fn new(config: &ConnectionConfig, path: Option<&Path>) -> Result<Self, DbError> {
        let policy = JournalPolicy::from_tags(&config.tags)?;
        let threshold = policy.row_threshold;
        let store = path.zip(connecting_id()).map(|(path, id)| JournalStore {
            path: path.to_owned(),
            id,
            policy,
        });
        Ok(Self {
            store,
            guard: config.is_production().then(Default::default),
            readonly: config.readonly,
            threshold,
        })
    }

    pub fn read(&self, driver: DriverType, sql: &str) -> Result<(), DbError> {
        if self.guard.is_none() {
            return Ok(());
        }
        if classify_script_safety_for_driver(sql, driver) == Some(StatementSafety::Read) && !sql.contains("/*!") {
            return Ok(());
        }
        self.writable()?;
        Err(DbError::Validation(
            "Production SQL writes require Preview write and confirmation".into(),
        ))
    }

    pub fn batch(&self, driver: DriverType, statements: &[String]) -> Result<(), DbError> {
        for sql in statements {
            self.read(driver, sql)?;
        }
        Ok(())
    }

    fn writable(&self) -> Result<(), DbError> {
        if self.readonly {
            return Err(DbError::QueryFailed("Connection is read-only".into()));
        }
        if let Some(guard) = &self.guard {
            guard.lock().unwrap_or_else(|e| e.into_inner()).require_unlocked()?;
        }
        Ok(())
    }

    pub fn grid(&self, statements: &[ParameterizedTransactionStatement]) -> Result<Option<GridJournal>, DbError> {
        if self.store.is_none() && self.guard.is_none() {
            return Ok(None);
        }
        let target = grid_target();
        if self.guard.is_some() {
            self.writable()?;
            if target.is_none() || statements.len() > self.threshold as usize {
                return Err(DbError::Validation(
                    "Production requires a bounded grid edit or a confirmed SQL preview".into(),
                ));
            }
        }
        let Some((target, store)) = target.zip(self.store.clone()) else {
            return Ok(None);
        };
        if !store.policy.captures(&target.schema, &target.table) {
            return Ok(None);
        }
        Ok(Some(GridJournal {
            target,
            store,
            entries: Vec::new(),
            transaction_id: Uuid::new_v4(),
        }))
    }

    pub async fn command(&self, tx: &mut ServerTx<'_>, cmd: ChangeCommand) -> Result<ChangeEvent, DbError> {
        let store = || {
            self.store
                .as_ref()
                .ok_or_else(|| DbError::Unsupported("Journal requires a saved connection".into()))
        };
        match cmd {
            ChangeCommand::List => Ok(ChangeEvent::Entries(store()?.entries(None)?)),
            ChangeCommand::Export(format) => Ok(ChangeEvent::Exported(export(&store()?.entries(None)?, format)?)),
            ChangeCommand::PreviewUndo(id) => {
                let (sql, _) = store()?.entry(id)?.inverse(tx.dialect())?;
                Ok(ChangeEvent::UndoPlan { id, sql })
            }
            ChangeCommand::Undo(id) => {
                self.writable()?;
                let entry = store()?.entry(id)?;
                tx.undo(&entry).await?;
                self.writable()?;
                Ok(ChangeEvent::Executed(1))
            }
            _ => self.production(tx, cmd).await,
        }
    }

    pub fn committed(&self, cmd: &ChangeCommand, result: ChangeEvent) -> Result<ChangeEvent, DbError> {
        if let (ChangeCommand::Undo(id), Some(store)) = (cmd, &self.store) {
            store
                .mark_undone(*id)
                .map_err(|e| DbError::Internal(format!("Undo committed but metadata update failed: {e}")))?;
            return Ok(ChangeEvent::Entries(store.entries(None)?));
        }
        Ok(result)
    }

    async fn production(&self, tx: &mut ServerTx<'_>, cmd: ChangeCommand) -> Result<ChangeEvent, DbError> {
        if self.readonly {
            return Err(DbError::QueryFailed("Connection is permanently read-only".into()));
        }
        let guard = self
            .guard
            .as_ref()
            .ok_or_else(|| DbError::Validation("Not a Production connection".into()))?;
        let lock = || guard.lock().unwrap_or_else(|e| e.into_inner());
        match cmd {
            ChangeCommand::Unlock => Ok(ChangeEvent::LockChanged(Some(lock().unlock_for_minutes(10)))),
            ChangeCommand::Lock => {
                lock().lock();
                Ok(ChangeEvent::LockChanged(None))
            }
            ChangeCommand::PreviewWrite(sql) => {
                self.writable()?;
                let (table, rows) = tx.preview(&sql).await?;
                lock().preview(sql, table, rows, self.threshold)
            }
            ChangeCommand::ConfirmWrite { preview, table } => {
                let (sql, expected) = lock().confirm(preview, &table)?;
                let (_, rows) = tx.preview(&sql).await?;
                if rows != expected {
                    return Err(DbError::Conflict("Row count changed. Preview again.".into()));
                }
                self.writable()?;
                Ok(ChangeEvent::Executed(rows))
            }
            _ => Err(DbError::Validation("Unknown production action".into())),
        }
    }
}

pub(crate) enum ServerTx<'a> {
    Pg(&'a mut sqlx::PgConnection),
    My(&'a mut sqlx::MySqlConnection),
}

fn validate_mysql_preview(sql: &str, verb: &str, table: &str) -> Result<(), DbError> {
    // Refuse multi-table statements and implicit-commit operations.
    let parts = sql.trim().trim_end_matches(';').split_whitespace().collect::<Vec<_>>();
    let index = if verb == "UPDATE" { 1 } else { 2 };
    if parts.get(index) != Some(&table)
        || (verb == "UPDATE" && !parts.get(2).is_some_and(|p| p.eq_ignore_ascii_case("set")))
        || (verb == "DELETE" && parts.get(3).is_some_and(|p| !p.eq_ignore_ascii_case("where")))
    {
        return Err(DbError::Unsupported(
            "MySQL preview requires one unqualified target table".into(),
        ));
    }

    Ok(())
}

impl ServerTx<'_> {
    fn dialect(&self) -> &dyn SqlDialect {
        match self {
            Self::Pg(_) => &postgres::connector::PostgresDialect,
            Self::My(_) => &mysql::connector::MySqlDialect,
        }
    }

    async fn preview(&mut self, sql: &str) -> Result<(String, u64), DbError> {
        let driver = match self {
            Self::Pg(_) => DriverType::Postgres,
            Self::My(_) => DriverType::Mysql,
        };
        let unsupported = || {
            DbError::Unsupported("Preview requires a single UPDATE, DELETE, or PostgreSQL DROP TABLE/TRUNCATE".into())
        };
        let (verb, table) = crate::sqlite::journal::target(sql, driver).ok_or_else(unsupported)?;
        if split_statements_for_driver(sql, driver).len() != 1 || sql.contains("/*!") {
            return Err(unsupported());
        }
        let rows = match verb.as_str() {
            "UPDATE" | "DELETE" => {
                if let Self::My(conn) = self {
                    validate_mysql_preview(sql, &verb, &table)?;
                    mysql::connector::validate_mysql_atomic_targets(conn, std::slice::from_ref(&table)).await?;
                }
                let rows = self.execute(sql, &[]).await?;
                if rows == 0 {
                    return Err(DbError::Conflict("No rows affected".into()));
                }
                rows
            }
            "DROP" | "TRUNCATE" => self.ddl_count(sql, &verb, &table).await?,
            _ => return Err(unsupported()),
        };
        Ok((table, rows))
    }

    async fn ddl_count(&mut self, sql: &str, verb: &str, table: &str) -> Result<u64, DbError> {
        let unsupported = || {
            DbError::Unsupported("Only single-table PostgreSQL DROP and TRUNCATE support transactional previews".into())
        };
        let Self::Pg(conn) = self else {
            return Err(unsupported());
        };
        let target = postgres::connector::PostgresDialect.quote_identifier(table);
        let normalized = sql.trim().trim_end_matches(';').trim().to_ascii_lowercase();
        let prefix = if verb == "DROP" { "drop table" } else { "truncate" };
        if ![
            format!("{prefix} {table}"),
            format!("{prefix} {target}"),
            format!("truncate table {table}"),
        ]
        .contains(&normalized)
        {
            return Err(unsupported());
        }
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "LOCK TABLE {target} IN ACCESS EXCLUSIVE MODE"
        )))
        .execute(&mut **conn)
        .await
        .map_err(db)?;
        let count: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT COUNT(*) FROM {target}")))
            .fetch_one(&mut **conn)
            .await
            .map_err(db)?;
        self.execute(sql, &[]).await?;
        Ok(count as u64)
    }

    async fn execute(&mut self, sql: &str, params: &[QueryParam]) -> Result<u64, DbError> {
        let sql = sqlx::AssertSqlSafe(sql.to_owned());
        match self {
            Self::Pg(conn) => {
                let mut args = sqlx::postgres::PgArguments::default();
                postgres::query_mapper::bind_params(params, &mut args)?;
                Ok(sqlx::query_with(sql, args)
                    .execute(&mut **conn)
                    .await
                    .map_err(db)?
                    .rows_affected())
            }
            Self::My(conn) => {
                let mut args = sqlx::mysql::MySqlArguments::default();
                mysql::query_mapper::bind_params(params, &mut args)?;
                Ok(sqlx::query_with(sql, args)
                    .execute(&mut **conn)
                    .await
                    .map_err(db)?
                    .rows_affected())
            }
        }
    }

    async fn image(&mut self, target: &str, key: &RowImage) -> Result<Option<RowImage>, DbError> {
        if key.is_empty() {
            return Err(DbError::Validation("Missing primary key".into()));
        }
        let predicate = key
            .keys()
            .enumerate()
            .map(|(i, k)| {
                format!(
                    "{} = {}",
                    self.dialect().quote_identifier(k),
                    self.dialect().placeholder(i + 1)
                )
            })
            .collect::<Vec<_>>()
            .join(" AND ");
        let sql = sqlx::AssertSqlSafe(format!("SELECT * FROM {target} WHERE {predicate} LIMIT 2 FOR UPDATE"));
        let params = key.values().cloned().collect::<Vec<_>>();
        let (columns, mut rows) = match self {
            Self::Pg(conn) => {
                let mut args = sqlx::postgres::PgArguments::default();
                postgres::query_mapper::bind_params(&params, &mut args)?;
                let rows = sqlx::query_with(sql, args).fetch_all(&mut **conn).await.map_err(db)?;
                let Some(first) = rows.first() else { return Ok(None) };
                let columns = first
                    .columns()
                    .iter()
                    .map(|c| ColumnMeta {
                        name: c.name().into(),
                        data_type: c.type_info().name().into(),
                        nullable: true,
                    })
                    .collect::<Vec<_>>();
                let values = rows
                    .iter()
                    .map(|row| postgres::query_mapper::map_row(row, &columns))
                    .collect::<Result<Vec<_>, _>>()?;
                (columns, values)
            }
            Self::My(conn) => {
                let mut args = sqlx::mysql::MySqlArguments::default();
                mysql::query_mapper::bind_params(&params, &mut args)?;
                let rows = sqlx::query_with(sql, args).fetch_all(&mut **conn).await.map_err(db)?;
                let result = mysql::query_mapper::MySqlQueryMapper::map_rows(rows)?;
                (result.columns, result.rows)
            }
        };
        if rows.len() > 1 {
            return Err(DbError::Conflict("Ambiguous row identity".into()));
        }
        Ok(rows.pop().map(|row| {
            columns
                .into_iter()
                .zip(row.0)
                .map(|(c, v)| (c.name, cell_to_param(&v)))
                .collect()
        }))
    }

    async fn insert(
        &mut self,
        schema: &str,
        table: &str,
        statement: &ParameterizedTransactionStatement,
        mut values: RowImage,
    ) -> Result<(u64, RowImage), DbError> {
        let mut key = RowImage::new();
        match self {
            Self::Pg(conn) => {
                let mut args = sqlx::postgres::PgArguments::default();
                postgres::query_mapper::bind_params(&statement.params, &mut args)?;
                let sql = sqlx::AssertSqlSafe(format!("{} RETURNING *", statement.sql));
                let Some(row) = sqlx::query_with(sql, args)
                    .fetch_optional(&mut **conn)
                    .await
                    .map_err(db)?
                else {
                    return Ok((0, key));
                };
                let columns = row
                    .columns()
                    .iter()
                    .map(|c| ColumnMeta {
                        name: c.name().into(),
                        data_type: c.type_info().name().into(),
                        nullable: true,
                    })
                    .collect::<Vec<_>>();
                let cells = postgres::query_mapper::map_row(&row, &columns)?;
                let keys:Vec<String>=sqlx::query_scalar("SELECT a.attname::text FROM pg_catalog.pg_index i JOIN pg_catalog.pg_attribute a ON a.attrelid=i.indrelid AND a.attnum=ANY(i.indkey) WHERE i.indisprimary AND i.indrelid=to_regclass($1)")
                    .bind(qualify(&postgres::connector::PostgresDialect,schema,table)).fetch_all(&mut **conn).await.map_err(db)?;
                for (column, value) in columns.iter().zip(cells.0) {
                    if keys.contains(&column.name) {
                        key.insert(column.name.clone(), cell_to_param(&value));
                    }
                }
            }
            Self::My(conn) => {
                let mut args = sqlx::mysql::MySqlArguments::default();
                mysql::query_mapper::bind_params(&statement.params, &mut args)?;
                let result = sqlx::query_with(sqlx::AssertSqlSafe(statement.sql.clone()), args)
                    .execute(&mut **conn)
                    .await
                    .map_err(db)?;
                if result.rows_affected() != 1 {
                    return Ok((result.rows_affected(), key));
                }
                let keys:Vec<(String,String)>=sqlx::query_as("SELECT COLUMN_NAME, EXTRA FROM information_schema.COLUMNS WHERE TABLE_SCHEMA=COALESCE(NULLIF(?,''),DATABASE()) AND TABLE_NAME=? AND COLUMN_KEY='PRI'")
                    .bind(schema).bind(table).fetch_all(&mut **conn).await.map_err(db)?;
                for (name, extra) in keys {
                    let value = if extra.contains("auto_increment") && result.last_insert_id() != 0 {
                        QueryParam::Int64(
                            result
                                .last_insert_id()
                                .try_into()
                                .map_err(|_| DbError::Unsupported("Unsigned key exceeds journal range".into()))?,
                        )
                    } else {
                        values
                            .remove(&name)
                            .ok_or_else(|| DbError::Unsupported("Cannot resolve generated primary key".into()))?
                    };
                    key.insert(name, value);
                }
            }
        }
        Ok((1, key))
    }

    async fn validate_engine(&mut self, schema: &str, table: &str) -> Result<(), DbError> {
        if let Self::My(conn) = self {
            if schema.contains('.') || table.contains('.') {
                return Err(DbError::Unsupported("Ambiguous MySQL target".into()));
            }
            let name = if schema.is_empty() {
                table.to_owned()
            } else {
                format!("{schema}.{table}")
            };
            mysql::connector::validate_mysql_atomic_targets(conn, &[name]).await?;
        }
        Ok(())
    }

    async fn undo(&mut self, entry: &ChangeJournalEntry) -> Result<(), DbError> {
        self.validate_engine(&entry.schema, &entry.table_name).await?;
        let target = qualify(self.dialect(), &entry.schema, &entry.table_name);
        let (sql, params) = entry.inverse(self.dialect())?;
        let key = &entry.primary_key_json;
        if self.image(&target, key).await? != entry.after_image_json {
            return Err(DbError::Conflict("Undo conflict: row changed since commit".into()));
        }
        if self.execute(&sql, &params).await? != 1 || self.image(&target, key).await? != entry.before_image_json {
            return Err(DbError::Conflict(
                "Undo conflict: could not restore original row".into(),
            ));
        }
        Ok(())
    }
}

pub(crate) struct GridJournal {
    target: Arc<GridTarget>,
    entries: Vec<ChangeJournalEntry>,
    transaction_id: Uuid,
    store: JournalStore,
}

impl GridJournal {
    pub async fn execute(
        &mut self,
        mut tx: ServerTx<'_>,
        index: usize,
        statement: &ParameterizedTransactionStatement,
    ) -> Result<u64, DbError> {
        let table = &self.target.table;
        let schema = &self.target.schema;
        let target = qualify(tx.dialect(), schema, table);
        if index == 0 {
            tx.validate_engine(schema, table).await?;
        }
        let (operation, mut key) = self
            .target
            .mutations
            .get(index)
            .cloned()
            .ok_or_else(|| DbError::Internal("Missing grid mutation identity".into()))?;
        let before = if operation == Operation::Insert {
            None
        } else {
            tx.image(&target, &key).await?
        };
        let count = if operation == Operation::Insert {
            let (count, insert_key) = tx.insert(schema, table, statement, key).await?;
            if insert_key.is_empty() {
                return Ok(count);
            }
            key = insert_key;
            count
        } else {
            tx.execute(&statement.sql, &statement.params).await?
        };
        if count != 1 {
            return Ok(count);
        }
        let after = if operation == Operation::Delete {
            None
        } else {
            tx.image(&target, &key).await?
        };
        if before.is_none() && operation != Operation::Insert || after.is_none() && operation != Operation::Delete {
            return Err(DbError::Conflict(
                "Journal could not resolve the affected primary key".into(),
            ));
        }
        if let Some(image) = before.as_ref().or(after.as_ref()) {
            if !self
                .store
                .policy
                .captures_columns(&image.keys().cloned().collect::<Vec<_>>())
            {
                return Ok(count);
            }
        }
        self.entries.push(ChangeJournalEntry {
            id: Uuid::new_v4(),
            connection_id: self.store.id,
            schema: schema.clone(),
            table_name: table.clone(),
            operation,
            primary_key_json: key,
            before_image_json: before,
            after_image_json: after,
            executed_sql: statement.sql.clone(),
            timestamp_utc: chrono::Utc::now(),
            transaction_id: self.transaction_id,
            undone_at: None,
        });
        Ok(count)
    }

    pub async fn persist(self) -> Result<(), DbError> {
        tokio::task::spawn_blocking(move || self.store.append(&self.entries))
            .await
            .map_err(|e| DbError::Internal(e.to_string()))?
            .map_err(|e| DbError::Internal(format!("Database committed but journal persistence failed: {e}")))
    }
}
