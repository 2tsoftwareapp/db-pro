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
    if definition.trim().is_empty() {
        // No definition (e.g. a constraint's own index) is always plain.
        return true;
    }
    let scrubbed = strip_quoted_and_commented(definition);
    let Some(key_columns) = key_column_list(&scrubbed) else {
        // A definition that has no recognizable `ON ... (...)` key-column list is not
        // something we understand well enough to call plain; treat it as covering nothing
        // rather than silently skipping the WHERE/partial-index check below.
        return false;
    };
    // A plain key column list has no parentheses of its own; a function call does, e.g.
    // `(order_id, lower(sku))`. `INCLUDE (...)` and `WITH (...)` clauses sit outside this list
    // and so cannot be mistaken for one.
    let is_expression = key_columns.contains('(');
    // Split on punctuation too: `WHERE(active)` needs no space.
    let is_partial = scrubbed
        .split(|character: char| !(character.is_alphanumeric() || character == '_'))
        .any(|word| word.eq_ignore_ascii_case("where"));
    !is_expression && !is_partial
}

/// Blanks out quoted identifiers, string literals, and comments, so a `where` or a parenthesis
/// inside one of those cannot be mistaken for SQL.
fn strip_quoted_and_commented(definition: &str) -> String {
    let mut out = String::with_capacity(definition.len());
    let mut chars = definition.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\'' | '"' | '`' => {
                out.push(' ');
                for inner in chars.by_ref() {
                    if inner == ch {
                        break;
                    }
                }
            }
            '-' if chars.peek() == Some(&'-') => {
                skip_to_end_of_line(&mut chars);
                out.push('\n');
            }
            '/' if chars.peek() == Some(&'*') => {
                chars.next();
                out.push(' ');
                skip_block_comment(&mut chars);
            }
            _ => out.push(ch),
        }
    }
    out
}

/// Advances `chars` past the rest of the current `--` line comment, up to and including the
/// newline that ends it (or to the end of input, if the comment runs off the end).
fn skip_to_end_of_line(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) {
    for inner in chars.by_ref() {
        if inner == '\n' {
            break;
        }
    }
}

/// Advances `chars` past the `*/` that closes a block comment, or to the end of input.
fn skip_block_comment(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) {
    let mut previous = ' ';
    for inner in chars.by_ref() {
        if previous == '*' && inner == '/' {
            break;
        }
        previous = inner;
    }
}

/// The parenthesized key-column list right after `ON <table>`, ignoring any `INCLUDE (...)` or
/// `WITH (...)` clause that follows it.
fn key_column_list(definition: &str) -> Option<&str> {
    let after_on = after_on_keyword(definition)?;
    let open = after_on.find('(')?;
    let mut depth = 0usize;
    for (offset, ch) in after_on[open..].char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(&after_on[open + 1..open + offset]);
                }
            }
            _ => {}
        }
    }
    None
}

/// The remainder of `definition` after a whitespace-delimited `ON` keyword, matched
/// case-insensitively and regardless of how much or what kind of whitespace surrounds it
/// (a single space, a newline, a tab, or several of any of those).
fn after_on_keyword(definition: &str) -> Option<&str> {
    let mut word_start = 0usize;
    for (index, ch) in definition.char_indices() {
        if ch.is_whitespace() {
            if index > word_start && definition[word_start..index].eq_ignore_ascii_case("on") {
                return Some(&definition[index..]);
            }
            word_start = index + ch.len_utf8();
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
