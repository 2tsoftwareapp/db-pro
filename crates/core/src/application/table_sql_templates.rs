//! Dialect-safe SQL template generation, table mutation capabilities, and structure formatters.

use crate::application::result_export::{qualified_sql_name, quote_sql_identifier};
use crate::domain::connection::DriverType;

/// Capability flags for table-level maintenance and destructive SQL operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TableMutationCapabilities {
    /// Whether `TRUNCATE TABLE` is supported by the engine.
    pub truncate: bool,
    /// Whether `CASCADE` is supported on `DROP TABLE` / `TRUNCATE TABLE`.
    pub cascade: bool,
}

/// Returns explicit table mutation capabilities for the given database driver.
pub fn table_mutation_capabilities(driver: &str) -> TableMutationCapabilities {
    match DriverType::from_name(driver) {
        Some(DriverType::Postgres) => TableMutationCapabilities {
            truncate: true,
            cascade: true,
        },
        Some(DriverType::SQLite | DriverType::MongoDb) => TableMutationCapabilities {
            truncate: false,
            cascade: false,
        },
        Some(DriverType::Mysql | DriverType::SqlServer | DriverType::Oracle) => TableMutationCapabilities {
            truncate: true,
            cascade: false,
        },
        None => TableMutationCapabilities {
            truncate: true,
            cascade: false,
        },
    }
}

/// Supported SQL template kinds generated from a sidebar table node.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TableSqlTemplateKind {
    Select,
    Insert,
    Update,
    Delete,
    Empty,
    Truncate,
    Drop,
    Rename,
}

/// Lightweight borrowed column descriptor for structure export and SQL generation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TableStructureColumnRef<'a> {
    pub name: &'a str,
    pub data_type: &'a str,
    pub nullable: bool,
    pub is_primary_key: bool,
    pub is_foreign_key: bool,
}

/// Generates a dialect-safe SQL template for `table` using properly quoted identifiers.
///
/// Operations unsupported by the driver (such as `TRUNCATE TABLE` on SQLite) return an explicit
/// `Err` reason instead of emitting invalid SQL.
pub fn generate_table_sql(
    driver: &str,
    schema: &str,
    table: &str,
    columns: &[&str],
    pk_columns: &[&str],
    kind: TableSqlTemplateKind,
) -> Result<String, String> {
    let target = qualified_sql_name(driver, schema, table);
    let quoted_cols: Vec<String> = columns.iter().map(|col| quote_sql_identifier(driver, col)).collect();
    let where_cols: Vec<&str> = if !pk_columns.is_empty() {
        pk_columns.to_vec()
    } else if let Some(first) = columns.first() {
        vec![*first]
    } else {
        Vec::new()
    };

    match kind {
        TableSqlTemplateKind::Select => {
            let projection = if quoted_cols.is_empty() {
                "*".to_owned()
            } else {
                quoted_cols.join(", ")
            };
            Ok(match DriverType::from_name(driver) {
                Some(DriverType::Oracle) => {
                    format!("SELECT {projection}\nFROM {target}\nFETCH FIRST 100 ROWS ONLY;")
                }
                Some(DriverType::SqlServer) => format!("SELECT TOP 100 {projection}\nFROM {target};"),
                _ => format!("SELECT {projection}\nFROM {target}\nLIMIT 100;"),
            })
        }
        TableSqlTemplateKind::Insert => {
            if quoted_cols.is_empty() {
                return Ok(format!("INSERT INTO {target} ()\nVALUES ();"));
            }
            let placeholders = columns
                .iter()
                .map(|col| format!(":{col}"))
                .collect::<Vec<_>>()
                .join(", ");
            Ok(format!(
                "INSERT INTO {target} ({})\nVALUES ({placeholders});",
                quoted_cols.join(", ")
            ))
        }
        TableSqlTemplateKind::Update => {
            let set_cols: Vec<String> = columns
                .iter()
                .filter(|col| !pk_columns.contains(col))
                .map(|col| format!("{} = :{col}", quote_sql_identifier(driver, col)))
                .collect();
            let assignments = if set_cols.is_empty() {
                quoted_cols
                    .first()
                    .map(|col| format!("{col} = :value"))
                    .unwrap_or_else(|| "column_name = :value".to_owned())
            } else {
                set_cols.join(",\n    ")
            };
            let predicate = format_where_clause(driver, &where_cols);
            Ok(format!("UPDATE {target}\nSET {assignments}\nWHERE {predicate};"))
        }
        TableSqlTemplateKind::Delete => {
            let predicate = format_where_clause(driver, &where_cols);
            Ok(format!("DELETE FROM {target}\nWHERE {predicate};"))
        }
        TableSqlTemplateKind::Empty => Ok(format!("DELETE FROM {target};")),
        TableSqlTemplateKind::Truncate => {
            if !table_mutation_capabilities(driver).truncate {
                return Err(format!(
                    "TRUNCATE TABLE is not supported by {driver}; use Empty Table (DELETE FROM) instead."
                ));
            }
            Ok(format!("TRUNCATE TABLE {target};"))
        }
        TableSqlTemplateKind::Drop => Ok(format!("DROP TABLE {target};")),
        TableSqlTemplateKind::Rename => {
            let new_name = format!("{table}_renamed");
            Ok(match DriverType::from_name(driver) {
                Some(DriverType::SqlServer) => {
                    let qualified_raw = if schema.trim().is_empty() {
                        table.to_owned()
                    } else {
                        format!("{schema}.{table}")
                    };
                    format!(
                        "EXEC sp_rename N'{}', N'{}';",
                        escape_sql_single_quote(&qualified_raw),
                        escape_sql_single_quote(&new_name)
                    )
                }
                _ => format!(
                    "ALTER TABLE {target} RENAME TO {};",
                    quote_sql_identifier(driver, &new_name)
                ),
            })
        }
    }
}

/// Formats a table's column structure as tab-separated values (TSV) for clipboard export.
pub fn format_table_structure_tsv(schema: &str, table: &str, columns: &[TableStructureColumnRef<'_>]) -> String {
    let mut lines = Vec::with_capacity(columns.len() + 1);
    lines.push("table\tcolumn\ttype\tnullable\tkey".to_owned());
    let table_name = if schema.trim().is_empty() {
        table.to_owned()
    } else {
        format!("{schema}.{table}")
    };
    for col in columns {
        let key = format_key_flags(col.is_primary_key, col.is_foreign_key);
        let nullable = if col.nullable { "YES" } else { "NO" };
        lines.push(format!(
            "{}\t{}\t{}\t{}\t{}",
            sanitize_tsv_cell(&table_name),
            sanitize_tsv_cell(col.name),
            sanitize_tsv_cell(col.data_type),
            nullable,
            key
        ));
    }
    lines.join("\n")
}

/// Formats a table's column structure as a Markdown table for docs or issue sharing.
pub fn format_table_structure_markdown(schema: &str, table: &str, columns: &[TableStructureColumnRef<'_>]) -> String {
    let heading = if schema.trim().is_empty() {
        table.to_owned()
    } else {
        format!("{schema}.{table}")
    };
    let mut lines = Vec::with_capacity(columns.len() + 4);
    lines.push(format!("### `{heading}`"));
    lines.push(String::new());
    lines.push("| Column | Type | Nullable | Key |".to_owned());
    lines.push("| :--- | :--- | :---: | :---: |".to_owned());
    for col in columns {
        let key = format_key_flags(col.is_primary_key, col.is_foreign_key);
        let nullable = if col.nullable { "YES" } else { "NO" };
        lines.push(format!(
            "| {} | `{}` | {} | {} |",
            escape_markdown_cell(col.name),
            escape_markdown_cell(col.data_type),
            nullable,
            key
        ));
    }
    lines.join("\n")
}

fn format_where_clause(driver: &str, columns: &[&str]) -> String {
    if columns.is_empty() {
        return "1 = 0".to_owned();
    }
    columns
        .iter()
        .map(|col| format!("{} = :{col}", quote_sql_identifier(driver, col)))
        .collect::<Vec<_>>()
        .join(" AND ")
}

fn format_key_flags(is_pk: bool, is_fk: bool) -> &'static str {
    match (is_pk, is_fk) {
        (true, true) => "PK, FK",
        (true, false) => "PK",
        (false, true) => "FK",
        (false, false) => "",
    }
}

fn escape_sql_single_quote(value: &str) -> String {
    value.replace('\'', "''")
}

fn sanitize_tsv_cell(value: &str) -> String {
    value.replace(['\t', '\r', '\n'], " ")
}

fn escape_markdown_cell(value: &str) -> String {
    value.replace('|', "\\|").replace(['\r', '\n'], " ")
}

#[cfg(test)]
#[path = "tests/table_sql_templates_tests.rs"]
mod tests;
