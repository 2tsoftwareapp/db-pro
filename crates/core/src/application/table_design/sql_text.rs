//! Quoting and vetting of the text that ends up in generated statements.

use super::definition_parser::split_top_level;
use crate::application::DriverDialect;
use crate::domain::safety::single_expression_fragment;
use crate::domain::table_design::DesignTarget;
use crate::ports::SqlDialect;

pub(super) fn quote(target: &DesignTarget, name: &str) -> String {
    DriverDialect::new(target.driver).quote_identifier(name)
}

/// `"schema"."table"`.
pub(super) fn table(target: &DesignTarget) -> String {
    in_schema(target, &target.table)
}

/// An object that lives in the table's schema, such as an index.
pub(super) fn in_schema(target: &DesignTarget, name: &str) -> String {
    format!("{}.{}", quote(target, &target.schema), quote(target, name))
}

pub(super) fn quote_list(target: &DesignTarget, names: &[String]) -> String {
    let quoted: Vec<_> = names.iter().map(|name| quote(target, name)).collect();
    quoted.join(", ")
}

/// A string literal that reads the same whatever `standard_conforming_strings` is set to.
pub(super) fn literal(text: &str) -> String {
    let quoted = text.replace('\'', "''");
    if quoted.contains('\\') {
        format!("E'{}'", quoted.replace('\\', "\\\\"))
    } else {
        format!("'{quoted}'")
    }
}

/// `COMMENT ON <object> IS …`, when the comment changes.
pub(super) fn comment_statement(object: &str, from: Option<&str>, to: Option<&str>) -> Option<String> {
    (from != to).then(|| {
        let value = to.map_or_else(|| "NULL".to_owned(), literal);
        format!("COMMENT ON {object} IS {value}")
    })
}

pub(super) fn require_name<'a>(name: &'a str, what: &str) -> Result<&'a str, String> {
    if name.trim().is_empty() {
        return Err(format!("{what} name is required"));
    }
    Ok(name)
}

/// Raw SQL the user wrote, checked to be one self-contained piece.
pub(super) fn fragment<'a>(target: &DesignTarget, text: &'a str, what: &str) -> Result<&'a str, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err(format!("{what} is required"));
    }
    if !single_expression_fragment(text, target.driver) {
        return Err(format!(
            "{what} must be one expression, without semicolons, comments or unbalanced parentheses"
        ));
    }
    Ok(text)
}

/// A fragment that must not contain a comma of its own, because it is used where a comma would
/// start another `ALTER TABLE` action or column.
pub(super) fn single_item<'a>(target: &DesignTarget, text: &'a str, what: &str) -> Result<&'a str, String> {
    let text = fragment(target, text, what)?;
    if split_top_level(text).len() != 1 || text.ends_with(',') || text.starts_with(',') {
        return Err(format!("{what} must not contain a comma outside parentheses"));
    }
    Ok(text)
}

/// Clauses carried over from the server, with the space that separates them. May be empty.
pub(super) fn clause(target: &DesignTarget, text: &str) -> Result<String, String> {
    if text.trim().is_empty() {
        return Ok(String::new());
    }
    fragment(target, text, "The definition").map(|text| format!(" {text}"))
}

/// Checks that every name is a column of the table, once, and quotes the list.
pub(super) fn table_columns(target: &DesignTarget, names: &[String]) -> Result<String, String> {
    if names.is_empty() {
        return Err("at least one column is required".to_owned());
    }
    for (at, name) in names.iter().enumerate() {
        if !target.columns.contains(name) {
            return Err(format!("{} has no column {name}", target.table));
        }
        if names[..at].contains(name) {
            return Err(format!("column {name} is listed twice"));
        }
    }
    Ok(quote_list(target, names))
}

/// Matches `value` against the keywords the grammar allows and returns the keyword.
pub(super) fn keyword(value: &str, allowed: &[&'static str], what: &str) -> Result<&'static str, String> {
    allowed
        .iter()
        .find(|candidate| candidate.eq_ignore_ascii_case(value.trim()))
        .copied()
        .ok_or_else(|| format!("{what} must be one of {}", allowed.join(", ")))
}
