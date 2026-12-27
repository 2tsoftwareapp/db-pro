use super::*;
use db_pro_core::domain::query::QueryParam;

#[test]
fn a_value_is_bound_as_its_chosen_kind() {
    let bind = |kind: ValueKind, value: &str| kind.bind(":p", value.to_owned());
    assert_eq!(bind(ValueKind::Text, " 7 "), Ok(QueryParam::Text(" 7 ".to_owned())));
    assert_eq!(bind(ValueKind::Number, " 7 "), Ok(QueryParam::Int64(7)));
    assert_eq!(
        bind(ValueKind::Number, "-12345678901234567890.5"),
        Ok(QueryParam::Decimal("-12345678901234567890.5".to_owned()))
    );
    assert_eq!(bind(ValueKind::Null, "ignored"), Ok(QueryParam::Null));
    assert_eq!(
        bind(ValueKind::Date, "2026-12-27"),
        Ok(QueryParam::DateTime("2026-12-27".to_owned()))
    );
}

#[test]
fn an_unreadable_number_or_date_is_refused() {
    for value in ["", "1e5", "1.", ".5", "--1", "abc"] {
        assert!(ValueKind::Number.bind(":p", value.to_owned()).is_err(), "{value}");
    }
    assert!(ValueKind::Date.bind(":p", "27/12/2026".to_owned()).is_err());
}
