//! Client-side ordering of an already fetched result, by value type rather than by text.

use std::cmp::Ordering;

use bigdecimal::BigDecimal;
use db_pro_protocol::UiCell;

/// Parsed once per cell; cells of different kinds fall back to their text.
enum Key {
    Null,
    Bool(bool),
    Number(BigDecimal),
    Instant(chrono::DateTime<chrono::FixedOffset>),
    Local(chrono::NaiveDateTime),
    Text,
}

fn key(cell: Option<&UiCell>) -> Key {
    match cell {
        None | Some(UiCell::Null) => Key::Null,
        Some(UiCell::Boolean(value)) => Key::Bool(*value),
        Some(UiCell::Number(value)) => value.parse().map(Key::Number).unwrap_or(Key::Text),
        Some(UiCell::Text(value)) => {
            if let Ok(instant) = chrono::DateTime::parse_from_rfc3339(value) {
                Key::Instant(instant)
            } else if let Ok(local) = chrono::NaiveDateTime::parse_from_str(value, "%Y-%m-%d %H:%M:%S%.f") {
                Key::Local(local)
            } else {
                Key::Text
            }
        }
        Some(UiCell::Json(_) | UiCell::Bytes(_)) => Key::Text,
    }
}

fn text(cell: Option<&UiCell>) -> &str {
    match cell {
        None | Some(UiCell::Null) => "",
        Some(UiCell::Boolean(true)) => "true",
        Some(UiCell::Boolean(false)) => "false",
        Some(UiCell::Number(value) | UiCell::Text(value) | UiCell::Json(value) | UiCell::Bytes(value)) => value,
    }
}

/// Row indices in display order. NULLs stay last in both directions; ties keep fetch order.
pub(super) fn sorted_order(rows: &[Vec<UiCell>], column: usize, descending: bool) -> Vec<usize> {
    let keys = rows.iter().map(|row| key(row.get(column))).collect::<Vec<_>>();
    let mut order = (0..rows.len()).collect::<Vec<_>>();
    order.sort_by(|&a, &b| {
        let ordering = match (&keys[a], &keys[b]) {
            (Key::Null, Key::Null) => return Ordering::Equal,
            (Key::Null, _) => return Ordering::Greater,
            (_, Key::Null) => return Ordering::Less,
            (Key::Bool(a), Key::Bool(b)) => a.cmp(b),
            (Key::Number(a), Key::Number(b)) => a.cmp(b),
            (Key::Instant(a), Key::Instant(b)) => a.cmp(b),
            (Key::Local(a), Key::Local(b)) => a.cmp(b),
            _ => text(rows[a].get(column)).cmp(text(rows[b].get(column))),
        };
        if descending {
            ordering.reverse()
        } else {
            ordering
        }
    });
    order
}

#[cfg(test)]
#[path = "tests/result_sort_tests.rs"]
mod tests;
