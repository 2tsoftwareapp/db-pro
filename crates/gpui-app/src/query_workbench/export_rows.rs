//! Which rows an export writes: the choices, their counts and why one is not available.

use db_pro_protocol::{UiCell, UiExportSource, UiQueryResult};

use super::table_pages::grouped;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ExportScope {
    Selected,
    /// Loaded rows that match the quick filter.
    Matching,
    Loaded,
    /// Read again from the database, without a row limit.
    Complete,
}

/// The rows the open result or table can export.
pub(super) struct ExportRows<'a> {
    pub(super) result: &'a UiQueryResult,
    /// Loaded rows in the order on screen; `None` keeps the order they came in.
    pub(super) order: Option<&'a [usize]>,
    /// Rows that match the quick filter, in the order on screen; `None` without a filter.
    pub(super) matching: Option<&'a [usize]>,
    pub(super) selected: Vec<usize>,
    /// `true` when `selected` comes from rows the user explicitly ticked, rather than merely
    /// having a cell focused there; even one ticked row is then a deliberate choice to export.
    pub(super) explicit: bool,
    /// Rows the database holds, when that is known.
    pub(super) total: Option<u64>,
    /// How to read every row, or why that cannot be done now.
    pub(super) complete: Result<UiExportSource, &'static str>,
}

impl ExportRows<'_> {
    pub(super) fn scopes(&self) -> Vec<ExportScope> {
        let mut scopes = vec![ExportScope::Selected];
        if self.matching.is_some() {
            scopes.push(ExportScope::Matching);
        }
        scopes.extend([ExportScope::Loaded, ExportScope::Complete]);
        scopes
    }

    /// Rows the scope writes; `None` when only the database can tell.
    pub(super) fn count(&self, scope: ExportScope) -> Option<u64> {
        match scope {
            ExportScope::Selected => Some(self.selected.len() as u64),
            ExportScope::Matching => Some(self.matching.map_or(self.result.rows.len(), <[usize]>::len) as u64),
            ExportScope::Loaded => Some(self.result.rows.len() as u64),
            ExportScope::Complete => self.total,
        }
    }

    /// Why the scope cannot be exported now.
    pub(super) fn blocker(&self, scope: ExportScope) -> Option<&'static str> {
        match scope {
            ExportScope::Selected if self.selected.is_empty() => {
                Some("Click a row number to select it. Shift adds a range, Ctrl or Cmd one row.")
            }
            ExportScope::Matching if self.count(scope) == Some(0) => Some("No loaded row matches the filter."),
            ExportScope::Complete => self.complete.as_ref().err().copied(),
            _ => None,
        }
    }

    /// Loaded rows of the scope. A complete export has these rows too, so they serve as its preview.
    pub(super) fn indices(&self, scope: ExportScope) -> Box<dyn Iterator<Item = usize> + '_> {
        let listed = match scope {
            ExportScope::Selected => Some(self.selected.as_slice()),
            ExportScope::Matching => self.matching,
            ExportScope::Loaded => self.order,
            ExportScope::Complete => None,
        };
        match listed {
            Some(rows) => Box::new(rows.iter().copied()),
            None => Box::new(0..self.result.rows.len()),
        }
    }

    pub(super) fn cells(&self, scope: ExportScope) -> impl Iterator<Item = &Vec<UiCell>> {
        self.indices(scope).filter_map(|row| self.result.rows.get(row))
    }

    /// The grid keeps only the start of very long values; a file must not end up with those.
    pub(super) fn has_shortened_values(&self, scope: ExportScope) -> bool {
        self.cells(scope).any(|row| row.iter().any(UiCell::is_truncated))
    }

    /// `12 selected rows`, `17 loaded rows`, `all 14,820 rows`.
    pub(super) fn describe(&self, scope: ExportScope) -> String {
        let kind = match scope {
            ExportScope::Selected => "selected",
            ExportScope::Matching => "matching",
            ExportScope::Loaded => "loaded",
            ExportScope::Complete => {
                return self.total.map_or_else(
                    || "the complete result".to_owned(),
                    |total| format!("all {}", rows_label(total)),
                );
            }
        };
        let count = self.count(scope).unwrap_or(0);
        format!("{} {kind} {}", grouped(count), row_word(count))
    }
}

/// Positions in the order on screen, for rows that were picked in any order.
pub(super) fn in_screen_order(
    picked: &std::collections::BTreeSet<usize>,
    shown: Option<&[usize]>,
    loaded: usize,
) -> Vec<usize> {
    match shown {
        Some(shown) if !picked.is_empty() => shown.iter().copied().filter(|row| picked.contains(row)).collect(),
        Some(_) => Vec::new(),
        None => picked.iter().copied().filter(|row| *row < loaded).collect(),
    }
}

pub(super) fn row_word(count: u64) -> &'static str {
    if count == 1 {
        "row"
    } else {
        "rows"
    }
}

/// `1 row`, `14,820 rows`.
pub(super) fn rows_label(count: u64) -> String {
    format!("{} {}", grouped(count), row_word(count))
}

#[cfg(test)]
#[path = "tests/export_rows_tests.rs"]
mod tests;
