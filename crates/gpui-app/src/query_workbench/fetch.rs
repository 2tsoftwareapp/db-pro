use db_pro_core::domain::{
    connection::DriverType,
    history::QuerySource,
    safety::{classify_statement_safety_for_driver, split_statements_for_driver, StatementSafety},
};
use db_pro_protocol::UiCommand;

use super::result_pager::ResultPages;

pub(super) const ROW_LIMIT_OPTIONS: [Option<u64>; 6] = [Some(100), Some(200), Some(500), Some(1000), Some(5000), None];
pub(super) const FETCH_ALL_CONFIRMATION_THRESHOLD: usize = 100_000;

pub(super) fn row_limit_index(limit: Option<u64>) -> usize {
    ROW_LIMIT_OPTIONS
        .iter()
        .position(|option| *option == limit)
        .unwrap_or(1)
}

pub(super) fn is_fetchable(sql: &str, driver: DriverType, is_script: bool) -> bool {
    !is_script
        && split_statements_for_driver(sql, driver).len() == 1
        && classify_statement_safety_for_driver(sql, driver) == Some(StatementSafety::Read)
}

pub(super) fn next_row_limit(current_rows: usize, page_size: Option<u64>) -> Option<u64> {
    Some((current_rows as u64).saturating_add(page_size?.max(1)))
}

pub(super) fn needs_fetch_all_confirmation(current_rows: Option<usize>) -> bool {
    current_rows.is_none_or(|rows| rows >= FETCH_ALL_CONFIRMATION_THRESHOLD)
}

impl super::QueryWorkbench {
    pub(super) fn fetch_next_page(&mut self) {
        let tab = self.active_tab();
        if tab.running_request.is_some()
            || !tab.query_result_truncated
            || tab.result_capped
            || tab.fetchable_query.is_none()
        {
            return;
        }
        let rows = tab
            .output
            .as_ref()
            .and_then(|output| output.statements.get(tab.selected_statement))
            .and_then(|statement| statement.result_set.as_ref())
            .map_or(0, |result| result.rows.len());
        let next_limit = super::fetch::next_row_limit(rows, Some(tab.fetch_page_size.unwrap_or(200)));
        if let Some(max_rows) = next_limit {
            self.dispatch_fetch_query(Some(max_rows));
        }
    }

    pub(super) fn request_fetch_all(&mut self) {
        let tab = self.active_tab_mut();
        if tab.query_result_truncated
            && !tab.result_capped
            && tab.fetchable_query.is_some()
            && tab.running_request.is_none()
        {
            let current_rows = tab
                .output
                .as_ref()
                .and_then(|output| output.statements.get(tab.selected_statement))
                .and_then(|statement| statement.result_set.as_ref())
                .map(|result| result.rows.len());
            if needs_fetch_all_confirmation(current_rows) {
                tab.pending_fetch_all = true;
            } else {
                tab.pending_fetch_all = false;
                self.dispatch_fetch_query(None);
            }
        }
    }

    pub(super) fn cancel_fetch_all(&mut self) {
        self.active_tab_mut().pending_fetch_all = false;
    }

    pub(super) fn confirm_fetch_all(&mut self) {
        let tab = self.active_tab_mut();
        if !tab.pending_fetch_all || !tab.query_result_truncated || tab.result_capped || tab.fetchable_query.is_none() {
            return;
        }
        tab.pending_fetch_all = false;
        self.dispatch_fetch_query(None);
    }

    fn dispatch_fetch_query(&mut self, max_rows: Option<u64>) {
        if !self.check_run_guards() {
            return;
        }
        let tab = self.active_tab();
        let Some(query) = tab.fetchable_query.clone() else {
            return;
        };
        let driver = super::driver_type(&self.connection.driver);
        if !driver.is_some_and(|driver| is_fetchable(&query.sql, driver, query.origin.is_script)) {
            return;
        }
        let tab_id = tab.id.clone();
        let page_size = tab.fetch_page_size;
        let request_id = self.bridge.next_request_id();
        let command = UiCommand::RunQuery {
            request_id,
            connection_id: self.connection.id.clone(),
            sql: query.sql.clone(),
            params: query.params.clone(),
            max_rows,
            schema: query.schema.clone(),
            session_id: Some(tab_id.clone()),
            // The statement is in history already; this only reads further into it.
            source: QuerySource::App,
        };
        if self.bridge.send(command).is_err() {
            return;
        }
        let tab = self.active_tab_mut();
        tab.running_request = Some(request_id);
        tab.begin_section_runs(&query.origin);
        // Clamped to the last page once the rows arrive.
        tab.pending_result_page = Some(max_rows.map_or(usize::MAX, |rows| {
            let page_size = ResultPages::new(page_size).page_size;
            usize::try_from(rows).map_or(usize::MAX, |rows| rows.saturating_sub(1) / page_size)
        }));
        tab.running_text_version = Some(tab.text_version);
        tab.running_query_origin = Some(query.origin.clone());
        tab.running_sql = query.sql.clone();
        tab.running_started_at = Some(std::time::Instant::now());
        tab.fetchable_query = Some(query);
        tab.fetch_page_size = page_size;
        tab.query_result_truncated = false;
        tab.pending_fetch_all = false;
        tab.error = None;
        tab.status = if max_rows.is_some() {
            "Fetching next page…".to_owned()
        } else {
            "Fetching all rows…".to_owned()
        };
    }
}

#[cfg(test)]
#[path = "tests/fetch_tests.rs"]
mod tests;
