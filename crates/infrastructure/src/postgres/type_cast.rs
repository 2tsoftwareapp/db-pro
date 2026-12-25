//! Casts for text parameters compared with or written to non-text columns.

const CHARACTER_TYPES: [&str; 8] = [
    "text",
    "character varying",
    "varchar",
    "character",
    "char",
    "bpchar",
    "name",
    "\"char\"",
];

/// Types the driver binds in their own form, so a value needs no cast to reach them.
const NATIVE_TYPES: [&str; 28] = [
    "smallint",
    "integer",
    "bigint",
    "int2",
    "int4",
    "int8",
    "real",
    "double precision",
    "float4",
    "float8",
    "numeric",
    "boolean",
    "bool",
    "bytea",
    "uuid",
    "json",
    "jsonb",
    "date",
    "interval",
    "inet",
    "cidr",
    "time without time zone",
    "time with time zone",
    "timestamp without time zone",
    "timestamp with time zone",
    "timestamp",
    "timestamptz",
    // Compared as text on purpose: its own operator would ignore a change of case.
    "citext",
];

/// The value of an edited cell, cast when the column's type (an enum, say) has no bind form.
pub(super) fn edit_operand(placeholder: &str, data_type: &str) -> String {
    let is_native = castable_type_name(data_type)
        .is_some_and(|name| NATIVE_TYPES.iter().any(|native| name.eq_ignore_ascii_case(native)));
    let cast = if is_native {
        None
    } else {
        text_cast(placeholder, data_type)
    };
    cast.unwrap_or_else(|| placeholder.to_owned())
}

/// `CAST(CAST($1 AS TEXT) AS <type>)`, or `None` when the column is a character type
/// (no cast needed) or the type name is not one PostgreSQL's `format_type` can
/// produce. The name comes from catalog metadata, but it is checked again here
/// because it is the one part of the statement that cannot be a bind parameter.
pub(super) fn text_cast(placeholder: &str, data_type: &str) -> Option<String> {
    let type_name = castable_type_name(data_type)?;
    Some(format!("CAST(CAST({placeholder} AS TEXT) AS {type_name})"))
}

/// The type name without its length or precision, so a cast never truncates or
/// rounds the value being compared.
fn castable_type_name(data_type: &str) -> Option<String> {
    let mut name = String::with_capacity(data_type.len());
    let mut chars = data_type.trim().chars().peekable();
    while let Some(character) = chars.next() {
        match character {
            '"' => {
                name.push('"');
                loop {
                    let inner = chars.next()?;
                    name.push(inner);
                    if inner == '"' {
                        if chars.peek() != Some(&'"') {
                            break;
                        }
                        name.push(chars.next()?);
                    }
                }
            }
            '(' => loop {
                match chars.next()? {
                    ')' => break,
                    '0'..='9' | ',' | ' ' | '-' => {}
                    _ => return None,
                }
            },
            '[' => {
                (chars.next()? == ']').then_some(())?;
                name.push_str("[]");
            }
            character if character.is_alphanumeric() || matches!(character, '_' | '.' | ' ') => name.push(character),
            _ => return None,
        }
    }
    let unmodified = name.split_whitespace().collect::<Vec<_>>().join(" ");
    let is_character = CHARACTER_TYPES
        .iter()
        .any(|character| unmodified.eq_ignore_ascii_case(character));
    // A quoted name keeps its inner spacing; only unquoted names are normalized.
    let name = if name.contains('"') { name } else { unmodified };
    (!name.is_empty() && !is_character).then_some(name)
}

#[cfg(test)]
#[path = "tests/type_cast_tests.rs"]
mod tests;
