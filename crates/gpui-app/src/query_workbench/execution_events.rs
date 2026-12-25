//! Applies runtime execution events to the tab that issued the request.

use std::rc::Rc;

use db_pro_protocol::{RequestId, UiEvent, UiQueryExecutionOutput, UiQueryResult, UiStatementOutput};
use gpui_kit::Context;

use super::{
    query_origin::QueryOrigin,
    result_state::{build_messages, statement_summary, QueryMessage, MAX_MESSAGE_LINES},
    QueryWorkbench,
};

impl QueryWorkbench {
    pub(super) fn apply_pending_editor_location(&mut self, window: &mut gpui_kit::Window, cx: &mut Context<Self>) {
        for tab in &mut self.tabs {
            if !tab.clear_diagnostic_pending && tab.pending_editor_jump.is_none() {
                continue;
            }
            let editor = tab.editor.clone();
            if tab.clear_diagnostic_pending {
                editor.update(cx, |state, _| {
                    if let Some(diagnostics) = state.diagnostics_mut() {
                        diagnostics.clear();
                    }
                });
                tab.clear_diagnostic_pending = false;
            }
            let Some((line, column, message)) = tab.pending_editor_jump.take() else {
                continue;
            };
            let text = editor.read(cx).value().to_string();
            let (editor_position, diagnostic_range) = editor_error_positions(&text, line, column);
            editor.update(cx, |state, cx| {
                state.set_cursor_position(editor_position, window, cx);
                let text = state.text().clone();
                if let Some(diagnostics) = state.diagnostics_mut() {
                    diagnostics.reset(&text);
                    diagnostics.push(lsp_types::Diagnostic {
                        range: diagnostic_range,
                        severity: Some(lsp_types::DiagnosticSeverity::ERROR),
                        message,
                        ..Default::default()
                    });
                }
            });
        }
    }

    pub(super) fn on_execution_event(&mut self, event: &UiEvent) -> bool {
        let Some(request_id) = execution_request_id(event) else {
            return false;
        };
        let Some(index) = self.tabs.iter().position(|tab| tab.running_request == Some(request_id)) else {
            return false;
        };
        self.settle_execution_transaction(index, event);
        let origin = self.tabs[index].running_query_origin.take();
        self.log_execution_messages(index, event, origin.as_ref());
        self.with_active_tab(index, |this| {
            this.apply_execution_event(event, origin.as_ref());
            this.dispatch_pending_manual_query();
        });
        true
    }

    /// Runs `action` with the tab at `index` active, then restores the active tab.
    fn with_active_tab(&mut self, index: usize, action: impl FnOnce(&mut Self)) {
        let active_index = std::mem::replace(&mut self.active_tab_index, index);
        action(self);
        self.active_tab_index = active_index;
    }

    fn log_execution_messages(&mut self, index: usize, event: &UiEvent, origin: Option<&QueryOrigin>) {
        match event {
            UiEvent::QueryMultiCompleted { output, .. } => self.append_messages(index, output, origin),
            UiEvent::QueryCompleted { result, messages, .. } => {
                let message = (!messages.is_empty()).then(|| messages.join("\n"));
                self.append_messages(index, &single_statement_output(result, message), origin);
            }
            _ => {
                if let Some(error) = execution_failure(event, origin) {
                    self.log_execution_failure(index, error);
                }
            }
        }
    }

    fn log_execution_failure(&mut self, index: usize, error: String) {
        let tab = &self.tabs[index];
        let message = QueryMessage {
            timestamp_ms: now_ms(),
            statement: statement_summary(&tab.running_sql),
            duration_ms: tab
                .running_started_at
                .map_or(0, |start| start.elapsed().as_millis() as u64),
            row_summary: None,
            server_messages: Vec::new(),
            error: Some(error),
        };
        self.push_messages(index, [message]);
    }

    fn apply_execution_event(&mut self, event: &UiEvent, origin: Option<&QueryOrigin>) {
        match event {
            UiEvent::QueryCompleted {
                request_id,
                result,
                truncated,
                ..
            } => {
                self.on_single_query_completed(*request_id, result, *truncated);
            }
            UiEvent::QueryMultiCompleted { request_id, output } => {
                self.on_query_completed(*request_id, output, false);
            }
            UiEvent::QueryFailedDetailed {
                code,
                message,
                position,
                ..
            } => {
                let location = error_location(*position, origin);
                let tab = self.active_tab_mut();
                let is_current_text = tab.running_text_version == Some(tab.text_version);
                tab.pending_editor_jump = location
                    .filter(|_| is_current_text)
                    .map(|(line, column)| (line, column, format!("{code}: {message}")));
                self.on_query_failed(format_query_error(code, message, *position, location));
            }
            UiEvent::QueryFailed { message, .. } => {
                self.on_query_failed(message.clone());
            }
            UiEvent::QueryCancelled { .. } => self.on_query_cancelled(),
            _ => {}
        }
    }

    fn on_query_cancelled(&mut self) {
        let tab = self.active_tab_mut();
        tab.running_request = None;
        tab.status = "Query cancelled".to_owned();
        self.reload_query_history();
    }

    /// Sends the query that waited for `BEGIN`, or drops it when the transaction did not open.
    fn dispatch_pending_manual_query(&mut self) {
        let tab = self.active_tab_mut();
        if tab.in_transaction {
            if let Some(query) = tab.pending_manual_query.take() {
                self.dispatch(query);
            }
        } else if tab.running_request.is_none() {
            tab.pending_manual_query = None;
        }
    }

    fn settle_execution_transaction(&mut self, index: usize, event: &UiEvent) {
        let output = match event {
            UiEvent::QueryMultiCompleted { output, .. } => Some(output),
            _ => None,
        };
        let succeeded = match event {
            UiEvent::QueryCompleted { .. } => true,
            UiEvent::QueryMultiCompleted { output, .. } => {
                !output.statements.iter().any(|statement| statement.error.is_some())
            }
            _ => false,
        };
        if let Some(request_id) = self.tabs[index].running_request {
            self.tabs[index].settle_transaction(request_id, output, succeeded);
        }
    }

    fn append_messages(
        &mut self,
        index: usize,
        output: &UiQueryExecutionOutput,
        origin: Option<&super::query_origin::QueryOrigin>,
    ) {
        let (Some(origin), Some(driver)) = (origin, super::driver_type(&self.connection.driver)) else {
            return;
        };
        let messages = build_messages(&self.tabs[index].running_sql, driver, output, now_ms(), origin);
        self.push_messages(index, messages);
    }

    /// Appends to the tab's message log, keeping only the newest `MAX_MESSAGE_LINES`.
    fn push_messages(&mut self, index: usize, messages: impl IntoIterator<Item = QueryMessage>) {
        let log = &mut self.tabs[index].messages;
        log.extend(messages);
        let excess = log.len().saturating_sub(MAX_MESSAGE_LINES);
        log.drain(..excess);
    }

    fn on_single_query_completed(&mut self, request_id: RequestId, result: &UiQueryResult, truncated: bool) -> bool {
        let message = result
            .columns
            .is_empty()
            .then(|| format!("{} rows affected", result.row_count));
        let output = single_statement_output(result, message);
        self.on_query_completed(request_id, &output, truncated)
    }

    fn on_query_completed(&mut self, request_id: RequestId, output: &UiQueryExecutionOutput, truncated: bool) -> bool {
        let tab = self.active_tab_mut();
        tab.running_request = None;
        let has_errors = output.statements.iter().any(|statement| statement.error.is_some());
        tab.output = Some(Rc::new(output.clone()));
        tab.output_request = Some(request_id);
        tab.selected_statement = first_result_statement(output).unwrap_or(0);
        tab.result_table = None;
        tab.result_table_key = None;
        tab.query_result_truncated = truncated;
        if !truncated {
            tab.fetchable_query = None;
            tab.fetch_page_size = None;
        }
        tab.error = None;
        tab.status = if has_errors {
            format!("Completed with errors in {} ms", output.total_duration_ms)
        } else {
            format!("Completed in {} ms", output.total_duration_ms)
        };
        self.reload_query_history();
        true
    }

    fn on_query_failed(&mut self, message: String) -> bool {
        let tab = self.active_tab_mut();
        tab.running_request = None;
        tab.error = Some(message);
        tab.status = "Query failed".to_owned();
        self.reload_query_history();
        true
    }
}

fn execution_request_id(event: &UiEvent) -> Option<RequestId> {
    match event {
        UiEvent::QueryCompleted { request_id, .. }
        | UiEvent::QueryMultiCompleted { request_id, .. }
        | UiEvent::QueryFailedDetailed { request_id, .. }
        | UiEvent::QueryFailed { request_id, .. }
        | UiEvent::QueryCancelled { request_id } => Some(*request_id),
        _ => None,
    }
}

fn execution_failure(event: &UiEvent, origin: Option<&QueryOrigin>) -> Option<String> {
    match event {
        UiEvent::QueryFailedDetailed {
            code,
            message,
            position,
            ..
        } => Some(format_query_error(
            code,
            message,
            *position,
            error_location(*position, origin),
        )),
        UiEvent::QueryFailed { message, .. } => Some(message.clone()),
        UiEvent::QueryCancelled { .. } => Some("Query cancelled".to_owned()),
        _ => None,
    }
}

fn error_location(position: Option<usize>, origin: Option<&QueryOrigin>) -> Option<(usize, usize)> {
    position
        .zip(origin)
        .and_then(|(position, origin)| origin.line_column(position))
}

fn single_statement_output(result: &UiQueryResult, message: Option<String>) -> UiQueryExecutionOutput {
    let has_result_set = !result.columns.is_empty();
    UiQueryExecutionOutput {
        statements: vec![UiStatementOutput {
            statement_index: 0,
            result_set: has_result_set.then(|| result.clone()),
            affected_rows: (!has_result_set).then_some(result.row_count),
            duration_ms: result.duration_ms,
            message,
            error: None,
        }],
        total_duration_ms: result.duration_ms,
    }
}

fn now_ms() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| duration.as_millis())
}

fn editor_error_positions(text: &str, line: usize, column: usize) -> (lsp_types::Position, lsp_types::Range) {
    let line_index = line.saturating_sub(1);
    let line_text = text.lines().nth(line_index).unwrap_or("");
    let chars: Vec<char> = line_text.chars().collect();
    let cursor_char = column.saturating_sub(1).min(chars.len());
    let marker_char = if cursor_char == chars.len() && cursor_char > 0 {
        cursor_char - 1
    } else {
        cursor_char
    };
    let utf16_column =
        |char_index: usize| -> u32 { chars.iter().take(char_index).map(|ch| ch.len_utf16() as u32).sum() };
    let cursor = lsp_types::Position::new(line_index as u32, utf16_column(cursor_char));
    let range = lsp_types::Range::new(
        lsp_types::Position::new(line_index as u32, utf16_column(marker_char)),
        lsp_types::Position::new(line_index as u32, utf16_column((marker_char + 1).min(chars.len()))),
    );
    (cursor, range)
}

fn format_query_error(code: &str, message: &str, position: Option<usize>, location: Option<(usize, usize)>) -> String {
    match position {
        Some(position) => match location {
            Some((line, column)) => format!("{code}: {message} (line {line}, column {column})"),
            None => format!("{code}: {message} (position {position})"),
        },
        None => format!("{code}: {message}"),
    }
}

fn first_result_statement(output: &UiQueryExecutionOutput) -> Option<usize> {
    output
        .statements
        .iter()
        .position(|statement| statement.result_set.is_some())
}
