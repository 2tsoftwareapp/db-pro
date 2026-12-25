//! Pages of an open table, read from the server one at a time.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct TablePages {
    pub(super) offset: u64,
    pub(super) page_size: u64,
    pub(super) total_rows: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PageMove {
    First,
    Previous,
    Next,
    Last,
}

/// Page sizes offered below the grid.
pub(super) const PAGE_SIZES: [u64; 6] = [25, 50, 100, 200, 500, 1000];

impl TablePages {
    /// Zero-based.
    pub(super) fn page(self) -> u64 {
        self.offset / self.page_size.max(1)
    }

    pub(super) fn count(self) -> u64 {
        self.total_rows.div_ceil(self.page_size.max(1)).max(1)
    }

    /// Offset of the page the move leads to, or `None` when there is no such page.
    pub(super) fn target(self, page_move: PageMove) -> Option<u64> {
        let (page, last) = (self.page(), self.count() - 1);
        let target = match page_move {
            PageMove::First if page > 0 => 0,
            PageMove::Previous if page > 0 => page - 1,
            PageMove::Next if page < last => page + 1,
            PageMove::Last if page < last => last,
            _ => return None,
        };
        Some(target * self.page_size)
    }

    /// The same first row under another page size.
    pub(super) fn resized(self, page_size: u64) -> u64 {
        self.offset / page_size.max(1) * page_size
    }
}

/// `Showing 1–50 of 14,820 rows`; `matching` counts what the quick search left of the page.
pub(super) fn rows_summary(pages: TablePages, loaded: usize, matching: usize) -> String {
    if loaded == 0 {
        return "No rows".to_owned();
    }
    let first = pages.offset + 1;
    let last = pages.offset + loaded as u64;
    let total = grouped(pages.total_rows);
    let noun = if pages.total_rows == 1 { "row" } else { "rows" };
    let shown = format!("Showing {}–{} of {total} {noun}", grouped(first), grouped(last));
    if matching == loaded {
        shown
    } else {
        format!("{shown} · {matching} match on this page")
    }
}

/// `14820` as `14,820`.
pub(super) fn grouped(number: u64) -> String {
    let digits = number.to_string();
    let mut text = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

#[cfg(test)]
#[path = "tests/table_pages_tests.rs"]
mod tests;
