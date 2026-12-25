use std::ops::Range;

use crate::domain::connection::DriverType;

use super::backslash_escapes_for_driver;
use super::safety_lexer::{comment_end_for_driver, special_token_end_for_driver};
use super::safety_split::{oracle_slash_line_end, BlockSplitter, StatementBodyTerminator};

pub(super) fn raw_statement_ranges(sql: &str, driver: DriverType) -> (Vec<Range<usize>>, Vec<StatementBodyTerminator>) {
    let mut ranges = Vec::new();
    let mut body_terminators = Vec::new();
    let backslash_escapes = backslash_escapes_for_driver(driver);
    let mut splitter = BlockSplitter::new(driver);
    let mut start = 0;
    let mut index = 0;
    let bytes = sql.as_bytes();

    while index < bytes.len() {
        if let Some(end) = special_token_end_for_driver(bytes, index, driver, backslash_escapes) {
            index = end;
        } else if driver == DriverType::Oracle && bytes[index] == b'/' && splitter.is_oracle_block() {
            if let Some(end) = oracle_slash_line_end(sql, index) {
                ranges.push(start..index);
                start = end;
                splitter.finish_oracle_block(end);
                index = end;
            } else {
                index += 1;
            }
        } else if bytes[index] == b';' && splitter.terminates_statement(sql, index, backslash_escapes) {
            body_terminators.append(&mut splitter.take_body_terminators());
            ranges.push(start..index);
            start = index + 1;
            index += 1;
        } else {
            index += sql[index..].chars().next().map_or(1, char::len_utf8);
        }
    }
    body_terminators.append(&mut splitter.take_body_terminators());
    ranges.push(start..bytes.len());
    (ranges, body_terminators)
}

/// Every statement of a script, trimmed the way [`statement_range_at_byte_offset`]
/// trims one. The order and count match `split_statements_for_driver`, so an
/// index into one is an index into the other.
pub fn statement_ranges_for_driver(sql: &str, driver: DriverType) -> Vec<Range<usize>> {
    raw_statement_ranges(sql, driver)
        .0
        .into_iter()
        .filter_map(|range| {
            let end = range.start + sql[range.clone()].trim_end().len();
            first_sql_byte(sql, range, driver).map(|first| first..end)
        })
        .collect()
}

/// Return the statement range at a UTF-8 byte offset, trimmed to the statement's
/// own text (leading whitespace/comments and trailing whitespace excluded). A cursor
/// in whitespace between statements selects the preceding statement; comment text
/// is never a statement location.
pub fn statement_range_at_byte_offset(sql: &str, driver: DriverType, offset: usize) -> Option<Range<usize>> {
    let offset = offset.min(sql.len());
    let ranges = raw_statement_ranges(sql, driver).0;
    let in_comment = cursor_is_in_comment(sql, driver, offset);
    let mut preceding = None;
    let mut following = None;
    for range in ranges {
        if !has_sql_content(&sql[range.clone()], driver) {
            continue;
        }
        let first = first_sql_byte(sql, range.clone(), driver)?;
        if in_comment && first > offset {
            return None;
        }
        let end = range.start + sql[range.clone()].trim_end().len();
        if first <= offset && offset <= range.end {
            return Some(first..end);
        }
        if range.end < offset {
            preceding = Some(first..end);
        } else if first > offset && following.is_none() {
            following = Some(first..end);
        }
    }
    if in_comment {
        return None;
    }
    preceding.or(following)
}

pub(super) fn has_sql_content(sql: &str, driver: DriverType) -> bool {
    first_sql_byte(sql, 0..sql.len(), driver).is_some()
}

/// First byte in `range` that is neither whitespace nor comment.
fn first_sql_byte(sql: &str, range: Range<usize>, driver: DriverType) -> Option<usize> {
    let bytes = sql.as_bytes();
    let mut index = range.start;
    while index < range.end {
        if bytes[index].is_ascii_whitespace() {
            index += 1;
        } else if let Some(end) = comment_end_for_driver(bytes, index, driver) {
            index = end;
        } else {
            return Some(index);
        }
    }
    None
}

fn cursor_is_in_comment(sql: &str, driver: DriverType, offset: usize) -> bool {
    let bytes = sql.as_bytes();
    let backslash_escapes = backslash_escapes_for_driver(driver);
    let mut index = 0;
    while index < bytes.len() && index <= offset {
        if let Some(end) = comment_end_for_driver(bytes, index, driver) {
            if offset < end {
                return true;
            }
            index = end;
        } else if let Some(end) = special_token_end_for_driver(bytes, index, driver, backslash_escapes) {
            index = end;
        } else {
            index += sql[index..].chars().next().map_or(1, char::len_utf8);
        }
    }
    false
}

#[cfg(test)]
#[path = "tests/safety_statement_ranges_tests.rs"]
mod tests;
