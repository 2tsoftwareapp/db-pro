use std::collections::BTreeSet;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};

use db_pro_core::application::result_export::{format_cell_sql_literal, ExportCell};
use db_pro_core::application::subset_clone_service::{cell_text, CloneTable, MaskedSubset};
use db_pro_core::domain::connection::DriverType;
use db_pro_core::domain::error::DbError;
use db_pro_core::domain::query::CellValue;
use db_pro_core::domain::subset_clone::{CloneReport, SubsetTarget};
use db_pro_core::domain::synthetic_data::quote_ident;
use rusqlite::{types::Value, Connection, OpenFlags, Transaction};

use crate::error::from_rusqlite;

fn io_error(error: io::Error) -> DbError {
    DbError::Io(error.to_string())
}

/// Publish only a verified file. A same-directory hard link atomically refuses existing destinations.
pub fn write_subset(subset: MaskedSubset, target: SubsetTarget) -> Result<CloneReport, DbError> {
    let path = match &target {
        SubsetTarget::Sqlite(path) | SubsetTarget::SqlDump(path) => path,
    };
    let staging = path.with_file_name(format!(".dbpro-{}.tmp", uuid::Uuid::new_v4()));
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let file = options.open(&staging).map_err(io_error)?;
    let outcome = (|| {
        match target {
            SubsetTarget::Sqlite(_) => {
                drop(file);
                let db =
                    Connection::open_with_flags(&staging, OpenFlags::SQLITE_OPEN_READ_WRITE).map_err(from_rusqlite)?;
                materialize(&subset, db, None)?;
            }
            SubsetTarget::SqlDump(_) => {
                let db = Connection::open_in_memory().map_err(from_rusqlite)?;
                materialize(&subset, db, Some(file))?;
            }
        }
        fs::hard_link(&staging, path).map_err(io_error)
    })();
    fs::remove_file(&staging).map_err(io_error)?;
    outcome?;
    Ok(CloneReport {
        rows: subset.tables.iter().map(|table| table.rows.len()).sum(),
        tables: subset.tables.len(),
        has_cycles: subset.has_cycles,
    })
}

fn materialize(subset: &MaskedSubset, mut db: Connection, mut dump: Option<File>) -> Result<(), DbError> {
    db.execute_batch("PRAGMA foreign_keys = ON").map_err(from_rusqlite)?;
    let tx = db.transaction().map_err(from_rusqlite)?;
    tx.execute_batch("PRAGMA defer_foreign_keys = ON")
        .map_err(from_rusqlite)?;
    if let Some(file) = &mut dump {
        writeln!(file, "BEGIN;").map_err(io_error)?;
    }
    create_schema(&tx, subset, dump.as_mut())?;
    for table in &subset.tables {
        insert_rows(&tx, table, dump.as_mut())?;
    }
    verify_keys(&tx)?;
    tx.commit().map_err(from_rusqlite)?;
    if let Some(mut file) = dump {
        writeln!(file, "COMMIT;").map_err(io_error)?;
        file.sync_all().map_err(io_error)?;
    }
    Ok(())
}

fn create_schema(tx: &Transaction<'_>, subset: &MaskedSubset, mut dump: Option<&mut File>) -> Result<(), DbError> {
    for table in &subset.tables {
        let ddl = table_ddl(table, subset);
        tx.execute(&ddl, []).map_err(from_rusqlite)?;
        if let Some(file) = &mut dump {
            writeln!(file, "{ddl};").map_err(io_error)?;
        }
    }
    Ok(())
}

fn verify_keys(tx: &Transaction<'_>) -> Result<(), DbError> {
    if tx
        .prepare("PRAGMA foreign_key_check")
        .map_err(from_rusqlite)?
        .exists([])
        .map_err(from_rusqlite)?
    {
        return Err(DbError::Validation("subset has unresolved foreign keys".into()));
    }
    Ok(())
}

fn identifiers(columns: &[String]) -> String {
    columns
        .iter()
        .map(|name| quote_ident(name))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Only reproduce structural metadata. Source defaults, expressions and trigger SQL are never executed.
fn table_ddl(table: &CloneTable, subset: &MaskedSubset) -> String {
    let mut fields = table
        .columns
        .iter()
        .map(|c| {
            let required = if c.nullable { "" } else { " NOT NULL" };
            format!("{} {}{required}", quote_ident(&c.name), storage_type(&c.data_type))
        })
        .collect::<Vec<_>>();
    if !table.primary_key.is_empty() {
        fields.push(format!("PRIMARY KEY ({})", identifiers(&table.primary_key)));
    }
    let unique: BTreeSet<_> = subset
        .tables
        .iter()
        .flat_map(|t| &t.foreign_keys)
        .filter(|fk| fk.to_table == table.name && fk.to_columns != table.primary_key)
        .map(|fk| identifiers(&fk.to_columns))
        .collect();
    fields.extend(unique.into_iter().map(|cols| format!("UNIQUE ({cols})")));
    for fk in &table.foreign_keys {
        fields.push(format!(
            "FOREIGN KEY ({}) REFERENCES {} ({}) DEFERRABLE INITIALLY DEFERRED",
            identifiers(&fk.from_columns),
            quote_ident(&fk.to_table),
            identifiers(&fk.to_columns)
        ));
    }
    format!("CREATE TABLE {} ({})", quote_ident(&table.name), fields.join(", "))
}

fn storage_type(declared: &str) -> &'static str {
    let ty = declared.to_ascii_uppercase();
    if ty.contains("INT") || ty == "BOOLEAN" {
        "INTEGER"
    } else if ty.is_empty() || ty == "BLOB" || ty == "BYTEA" {
        "BLOB"
    } else if ty.contains("REAL") || ty.contains("FLOA") || ty.contains("DOUB") {
        "REAL"
    } else {
        "TEXT"
    }
}

fn insert_rows(tx: &Transaction<'_>, table: &CloneTable, mut dump: Option<&mut File>) -> Result<(), DbError> {
    let columns = table
        .columns
        .iter()
        .map(|c| quote_ident(&c.name))
        .collect::<Vec<_>>()
        .join(", ");
    let prefix = format!("INSERT INTO {} ({columns}) VALUES", quote_ident(&table.name));
    let placeholders = vec!["?"; table.columns.len()].join(",");
    let mut insert = tx
        .prepare(&format!("{prefix} ({placeholders})"))
        .map_err(from_rusqlite)?;
    for row in &table.rows {
        let values = row.0.iter().map(sql_value).collect::<Result<Vec<_>, _>>()?;
        let affected = if let Some(file) = &mut dump {
            let literals = values.iter().map(literal).collect::<Result<Vec<_>, _>>()?.join(", ");
            let sql = format!("{prefix} ({literals})");
            let count = tx.execute(&sql, []).map_err(from_rusqlite)?;
            writeln!(file, "{sql};").map_err(io_error)?;
            count
        } else {
            insert
                .execute(rusqlite::params_from_iter(values))
                .map_err(from_rusqlite)?
        };
        if affected != 1 {
            return Err(DbError::QueryFailed("expected one cloned row".into()));
        }
    }
    Ok(())
}

fn sql_value(cell: &CellValue) -> Result<Value, DbError> {
    match cell {
        CellValue::Null => Ok(Value::Null),
        CellValue::Bool(v) => Ok(Value::Integer(i64::from(*v))),
        CellValue::Int64(v) => Ok(Value::Integer(*v)),
        CellValue::Float64(v) if v.is_finite() => Ok(Value::Real(*v)),
        CellValue::Float64(_) => Err(DbError::Validation("cannot clone non-finite number".into())),
        CellValue::Bytes(v) => Ok(Value::Blob(v.clone())),
        _ => Ok(Value::Text(cell_text(cell))),
    }
}

fn literal(value: &Value) -> Result<String, DbError> {
    match value {
        Value::Null => Ok("NULL".into()),
        Value::Integer(n) => Ok(n.to_string()),
        Value::Real(n) => Ok(format!("{n:?}")),
        Value::Text(s) if s.contains('\0') => Err(DbError::Validation("SQL dump cannot represent NUL text".into())),
        Value::Text(s) => Ok(format_cell_sql_literal(&ExportCell::Text(s), DriverType::SQLite)),
        Value::Blob(bytes) => {
            let hex = bytes.iter().map(|b| format!("{b:02X}")).collect::<String>();
            Ok(format!("X'{hex}'"))
        }
    }
}
