use super::*;

#[test]
fn temporal_values_read_as_iso_text() {
    assert_eq!(format_date(19_723), "2024-01-01");
    assert_eq!(format_date(-1), "1969-12-31");
    assert_eq!(format_date(i32::MAX), "infinity");
    assert_eq!(
        format_timestamp(TimeUnit::Microsecond, -500_000),
        "1969-12-31 23:59:59.500"
    );
    assert_eq!(format_timestamp(TimeUnit::Second, 0), "1970-01-01 00:00:00");
    assert_eq!(format_timestamp(TimeUnit::Microsecond, -i64::MAX), "-infinity");
    assert_eq!(format_time(TimeUnit::Microsecond, 3_723_000_000), "01:02:03");
    assert_eq!(format_time(TimeUnit::Microsecond, 86_400_000_000), "24:00:00");
}

#[test]
fn intervals_use_duckdb_spelling() {
    assert_eq!(
        format_interval(14, 3, 14_706_500_000_000),
        "1 year 2 months 3 days 04:05:06.5"
    );
    assert_eq!(format_interval(0, -1, 0), "-1 day");
    assert_eq!(format_interval(0, 0, -1_000_000_000), "-00:00:01");
    assert_eq!(format_interval(0, 0, 0), "00:00:00");
}
