//! A separate metadata connection keeps user SQL isolated from meta.db.
use crate::error::from_rusqlite as db;
use chrono::Utc;
use db_pro_core::domain::{
    change_journal::{ChangeJournalEntry, JournalPolicy},
    connection::ConnectionId,
    error::DbError,
};
use rusqlite::{params, Connection, OpenFlags};
use std::path::PathBuf;
use uuid::Uuid;

#[derive(Clone)]
pub(crate) struct JournalStore {
    pub path: PathBuf,
    pub id: ConnectionId,
    pub policy: JournalPolicy,
}

impl JournalStore {
    fn open(&self) -> Result<Connection, DbError> {
        Connection::open_with_flags(&self.path, OpenFlags::SQLITE_OPEN_READ_WRITE).map_err(db)
    }

    fn prune(&self, conn: &Connection) -> Result<(), DbError> {
        let cutoff = Utc::now().timestamp() - i64::from(self.policy.max_days) * 86400;
        conn.execute("DELETE FROM change_journal WHERE connection_id=?1 AND
            (timestamp_utc < ?2 OR rowid IN (SELECT rowid FROM change_journal WHERE connection_id=?1 ORDER BY rowid DESC LIMIT -1 OFFSET ?3))",
            params![self.id.to_string(),cutoff,self.policy.max_entries]).map_err(db)?;
        Ok(())
    }

    pub fn append(&self, entries: &[ChangeJournalEntry]) -> Result<(), DbError> {
        if entries.is_empty() {
            return Ok(());
        }
        let mut conn = self.open()?;
        let tx = conn.transaction().map_err(db)?;
        for entry in entries {
            let data = serde_json::to_string(entry).map_err(|e| DbError::Internal(e.to_string()))?;
            tx.execute("INSERT INTO change_journal(id,connection_id,table_name,timestamp_utc,transaction_id,entry_json) VALUES (?1,?2,?3,?4,?5,?6)",
                params![entry.id.to_string(),self.id.to_string(),entry.table_name,entry.timestamp_utc.timestamp(),entry.transaction_id.to_string(),data]).map_err(db)?;
        }
        self.prune(&tx)?;
        tx.commit().map_err(db)
    }

    pub fn entries(&self, id: Option<Uuid>) -> Result<Vec<ChangeJournalEntry>, DbError> {
        let conn = self.open()?;
        self.prune(&conn)?;
        let mut stmt = conn.prepare("SELECT id,entry_json,undone_at FROM change_journal WHERE connection_id=?1 AND (?2 IS NULL OR id=?2) ORDER BY rowid DESC").map_err(db)?;
        let mut rows = stmt
            .query(params![self.id.to_string(), id.map(|v| v.to_string())])
            .map_err(db)?;
        let mut entries = Vec::new();
        while let Some(row) = rows.next().map_err(db)? {
            let entry = self.decode(row)?;
            if self.visible(&entry) {
                entries.push(entry);
            }
        }
        Ok(entries)
    }

    fn visible(&self, entry: &ChangeJournalEntry) -> bool {
        self.policy.captures(&entry.schema, &entry.table_name)
            && entry
                .before_image_json
                .as_ref()
                .or(entry.after_image_json.as_ref())
                .is_some_and(|row| self.policy.captures_columns(&row.keys().cloned().collect::<Vec<_>>()))
    }

    fn decode(&self, row: &rusqlite::Row<'_>) -> Result<ChangeJournalEntry, DbError> {
        let json: String = row.get(1).map_err(db)?;
        let mut entry: ChangeJournalEntry =
            serde_json::from_str(&json).map_err(|e| DbError::Internal(e.to_string()))?;
        if entry.connection_id != self.id || entry.id.to_string() != row.get::<_, String>(0).map_err(db)? {
            return Err(DbError::Conflict("Journal identity mismatch".into()));
        }
        if let Some(time) = row.get::<_, Option<String>>(2).map_err(db)? {
            entry.undone_at = Some(
                time.parse()
                    .map_err(|_| DbError::Internal("Invalid undo timestamp".into()))?,
            );
        }
        Ok(entry)
    }

    pub fn entry(&self, id: Uuid) -> Result<ChangeJournalEntry, DbError> {
        self.entries(Some(id))?
            .pop()
            .ok_or_else(|| DbError::NotFound("Change expired or unavailable".into()))
    }

    pub fn mark_undone(&self, id: Uuid) -> Result<(), DbError> {
        let changed = self
            .open()?
            .execute(
                "UPDATE change_journal SET undone_at=?1 WHERE id=?2 AND connection_id=?3 AND undone_at IS NULL",
                params![Utc::now().to_rfc3339(), id.to_string(), self.id.to_string()],
            )
            .map_err(db)?;
        if changed != 1 {
            return Err(DbError::Conflict("Change expired or already undone".into()));
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "tests/change_journal_tests.rs"]
mod tests;
