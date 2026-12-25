//! Tests for `../type_cast.rs`.
use super::*;

#[test]
fn character_columns_need_no_cast() {
    for data_type in [
        "text",
        "character varying(20)",
        "VARCHAR",
        "character(3)",
        "name",
        "\"char\"",
    ] {
        assert_eq!(text_cast("$1", data_type), None, "{data_type}");
    }
}

#[test]
fn other_types_are_cast_without_their_modifiers() {
    for (data_type, expected) in [
        ("order_status", "order_status"),
        ("numeric(10,2)", "numeric"),
        ("timestamp(3) with time zone", "timestamp with time zone"),
        ("integer[]", "integer[]"),
        ("app.\"Order Status\"", "app.\"Order Status\""),
        ("\"odd\"\"name\"", "\"odd\"\"name\""),
        ("\"two  spaces\"", "\"two  spaces\""),
    ] {
        assert_eq!(
            text_cast("$1", data_type).as_deref(),
            Some(format!("CAST(CAST($1 AS TEXT) AS {expected})").as_str())
        );
    }
}

#[test]
fn a_name_that_could_carry_sql_is_refused() {
    for data_type in [
        "",
        "int); DROP TABLE users; --",
        "int) OR (1=1",
        "\"unterminated",
        "int'",
        "int/**/",
        "integer[1]",
        "numeric(1",
    ] {
        assert_eq!(text_cast("$1", data_type), None, "{data_type}");
    }
}

#[test]
fn an_edited_value_is_cast_only_when_its_type_has_no_bind_form() {
    for data_type in [
        "integer",
        "numeric(10,2)",
        "text",
        "timestamp(3) with time zone",
        "citext",
        "jsonb",
    ] {
        assert_eq!(edit_operand("$1", data_type), "$1", "{data_type}");
    }
    assert_eq!(
        edit_operand("$1", "order_status"),
        "CAST(CAST($1 AS TEXT) AS order_status)"
    );
    assert_eq!(edit_operand("$1", "int); DROP TABLE t; --"), "$1");
}
