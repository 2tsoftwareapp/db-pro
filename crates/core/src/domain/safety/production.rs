use super::{classify_statement_safety_for_driver, split_statements_for_driver, StatementSafety};
use crate::domain::{change_journal::ChangeEvent, connection::DriverType, error::DbError};
use chrono::{DateTime, Duration, Utc};
use uuid::Uuid;

#[derive(Default)]
pub struct ProductionGuard {
    unlocked_until: Option<DateTime<Utc>>,
    pending: Option<Preview>,
}

struct Preview {
    id: Uuid,
    sql: String,
    table: String,
    rows: u64,
    require_name: bool,
}

impl ProductionGuard {
    pub fn unlock_for_minutes(&mut self, minutes: u32) -> DateTime<Utc> {
        let until = Utc::now() + Duration::minutes(i64::from(minutes.min(10)));
        self.unlocked_until = Some(until);
        self.pending = None;
        until
    }

    pub fn lock(&mut self) {
        *self = Self::default();
    }

    pub fn unlocked_at(&self, now: DateTime<Utc>) -> bool {
        self.unlocked_until.is_some_and(|expiry| now < expiry)
    }

    pub fn require_unlocked(&self) -> Result<(), DbError> {
        if !self.unlocked_at(Utc::now()) {
            return Err(DbError::QueryFailed(
                "Production is read-only. Unlock for 10 minutes before writing.".into(),
            ));
        }
        Ok(())
    }

    pub fn check(&self, driver: DriverType, sql: &str) -> Result<(), DbError> {
        let statements = split_statements_for_driver(sql, driver);
        for stmt in &statements {
            let safety = classify_statement_safety_for_driver(stmt, driver);
            if safety == Some(StatementSafety::Read) {
                continue;
            }
            self.require_unlocked()?;
            let verb = super::effective_statement_keyword(stmt, driver);
            let unguarded = match verb.as_deref() {
                Some("DROP" | "TRUNCATE") => true,
                Some("UPDATE" | "DELETE") => super::statement_lacks_effective_where(stmt, driver),
                _ => false,
            };
            if statements.len() != 1 || unguarded || matches!(safety, None | Some(StatementSafety::Destructive)) {
                return Err(DbError::Validation(
                    "Production requires a single statement. Preview the write and confirm it separately.".into(),
                ));
            }
        }
        Ok(())
    }

    pub fn preview(&mut self, sql: String, table: String, rows: u64, threshold: u32) -> Result<ChangeEvent, DbError> {
        self.require_unlocked()?;
        let id = Uuid::new_v4();
        let require_name = rows > u64::from(threshold);
        if table.is_empty() {
            return Err(DbError::Validation("Cannot identify target table".into()));
        }
        self.pending = Some(Preview {
            id,
            sql,
            table: table.clone(),
            rows,
            require_name,
        });
        Ok(ChangeEvent::WritePreview {
            preview: id,
            rows,
            table,
            require_name,
        })
    }

    pub fn confirm(&mut self, id: Uuid, name: &str) -> Result<(String, u64), DbError> {
        self.require_unlocked()?;
        let preview = self
            .pending
            .take()
            .filter(|p| p.id == id)
            .ok_or_else(|| DbError::Conflict("Preview expired. Preview the statement again.".into()))?;
        if preview.require_name && preview.table != name {
            return Err(DbError::Validation(
                "Type the exact table name to confirm this write.".into(),
            ));
        }
        Ok((preview.sql, preview.rows))
    }
}

#[cfg(test)]
#[path = "tests/production_tests.rs"]
mod tests;
