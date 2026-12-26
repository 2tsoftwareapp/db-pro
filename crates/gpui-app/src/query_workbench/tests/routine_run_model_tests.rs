use std::collections::HashMap;

use db_pro_protocol::UiRoutineParameter;

use super::super::sidebar_fixture::function;
use super::*;

fn parameter(name: &str, data_type: &str, mode: &str, has_default: bool) -> UiRoutineParameter {
    UiRoutineParameter {
        name: name.to_owned(),
        data_type: data_type.to_owned(),
        mode: mode.to_owned(),
        has_default,
        default_expr: if has_default { "0".to_owned() } else { String::new() },
    }
}

fn procedure_with_out() -> db_pro_protocol::UiFunctionSummary {
    let mut routine = function("public", "set_price", "void");
    routine.routine_type = "PROCEDURE".to_owned();
    routine.identity_arguments = "p_id integer, p_price numeric, p_out OUT text".to_owned();
    routine.parameters = vec![
        parameter("p_id", "integer", "IN", false),
        parameter("p_price", "numeric", "", true),
        parameter("p_out", "text", "OUT", false),
    ];
    routine
}

#[test]
fn call_args_normalizes_empty_mode_to_in() {
    let args = call_args(&procedure_with_out());
    assert_eq!(args[1].mode, "IN");
}

#[test]
fn takes_input_excludes_defaults_and_output_arguments() {
    let args = call_args(&procedure_with_out());
    assert!(args[0].takes_input(), "a plain IN argument takes a value");
    assert!(
        !args[1].takes_input(),
        "a defaulted argument is always left out of the call"
    );
    assert!(!args[2].takes_input(), "an OUT argument has no value to type");
}

#[test]
fn is_routine_procedure_reads_the_routine_type() {
    assert!(is_routine_procedure(&procedure_with_out()));
    assert!(!is_routine_procedure(&function("public", "total", "integer")));
}

#[test]
fn routine_signature_combines_name_and_identity_arguments() {
    assert_eq!(
        routine_signature(&procedure_with_out()),
        "set_price(p_id integer, p_price numeric, p_out OUT text)"
    );
}

#[test]
fn generated_call_sql_is_a_call_with_one_placeholder_per_input_argument() {
    let sql = generated_call_sql("PostgreSQL", &procedure_with_out());
    assert_eq!(sql, "CALL \"public\".\"set_price\"(:p_id, NULL);");
}

#[test]
fn prepare_call_binds_entered_values_in_order() {
    let mut values = HashMap::new();
    values.insert(":p_id".to_owned(), "7".to_owned());
    let prepared = prepare_call("PostgreSQL", &procedure_with_out(), &values).unwrap();
    assert_eq!(prepared.sql, "CALL \"public\".\"set_price\"($1, NULL);");
    assert_eq!(prepared.values, vec!["7".to_owned()]);
}

#[test]
fn prepare_call_reports_a_missing_value_by_name() {
    let error = prepare_call("PostgreSQL", &procedure_with_out(), &HashMap::new()).unwrap_err();
    assert_eq!(error, "Enter a value for :p_id before running.");
}

fn function_with_unnamed_parameters() -> db_pro_protocol::UiFunctionSummary {
    let mut routine = function("public", "add", "integer");
    routine.identity_arguments = "integer, text".to_owned();
    routine.parameters = vec![
        parameter("", "integer", "IN", false),
        parameter("", "text", "IN", false),
    ];
    routine
}

#[test]
fn bind_key_falls_back_to_positional_arg_for_unnamed_parameters() {
    // Two unnamed PostgreSQL parameters (e.g. `CREATE FUNCTION add(integer, text)`) must not
    // collide on the same ":" key — call_value's fallback is :arg{index + 1}.
    let args = call_args(&function_with_unnamed_parameters());
    assert_eq!(args[0].bind_key(), ":arg1");
    assert_eq!(args[1].bind_key(), ":arg2");
    assert_ne!(args[0].bind_key(), args[1].bind_key());
}

#[test]
fn bind_key_falls_back_to_positional_arg_for_non_identifier_names() {
    // A digit-led name or one containing punctuation/spaces isn't a valid bind identifier, so
    // it must fall back to the positional :arg{index + 1}, same as an empty name.
    let mut routine = function("public", "weird", "integer");
    routine.identity_arguments = "integer, text".to_owned();
    routine.parameters = vec![
        parameter("1st", "integer", "IN", false),
        parameter("has space", "text", "IN", false),
    ];
    let args = call_args(&routine);
    assert_eq!(args[0].bind_key(), ":arg1");
    assert_eq!(args[1].bind_key(), ":arg2");
}

#[test]
fn generated_call_sql_matches_bind_key_placeholders_for_unnamed_parameters() {
    let function = function_with_unnamed_parameters();
    let sql = generated_call_sql("PostgreSQL", &function);
    assert_eq!(sql, "SELECT * FROM \"public\".\"add\"(:arg1, :arg2);");
    let args = call_args(&function);
    assert!(sql.contains(&args[0].bind_key()));
    assert!(sql.contains(&args[1].bind_key()));
}

#[test]
fn positional_fallback_does_not_reuse_an_explicit_parameter_name() {
    let mut routine = function("public", "f", "integer");
    routine.identity_arguments = "integer, text, text".to_owned();
    routine.parameters = vec![
        parameter("", "integer", "IN", false),
        parameter("arg1", "text", "IN", false),
        parameter("arg1_", "text", "IN", false),
    ];
    let args = call_args(&routine);
    let keys: Vec<String> = args.iter().map(RoutineCallArg::bind_key).collect();
    assert_eq!(keys, [":arg1__", ":arg1", ":arg1_"]);
    let sql = generated_call_sql("PostgreSQL", &routine);
    assert!(sql.contains("(:arg1__, :arg1, :arg1_)"), "{sql}");
}
