//! Applies runtime execution events to the tab that issued the request.

use db_pro_protocol::{RequestId, UiEvent, UiQueryExecutionOutput, UiQueryResult, UiStatementOutput};
use gpui_kit::Context;
use std::rc::Rc;

use super::QueryWorkbench;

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
        let Some(index) = self.tabs.iter().position(|tab| {
            let request_id = match event {
                UiEvent::QueryCompleted { request_id, .. }
                | UiEvent::QueryMultiCompleted { request_id, .. }
                | UiEvent::QueryFailedDetailed { request_id, .. }
                | UiEvent::QueryFailed { request_id, .. }
                | UiEvent::QueryCancelled { request_id } => *request_id,
                _ => return false,
            };
            tab.running_request == Some(request_id)
        }) else {
            return false;
        };
        self.settle_execution_transaction(index, event);
        let query_origin = self.tabs[index].running_query_origin.take();
        let active_index = self.active_tab_index;
        self.active_tab_index = index;
        let handled = match event {
            UiEvent::QueryCompleted { request_id, result } => self.on_single_query_completed(*request_id, result),
            UiEvent::QueryMultiCompleted { request_id, output } => self.on_query_completed(*request_id, output),
            UiEvent::QueryFailedDetailed {
                code,
                message,
                position,
                ..
            } => {
                let location = position.zip(query_origin.as_ref()).and_then(|(position, origin)| origin.line_column(position));
                let current_version = self.tabs[index].running_text_version == Some(self.tabs[index].text_version);
                self.tabs[index].pending_editor_jump = location
                    .filter(|_| current_version)
                    .map(|(line, column)| (line, column, format!("{code}: {message}")));
                self.on_query_failed(format_query_error(code, message, *position, location))
            }
            UiEvent::QueryFailed { message, .. } => self.on_query_failed(message.clone()),
            UiEvent::QueryCancelled { .. } => {
                let tab = self.active_tab_mut();
                tab.running_request = None;
                tab.running_query_origin = None;
                tab.status = "Query cancelled".to_owned();
                self.reload_query_history();
                true
            }
            _ => false,
        };
        self.active_tab_index = active_index;
        handled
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

    fn on_single_query_completed(&mut self, request_id: RequestId, result: &UiQueryResult) -> bool {
        let has_result_set = !result.columns.is_empty();
        let output = UiQueryExecutionOutput {
            statements: vec![UiStatementOutput {
                statement_index: 0,
                result_set: has_result_set.then(|| result.clone()),
                affected_rows: (!has_result_set).then_some(result.row_count),
                duration_ms: result.duration_ms,
                message: (!has_result_set).then(|| format!("{} rows affected", result.row_count)),
                error: None,
            }],
            total_duration_ms: result.duration_ms,
        };
        self.on_query_completed(request_id, &output)
    }

    fn on_query_completed(&mut self, request_id: RequestId, output: &UiQueryExecutionOutput) -> bool {
        let tab = self.active_tab_mut();
        tab.running_request = None;
        let has_errors = output.statements.iter().any(|statement| statement.error.is_some());
        tab.output = Some(Rc::new(output.clone()));
        tab.output_request = Some(request_id);
        tab.selected_statement = first_result_statement(output).unwrap_or(0);
        tab.result_table = None;
        tab.result_table_key = None;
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

fn editor_error_positions(
    text: &str,
    line: usize,
    column: usize,
) -> (lsp_types::Position, lsp_types::Range) {
    let line_index = line.saturating_sub(1);
    let line_text = text.lines().nth(line_index).unwrap_or("");
    let chars: Vec<char> = line_text.chars().collect();
    let cursor_char = column.saturating_sub(1).min(chars.len());
    let marker_char = if cursor_char == chars.len() && cursor_char > 0 {
        cursor_char - 1
    } else {
        cursor_char
    };
    let utf16_column = |char_index: usize| -> u32 {
        chars.iter().take(char_index).map(|ch| ch.len_utf16() as u32).sum()
    };
    let cursor = lsp_types::Position::new(line_index as u32, utf16_column(cursor_char));
    let range = lsp_types::Range::new(
        lsp_types::Position::new(line_index as u32, utf16_column(marker_char)),
        lsp_types::Position::new(line_index as u32, utf16_column((marker_char + 1).min(chars.len()))),
    );
    (cursor, range)
}

fn format_query_error(
    code: &str,
    message: &str,
    position: Option<usize>,
    location: Option<(usize, usize)>,
) -> String {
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
