//! What the active run did to a tab: section outcomes, the failure and the log.

use std::{rc::Rc, time::Instant};

use db_pro_core::domain::{
    connection::DriverType,
    safety::{classify_script_safety_for_driver, StatementSafety},
};
use db_pro_protocol::UiQueryExecutionOutput;
use gpui_kit::{App, Context};

use super::{
    completion::known_sql_names,
    driver_type,
    execution_events::now_ms,
    query_failure::{FailureContext, ReportedError, StatementFailure},
    query_origin::QueryOrigin,
    result_state::{result_name, MessageTag, QueryMessage},
    statement_sections::{section_at, statement_sections, StatementRun, StatementSection},
    tab_state::QueryTab,
    OutputTab, QueryWorkbench,
};

/// How often elapsed times are redrawn while something runs.
const ELAPSED_REFRESH: std::time::Duration = std::time::Duration::from_millis(100);

impl QueryTab {
    /// Recompute the sections after an edit, and forget outcomes of changed SQL.
    pub(super) fn refresh_sections(&mut self, cx: &App) {
        if self.sections_version == Some(self.text_version) {
            return;
        }
        let buffer = self.editor.read(cx).value().to_string();
        let sections = statement_sections(&buffer, driver_type(&self.driver));
        self.runs.retain_sections(&sections);
        self.sections = Rc::new(sections);
        self.sections_version = Some(self.text_version);
    }

    pub(super) fn current_section(&self, cx: &App) -> Option<&StatementSection> {
        section_at(&self.sections, self.editor.read(cx).cursor())
    }

    pub(super) fn begin_section_runs(&mut self, origin: &QueryOrigin) {
        self.executed_sections = origin.targets.clone();
        self.runs.begin(&origin.targets, Instant::now());
        self.failure = None;
        self.pending_editor_jump = None;
        self.clear_diagnostic_pending = true;
        self.pending_result_page = None;
        if self.output_tab != OutputTab::Messages {
            self.output_tab = OutputTab::Results;
        }
    }

    /// Section number of an output statement, for its `§n` label.
    pub(super) fn executed_section_number(&self, statement_index: usize) -> Option<usize> {
        self.executed_sections
            .get(statement_index)
            .map(|section| section.number)
    }

    /// Record the outcome of every statement the engine reported.
    fn settle_section_runs(&mut self, output: &UiQueryExecutionOutput, driver: DriverType) {
        let targets = std::mem::take(&mut self.executed_sections);
        self.result_names = self
            .statement_sql
            .iter()
            .enumerate()
            .map(|(index, sql)| {
                targets
                    .get(index)
                    .and_then(|section| section.title.clone())
                    .or_else(|| result_name(sql, driver))
            })
            .collect();
        let failed = output.statements.iter().any(|statement| statement.error.is_some());
        // A failed batch with writes was rolled back as a whole: statements that
        // ran before the failure have no lasting result to report.
        let rolled_back = failed
            && targets.len() > 1
            && !self.in_transaction
            && classify_script_safety_for_driver(&self.running_sql, driver) != Some(StatementSafety::Read);
        if rolled_back {
            self.runs.clear(&targets);
        }
        for statement in &output.statements {
            let Some(target) = targets.get(statement.statement_index) else {
                continue;
            };
            if statement.error.is_none() && !rolled_back {
                let elapsed = std::time::Duration::from_millis(statement.duration_ms);
                let rows = statement
                    .result_set
                    .as_ref()
                    .map(|result| result.row_count)
                    .or(statement.affected_rows);
                self.runs.set(target, StatementRun::Done { elapsed, rows });
            }
        }
        self.runs.drop_unfinished(&targets);
        self.executed_sections = targets;
    }

    fn record_failure(&mut self, failure: StatementFailure, statement_index: usize) {
        if let Some(target) = self.executed_sections.get(statement_index) {
            let line = failure.location.map(|(line, _)| line);
            self.runs.set(target, StatementRun::Failed { line });
        }
        self.runs.drop_unfinished(&self.executed_sections);
        self.failure = Some(failure);
        self.output_tab = OutputTab::Errors;
    }

    pub(super) fn abandon_section_runs(&mut self) {
        self.runs.drop_unfinished(&self.executed_sections);
    }

    pub(super) fn running_section(&self) -> Option<&StatementSection> {
        let index = self.runs.running_index(&self.executed_sections)?;
        self.executed_sections.get(index)
    }

    /// Statement the script is on, and how many it has.
    pub(super) fn script_progress(&self) -> Option<(usize, usize)> {
        self.running_request?;
        let total = self.executed_sections.len();
        let index = self.runs.running_index(&self.executed_sections)?;
        (total > 0).then_some((index, total))
    }
}

impl QueryWorkbench {
    pub(super) fn on_statement_started(&mut self, tab_index: usize, statement_index: usize) {
        let tab = &mut self.tabs[tab_index];
        tab.runs
            .advance(&tab.executed_sections, statement_index, Instant::now());
    }

    pub(super) fn settle_output(&mut self, output: &UiQueryExecutionOutput, origin: Option<&QueryOrigin>) {
        let Some(driver) = driver_type(&self.connection.driver) else {
            return;
        };
        self.active_tab_mut().settle_section_runs(output, driver);
        let failed = output
            .statements
            .iter()
            .find_map(|statement| Some((statement.statement_index, statement.error.as_ref()?)));
        if let Some((statement_index, error)) = failed {
            let error = ReportedError {
                code: error.code.clone(),
                message: error.message.clone(),
                position: error.position,
                sqlstate: error.sqlstate.clone(),
                hint: error.hint.clone(),
            };
            self.settle_failure(statement_index, error, origin);
        }
    }

    pub(super) fn settle_failure(&mut self, reported_index: usize, error: ReportedError, origin: Option<&QueryOrigin>) {
        let driver = driver_type(&self.connection.driver);
        let (Some(origin), Some(driver)) = (origin, driver) else {
            self.active_tab_mut().abandon_section_runs();
            return;
        };
        let tab = self.active_tab_mut();
        let statement_sql = origin
            .targets
            .get(reported_index)
            .map_or(origin.sql.as_str(), |section| section.text());
        let known = known_sql_names(&tab.completion, statement_sql);
        let failure = StatementFailure::new(
            &FailureContext {
                driver,
                origin,
                statement_index: reported_index,
                executed_sql: &tab.running_sql,
                elapsed: tab
                    .running_started_at
                    .map_or(std::time::Duration::ZERO, |start| start.elapsed()),
                text_version: tab.running_text_version.unwrap_or(tab.text_version),
            },
            error,
            &known,
        );
        if tab.running_text_version == Some(tab.text_version)
            && tab
                .last_known_sql
                .get(origin.start..)
                .is_some_and(|text| text.starts_with(&origin.sql))
        {
            tab.pending_editor_jump = failure.diagnostic.clone();
        }
        tab.record_failure(failure, reported_index);
    }

    pub(super) fn log_run_started(&mut self, origin: &QueryOrigin) {
        let connection = &self.connection.name;
        let (section, text) = match origin.targets.as_slice() {
            [only] => (Some(only.number), format!("Executing §{} on {connection}", only.number)),
            [] => (None, format!("Executing on {connection}")),
            many => (None, format!("Executing {} statements on {connection}", many.len())),
        };
        let message = QueryMessage::note(MessageTag::Info, section, text, now_ms());
        self.push_messages(self.active_tab_index, [message]);
    }

    /// Redraw while a query or a plan is running, so elapsed times move.
    pub(super) fn keep_elapsed_time_moving(&mut self, cx: &mut Context<Self>) {
        if self.elapsed_ticker.is_some() || !self.has_running_work() {
            return;
        }
        self.elapsed_ticker = Some(cx.spawn(async move |workbench, cx| loop {
            cx.background_executor().timer(ELAPSED_REFRESH).await;
            let running = workbench.update(cx, |this, cx| {
                cx.notify();
                if !this.has_running_work() {
                    this.elapsed_ticker = None;
                    return false;
                }
                true
            });
            if !running.unwrap_or(false) {
                break;
            }
        }));
    }

    /// A run button is replaced by a stop button once clicked. The editor takes its
    /// focus, so Esc still reaches the query surface and typing can go on.
    pub(super) fn focus_editor(&self, window: &mut gpui_kit::Window, cx: &mut Context<Self>) {
        self.active_tab()
            .editor
            .clone()
            .update(cx, |editor, cx| editor.focus(window, cx));
    }

    pub(super) fn has_running_work(&self) -> bool {
        let tab = self.active_tab();
        tab.running_request.is_some() || tab.plan.as_ref().is_some_and(|plan| plan.request.is_some())
    }

    /// Replace the misspelled name, when the editor still holds the failed text.
    pub(super) fn apply_error_fix(&mut self, window: &mut gpui_kit::Window, cx: &mut Context<Self>) {
        let tab = self.active_tab();
        let Some(failure) = tab
            .failure
            .as_ref()
            .filter(|failure| failure.text_version == tab.text_version)
        else {
            return;
        };
        let Some(fix) = failure.fix.clone() else {
            return;
        };
        let (tab_id, buffer) = self.active_document(cx);
        let Some(fixed) = replace_range(&buffer, &fix.range, &fix.replacement) else {
            return;
        };
        if self.replace_document(&tab_id, &buffer, &fixed, window, cx) {
            let cursor = fix.range.start + fix.replacement.len();
            self.active_tab().editor.clone().update(cx, |editor, cx| {
                editor.set_selected_range(cursor..cursor, cx);
                editor.focus(window, cx);
            });
            self.active_tab_mut().status = "Fix applied. Run the statement again.".to_owned();
        }
        cx.notify();
    }
}

fn replace_range(buffer: &str, range: &std::ops::Range<usize>, replacement: &str) -> Option<String> {
    let before = buffer.get(..range.start)?;
    let after = buffer.get(range.end..)?;
    Some(format!("{before}{replacement}{after}"))
}
