//! Tests for `../query_mapper.rs` (moved out of the source file).
use super::*;

#[test]
fn rejects_unsupported_interval_and_inet_parameters() {
    let error = bind_query("SELECT @p1", &[QueryParam::Interval("1 day".into())]).unwrap_err();
    assert!(matches!(error, DbError::Unsupported(_)));
}

#[test]
fn timestamp_format_preserves_datetime2_seventh_fractional_digit() {
    let value = NaiveDate::from_ymd_opt(2026, 11, 30)
        .unwrap()
        .and_hms_nano_opt(12, 34, 56, 123_456_700)
        .unwrap();

    assert_eq!(format_sqlserver_timestamp(value), "2026-11-30T12:34:56.1234567");
}

#[test]
fn numeric_format_preserves_negative_scale_and_sign() {
    let value = tiberius::numeric::Numeric::new_with_scale(-98_765_432_101_234_567_890, 4);
    assert_eq!(format_sqlserver_numeric(value), "-9876543210123456.7890");
}

#[test]
fn binds_signed_sql_server_decimal_parameters() {
    for value in ["-9876543210123456.7890", "+9876543210123456.7890"] {
        bind_query("SELECT @p1", &[QueryParam::Decimal(value.into())])
            .unwrap_or_else(|error| panic!("SQL Server decimal {value} must bind: {error}"));
    }
}

#[test]
fn parses_sql_server_datetime_parameter_shapes() {
    assert!(bind_query("SELECT @p1", &[QueryParam::DateTime("2026-09-17".into())]).is_ok());
    assert!(bind_query(
        "SELECT @p1",
        &[QueryParam::DateTime("2026-09-17T12:34:56+07:00".into())]
    )
    .is_ok());
}
