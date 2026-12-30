//! Applies runtime execution events to the tab that issued the request.

use std::rc::Rc;

use db_pro_protocol::{RequestId, UiEvent, UiQueryExecutionOutput, UiQueryResult, UiStatementOutput};
use gpui_kit::Context;

use super::{
    query_failure::ReportedError,
    query_origin::QueryOrigin,
    result_state::{build_messages, statement_summary, MessageTag, QueryMessage, MAX_MESSAGE_LINES},
    statement_sections::format_elapsed,
    OutputTab, QueryWorkbench,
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
        if let UiEvent::QueryStatementStarted {
            request_id,
            statement_index,
        } = event
        {
            let tab = self
                .tabs
                .iter()
                .position(|tab| tab.running_request == Some(*request_id));
            if let Some(tab_index) = tab {
                self.on_statement_started(tab_index, *statement_index);
            }
            return tab.is_some();
        }
        let Some(request_id) = execution_request_id(event) else {
            return false;
        };
        let Some(index) = self.tabs.iter().position(|tab| tab.running_request == Some(request_id)) else {
            return false;
        };
        let open_before = self.tabs[index].in_transaction;
        self.settle_execution_transaction(index, event);
        self.record_ledger_steps(index, event, open_before);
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
            UiEvent::QueryCancelled { .. } => self.log_execution_cancelled(index),
            _ => {
                if let Some(error) = execution_failure(event, origin) {
                    self.log_execution_failure(index, error);
                }
            }
        }
    }

    /// Feeds every statement this run touched into the tab's rollback ledger,
    /// and notes a lost session so the connection-wide banner can show.
    fn record_ledger_steps(&mut self, index: usize, event: &UiEvent, open_before: bool) {
        let Some(driver) = super::driver_type(&self.connection.driver) else {
            return;
        };
        let statement_sql = self.tabs[index].statement_sql.clone();
        let running_sql = self.tabs[index].running_sql.clone();
        let steps: Vec<(String, super::recovery::StepOutcome)> = match event {
            UiEvent::QueryCompleted { result, .. } => vec![(
                statement_sql.first().cloned().unwrap_or_else(|| running_sql.clone()),
                super::recovery::StepOutcome::Applied {
                    affected: Some(result.row_count),
                },
            )],
            UiEvent::QueryMultiCompleted { output, .. } => output
                .statements
                .iter()
                .filter_map(|statement| {
                    let sql = statement_sql.get(statement.statement_index)?.clone();
                    let outcome = match &statement.error {
                        Some(error) => super::recovery::StepOutcome::Failed {
                            reference: error.sqlstate.clone().unwrap_or_else(|| error.code.clone()),
                        },
                        None => super::recovery::StepOutcome::Applied {
                            affected: statement.affected_rows,
                        },
                    };
                    Some((sql, outcome))
                })
                .collect(),
            UiEvent::QueryFailedDetailed { code, sqlstate, .. } => {
                vec![(
                    running_sql.clone(),
                    super::recovery::StepOutcome::Failed {
                        reference: sqlstate.clone().unwrap_or_else(|| code.clone()),
                    },
                )]
            }
            UiEvent::QueryFailed { .. } => vec![(
                running_sql.clone(),
                super::recovery::StepOutcome::Failed {
                    reference: "QUERY_FAILED".to_owned(),
                },
            )],
            UiEvent::QueryCancelled { .. } => vec![(running_sql.clone(), super::recovery::StepOutcome::Cancelled)],
            _ => return,
        };
        let tab = &mut self.tabs[index];
        let mut open = open_before;
        for (sql, outcome) in steps {
            if sql.trim().is_empty() {
                continue;
            }
            open = tab.tx_ledger.record(&sql, outcome, open, driver);
        }
        if let Some(error) = execution_failure_report(event) {
            self.note_session_loss(&error, &running_sql);
        }
    }

    fn log_execution_cancelled(&mut self, index: usize) {
        let tab = &self.tabs[index];
        let section = tab.running_section().map(|section| section.number);
        let elapsed = tab
            .running_started_at
            .map_or_else(Default::default, |start| start.elapsed());
        let message = QueryMessage::note(MessageTag::Info, section, cancelled_message(section, elapsed), now_ms());
        self.push_messages(index, [message]);
    }

    fn log_execution_failure(&mut self, index: usize, error: String) {
        let tab = &self.tabs[index];
        let section = tab.running_section();
        let message = QueryMessage {
            timestamp_ms: now_ms(),
            tag: MessageTag::Error,
            section: section.map(|section| section.number),
            statement: statement_summary(section.map_or(tab.running_sql.as_str(), |section| section.text())),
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
                self.on_single_query_completed(*request_id, result, *truncated, origin);
            }
            UiEvent::QueryMultiCompleted { request_id, output } => {
                self.on_query_completed(*request_id, output.clone(), false, origin);
            }
            UiEvent::QueryFailedDetailed {
                code,
                message,
                position,
                sqlstate,
                hint,
                ..
            } => {
                let location = error_location(*position, origin);
                let tab = self.active_tab_mut();
                let is_current_text = tab.running_text_version == Some(tab.text_version);
                tab.pending_editor_jump = location
                    .filter(|_| is_current_text)
                    .map(|(line, column)| (line, column, format!("{code}: {message}")));
                let error = ReportedError {
                    code: code.clone(),
                    message: message.clone(),
                    position: *position,
                    sqlstate: sqlstate.clone(),
                    hint: hint.clone(),
                };
                self.on_query_failed(error, format_query_error(code, message, *position, location), origin);
            }
            UiEvent::QueryFailed { message, .. } => {
                let error = ReportedError {
                    code: "QUERY_FAILED".to_owned(),
                    message: message.clone(),
                    ..Default::default()
                };
                self.on_query_failed(error, message.clone(), origin);
            }
            UiEvent::QueryCancelled { .. } => self.on_query_cancelled(),
            _ => {}
        }
    }

    fn on_query_cancelled(&mut self) {
        let tab = self.active_tab_mut();
        tab.running_request = None;
        tab.pending_result_page = None;
        tab.abandon_section_runs();
        tab.status = "Query cancelled".to_owned();
        tab.output_tab = OutputTab::Messages;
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
    pub(super) fn push_messages(&mut self, index: usize, messages: impl IntoIterator<Item = QueryMessage>) {
        let log = &mut self.tabs[index].messages;
        log.extend(messages);
        let excess = log.len().saturating_sub(MAX_MESSAGE_LINES);
        log.drain(..excess);
    }

    fn on_single_query_completed(
        &mut self,
        request_id: RequestId,
        result: &UiQueryResult,
        truncated: bool,
        origin: Option<&QueryOrigin>,
    ) -> bool {
        let message = result
            .columns
            .is_empty()
            .then(|| format!("{} rows affected", result.row_count));
        let output = single_statement_output(result, message);
        self.on_query_completed(request_id, output, truncated, origin)
    }

    fn on_query_completed(
        &mut self,
        request_id: RequestId,
        mut output: UiQueryExecutionOutput,
        truncated: bool,
        origin: Option<&QueryOrigin>,
    ) -> bool {
        self.settle_output(&output, origin);
        let budget = self.result_memory_budget;
        let tab = self.active_tab_mut();
        tab.running_request = None;
        let has_errors = output.statements.iter().any(|statement| statement.error.is_some());
        let selected_statement = first_result_statement(&output).unwrap_or(0);
        let total_duration_ms = output.total_duration_ms;
        let capped = budget.and_then(|budget| super::result_budget::cap_rows(&mut output, budget));
        tab.result_capped = capped.is_some();
        tab.output = Some(Rc::new(output));
        tab.output_request = Some(request_id);
        tab.selected_statement = selected_statement;
        tab.result_table = None;
        tab.result_table_key = None;
        tab.query_result_truncated = truncated || capped.is_some();
        if !truncated || capped.is_some() {
            tab.fetch_page_size = None;
        }
        tab.error = None;
        tab.status = if has_errors {
            format!("Completed with errors in {total_duration_ms} ms")
        } else {
            format!("Completed in {total_duration_ms} ms")
        };
        if let Some(rows) = capped {
            tab.pending_fetch_all = false;
            tab.status = format!("{} · showing the first {rows} rows (memory budget)", tab.status);
            self.push_toast(
                crate::app::notifications::FeedbackLevel::Warning,
                "Result memory budget reached",
                format!("Only the first {rows} rows are kept. Narrow the query, or raise the budget in Settings."),
            );
        }
        self.reload_query_history();
        true
    }

    fn on_query_failed(&mut self, error: ReportedError, message: String, origin: Option<&QueryOrigin>) -> bool {
        let running_index = {
            let tab = self.active_tab();
            tab.runs.running_index(&tab.executed_sections).unwrap_or(0)
        };
        self.settle_failure(running_index, error, origin);
        let tab = self.active_tab_mut();
        tab.running_request = None;
        tab.pending_result_page = None;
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
        _ => None,
    }
}

/// The reported error that ended this run, when it named a provider error
/// code (a script's own multi-statement error is reported per statement, not
/// picked up here — those never carry a connection-loss code at script level).
fn execution_failure_report(event: &UiEvent) -> Option<ReportedError> {
    match event {
        UiEvent::QueryFailedDetailed {
            code,
            message,
            position,
            sqlstate,
            hint,
            ..
        } => Some(ReportedError {
            code: code.clone(),
            message: message.clone(),
            position: *position,
            sqlstate: sqlstate.clone(),
            hint: hint.clone(),
        }),
        UiEvent::QueryFailed { message, .. } => Some(ReportedError {
            code: "QUERY_FAILED".to_owned(),
            message: message.clone(),
            ..Default::default()
        }),
        UiEvent::QueryMultiCompleted { output, .. } => output.statements.iter().find_map(|statement| {
            let error = statement.error.as_ref()?;
            Some(ReportedError {
                code: error.code.clone(),
                message: error.message.clone(),
                position: error.position,
                sqlstate: error.sqlstate.clone(),
                hint: error.hint.clone(),
            })
        }),
        _ => None,
    }
}

fn cancelled_message(section: Option<usize>, elapsed: std::time::Duration) -> String {
    let subject = section.map_or_else(|| "Query".to_owned(), |number| format!("§{number}"));
    format!("{subject} cancelled after {}", format_elapsed(elapsed))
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

pub(super) fn now_ms() -> u128 {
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

#[cfg(test)]
#[path = "tests/execution_events_tests.rs"]
mod tests;
