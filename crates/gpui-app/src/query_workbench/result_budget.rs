//! Caps the memory one query tab keeps for result rows.

use std::mem::size_of;

use db_pro_protocol::{UiCell, UiQueryExecutionOutput};

/// Drops the rows that do not fit in `budget` bytes, counted across every statement of the run.
/// Returns how many rows were kept when any were dropped. The first row always stays, so one
/// very wide row never shows as an empty result.
pub(super) fn cap_rows(output: &mut UiQueryExecutionOutput, budget: usize) -> Option<usize> {
    let mut used = 0usize;
    let mut kept = 0usize;
    let mut dropped = false;
    for result in output
        .statements
        .iter_mut()
        .filter_map(|statement| statement.result_set.as_mut())
    {
        let fitting = result
            .rows
            .iter()
            .enumerate()
            .take_while(|(index, row)| {
                used = used.saturating_add(row_bytes(row));
                used <= budget || (kept == 0 && *index == 0)
            })
            .count();
        kept += fitting;
        if fitting < result.rows.len() {
            dropped = true;
            result.rows.truncate(fitting);
            result.rows.shrink_to_fit();
            result.row_count = fitting as u64;
        }
    }
    dropped.then_some(kept)
}

fn row_bytes(row: &[UiCell]) -> usize {
    let text: usize = row
        .iter()
        .map(|cell| match cell {
            UiCell::Null | UiCell::Boolean(_) => 0,
            UiCell::Number(value) | UiCell::Text(value) | UiCell::Json(value) | UiCell::Bytes(value) => value.len(),
        })
        .sum();
    size_of::<Vec<UiCell>>() + std::mem::size_of_val(row) + text
}

#[cfg(test)]
#[path = "tests/result_budget_tests.rs"]
mod tests;
