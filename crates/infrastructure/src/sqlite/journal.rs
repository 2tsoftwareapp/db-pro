use chrono::Utc;
use db_pro_core::domain::{
    change_journal::{ChangeJournalEntry, Operation, RowImage},
    connection::DriverType,
    error::DbError,
    query::QueryParam,
    sql_syntax::{tokenize_sql, SqlSyntaxDialect, SqlTokenKind},
};
use db_pro_core::ports::SqlDialect;
use rusqlite::{types::ValueRef, Connection};
use uuid::Uuid;

use super::{connector::SqliteDialect, query_mapper::to_rusqlite_params};
use crate::{error::from_rusqlite as db, meta::change_journal::JournalStore};

fn quote(name: &str) -> String {
    SqliteDialect.quote_identifier(name)
}

pub(crate) fn target(sql: &str, driver: DriverType) -> Option<(String, String)> {
    let tokens = tokenize_sql(sql, SqlSyntaxDialect::from_driver(driver));
    let mut words = tokens
        .iter()
        .filter(|t| !matches!(t.kind, SqlTokenKind::Whitespace | SqlTokenKind::Comment))
        .map(|t| &sql[t.range.0..t.range.1])
        .peekable();
    let verb = words.next()?.to_ascii_uppercase();
    if words.peek()?.eq_ignore_ascii_case("OR") {
        words.next();
        words.next()?;
    }
    match verb.as_str() {
        "DELETE" if words.next()?.eq_ignore_ascii_case("FROM") => {}
        "INSERT" if words.next()?.eq_ignore_ascii_case("INTO") => {}
        "DROP" if words.next()?.eq_ignore_ascii_case("TABLE") => {
            if words.peek()?.eq_ignore_ascii_case("IF") {
                words.next();
                words.next()?;
            }
        }
        "TRUNCATE" => {
            if words.peek()?.eq_ignore_ascii_case("TABLE") {
                words.next();
            }
        }
        "UPDATE" => {}
        _ => return None,
    }
    let mut name = words.next()?;
    if words.peek() == Some(&".") {
        if driver == DriverType::SQLite && !unquote(name).eq_ignore_ascii_case("main") {
            return None;
        }
        words.next();
        name = words.next()?;
    }
    Some((verb, unquote(name)))
}

fn unquote(name: &str) -> String {
    for (start, end) in [('"', '"'), ('`', '`'), ('[', ']'), ('\'', '\'')] {
        if let Some(value) = name.strip_prefix(start).and_then(|v| v.strip_suffix(end)) {
            return value.replace(&format!("{end}{end}"), &end.to_string());
        }
    }
    name.to_owned()
}

struct Layout {
    names: Vec<String>,
    pk: Vec<String>,
}

impl Layout {
    fn load(conn: &Connection, table: &str) -> Result<Self, DbError> {
        let mut stmt = conn
            .prepare("SELECT name,pk FROM pragma_table_xinfo(?1,'main') WHERE hidden=0 ORDER BY cid")
            .map_err(db)?;
        let mut rows = stmt.query([table]).map_err(db)?;
        let mut layout = Self {
            names: vec![],
            pk: vec![],
        };
        while let Some(row) = rows.next().map_err(db)? {
            let name: String = row.get(0).map_err(db)?;
            if row.get::<_, i64>(1).map_err(db)? > 0 {
                layout.pk.push(name.clone());
            }
            layout.names.push(name);
        }
        Ok(layout)
    }

    fn image(&self, row: &rusqlite::Row<'_>, offset: usize) -> Result<RowImage, DbError> {
        self.names
            .iter()
            .enumerate()
            .map(|(i, name)| {
                let value = match row.get_ref(i + offset).map_err(db)? {
                    ValueRef::Null => QueryParam::Null,
                    ValueRef::Integer(i) => QueryParam::Int64(i),
                    ValueRef::Real(f) if f.is_finite() => QueryParam::Float64(f),
                    ValueRef::Real(_) => return Err(DbError::Unsupported("Cannot journal a non-finite value".into())),
                    ValueRef::Blob(bytes) => QueryParam::Bytes(bytes.to_vec()),
                    ValueRef::Text(_) => QueryParam::Text(row.get(i + offset).map_err(db)?),
                };
                Ok((name.clone(), value))
            })
            .collect()
    }

    fn key(&self, row: &RowImage) -> Result<RowImage, DbError> {
        self.pk
            .iter()
            .map(|name| {
                let value = row
                    .get(name)
                    .filter(|v| !matches!(v, QueryParam::Null))
                    .ok_or_else(|| DbError::Conflict("Missing or NULL primary key".into()))?;
                Ok((name.clone(), value.clone()))
            })
            .collect()
    }

    fn current(&self, conn: &Connection, table: &str, key: &RowImage) -> Result<Option<RowImage>, DbError> {
        let columns = self.names.iter().map(|n| quote(n)).collect::<Vec<_>>().join(",");
        let predicate = key
            .keys()
            .map(|n| format!("{} = ?", quote(n)))
            .collect::<Vec<_>>()
            .join(" AND ");
        let sql = format!("SELECT {columns} FROM main.{} WHERE {predicate}", quote(table));
        let params = to_rusqlite_params(&key.values().cloned().collect::<Vec<_>>());
        let mut stmt = conn.prepare(&sql).map_err(db)?;
        let mut rows = stmt.query(rusqlite::params_from_iter(params.iter())).map_err(db)?;
        rows.next().map_err(db)?.map(|row| self.image(row, 0)).transpose()
    }
}

/// The temp trigger sees the engine's OLD and NEW values, including generated keys.
/// Typeless scratch columns preserve storage classes without JSON or text coercion.
struct Capture {
    layout: Layout,
    table: String,
    scratch: String,
    operation: Operation,
}

impl Capture {
    fn start(conn: &Connection, store: &JournalStore, sql: &str) -> Result<Option<Self>, DbError> {
        let Some((verb, table)) = target(sql, DriverType::SQLite) else {
            return Ok(None);
        };
        let operation = match verb.as_str() {
            "UPDATE" => Operation::Update,
            "DELETE" => Operation::Delete,
            "INSERT" => Operation::Insert,
            _ => return Ok(None),
        };
        if !store.policy.captures("main", &table) {
            return Ok(None);
        }
        let layout = Layout::load(conn, &table)?;
        if layout.pk.is_empty() || !store.policy.captures_columns(&layout.names) {
            return Ok(None);
        }
        let scratch = format!("dbpro_{}", Uuid::new_v4().simple());
        let sources: &[&str] = match operation {
            Operation::Update => &["OLD", "NEW"],
            Operation::Insert => &["NEW"],
            Operation::Delete => &["OLD"],
        };
        let mut values = Vec::new();
        for prefix in sources {
            values.extend(layout.names.iter().map(|n| format!("{prefix}.{}", quote(n))));
        }
        let columns = (0..values.len()).map(|i| format!("c{i}")).collect::<Vec<_>>().join(",");
        let trigger = format!(
            "CREATE TEMP TABLE {scratch} ({columns});
            CREATE TEMP TRIGGER {scratch}_trigger AFTER {verb} ON main.{}
            WHEN (SELECT count(*) FROM {scratch}) < {}
            BEGIN INSERT INTO {scratch} VALUES ({}); END;",
            quote(&table),
            store.policy.max_entries,
            values.join(",")
        );
        conn.execute_batch(&trigger).map_err(db)?;
        Ok(Some(Self {
            layout,
            table,
            scratch,
            operation,
        }))
    }

    fn finish(
        &self,
        conn: &Connection,
        store: &JournalStore,
        sql: &str,
        entries: &mut Vec<ChangeJournalEntry>,
    ) -> Result<(), DbError> {
        let scratch = &self.scratch;
        let transaction_id = entries.first().map_or_else(Uuid::new_v4, |e| e.transaction_id);
        {
            let mut stmt = conn
                .prepare(&format!("SELECT * FROM temp.{scratch} LIMIT ?"))
                .map_err(db)?;
            let mut rows = stmt.query([store.policy.max_entries]).map_err(db)?;
            while let Some(row) = rows.next().map_err(db)? {
                let first = self.layout.image(row, 0)?;
                let (before, after) = match self.operation {
                    Operation::Delete => (Some(first), None),
                    Operation::Insert => (None, Some(first)),
                    Operation::Update => (Some(first), Some(self.layout.image(row, self.layout.names.len())?)),
                };
                let image = after
                    .as_ref()
                    .or(before.as_ref())
                    .ok_or_else(|| DbError::Internal("Missing row image".into()))?;
                let key = self.layout.key(image)?;
                entries.push(ChangeJournalEntry {
                    id: Uuid::new_v4(),
                    connection_id: store.id,
                    schema: "main".into(),
                    table_name: self.table.clone(),
                    operation: self.operation,
                    primary_key_json: key,
                    before_image_json: before,
                    after_image_json: after,
                    executed_sql: sql.to_owned(),
                    timestamp_utc: Utc::now(),
                    transaction_id,
                    undone_at: None,
                });
            }
        }
        conn.execute_batch(&format!(
            "DROP TRIGGER temp.{scratch}_trigger; DROP TABLE temp.{scratch}"
        ))
        .map_err(db)
    }
}

pub(super) fn capture<T>(
    conn: &Connection,
    store: Option<&JournalStore>,
    sql: &str,
    entries: &mut Vec<ChangeJournalEntry>,
    run: impl FnOnce() -> Result<T, DbError>,
) -> Result<T, DbError> {
    let Some(store) = store else { return run() };
    let capture = Capture::start(conn, store, sql)?;
    let result = run()?;
    if let Some(capture) = capture {
        capture.finish(conn, store, sql, entries)?;
    }
    Ok(result)
}

pub(super) fn undo(conn: &Connection, store: &JournalStore, id: Uuid) -> Result<(), DbError> {
    let tx = rusqlite::Transaction::new_unchecked(conn, rusqlite::TransactionBehavior::Immediate).map_err(db)?;
    let entry = store.entry(id)?;
    let (sql, params) = entry.inverse(&SqliteDialect)?;
    let layout = Layout::load(&tx, &entry.table_name)?;
    let key = &entry.primary_key_json;
    if entry.schema != "main"
        || layout.pk.len() != key.len()
        || !layout.pk.iter().all(|name| key.contains_key(name))
        || layout.current(&tx, &entry.table_name, key)? != entry.after_image_json
    {
        return Err(DbError::Conflict(
            "Undo conflict: row or primary key changed since commit".into(),
        ));
    }
    let params = to_rusqlite_params(&params);
    let affected = tx
        .execute(&sql, rusqlite::params_from_iter(params.iter()))
        .map_err(db)?;
    let restored = match &entry.before_image_json {
        Some(row) => layout.key(row)?,
        None => key.clone(),
    };
    if affected != 1 || layout.current(&tx, &entry.table_name, &restored)? != entry.before_image_json {
        return Err(DbError::Conflict(
            "Undo conflict: original row could not be restored exactly".into(),
        ));
    }
    tx.commit().map_err(db)?;
    store
        .mark_undone(id)
        .map_err(|e| DbError::Internal(format!("Undo committed but metadata update failed: {e}")))
}
