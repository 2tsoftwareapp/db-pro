//! Rows picked in a result grid by their row numbers.

use std::collections::BTreeSet;

/// Rows are named by their position in the loaded result, so sorting does not move the selection.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct RowSelection {
    anchor: Option<usize>,
    rows: BTreeSet<usize>,
}

/// What a click on a row number does to the rows picked before it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RowClick {
    Replace,
    /// Everything between the last clicked row and this one.
    Extend,
    Toggle,
}

impl RowClick {
    pub(super) fn from_modifiers(modifiers: gpui_kit::Modifiers, cx: &gpui_kit::App) -> Self {
        if modifiers.shift {
            Self::Extend
        } else if modifiers.secondary(cx) {
            Self::Toggle
        } else {
            Self::Replace
        }
    }
}

impl RowSelection {
    /// `position_of` tells where a row is on screen and `row_at` which row is there.
    pub(super) fn click(
        &mut self,
        row: usize,
        click: RowClick,
        position_of: impl Fn(usize) -> Option<usize>,
        row_at: impl Fn(usize) -> Option<usize>,
    ) {
        match click {
            RowClick::Replace => {
                self.rows.clear();
                self.rows.insert(row);
                self.anchor = Some(row);
            }
            RowClick::Toggle => {
                if !self.rows.remove(&row) {
                    self.rows.insert(row);
                }
                self.anchor = Some(row);
            }
            RowClick::Extend => {
                let anchor = self.anchor.unwrap_or(row);
                let (Some(from), Some(to)) = (position_of(anchor), position_of(row)) else {
                    return;
                };
                self.rows = (from.min(to)..=from.max(to)).filter_map(row_at).collect();
                self.anchor = Some(anchor);
            }
        }
    }

    pub(super) fn clear(&mut self) {
        *self = Self::default();
    }

    pub(super) fn contains(&self, row: usize) -> bool {
        self.rows.contains(&row)
    }

    pub(super) fn len(&self) -> usize {
        self.rows.len()
    }

    pub(super) fn rows(&self) -> &BTreeSet<usize> {
        &self.rows
    }
}

#[cfg(test)]
#[path = "tests/row_selection_tests.rs"]
mod tests;
