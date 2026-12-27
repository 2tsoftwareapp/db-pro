//! Backups of `meta.db` taken before a schema migration, and the way back to one.
//!
//! `meta.db` holds the saved connections, history and journal, so a damaged file has to be
//! reported and restored, never replaced by an empty one.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use db_pro_core::domain::error::DbError;
use rusqlite::{Connection, ErrorCode, OpenFlags};

const BACKUP_DIR: &str = "backups";
const BACKUPS_KEPT: usize = 5;

/// Why `meta.db` cannot be used, or `None` when it is sound or does not exist yet. A locked or
/// unreadable file is an error: it says nothing about damage.
pub fn damage(meta_path: &Path) -> Result<Option<String>, DbError> {
    let length = match fs::metadata(meta_path) {
        Ok(metadata) => metadata.len(),
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(io_error("read", meta_path, &error)),
    };
    // SQLite reads an empty file as an empty database, which would hide a truncation.
    if length == 0 && latest_backup(meta_path)?.is_some() {
        return Ok(Some("the file is empty".to_owned()));
    }
    let check = || -> rusqlite::Result<String> {
        let connection = Connection::open_with_flags(meta_path, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        connection.query_row("PRAGMA quick_check(1)", [], |row| row.get(0))
    };
    match check() {
        Ok(result) if result == "ok" => Ok(None),
        Ok(result) => Ok(Some(result)),
        Err(rusqlite::Error::SqliteFailure(failure, message))
            if matches!(failure.code, ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase) =>
        {
            Ok(Some(message.unwrap_or_else(|| failure.to_string())))
        }
        Err(error) => Err(crate::error::from_rusqlite(error)),
    }
}

/// Copies `meta.db` into `backups/` when its schema is older than `target_version`, and keeps
/// the newest [`BACKUPS_KEPT`] copies. A new database has nothing to keep.
pub(crate) fn backup_before_migration(meta_path: &Path, target_version: u32) -> Result<Option<PathBuf>, DbError> {
    if !meta_path.exists() {
        return Ok(None);
    }
    let connection = Connection::open_with_flags(meta_path, OpenFlags::SQLITE_OPEN_READ_WRITE)
        .map_err(crate::error::from_rusqlite)?;
    let version: u32 = connection
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'schema_version'",
            [],
            |row| row.get::<_, u32>(0),
        )
        .and_then(|tables| match tables {
            0 => Ok(0),
            _ => connection.query_row("SELECT COALESCE(MAX(version), 0) FROM schema_version", [], |row| {
                row.get(0)
            }),
        })
        .map_err(crate::error::from_rusqlite)?;
    if version == 0 || version >= target_version {
        return Ok(None);
    }

    let directory = backup_dir(meta_path);
    fs::create_dir_all(&directory).map_err(|error| io_error("create", &directory, &error))?;
    let stamp = chrono::Utc::now().format("%Y%m%dT%H%M%S%3fZ");
    let backup = directory.join(format!("meta-{stamp}-v{version}.db"));
    // Written under another name first, so that a half-written copy is never offered for restore.
    let partial = backup.with_extension("partial");
    // `VACUUM INTO` includes what is still in the write-ahead log.
    connection
        .execute("VACUUM INTO ?1", [partial.to_string_lossy()])
        .map_err(crate::error::from_rusqlite)?;
    fs::rename(&partial, &backup).map_err(|error| io_error("write", &backup, &error))?;

    let backups = backups(meta_path)?;
    for old in backups.iter().rev().skip(BACKUPS_KEPT) {
        if let Err(error) = fs::remove_file(old) {
            tracing::warn!(%error, "an old meta.db backup could not be removed");
        }
    }
    Ok(Some(backup))
}

pub fn latest_backup(meta_path: &Path) -> Result<Option<PathBuf>, DbError> {
    Ok(backups(meta_path)?.pop())
}

/// Puts `backup` in place of `meta.db`. The damaged file and its journals are kept; the
/// returned path is where the database went.
///
/// `meta.db` exists at every step: a missing one would be replaced by an empty database at the
/// next start.
pub fn restore(meta_path: &Path, backup: &Path) -> Result<PathBuf, DbError> {
    let staged = meta_path.with_extension("restoring");
    fs::copy(backup, &staged).map_err(|error| io_error("copy", backup, &error))?;
    let stamp = chrono::Utc::now().format("%Y%m%dT%H%M%S%3fZ");
    let aside = sibling(meta_path, &format!(".damaged-{stamp}"));
    fs::copy(meta_path, &aside).map_err(|error| io_error("copy", meta_path, &error))?;
    // A journal left beside the restored file would be replayed into it.
    for suffix in ["-wal", "-shm", "-journal"] {
        let from = sibling(meta_path, suffix);
        match fs::rename(&from, sibling(&aside, suffix)) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(io_error("rename", &from, &error)),
        }
    }
    // Replaces the damaged file in one step.
    fs::rename(&staged, meta_path).map_err(|error| io_error("restore", meta_path, &error))?;
    Ok(aside)
}

/// Oldest first: the file names start with the time of the backup.
fn backups(meta_path: &Path) -> Result<Vec<PathBuf>, DbError> {
    let directory = backup_dir(meta_path);
    let entries = match fs::read_dir(&directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(io_error("read", &directory, &error)),
    };
    let mut found = Vec::new();
    for entry in entries {
        let path = entry.map_err(|error| io_error("read", &directory, &error))?.path();
        let name = path.file_name().map(|name| name.to_string_lossy().into_owned());
        if name.is_some_and(|name| name.starts_with("meta-") && name.ends_with(".db")) {
            found.push(path);
        }
    }
    found.sort();
    Ok(found)
}

fn backup_dir(meta_path: &Path) -> PathBuf {
    meta_path.parent().unwrap_or(Path::new(".")).join(BACKUP_DIR)
}

/// `meta.db` + `-wal` -> `meta.db-wal`.
fn sibling(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

fn io_error(action: &str, path: &Path, error: &io::Error) -> DbError {
    DbError::Internal(format!("could not {action} {}: {error}", path.display()))
}

#[cfg(test)]
#[path = "tests/recovery_tests.rs"]
mod tests;
