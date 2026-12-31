//! Statements of the open script as numbered sections, and what the latest runs
//! did to each of them.

use std::{
    collections::HashMap,
    ops::Range,
    time::{Duration, Instant},
};

use db_pro_core::domain::{
    connection::DriverType,
    safety::{split_statements_for_driver, statement_ranges_for_driver},
};

/// Identity of a statement across runs: its text, plus which copy of that text
/// it is. Editing a statement changes the key, so an old outcome never sticks to
/// SQL that did not produce it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) struct StatementKey {
    text: String,
    copy: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct StatementSection {
    /// One-based number shown as `§n`.
    pub(super) number: usize,
    /// Captured separately because running a section excludes its heading from the SQL.
    pub(super) title: Option<String>,
    pub(super) key: StatementKey,
    /// Byte range of the statement text, without its trailing separator.
    pub(super) range: Range<usize>,
    /// Zero-based rows of the section, including the comments directly above it.
    pub(super) rows: Range<usize>,
}

impl StatementSection {
    pub(super) fn text(&self) -> &str {
        &self.key.text
    }
}

fn result_title(before: &str) -> Option<String> {
    let (above, indent) = before.rsplit_once('\n')?;
    if !indent.trim().is_empty() {
        return None;
    }
    let line = above.rsplit('\n').next()?.trim();
    let title = line.strip_prefix("--")?.trim_start().strip_prefix("title:")?.trim();
    (!title.is_empty()).then(|| title.to_owned())
}

pub(super) fn statement_sections(buffer: &str, driver: Option<DriverType>) -> Vec<StatementSection> {
    let Some(driver) = driver.filter(|driver| *driver != DriverType::MongoDb) else {
        return Vec::new();
    };
    let line_starts = std::iter::once(0)
        .chain(buffer.match_indices('\n').map(|(index, _)| index + 1))
        .collect::<Vec<_>>();
    let row_of = |offset: usize| line_starts.partition_point(|start| *start <= offset) - 1;
    let is_blank = |row: usize| {
        let end = line_starts.get(row + 1).copied().unwrap_or(buffer.len());
        buffer[line_starts[row]..end].trim().is_empty()
    };
    let mut copies: HashMap<&str, usize> = HashMap::new();
    let mut first_free_row = 0;
    statement_ranges_for_driver(buffer, driver)
        .into_iter()
        .enumerate()
        .map(|(index, range)| {
            let text = &buffer[range.clone()];
            let copy = copies.entry(text).or_default();
            let key = StatementKey {
                text: text.to_owned(),
                copy: *copy,
            };
            *copy += 1;
            let mut start_row = row_of(range.start);
            let title = result_title(&buffer[..range.start]);
            while start_row > first_free_row && !is_blank(start_row - 1) {
                start_row -= 1;
            }
            let end_row = row_of(range.end.saturating_sub(1).max(range.start)) + 1;
            first_free_row = end_row;
            StatementSection {
                number: index + 1,
                title,
                key,
                range,
                rows: start_row..end_row,
            }
        })
        .collect()
}

/// Section the cursor belongs to: the one that covers it, else the one before it.
pub(super) fn section_at(sections: &[StatementSection], cursor: usize) -> Option<&StatementSection> {
    sections
        .iter()
        .rev()
        .find(|section| section.range.start <= cursor)
        .or_else(|| sections.first())
}

/// Sections that lie inside an executed byte range, in execution order.
pub(super) fn sections_in(sections: &[StatementSection], range: &Range<usize>) -> Vec<StatementSection> {
    sections
        .iter()
        .filter(|section| range.start <= section.range.start && section.range.end <= range.end)
        .cloned()
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum StatementRun {
    Queued,
    Running { since: Instant },
    Done { elapsed: Duration, rows: Option<u64> },
    Failed { line: Option<usize> },
}

/// Outcome of the latest run of each statement that is still in the editor.
#[derive(Debug, Default)]
pub(super) struct StatementRuns(HashMap<StatementKey, StatementRun>);

impl StatementRuns {
    pub(super) fn get(&self, key: &StatementKey) -> Option<StatementRun> {
        self.0.get(key).copied()
    }

    pub(super) fn retain_sections(&mut self, sections: &[StatementSection]) {
        self.0
            .retain(|key, _| sections.iter().any(|section| section.key == *key));
    }

    /// The first statement runs, the rest wait.
    pub(super) fn begin(&mut self, targets: &[StatementSection], now: Instant) {
        for (index, target) in targets.iter().enumerate() {
            let state = if index == 0 {
                StatementRun::Running { since: now }
            } else {
                StatementRun::Queued
            };
            self.0.insert(target.key.clone(), state);
        }
    }

    /// The statement at `index` started, so every one before it has finished.
    pub(super) fn advance(&mut self, targets: &[StatementSection], index: usize, now: Instant) {
        for target in targets.iter().take(index) {
            if let Some(StatementRun::Running { since }) = self.get(&target.key) {
                self.set(
                    target,
                    StatementRun::Done {
                        elapsed: now - since,
                        rows: None,
                    },
                );
            }
        }
        if let Some(target) = targets.get(index) {
            if self.get(&target.key) == Some(StatementRun::Queued) {
                self.set(target, StatementRun::Running { since: now });
            }
        }
    }

    pub(super) fn set(&mut self, target: &StatementSection, run: StatementRun) {
        self.0.insert(target.key.clone(), run);
    }

    /// Forget statements that did not finish: a cancelled or failed run reached
    /// no outcome for them.
    pub(super) fn drop_unfinished(&mut self, targets: &[StatementSection]) {
        for target in targets {
            if matches!(
                self.get(&target.key),
                Some(StatementRun::Queued | StatementRun::Running { .. })
            ) {
                self.0.remove(&target.key);
            }
        }
    }

    pub(super) fn clear(&mut self, targets: &[StatementSection]) {
        for target in targets {
            self.0.remove(&target.key);
        }
    }

    pub(super) fn running_index(&self, targets: &[StatementSection]) -> Option<usize> {
        targets
            .iter()
            .position(|target| matches!(self.get(&target.key), Some(StatementRun::Running { .. })))
    }
}

/// Byte offset of each executed statement inside the executed text. The split
/// keeps leading comments, so these differ from the section ranges.
pub(super) fn executed_statements(sql: &str, driver: DriverType) -> Vec<(usize, String)> {
    let mut search_from = 0;
    split_statements_for_driver(sql, driver)
        .into_iter()
        .map(|statement| {
            let offset = sql
                .get(search_from..)
                .and_then(|tail| tail.find(&statement))
                .map_or(search_from, |relative| search_from + relative);
            search_from = offset + statement.len();
            (offset, statement)
        })
        .collect()
}

pub(super) fn result_metric(rows: Option<u64>, elapsed: Duration) -> String {
    let time = format_elapsed(elapsed);
    match rows {
        Some(rows) => format!("{rows} rows · {time}"),
        None => time,
    }
}

/// `<1 ms`, `14 ms`, `1.4 s` or `2 m 05 s`: whole milliseconds are the finest
/// unit the drivers report.
pub(super) fn format_elapsed(elapsed: Duration) -> String {
    let millis = elapsed.as_millis();
    if millis == 0 {
        return "<1 ms".to_owned();
    }
    if millis < 1_000 {
        return format!("{millis} ms");
    }
    if millis < 60_000 {
        return format!("{}.{} s", millis / 1_000, millis % 1_000 / 100);
    }
    format!("{} m {:02} s", millis / 60_000, millis % 60_000 / 1_000)
}

#[cfg(test)]
#[path = "tests/statement_sections_tests.rs"]
mod tests;
