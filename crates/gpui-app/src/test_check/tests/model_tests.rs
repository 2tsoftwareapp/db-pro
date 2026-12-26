use super::*;

#[test]
fn param_type_parses_declared_shape() {
    assert_eq!(ParamType::Int64.parse("42"), Ok(QueryParam::Int64(42)));
    assert!(ParamType::Int64.parse("abc").is_err());
    assert_eq!(ParamType::Bool.parse("true"), Ok(QueryParam::Bool(true)));
    assert_eq!(ParamType::Bool.parse("0"), Ok(QueryParam::Bool(false)));
    assert!(ParamType::Bool.parse("maybe").is_err());
    assert_eq!(
        ParamType::DateTime.parse("2026-12-21"),
        Ok(QueryParam::DateTime("2026-12-21".to_owned()))
    );
    assert!(ParamType::DateTime.parse("not a date").is_err());
    assert_eq!(ParamType::Text.parse("hello"), Ok(QueryParam::Text("hello".to_owned())));
    assert!(ParamType::Text.parse("   ").is_err());
}

#[test]
fn param_type_cycles_through_all() {
    let mut kind = ParamType::Text;
    for _ in 0..ParamType::ALL.len() {
        kind = kind.next();
    }
    assert_eq!(kind, ParamType::Text);
}

#[test]
fn pass_condition_numeric_compare() {
    assert_eq!(PassCondition::Equals.evaluate(ParamType::Int64, "3", "3"), Some(true));
    assert_eq!(PassCondition::Equals.evaluate(ParamType::Int64, "3", "4"), Some(false));
    assert_eq!(
        PassCondition::GreaterThan.evaluate(ParamType::Int64, "5", "3"),
        Some(true)
    );
    assert_eq!(
        PassCondition::LessThan.evaluate(ParamType::Float64, "1.5", "2.0"),
        Some(true)
    );
    assert_eq!(PassCondition::NotEquals.evaluate(ParamType::Text, "a", "b"), Some(true));
}

#[test]
fn pass_condition_bool_rejects_ordering() {
    assert_eq!(
        PassCondition::GreaterThan.evaluate(ParamType::Bool, "true", "false"),
        None
    );
    assert_eq!(PassCondition::Equals.evaluate(ParamType::Bool, "true", "1"), Some(true));
}

#[test]
fn pass_condition_bool_matches_parse_shorthand() {
    assert_eq!(PassCondition::Equals.evaluate(ParamType::Bool, "t", "true"), Some(true));
    assert_eq!(PassCondition::Equals.evaluate(ParamType::Bool, "f", "0"), Some(true));
    assert_eq!(PassCondition::Equals.evaluate(ParamType::Bool, "true", "maybe"), None);
}

#[test]
fn float64_rejects_non_finite_values() {
    assert!(ParamType::Float64.parse("NaN").is_err());
    assert!(ParamType::Float64.parse("inf").is_err());
    assert!(ParamType::Float64.parse("-inf").is_err());
    assert_eq!(ParamType::Float64.parse("1.5"), Ok(QueryParam::Float64(1.5)));
}

#[test]
fn sync_parameters_discovers_numbered_placeholders_in_order() {
    let mut check = TestCheck::new("id".to_owned(), "now".to_owned());
    check.sql = "SELECT * FROM t WHERE a = $1 AND b = $2".to_owned();
    check.sync_parameters();
    let tokens: Vec<&str> = check
        .parameters
        .iter()
        .map(|parameter| parameter.token.as_str())
        .collect();
    assert_eq!(tokens, vec!["$1", "$2"]);
    assert_eq!(check.parameters[0].param_type, ParamType::Text);
}

#[test]
fn sync_parameters_keeps_edited_name_and_type_by_token() {
    let mut check = TestCheck::new("id".to_owned(), "now".to_owned());
    check.sql = "SELECT $1".to_owned();
    check.sync_parameters();
    check.parameters[0].name = "batch_date".to_owned();
    check.parameters[0].param_type = ParamType::DateTime;

    // Editing the SQL to add a second placeholder must not disturb the first.
    check.sql = "SELECT $1, $2".to_owned();
    check.sync_parameters();
    assert_eq!(check.parameters.len(), 2);
    assert_eq!(check.parameters[0].name, "batch_date");
    assert_eq!(check.parameters[0].param_type, ParamType::DateTime);
    assert_eq!(check.parameters[1].token, "$2");
}

#[test]
fn sync_parameters_drops_removed_tokens() {
    let mut check = TestCheck::new("id".to_owned(), "now".to_owned());
    check.sql = "SELECT $1, $2".to_owned();
    check.sync_parameters();
    check.sql = "SELECT $1".to_owned();
    check.sync_parameters();
    assert_eq!(check.parameters.len(), 1);
    assert_eq!(check.parameters[0].token, "$1");
}
