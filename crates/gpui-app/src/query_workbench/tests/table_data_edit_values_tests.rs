//! Tests for `../table_data_edit/values.rs`.
use super::*;

const ZONED: &str = "timestamp(3) with time zone";

#[test]
fn a_zoned_timestamp_is_stored_in_the_form_the_database_layer_reads() {
    let text = |value: &str| UiCell::Text(value.to_owned());
    assert_eq!(
        parse_update_value("2026-01-31 09:30:00 +07:00", ZONED),
        Ok(text("2026-01-31T09:30:00+07:00"))
    );
    assert_eq!(
        parse_update_value("2026-01-31T02:30:00.000000Z", ZONED),
        Ok(text("2026-01-31T02:30:00.000000Z"))
    );
    assert!(parse_update_value("2026-01-31 09:30:00", ZONED).is_err());
}

#[test]
fn a_timestamp_without_a_zone_never_gains_one() {
    let kind = "timestamp without time zone";
    assert!(editor_hint(kind, "") == CellEditorHint::DateTime);
    assert_eq!(
        parse_update_value("2026-01-31 09:30:00", kind),
        Ok(UiCell::Text("2026-01-31 09:30:00".to_owned()))
    );
}

#[test]
fn now_and_picked_times_are_accepted_by_a_zoned_column() {
    assert!(editor_hint(ZONED, "") == CellEditorHint::ZonedDateTime);
    let picked = zoned_timestamp("2026-01-31 09:30:00").expect("a local time that exists");
    assert!(picked.starts_with("2026-01-31T09:30:00"), "{picked}");
    for value in [picked, now_zoned_timestamp()] {
        assert!(parse_update_value(&value, ZONED).is_ok(), "{value}");
    }
}

#[test]
fn an_integer_error_says_whether_the_text_or_its_size_is_wrong() {
    let failure = |raw: &str, kind: &str| parse_update_value(raw, kind).unwrap_err();
    assert_eq!(failure("abc", "INTEGER"), "'abc' is not a whole number");
    assert_eq!(failure("3000000000", "int4"), "3000000000 is outside the range of int4");
    // SQLite's INTEGER holds 64 bits.
    assert_eq!(
        parse_update_value("3000000000", "INTEGER"),
        Ok(UiCell::Number("3000000000".to_owned()))
    );
}
