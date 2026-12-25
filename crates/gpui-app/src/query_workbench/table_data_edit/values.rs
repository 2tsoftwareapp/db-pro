use std::num::IntErrorKind;

use bigdecimal::BigDecimal;
use db_pro_protocol::{UiCell, MAX_CELL_TEXT_BYTES};

#[derive(Clone, Copy, PartialEq, Eq)]
enum EditKind {
    Text,
    Binary,
    Boolean,
    Number,
    Uuid,
    Json,
    Temporal,
    Unsupported,
}

pub(super) fn supports(data_type: &str) -> bool {
    edit_kind(&data_type.to_ascii_lowercase()) != EditKind::Unsupported
}

pub(super) fn editor_text(value: &UiCell) -> Result<String, String> {
    match value {
        UiCell::Null => Ok(String::new()),
        UiCell::Boolean(value) => Ok(value.to_string()),
        UiCell::Number(value) | UiCell::Text(value) | UiCell::Json(value) => Ok(value.clone()),
        UiCell::Bytes(value) => Ok(value.clone()),
    }
}

pub(super) fn parse_update_value(raw: &str, data_type: &str) -> Result<UiCell, String> {
    let kind = data_type.to_ascii_lowercase();
    let value_kind = edit_kind(&kind);
    if value_kind == EditKind::Text {
        return Ok(UiCell::Text(raw.to_owned()));
    }
    if value_kind == EditKind::Binary {
        return parse_binary(raw);
    }
    if raw.trim().is_empty() {
        return Err(format!("{data_type} cannot be empty; use Set NULL to clear it"));
    }
    let value = raw.trim();
    match value_kind {
        EditKind::Text => Ok(UiCell::Text(raw.to_owned())),
        EditKind::Binary => parse_binary(raw),
        EditKind::Boolean => parse_boolean(value),
        EditKind::Number => parse_number(value, data_type, &kind),
        EditKind::Uuid => parse_uuid(value),
        EditKind::Json => parse_json(value),
        EditKind::Temporal => parse_temporal(value, &kind),
        EditKind::Unsupported => Err(format!("Editing {data_type} values is not supported yet")),
    }
}

fn parse_binary(raw: &str) -> Result<UiCell, String> {
    let value = raw.trim();
    let value = value
        .strip_prefix("\\x")
        .or_else(|| value.strip_prefix("0x"))
        .unwrap_or(value);
    let digits: String = value.chars().filter(|character| !character.is_whitespace()).collect();
    if digits.len() > MAX_CELL_TEXT_BYTES {
        return Err(format!(
            "Binary values are limited to {} bytes in the table editor",
            MAX_CELL_TEXT_BYTES / 2
        ));
    }
    if !digits.len().is_multiple_of(2) {
        return Err("Enter binary data as pairs of hexadecimal digits".to_owned());
    }
    if !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("Binary data can contain only hexadecimal digits and spaces".to_owned());
    }
    Ok(UiCell::Bytes(format!("\\x{}", digits.to_ascii_lowercase())))
}

fn edit_kind(kind: &str) -> EditKind {
    let classifiers: [fn(&str) -> Option<EditKind>; 4] = [
        classify_text_binary,
        classify_numeric,
        classify_semantic,
        classify_temporal,
    ];
    for classify in classifiers {
        if let Some(kind) = classify(kind) {
            return kind;
        }
    }
    EditKind::Unsupported
}

fn classify_text_binary(kind: &str) -> Option<EditKind> {
    if is_text_type(kind) {
        Some(EditKind::Text)
    } else if is_binary_type(kind) {
        Some(EditKind::Binary)
    } else {
        None
    }
}

fn classify_numeric(kind: &str) -> Option<EditKind> {
    if kind.contains("bool") {
        Some(EditKind::Boolean)
    } else if is_integer_type(kind) || is_float_type(kind) || is_decimal_type(kind) {
        Some(EditKind::Number)
    } else {
        None
    }
}

fn classify_semantic(kind: &str) -> Option<EditKind> {
    if kind.contains("uuid") || kind.contains("guid") || kind.contains("uniqueidentifier") {
        Some(EditKind::Uuid)
    } else if kind.contains("json") {
        Some(EditKind::Json)
    } else {
        None
    }
}

fn classify_temporal(kind: &str) -> Option<EditKind> {
    if kind.contains("timestamp")
        || kind.contains("datetime")
        || kind == "date"
        || kind.starts_with("date(")
        || kind.starts_with("time")
    {
        Some(EditKind::Temporal)
    } else {
        None
    }
}

fn parse_boolean(value: &str) -> Result<UiCell, String> {
    match value.to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" => Ok(UiCell::Boolean(true)),
        "false" | "0" | "no" => Ok(UiCell::Boolean(false)),
        _ => Err("Expected true or false".to_owned()),
    }
}

fn parse_number(value: &str, data_type: &str, kind: &str) -> Result<UiCell, String> {
    if is_integer_type(kind) {
        return parse_integer(value, data_type, kind);
    }
    if is_float_type(kind) {
        return value
            .parse::<f64>()
            .map(|value| UiCell::Number(value.to_string()))
            .map_err(|_| format!("{value} is not a valid floating-point number"));
    }
    parse_decimal(value, data_type)
}

fn parse_uuid(value: &str) -> Result<UiCell, String> {
    uuid::Uuid::parse_str(value)
        .map(|value| UiCell::Text(value.to_string()))
        .map_err(|_| format!("{value} is not a valid UUID"))
}

fn parse_json(value: &str) -> Result<UiCell, String> {
    serde_json::from_str::<serde_json::Value>(value)
        .map(|_| UiCell::Json(value.to_owned()))
        .map_err(|_| "Expected valid JSON".to_owned())
}

fn parse_temporal(value: &str, kind: &str) -> Result<UiCell, String> {
    if kind.contains("timestamp") || kind.contains("datetime") {
        return parse_timestamp(value, kind);
    }
    if kind == "date" || kind.starts_with("date(") {
        return chrono::NaiveDate::parse_from_str(value, "%Y-%m-%d")
            .map(|_| UiCell::Text(value.to_owned()))
            .map_err(|_| format!("{value} is not a valid date (expected YYYY-MM-DD)"));
    }
    parse_time(value)
}

fn parse_integer(value: &str, data_type: &str, kind: &str) -> Result<UiCell, String> {
    let parsed = if kind.contains("smallint") || kind.contains("int2") {
        value.parse::<i16>().map(i64::from)
    } else if kind == "int" || kind.contains("int4") {
        value.parse::<i32>().map(i64::from)
    } else {
        // "integer" too: it holds 64 bits in SQLite, and PostgreSQL checks its own range.
        value.parse::<i64>()
    };
    parsed
        .map(|value| UiCell::Number(value.to_string()))
        .map_err(|error| match error.kind() {
            IntErrorKind::PosOverflow | IntErrorKind::NegOverflow => {
                format!("{value} is outside the range of {data_type}")
            }
            _ => format!("'{value}' is not a whole number"),
        })
}

fn parse_decimal(value: &str, data_type: &str) -> Result<UiCell, String> {
    let decimal = value
        .parse::<BigDecimal>()
        .map_err(|_| format!("{value} is not a valid exact decimal"))?;
    if let Some((precision, scale)) = decimal_constraints(data_type) {
        let actual_scale = decimal.fractional_digit_count();
        if actual_scale > scale {
            return Err(format!("{value} has more than {scale} fractional digits"));
        }
        let effective_precision = if actual_scale < 0 {
            decimal.digits().saturating_add((-actual_scale) as u64)
        } else {
            decimal.digits()
        };
        if effective_precision > precision {
            return Err(format!("{value} exceeds precision {precision}"));
        }
    }
    Ok(UiCell::Number(value.to_owned()))
}

fn decimal_constraints(data_type: &str) -> Option<(u64, i64)> {
    let kind = data_type.to_ascii_lowercase();
    let arguments = kind.split_once('(')?.1.split_once(')')?.0;
    let mut values = arguments.split(',').map(str::trim);
    let precision = values.next()?.parse().ok()?;
    let scale = values.next().and_then(|value| value.parse().ok()).unwrap_or(0);
    Some((precision, scale))
}

fn parse_timestamp(value: &str, kind: &str) -> Result<UiCell, String> {
    if has_time_zone(kind) {
        if chrono::DateTime::parse_from_rfc3339(value).is_ok() {
            return Ok(UiCell::Text(value.to_owned()));
        }
        return chrono::DateTime::parse_from_str(value, "%Y-%m-%d %H:%M:%S%.f %:z")
            .map(|value| UiCell::Text(value.to_rfc3339()))
            .map_err(|_| format!("{value} needs a date, a time and a zone, such as 2026-01-31T09:30:00+07:00"));
    }
    let valid = [
        "%Y-%m-%d %H:%M:%S%.f",
        "%Y-%m-%dT%H:%M:%S%.f",
        "%Y-%m-%d %H:%M:%S",
        "%Y-%m-%dT%H:%M:%S",
    ]
    .iter()
    .any(|format| chrono::NaiveDateTime::parse_from_str(value, format).is_ok());
    valid
        .then(|| UiCell::Text(value.to_owned()))
        .ok_or_else(|| format!("{value} is not a valid timestamp"))
}

fn has_time_zone(kind: &str) -> bool {
    kind.contains("timestamptz")
        || (kind.contains("time zone") && !kind.contains("without time zone"))
        || kind.contains("timezone")
}

fn parse_time(value: &str) -> Result<UiCell, String> {
    let valid = chrono::NaiveTime::parse_from_str(value, "%H:%M:%S%.f").is_ok()
        || chrono::NaiveTime::parse_from_str(value, "%H:%M:%S").is_ok()
        || chrono::DateTime::parse_from_str(&format!("1970-01-01 {value}"), "%Y-%m-%d %H:%M:%S%.f %:z").is_ok();
    valid
        .then(|| UiCell::Text(value.to_owned()))
        .ok_or_else(|| format!("{value} is not a valid time"))
}

fn is_text_type(kind: &str) -> bool {
    ["text", "char", "varchar", "clob", "citext", "string"]
        .iter()
        .any(|name| kind.contains(name))
}

pub(super) fn is_binary_type(kind: &str) -> bool {
    let kind = kind.to_ascii_lowercase();
    ["bytea", "blob", "binary", "raw"]
        .iter()
        .any(|name| kind.contains(name))
}

fn is_integer_type(kind: &str) -> bool {
    (kind.contains("int") && !kind.contains("interval")) || kind.contains("serial")
}

fn is_float_type(kind: &str) -> bool {
    ["real", "float", "double"].iter().any(|name| kind.contains(name))
}

fn is_decimal_type(kind: &str) -> bool {
    kind.split('(')
        .next()
        .is_some_and(|name| matches!(name.trim(), "numeric" | "decimal" | "number"))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::query_workbench) enum CellEditorHint {
    #[default]
    Plain,
    Enum,
    Boolean,
    Date,
    DateTime,
    ZonedDateTime,
    Json,
    Binary,
}

pub(in crate::query_workbench) fn editor_hint(data_type: &str, current_raw: &str) -> CellEditorHint {
    let kind = data_type.to_ascii_lowercase();
    if is_binary_type(&kind) {
        return CellEditorHint::Binary;
    }
    if kind.contains("bool") {
        return CellEditorHint::Boolean;
    }
    if kind.contains("timestamp") && has_time_zone(&kind) {
        return CellEditorHint::ZonedDateTime;
    }
    if kind.contains("timestamp") || kind.contains("datetime") {
        return CellEditorHint::DateTime;
    }
    if kind.contains("date") && !kind.contains("time") {
        return CellEditorHint::Date;
    }
    if kind.contains("json") {
        return CellEditorHint::Json;
    }
    if is_text_type(&kind) {
        return text_hint(current_raw.trim());
    }
    CellEditorHint::Plain
}

/// SQLite keeps dates and JSON in text columns, so the value itself decides the editor.
fn text_hint(value: &str) -> CellEditorHint {
    let wrapped = |open, close| value.starts_with(open) && value.ends_with(close);
    if looks_like_iso_datetime(value) {
        CellEditorHint::DateTime
    } else if looks_like_iso_date(value) {
        CellEditorHint::Date
    } else if wrapped('{', '}') || wrapped('[', ']') {
        CellEditorHint::Json
    } else {
        CellEditorHint::Plain
    }
}

pub(super) fn enum_value(raw: &str, labels: &[String]) -> Result<UiCell, String> {
    if labels.iter().any(|label| label == raw) {
        Ok(UiCell::Text(raw.to_owned()))
    } else {
        Err(format!("Choose one of the {} allowed values", labels.len()))
    }
}

fn looks_like_iso_date(value: &str) -> bool {
    value.len() == 10 && chrono::NaiveDate::parse_from_str(value, "%Y-%m-%d").is_ok()
}

fn looks_like_iso_datetime(value: &str) -> bool {
    value.len() >= 16
        && (chrono::NaiveDateTime::parse_from_str(value, "%Y-%m-%d %H:%M:%S").is_ok()
            || chrono::NaiveDateTime::parse_from_str(value, "%Y-%m-%dT%H:%M:%S").is_ok()
            || chrono::DateTime::parse_from_rfc3339(value).is_ok())
}

pub(in crate::query_workbench) fn today_iso_date() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}

pub(in crate::query_workbench) fn now_iso_timestamp() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

pub(in crate::query_workbench) fn now_zoned_timestamp() -> String {
    chrono::Local::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, false)
}

/// A picked wall-clock time with this computer's offset at that moment.
pub(super) fn zoned_timestamp(picked: &str) -> Option<String> {
    let naive = chrono::NaiveDateTime::parse_from_str(picked, "%Y-%m-%d %H:%M:%S").ok()?;
    let local = naive.and_local_timezone(chrono::Local).earliest()?;
    Some(local.to_rfc3339_opts(chrono::SecondsFormat::Secs, false))
}

pub(in crate::query_workbench) fn format_cell_preview(cell: &UiCell) -> String {
    match cell {
        UiCell::Null => "NULL".to_owned(),
        UiCell::Text(v) if v.is_empty() => "''".to_owned(),
        UiCell::Boolean(v) => v.to_string(),
        UiCell::Number(v) | UiCell::Text(v) | UiCell::Json(v) => {
            if v.chars().count() > 48 {
                let prefix: String = v.chars().take(48).collect();
                format!("{prefix}…")
            } else {
                v.clone()
            }
        }
        UiCell::Bytes(v) => format!("BLOB ({} chars)", v.len()),
    }
}

#[cfg(test)]
#[path = "../tests/table_data_edit_values_tests.rs"]
mod tests;
