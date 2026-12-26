//! Keys and relationships of the object whose DDL is on screen, read from the loaded schema.

use db_pro_core::domain::connection::DriverType;
use db_pro_protocol::{UiSchemaForeignKey, UiSchemaSummary, UiTableSummary};

use super::driver_type;
use super::table_tabs::TableTabKey;

#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct ObjectSummary {
    /// Views have neither keys nor a place in the diagram.
    pub(super) is_table: bool,
    /// `name (columns)`, or only the columns when the provider reports no name.
    pub(super) primary_key: Option<String>,
    pub(super) foreign_keys: Vec<Relation>,
    pub(super) referenced_by: Vec<Relation>,
}

/// One foreign key, seen from the object on screen.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Relation {
    /// `customer_id → customers.id`
    pub(super) mapping: String,
    pub(super) name: Option<String>,
    pub(super) cardinality: &'static str,
    /// The table at the other end.
    pub(super) table: TableTabKey,
}

/// `None` when the loaded schema does not hold the object.
pub(super) fn object_summary(
    summary: &UiSchemaSummary,
    driver: &str,
    (schema, name): (&str, &str),
) -> Option<ObjectSummary> {
    let Some(table) = summary
        .table_details
        .iter()
        .find(|table| table.schema == schema && table.name == name)
    else {
        let is_view = summary
            .views
            .iter()
            .any(|view| view.schema == schema && view.name == name);
        return is_view.then(ObjectSummary::default);
    };
    let foreign_keys = table
        .foreign_keys
        .iter()
        .map(|key| Relation {
            mapping: format!(
                "{} → {}",
                column_list(&key.from_columns),
                qualified_columns(schema, (&key.to_schema, &key.to_table), &key.to_columns)
            ),
            name: constraint_name(key, driver),
            cardinality: if is_one_to_one(summary, table, key) {
                "1:1"
            } else {
                "N:1"
            },
            table: (key.to_schema.clone(), key.to_table.clone()),
        })
        .collect();
    let referenced_by = summary
        .table_details
        .iter()
        .flat_map(|source| source.foreign_keys.iter().map(move |key| (source, key)))
        .filter(|(_, key)| key.to_schema == schema && key.to_table == name)
        .map(|(source, key)| Relation {
            mapping: format!(
                "{} → {}",
                qualified_columns(schema, (&source.schema, &source.name), &key.from_columns),
                column_list(&key.to_columns)
            ),
            name: constraint_name(key, driver),
            cardinality: if is_one_to_one(summary, source, key) {
                "1:1"
            } else {
                "1:N"
            },
            table: (source.schema.clone(), source.name.clone()),
        })
        .collect();
    Some(ObjectSummary {
        is_table: true,
        primary_key: primary_key(summary, table),
        foreign_keys,
        referenced_by,
    })
}

fn primary_key(summary: &UiSchemaSummary, table: &UiTableSummary) -> Option<String> {
    let index = summary
        .indexes
        .iter()
        .find(|index| index.primary && index.schema == table.schema && index.table_name == table.name);
    if let Some(index) = index {
        return Some(format!("{} ({})", index.name, index.columns.join(", ")));
    }
    let columns = primary_key_columns(table);
    (!columns.is_empty()).then(|| format!("({})", columns.join(", ")))
}

fn primary_key_columns(table: &UiTableSummary) -> Vec<&str> {
    table
        .columns
        .iter()
        .filter(|column| column.is_primary_key)
        .map(|column| column.name.as_str())
        .collect()
}

/// SQLite reports no constraint names; introspection numbers the keys instead.
fn constraint_name(key: &UiSchemaForeignKey, driver: &str) -> Option<String> {
    (driver_type(driver) != Some(DriverType::SQLite) && !key.name.is_empty()).then(|| key.name.clone())
}

/// Each referenced row can have one referencing row at most, because the key columns are unique.
fn is_one_to_one(summary: &UiSchemaSummary, table: &UiTableSummary, key: &UiSchemaForeignKey) -> bool {
    let covers = |unique: &[&str]| {
        !unique.is_empty()
            && unique
                .iter()
                .all(|column| key.from_columns.iter().any(|from| from == column))
    };
    if covers(&primary_key_columns(table)) {
        return true;
    }
    summary
        .indexes
        .iter()
        .filter(|index| index.unique && index.schema == table.schema && index.table_name == table.name)
        .filter(|index| covers_plain_columns(&index.definition))
        .any(|index| covers(&index.columns.iter().map(String::as_str).collect::<Vec<_>>()))
}

/// Partial and expression indexes do not make their columns unique across the table. A constraint's
/// own index may come without a definition and is always plain.
fn covers_plain_columns(definition: &str) -> bool {
    let scrubbed = strip_quoted_and_commented(definition);
    let Some(key_columns) = key_column_list(&scrubbed) else {
        // No definition (e.g. a constraint's own index) is always plain.
        return true;
    };
    // A plain key column list has no parentheses of its own; a function call does, e.g.
    // `(order_id, lower(sku))`. `INCLUDE (...)` and `WITH (...)` clauses sit outside this list
    // and so cannot be mistaken for one.
    let is_expression = key_columns.contains('(');
    let is_partial = scrubbed
        .split_whitespace()
        .any(|word| word.eq_ignore_ascii_case("where"));
    !is_expression && !is_partial
}

/// Blanks out quoted identifiers, string literals, and `--` line comments, so a standalone
/// `where` inside one of those cannot be mistaken for the keyword.
fn strip_quoted_and_commented(definition: &str) -> String {
    let mut out = String::with_capacity(definition.len());
    let mut chars = definition.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\'' | '"' => {
                out.push(' ');
                for inner in chars.by_ref() {
                    if inner == ch {
                        break;
                    }
                }
            }
            '-' if chars.peek() == Some(&'-') => break,
            _ => out.push(ch),
        }
    }
    out
}

/// The parenthesized key-column list right after `ON <table>`, ignoring any `INCLUDE (...)` or
/// `WITH (...)` clause that follows it.
fn key_column_list(definition: &str) -> Option<&str> {
    let lower = definition.to_ascii_lowercase();
    let after_on = &definition[lower.find(" on ")? + 4..];
    let open = after_on.find('(')?;
    let mut depth = 0usize;
    for (index, ch) in after_on.char_indices().skip(open) {
        match ch {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(&after_on[open + 1..index]);
                }
            }
            _ => {}
        }
    }
    None
}

fn column_list(columns: &[String]) -> String {
    match columns {
        [column] => column.clone(),
        _ => format!("({})", columns.join(", ")),
    }
}

/// `customers.id` or `customers (a, b)`, with the schema when it is not the current one.
fn qualified_columns(current_schema: &str, (schema, table): (&str, &str), columns: &[String]) -> String {
    let table = if schema == current_schema {
        table.to_owned()
    } else {
        format!("{schema}.{table}")
    };
    match columns {
        [] => table,
        [column] => format!("{table}.{column}"),
        _ => format!("{table} {}", column_list(columns)),
    }
}

#[cfg(test)]
#[path = "tests/table_ddl_summary_tests.rs"]
mod tests;
