//! Pure model for the "Run Function" / "Call Procedure" dialog: argument rows and the
//! parameterized call that running them actually executes.

use std::collections::HashMap;

use db_pro_core::application::object_sql_templates::{call_routine_sql, is_procedure, SqlObjectRef};
use db_pro_core::domain::query::sql_parameters::{placeholder_style_for_driver, prepare_bound_sql, PreparedSql};
use db_pro_protocol::UiFunctionSummary;

use super::sidebar_menu::routine_arguments;

/// One argument row the dialog shows, in declaration order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct RoutineCallArg {
    pub(super) name: String,
    /// Normalized upper-case mode: `IN`, `OUT`, `INOUT`, `VARIADIC`, `TABLE` (an empty catalog mode is `IN`).
    pub(super) mode: String,
    pub(super) data_type: String,
    pub(super) has_default: bool,
    pub(super) default_expr: String,
    /// 0-based position in the routine's own declaration order — matches the `index` that
    /// `object_sql_templates::call_value` falls back to when it names the `:argN` placeholder.
    pub(super) index: usize,
}

impl RoutineCallArg {
    /// Whether the dialog offers a value for this argument: output-only arguments never do, and
    /// an argument with a default is always left out of the call (the database applies it).
    pub(super) fn takes_input(&self) -> bool {
        !self.has_default && !matches!(self.mode.as_str(), "OUT" | "TABLE")
    }

    /// The key this argument's value is bound under. Mirrors `call_value`'s placeholder choice
    /// exactly: a plain identifier name gets `:name`, otherwise (empty, digit-led, or containing
    /// characters other than ASCII alphanumerics/`_` — common for PostgreSQL routines with
    /// unnamed parameters) it falls back to the positional `:arg{index + 1}`, so two unnamed
    /// arguments can never collide on the same `":"` key.
    pub(super) fn bind_key(&self) -> String {
        let is_plain = !self.name.is_empty()
            && !self.name.starts_with(|ch: char| ch.is_ascii_digit())
            && self.name.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '_');
        if is_plain {
            format!(":{}", self.name)
        } else {
            format!(":arg{}", self.index + 1)
        }
    }
}

/// Call arguments in declaration order, for display.
pub(super) fn call_args(function: &UiFunctionSummary) -> Vec<RoutineCallArg> {
    function
        .parameters
        .iter()
        .enumerate()
        .map(|(index, parameter)| RoutineCallArg {
            name: parameter.name.clone(),
            mode: normalized_mode(&parameter.mode),
            data_type: parameter.data_type.clone(),
            has_default: parameter.has_default,
            default_expr: parameter.default_expr.clone(),
            index,
        })
        .collect()
}

fn normalized_mode(mode: &str) -> String {
    if mode.trim().is_empty() {
        "IN".to_owned()
    } else {
        mode.to_ascii_uppercase()
    }
}

pub(super) fn is_routine_procedure(function: &UiFunctionSummary) -> bool {
    is_procedure(&function.routine_type)
}

/// `name(arguments)`, which tells overloads apart.
pub(super) fn routine_signature(function: &UiFunctionSummary) -> String {
    format!("{}({})", function.name, function.identity_arguments)
}

/// The call this dialog runs, with one `:name` placeholder per argument that takes a value.
pub(super) fn generated_call_sql(driver: &str, function: &UiFunctionSummary) -> String {
    let object = SqlObjectRef {
        driver,
        schema: &function.schema,
        name: &function.name,
    };
    call_routine_sql(object, &function.routine_type, &routine_arguments(function))
}

/// Rewrites the generated call's `:name` placeholders into the driver's own bind syntax, paired
/// with the bound values in the same order. `values` must hold every argument that takes input.
pub(super) fn prepare_call(
    driver: &str,
    function: &UiFunctionSummary,
    values: &HashMap<String, String>,
) -> Result<PreparedSql, String> {
    let sql = generated_call_sql(driver, function);
    prepare_bound_sql(&sql, values, placeholder_style_for_driver(driver))
        .map_err(|name| format!("Enter a value for {name} before running."))
}

#[cfg(test)]
#[path = "tests/routine_run_model_tests.rs"]
mod tests;
