//! Dialect-safe SQL for schema objects: create, edit, call and drop statements.
//!
//! Anything an engine cannot do returns an `Err` with the reason to show, never invalid SQL.

use crate::application::result_export::{qualified_sql_name, quote_sql_identifier};
use crate::application::table_sql_templates::generate_drop_index_sql;
use crate::domain::connection::DriverType;
use crate::domain::schema::RelationKind;

/// A schema-level name on one connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SqlObjectRef<'a> {
    pub driver: &'a str,
    pub schema: &'a str,
    pub name: &'a str,
}

impl SqlObjectRef<'_> {
    fn engine(&self) -> Option<DriverType> {
        DriverType::from_name(self.driver)
    }

    fn qualified(&self) -> String {
        qualified_sql_name(self.driver, self.schema, self.name)
    }

    fn quote(&self, identifier: &str) -> String {
        quote_sql_identifier(self.driver, identifier)
    }
}

/// What a `DROP` statement removes. The object itself is named by [`SqlObjectRef`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DropTarget<'a> {
    /// The schema is the `name`; `schema` is ignored.
    Schema,
    Table,
    View(RelationKind),
    Routine {
        routine_type: &'a str,
        identity_arguments: &'a str,
    },
    Trigger {
        table: &'a str,
    },
    Sequence,
    Index {
        table: &'a str,
    },
    /// The table is the `name`.
    Column(&'a str),
}

/// Whether `DROP …` on this engine and target accepts `CASCADE`.
pub fn supports_drop_cascade(driver: &str, target: DropTarget<'_>) -> bool {
    DriverType::from_name(driver) == Some(DriverType::Postgres) && !matches!(target, DropTarget::Index { .. })
}

pub fn drop_object_sql(object: SqlObjectRef<'_>, target: DropTarget<'_>, cascade: bool) -> Result<String, String> {
    let name = object.qualified();
    let engine = object.engine();
    let statement = match target {
        DropTarget::Schema => match engine {
            Some(DriverType::Postgres | DriverType::Mysql | DriverType::SqlServer) => {
                format!("DROP SCHEMA {}", object.quote(object.name))
            }
            _ => return Err(format!("{} has no schemas to drop.", object.driver)),
        },
        DropTarget::Table => format!("DROP TABLE {name}"),
        DropTarget::View(kind) => format!("DROP {} {name}", relation_keyword(kind)),
        DropTarget::Routine {
            routine_type,
            identity_arguments,
        } => {
            let keyword = routine_keyword(routine_type);
            if engine == Some(DriverType::Postgres) {
                format!("DROP {keyword} {name}({identity_arguments})")
            } else {
                format!("DROP {keyword} {name}")
            }
        }
        DropTarget::Trigger { table } => drop_trigger(object, table),
        DropTarget::Sequence => format!("DROP SEQUENCE {name}"),
        DropTarget::Index { table } => {
            return Ok(generate_drop_index_sql(
                object.driver,
                object.schema,
                table,
                object.name,
            ))
        }
        DropTarget::Column(column) => format!("ALTER TABLE {name} DROP COLUMN {}", object.quote(column)),
    };
    let cascade = if cascade && supports_drop_cascade(object.driver, target) {
        " CASCADE"
    } else {
        ""
    };
    Ok(format!("{statement}{cascade};"))
}

/// PostgreSQL names a trigger within its table; every other engine within the schema.
fn drop_trigger(object: SqlObjectRef<'_>, table: &str) -> String {
    if object.engine() == Some(DriverType::Postgres) {
        let table = qualified_sql_name(object.driver, object.schema, table);
        format!("DROP TRIGGER {} ON {table}", object.quote(object.name))
    } else {
        format!("DROP TRIGGER {}", object.qualified())
    }
}

fn relation_keyword(kind: RelationKind) -> &'static str {
    match kind {
        RelationKind::View => "VIEW",
        RelationKind::MaterializedView => "MATERIALIZED VIEW",
        RelationKind::ForeignTable => "FOREIGN TABLE",
    }
}

fn routine_keyword(routine_type: &str) -> &'static str {
    if is_procedure(routine_type) {
        "PROCEDURE"
    } else {
        "FUNCTION"
    }
}

pub fn is_procedure(routine_type: &str) -> bool {
    routine_type.eq_ignore_ascii_case("procedure")
}

pub fn new_table_sql(driver: &str, schema: &str) -> String {
    let name = qualified_sql_name(driver, schema, "new_table");
    let columns = match DriverType::from_name(driver) {
        Some(DriverType::SQLite) => {
            "id INTEGER PRIMARY KEY,\n    name TEXT NOT NULL,\n    created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP"
        }
        Some(DriverType::Mysql) => {
            "id BIGINT AUTO_INCREMENT PRIMARY KEY,\
             \n    name VARCHAR(255) NOT NULL,\
             \n    created_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP"
        }
        Some(DriverType::SqlServer) => {
            "id BIGINT IDENTITY(1, 1) PRIMARY KEY,\
             \n    name NVARCHAR(255) NOT NULL,\
             \n    created_at DATETIME2 NOT NULL DEFAULT SYSUTCDATETIME()"
        }
        Some(DriverType::Oracle) => {
            "id NUMBER GENERATED BY DEFAULT AS IDENTITY PRIMARY KEY,\
             \n    name VARCHAR2(255) NOT NULL,\
             \n    created_at TIMESTAMP DEFAULT SYSTIMESTAMP NOT NULL"
        }
        _ => {
            "id bigint GENERATED BY DEFAULT AS IDENTITY PRIMARY KEY,\
             \n    name text NOT NULL,\
             \n    created_at timestamptz NOT NULL DEFAULT now()"
        }
    };
    format!("CREATE TABLE {name} (\n    {columns}\n);")
}

pub fn new_view_sql(driver: &str, schema: &str) -> String {
    let name = qualified_sql_name(driver, schema, "new_view");
    let from = if DriverType::from_name(driver) == Some(DriverType::Oracle) {
        " FROM dual"
    } else {
        ""
    };
    format!("CREATE VIEW {name} AS\nSELECT 1 AS id{from};")
}

pub fn new_function_sql(driver: &str, schema: &str) -> Result<String, String> {
    let name = qualified_sql_name(driver, schema, "new_function");
    match DriverType::from_name(driver) {
        Some(DriverType::Postgres) => Ok(format!(
            "CREATE FUNCTION {name}(value integer)\
             \nRETURNS integer\
             \nLANGUAGE plpgsql\
             \nAS $$\
             \nBEGIN\
             \n    RETURN value;\
             \nEND;\
             \n$$;"
        )),
        Some(DriverType::Mysql) => Ok(format!(
            "CREATE FUNCTION {name}(value INT)\nRETURNS INT DETERMINISTIC\nRETURN value;"
        )),
        Some(DriverType::SqlServer) => Ok(format!(
            "CREATE FUNCTION {name}(@value INT)\nRETURNS INT\nAS\nBEGIN\n    RETURN @value;\nEND;"
        )),
        Some(DriverType::Oracle) => Ok(format!(
            "CREATE FUNCTION {name}(value IN NUMBER)\nRETURN NUMBER\nIS\nBEGIN\n    RETURN value;\nEND;"
        )),
        _ => Err(format!("{driver} does not store functions.")),
    }
}

/// A script that replaces a view with an edited `definition` (the full statement or its query).
pub fn edit_view_sql(view: SqlObjectRef<'_>, kind: RelationKind, definition: &str) -> Result<String, String> {
    let body = definition.trim().trim_end_matches(';');
    if body.is_empty() {
        return Err("The database returned no definition.".to_owned());
    }
    if kind == RelationKind::ForeignTable {
        return Err("Foreign tables have no view definition.".to_owned());
    }
    let name = view.qualified();
    let is_statement = strip_keyword(body, "CREATE").is_some();
    if kind == RelationKind::MaterializedView {
        return Ok(format!(
            "DROP MATERIALIZED VIEW {name};\n\nCREATE MATERIALIZED VIEW {name} AS\n{body};"
        ));
    }
    Ok(match view.engine() {
        Some(DriverType::SQLite) if is_statement => format!("DROP VIEW {name};\n\n{body};"),
        Some(DriverType::SQLite) => format!("DROP VIEW {name};\n\nCREATE VIEW {name} AS\n{body};"),
        Some(DriverType::SqlServer) if is_statement => match strip_keyword(body, "CREATE VIEW") {
            Some(rest) => format!("CREATE OR ALTER VIEW{rest};"),
            None => format!("{body};"),
        },
        _ if is_statement => format!("{body};"),
        _ => format!("CREATE OR REPLACE VIEW {name} AS\n{body};"),
    })
}

/// The text after `keyword` when `sql` starts with it, ignoring case.
fn strip_keyword<'a>(sql: &'a str, keyword: &str) -> Option<&'a str> {
    let head = sql.get(..keyword.len())?;
    let rest = &sql[keyword.len()..];
    (head.eq_ignore_ascii_case(keyword) && rest.starts_with(char::is_whitespace)).then_some(rest)
}

/// Statements that change one column. `data_type` is its current type.
pub fn alter_column_sql(table: SqlObjectRef<'_>, column: &str, data_type: &str) -> Result<String, String> {
    let target = table.qualified();
    let name = table.quote(column);
    match table.engine() {
        Some(DriverType::Postgres) => Ok(format!(
            "ALTER TABLE {target} ALTER COLUMN {name} TYPE {data_type};\
             \n-- ALTER TABLE {target} ALTER COLUMN {name} SET DEFAULT <expression>;\
             \n-- ALTER TABLE {target} ALTER COLUMN {name} DROP DEFAULT;"
        )),
        Some(DriverType::Mysql) => Ok(format!(
            "-- MODIFY replaces the whole column definition: repeat NOT NULL, DEFAULT and AUTO_INCREMENT.\
             \nALTER TABLE {target} MODIFY COLUMN {name} {data_type};\
             \n-- ALTER TABLE {target} ALTER COLUMN {name} SET DEFAULT <expression>;"
        )),
        Some(DriverType::SqlServer) => Ok(format!(
            "ALTER TABLE {target} ALTER COLUMN {name} {data_type};\
             \n-- ALTER TABLE {target} ADD DEFAULT <expression> FOR {name};"
        )),
        Some(DriverType::Oracle) => Ok(format!(
            "ALTER TABLE {target} MODIFY ({name} {data_type});\
             \n-- ALTER TABLE {target} MODIFY ({name} DEFAULT <expression>);"
        )),
        _ => Err(format!("{} cannot change a column's type or default.", table.driver)),
    }
}

pub fn create_index_sql(table: SqlObjectRef<'_>, column: &str) -> String {
    let index = format!("idx_{}_{column}", table.name);
    let column = table.quote(column);
    if table.engine() == Some(DriverType::SQLite) {
        // SQLite qualifies the index and requires a bare table name.
        let index = qualified_sql_name(table.driver, table.schema, &index);
        return format!("CREATE INDEX {index} ON {} ({column});", table.quote(table.name));
    }
    format!(
        "CREATE INDEX {} ON {} ({column});",
        table.quote(&index),
        table.qualified()
    )
}

/// Null and distinct counts, then the 100 most frequent values of one column.
pub fn column_stats_sql(table: SqlObjectRef<'_>, column: &str, data_type: &str) -> String {
    let target = table.qualified();
    let name = table.quote(column);
    let is_pg_json = table.engine() == Some(DriverType::Postgres) && data_type.eq_ignore_ascii_case("json");
    // PostgreSQL's `json` has no equality operator, so it can only be grouped as text.
    let value = if is_pg_json {
        format!("{name}::text")
    } else {
        name.clone()
    };
    let (top, limit) = match table.engine() {
        Some(DriverType::SqlServer) => ("TOP 100 ", ""),
        Some(DriverType::Oracle) => ("", "\nFETCH FIRST 100 ROWS ONLY"),
        _ => ("", "\nLIMIT 100"),
    };
    format!(
        "SELECT COUNT(*) AS total_rows,\
         \n    COUNT(*) - COUNT({name}) AS null_rows,\
         \n    COUNT(DISTINCT {value}) AS distinct_values\
         \nFROM {target};\
         \n\nSELECT {top}{value} AS value, COUNT(*) AS row_count\
         \nFROM {target}\
         \nGROUP BY {value}\
         \nORDER BY COUNT(*) DESC{limit};"
    )
}

/// One routine argument, in declaration order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoutineArgument<'a> {
    pub name: &'a str,
    /// IN / OUT / INOUT / VARIADIC / TABLE; empty means IN.
    pub mode: &'a str,
    pub has_default: bool,
}

/// A call with one `:parameter` per required argument; arguments with a default are left out.
pub fn call_routine_sql(routine: SqlObjectRef<'_>, routine_type: &str, arguments: &[RoutineArgument<'_>]) -> String {
    let name = routine.qualified();
    let procedure = is_procedure(routine_type);
    let names: Vec<&str> = arguments.iter().map(|argument| argument.name).collect();
    let values: Vec<String> = arguments
        .iter()
        .enumerate()
        .filter_map(|(index, argument)| call_value(&names, index, argument, procedure))
        .collect();
    let values = values.join(", ");
    match routine.engine() {
        Some(DriverType::SqlServer) if procedure => format!("EXEC {name} {values}").trim_end().to_owned() + ";",
        Some(DriverType::Oracle) if procedure => format!("BEGIN\n    {name}({values});\nEND;"),
        _ if procedure => format!("CALL {name}({values});"),
        Some(DriverType::Postgres) => format!("SELECT * FROM {name}({values});"),
        Some(DriverType::Oracle) => format!("SELECT {name}({values}) FROM dual;"),
        _ => format!("SELECT {name}({values});"),
    }
}

fn call_value(names: &[&str], index: usize, argument: &RoutineArgument<'_>, procedure: bool) -> Option<String> {
    let mode = argument.mode.to_ascii_uppercase();
    if argument.has_default || mode == "TABLE" {
        return None;
    }
    if mode == "OUT" {
        // PostgreSQL procedures need a placeholder for OUT arguments; functions must omit them.
        return procedure.then(|| "NULL".to_owned());
    }
    let prefix = if mode == "VARIADIC" { "VARIADIC " } else { "" };
    Some(format!("{prefix}{}", routine_bind_key(names, index)))
}

/// The `:name`/`:argN` placeholder the argument at `index` binds under, given every argument name
/// in declaration order. A plain identifier name (non-empty, not digit-led, only ASCII
/// alphanumerics/`_`) gets `:name`; otherwise the positional `:arg{index + 1}` — common for
/// PostgreSQL routines with unnamed parameters — with `_` appended while another argument is
/// explicitly named that. Shared by `call_value` and the Run/Call dialog's own argument binding
/// so the two can't drift apart.
pub fn routine_bind_key(names: &[&str], index: usize) -> String {
    let name = names.get(index).copied().unwrap_or_default();
    let is_plain = !name.is_empty()
        && !name.starts_with(|ch: char| ch.is_ascii_digit())
        && name.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '_');
    if is_plain {
        return format!(":{name}");
    }
    let mut fallback = format!("arg{}", index + 1);
    while names.contains(&fallback.as_str()) {
        fallback.push('_');
    }
    format!(":{fallback}")
}

/// The routine's own definition under a new name, as a plain `CREATE` so it cannot replace anything.
pub fn duplicate_routine_sql(routine: SqlObjectRef<'_>, definition: &str) -> Result<String, String> {
    let unreadable = || "The database returned no definition that can be copied.".to_owned();
    let definition = definition.trim().trim_end_matches(';');
    let open = argument_list_start(definition).ok_or_else(unreadable)?;
    let header = &definition[..open];
    let upper = header.to_ascii_uppercase();
    let keyword = ["FUNCTION ", "PROCEDURE "]
        .into_iter()
        .find(|keyword| upper.starts_with("CREATE") && upper.contains(keyword))
        .ok_or_else(unreadable)?;
    let copy = format!("{}_copy", routine.name);
    let name = qualified_sql_name(routine.driver, routine.schema, &copy);
    Ok(format!("CREATE {keyword}{name}{};", &definition[open..]))
}

/// Byte offset of the first `(` outside a quoted identifier.
fn argument_list_start(sql: &str) -> Option<usize> {
    let mut quoted = false;
    sql.char_indices().find_map(|(index, ch)| {
        if matches!(ch, '"' | '`') {
            quoted = !quoted;
        }
        (ch == '(' && !quoted).then_some(index)
    })
}

#[cfg(test)]
#[path = "tests/object_sql_templates_tests.rs"]
mod tests;
