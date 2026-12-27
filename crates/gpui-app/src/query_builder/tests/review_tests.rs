use super::*;

#[test]
fn coerce_param_falls_back_to_text_with_no_hint_or_empty_value() {
    assert_eq!(coerce_param(None, "5".to_owned()), QueryParam::Text("5".to_owned()));
    assert_eq!(
        coerce_param(Some("integer"), String::new()),
        QueryParam::Text(String::new())
    );
}

#[test]
fn coerce_param_parses_known_numeric_and_bool_types() {
    assert_eq!(coerce_param(Some("integer"), "42".to_owned()), QueryParam::Int64(42));
    assert_eq!(coerce_param(Some("bigserial"), "7".to_owned()), QueryParam::Int64(7));
    assert_eq!(
        coerce_param(Some("double precision"), "3.5".to_owned()),
        QueryParam::Float64(3.5)
    );
    assert_eq!(coerce_param(Some("boolean"), "true".to_owned()), QueryParam::Bool(true));
    assert_eq!(coerce_param(Some("boolean"), "f".to_owned()), QueryParam::Bool(false));
}

#[test]
fn coerce_param_falls_back_to_text_on_unparsable_value() {
    assert_eq!(
        coerce_param(Some("integer"), "not-a-number".to_owned()),
        QueryParam::Text("not-a-number".to_owned())
    );
    assert_eq!(
        coerce_param(Some("boolean"), "maybe".to_owned()),
        QueryParam::Text("maybe".to_owned())
    );
}

#[test]
fn coerce_param_passes_through_uuid_and_decimal_as_text_payloads() {
    assert_eq!(
        coerce_param(Some("uuid"), "11111111-1111-1111-1111-111111111111".to_owned()),
        QueryParam::Uuid("11111111-1111-1111-1111-111111111111".to_owned())
    );
    assert_eq!(
        coerce_param(Some("numeric"), "1.50".to_owned()),
        QueryParam::Decimal("1.50".to_owned())
    );
}

#[test]
fn slot_identity_changes_when_the_underlying_filter_changes() {
    let slot = ParamSlot {
        index: 1,
        alias: "o".to_owned(),
        column: "status".to_owned(),
        example_value: "paid".to_owned(),
    };
    let same_index_different_filter = ParamSlot {
        index: 1,
        alias: "o".to_owned(),
        column: "customer_id".to_owned(),
        example_value: "1".to_owned(),
    };
    assert_ne!(slot_identity(&slot), slot_identity(&same_index_different_filter));
}

#[test]
fn coerce_param_does_not_treat_int_substrings_as_integers() {
    for hint in ["interval", "point", "int4range", "integer[]"] {
        assert_eq!(
            coerce_param(Some(hint), "5".to_owned()),
            QueryParam::Text("5".to_owned()),
            "{hint}"
        );
    }
    assert_eq!(
        coerce_param(Some("int(10) unsigned"), "5".to_owned()),
        QueryParam::Int64(5)
    );
}

#[test]
fn coerce_param_trims_typed_string_values() {
    assert_eq!(
        coerce_param(Some("timestamp with time zone"), " 2026-01-02 03:04:05 ".to_owned()),
        QueryParam::DateTime("2026-01-02 03:04:05".to_owned())
    );
    assert_eq!(
        coerce_param(Some("time"), " 03:04:05 ".to_owned()),
        QueryParam::Time("03:04:05".to_owned())
    );
    assert_eq!(
        coerce_param(Some("numeric(10,2)"), " 1.50 ".to_owned()),
        QueryParam::Decimal("1.50".to_owned())
    );
}

#[test]
fn coerce_param_reads_sqlite_unsigned_integer_spellings() {
    for hint in [
        "UNSIGNED BIG INT",
        "unsigned int",
        "big int",
        "big int(8)",
        "unsigned big int (20)",
    ] {
        assert_eq!(
            coerce_param(Some(hint), "42".to_owned()),
            QueryParam::Int64(42),
            "{hint}"
        );
    }
}

#[test]
fn coerce_param_keeps_an_out_of_range_integer_as_text() {
    let too_large = "18446744073709551615".to_owned();
    assert_eq!(
        coerce_param(Some("unsigned big int"), too_large.clone()),
        QueryParam::Text(too_large)
    );
}
