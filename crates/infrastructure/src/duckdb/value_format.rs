//! Human-readable text for DuckDB temporal values and column types.

use chrono::{DateTime, NaiveDate, NaiveTime, TimeDelta};
use duckdb::core::{LogicalTypeHandle, LogicalTypeId};
use duckdb::types::TimeUnit;

pub(super) fn type_name(logical_type: &LogicalTypeHandle) -> String {
    match logical_type.id() {
        LogicalTypeId::Decimal => format!(
            "DECIMAL({},{})",
            logical_type.decimal_width(),
            logical_type.decimal_scale()
        ),
        LogicalTypeId::TimestampS => "TIMESTAMP_S".to_owned(),
        LogicalTypeId::TimestampMs => "TIMESTAMP_MS".to_owned(),
        LogicalTypeId::TimestampNs => "TIMESTAMP_NS".to_owned(),
        LogicalTypeId::List | LogicalTypeId::Array => format!("{}[]", type_name(&logical_type.child(0))),
        LogicalTypeId::Map => format!(
            "MAP({}, {})",
            type_name(&logical_type.child(0)),
            type_name(&logical_type.child(1))
        ),
        LogicalTypeId::Struct => {
            let fields: Vec<String> = (0..logical_type.num_children())
                .map(|index| {
                    format!(
                        "{} {}",
                        logical_type.child_name(index),
                        type_name(&logical_type.child(index))
                    )
                })
                .collect();
            format!("STRUCT({})", fields.join(", "))
        }
        id => format!("{id:?}").to_ascii_uppercase(),
    }
}

fn nanos_per(unit: TimeUnit) -> i128 {
    match unit {
        TimeUnit::Second => 1_000_000_000,
        TimeUnit::Millisecond => 1_000_000,
        TimeUnit::Microsecond => 1_000,
        TimeUnit::Nanosecond => 1,
    }
}

/// Values outside `chrono`'s range keep the raw number; DuckDB's sentinels read as `infinity`.
pub(super) fn format_timestamp(unit: TimeUnit, raw: i64) -> String {
    match raw {
        i64::MAX => return "infinity".to_owned(),
        value if value == -i64::MAX => return "-infinity".to_owned(),
        _ => {}
    }
    let nanos = i128::from(raw) * nanos_per(unit);
    let seconds = i64::try_from(nanos.div_euclid(1_000_000_000)).ok();
    seconds
        .and_then(|seconds| DateTime::from_timestamp(seconds, nanos.rem_euclid(1_000_000_000) as u32))
        .map(|instant| instant.naive_utc().format("%Y-%m-%d %H:%M:%S%.f").to_string())
        .unwrap_or_else(|| format!("timestamp({unit:?}, {raw})"))
}

pub(super) fn format_date(days: i32) -> String {
    match days {
        i32::MAX => return "infinity".to_owned(),
        value if value == -i32::MAX => return "-infinity".to_owned(),
        _ => {}
    }
    NaiveDate::default()
        .checked_add_signed(TimeDelta::days(days.into()))
        .map(|date| date.to_string())
        .unwrap_or_else(|| format!("date({days} days)"))
}

pub(super) fn format_time(unit: TimeUnit, raw: i64) -> String {
    let nanos = i128::from(raw) * nanos_per(unit);
    u32::try_from(nanos.div_euclid(1_000_000_000))
        .ok()
        .and_then(|seconds| {
            NaiveTime::from_num_seconds_from_midnight_opt(seconds, nanos.rem_euclid(1_000_000_000) as u32)
        })
        .map(|time| time.format("%H:%M:%S%.f").to_string())
        // `24:00:00` is a valid DuckDB time that `chrono` cannot hold.
        .unwrap_or_else(|| {
            let seconds = nanos / 1_000_000_000;
            format!("{:02}:{:02}:{:02}", seconds / 3600, seconds / 60 % 60, seconds % 60)
        })
}

/// DuckDB's own spelling, for example `1 year 2 months 3 days 04:05:06`.
pub(super) fn format_interval(months: i32, days: i32, nanos: i64) -> String {
    let mut parts = Vec::new();
    for (value, unit) in [(months / 12, "year"), (months % 12, "month"), (days, "day")] {
        if value != 0 {
            let plural = if value.abs() == 1 { "" } else { "s" };
            parts.push(format!("{value} {unit}{plural}"));
        }
    }
    if nanos != 0 || parts.is_empty() {
        let sign = if nanos < 0 { "-" } else { "" };
        let total = nanos.unsigned_abs();
        let seconds = total / 1_000_000_000;
        let mut time = format!(
            "{sign}{:02}:{:02}:{:02}",
            seconds / 3600,
            seconds / 60 % 60,
            seconds % 60
        );
        let fraction = total % 1_000_000_000;
        if fraction != 0 {
            time.push_str(format!(".{fraction:09}").trim_end_matches('0'));
        }
        parts.push(time);
    }
    parts.join(" ")
}

#[cfg(test)]
#[path = "tests/value_format_tests.rs"]
mod tests;
