//! Writing an export: the checks before it, its progress and how it ended.

use std::path::PathBuf;

use db_pro_core::application::export_file::write_rows_to_file;
use db_pro_core::application::result_writer::ExportSettings;
use db_pro_core::application::ExportSummary;
use db_pro_protocol::{RequestId, UiCell, UiColumn, UiCommand, UiEvent, UiExportSource};
use gpui_kit::{App, Context};

use super::export::{ui_cell_to_export_cell, ui_columns_to_export_columns, ExportFormat};
use super::export_panel::{ExportOrigin, WrittenExport};
use super::export_path::{home_folder, typed_path};
use super::export_rows::{rows_label, ExportScope};
use super::table_pages::grouped;
use super::QueryWorkbench;
use crate::app::notifications::FeedbackLevel;

/// The export being written. There is one at a time per connection.
pub(super) struct ExportRun {
    request_id: RequestId,
    pub(super) origin: ExportOrigin,
    path: PathBuf,
    pub(super) rows: u64,
    pub(super) total: Option<u64>,
    /// Rows come from the database, so the export takes time and can be stopped.
    pub(super) reads_database: bool,
    pub(super) stopping: bool,
}

enum ExportEnd {
    Written(ExportSummary),
    Failed(String),
    Stopped,
}

/// Everything decided before the first byte is written.
struct ExportPlan {
    path: PathBuf,
    replace: bool,
    settings: ExportSettings,
    rows: PlannedRows,
    total: Option<u64>,
}

enum PlannedRows {
    Loaded(Vec<UiColumn>, Vec<Vec<UiCell>>),
    FromDatabase(UiExportSource),
}

enum Refusal {
    Message(String),
    FileExists(PathBuf),
}

impl From<&str> for Refusal {
    fn from(message: &str) -> Self {
        Self::Message(message.to_owned())
    }
}

impl ExportRun {
    /// `Exporting 12,000 of 150,000 rows`
    pub(super) fn progress_label(&self) -> String {
        if self.stopping {
            return "Stopping the export…".to_owned();
        }
        match self.total.filter(|total| *total >= self.rows) {
            Some(total) => format!("Exporting {} of {}", grouped(self.rows), rows_label(total)),
            None => format!("Exporting, {} written", rows_label(self.rows)),
        }
    }
}

/// These kinds of error only repeat that something went wrong; the text after them says what.
fn plain_reason(message: &str) -> String {
    ["internal: ", "validation: "]
        .iter()
        .find_map(|kind| message.strip_prefix(kind))
        .unwrap_or(message)
        .to_owned()
}

impl QueryWorkbench {
    /// Whether the visible panel's own export is being written.
    pub(super) fn panel_export_running(&self) -> bool {
        let panel = self.export_panel.as_ref();
        self.export_run
            .as_ref()
            .is_some_and(|run| panel.is_some_and(|panel| panel.origin == run.origin))
    }

    pub(super) fn start_export(&mut self, cx: &mut Context<Self>) {
        if self.export_run.is_some() || !self.export_panel_visible() {
            return;
        }
        let plan = self.plan_export(cx);
        let Some(panel) = &mut self.export_panel else {
            return;
        };
        panel.changed();
        match plan {
            Ok(plan) => self.run_export(plan, cx),
            Err(Refusal::Message(message)) => panel.error = Some(message),
            Err(Refusal::FileExists(path)) => panel.asks_to_replace = Some(path),
        }
        cx.notify();
    }

    /// Runs the export again after the user agreed to replace the file it asked about.
    pub(super) fn replace_and_export(&mut self, cx: &mut Context<Self>) {
        if let Some(panel) = &mut self.export_panel {
            panel.replace = panel.asks_to_replace.take();
        }
        self.start_export(cx);
    }

    fn plan_export(&self, cx: &App) -> Result<ExportPlan, Refusal> {
        let panel = self.visible_export_panel().ok_or("Open the export again.")?;
        let rows = self
            .export_rows(cx)
            .ok_or("There are no rows to export. Run the query again.")?;
        if let Some(blocker) = rows.blocker(panel.scope) {
            return Err(blocker.into());
        }
        let settings = panel.current_settings(cx);
        if settings.table.is_empty() && matches!(settings.format, ExportFormat::SqlInsert | ExportFormat::SqlCopy) {
            return Err("Enter the name of the target table.".into());
        }
        let path = typed_path(&panel.path.read(cx).value(), home_folder().as_deref())?;
        let replace = panel.replace.as_ref() == Some(&path);
        let planned = if panel.scope == ExportScope::Complete {
            PlannedRows::FromDatabase(rows.complete.clone()?)
        } else {
            if rows.has_shortened_values(panel.scope) {
                return Err(
                    "Some values are too long to be loaded in full. Export the complete result instead.".into(),
                );
            }
            PlannedRows::Loaded(rows.result.columns.clone(), rows.cells(panel.scope).cloned().collect())
        };
        if !replace && path.exists() {
            return Err(Refusal::FileExists(path));
        }
        Ok(ExportPlan {
            path,
            replace,
            settings,
            rows: planned,
            total: rows.count(panel.scope),
        })
    }

    fn run_export(&mut self, plan: ExportPlan, cx: &mut Context<Self>) {
        let Some(origin) = self.export_panel.as_ref().map(|panel| panel.origin.clone()) else {
            return;
        };
        let request_id = self.bridge.next_request_id();
        self.export_run = Some(ExportRun {
            request_id,
            origin,
            path: plan.path.clone(),
            rows: 0,
            total: plan.total,
            reads_database: matches!(plan.rows, PlannedRows::FromDatabase(_)),
            stopping: false,
        });
        match plan.rows {
            PlannedRows::FromDatabase(source) => {
                let command = UiCommand::ExportRows {
                    request_id,
                    connection_id: self.connection.id.clone(),
                    source,
                    settings: Box::new(plan.settings),
                    path: plan.path,
                    replace: plan.replace,
                };
                if self.bridge.send(command).is_err() {
                    self.finish_export(
                        request_id,
                        ExportEnd::Failed("Runtime command channel is closed".to_owned()),
                    );
                }
            }
            PlannedRows::Loaded(columns, rows) => {
                let write = cx.background_executor().spawn(async move {
                    let columns = ui_columns_to_export_columns(&columns);
                    let cells = rows.iter().map(|row| row.iter().map(ui_cell_to_export_cell).collect());
                    write_rows_to_file(&plan.path, plan.replace, &columns, cells, plan.settings)
                });
                cx.spawn(async move |this, cx| {
                    let end = match write.await {
                        Ok(summary) => ExportEnd::Written(summary),
                        Err(error) => ExportEnd::Failed(error.to_string()),
                    };
                    let _ = this.update(cx, |this, cx| {
                        this.finish_export(request_id, end);
                        cx.notify();
                    });
                })
                .detach();
            }
        }
    }

    pub(super) fn cancel_export(&mut self) {
        let Some(run) = self
            .export_run
            .as_mut()
            .filter(|run| run.reads_database && !run.stopping)
        else {
            return;
        };
        let request_id = run.request_id;
        run.stopping = true;
        if self.bridge.send(UiCommand::CancelExport { request_id }).is_err() {
            self.finish_export(
                request_id,
                ExportEnd::Failed("Runtime command channel is closed".to_owned()),
            );
        }
    }

    pub(super) fn on_export_event(&mut self, event: &UiEvent) -> bool {
        let (request_id, end) = match event {
            UiEvent::ExportProgress { request_id, rows } => {
                if let Some(run) = self.export_run.as_mut().filter(|run| run.request_id == *request_id) {
                    run.rows = *rows;
                }
                return true;
            }
            UiEvent::ExportCompleted {
                request_id,
                rows,
                bytes,
            } => (
                *request_id,
                ExportEnd::Written(ExportSummary {
                    rows: *rows,
                    bytes: *bytes,
                }),
            ),
            UiEvent::ExportFailed { request_id, message } => (*request_id, ExportEnd::Failed(message.clone())),
            UiEvent::ExportCancelled { request_id } => (*request_id, ExportEnd::Stopped),
            _ => return false,
        };
        self.finish_export(request_id, end);
        true
    }

    /// Reports in the panel when it is still on screen, else in a notification.
    fn finish_export(&mut self, request_id: RequestId, end: ExportEnd) {
        let Some(run) = self.export_run.take_if(|run| run.request_id == request_id) else {
            return;
        };
        let in_panel = self
            .visible_export_panel()
            .is_some_and(|panel| panel.origin == run.origin);
        let panel = self.export_panel.as_mut().filter(|_| in_panel);
        match (end, panel) {
            (ExportEnd::Written(summary), panel) => {
                let written = format!(
                    "Exported {} ({})",
                    rows_label(summary.rows),
                    crate::backup::format_bytes(summary.bytes)
                );
                match panel {
                    Some(panel) => {
                        // Exporting again would write over the file that was just made.
                        panel.replace = None;
                        panel.written = Some(WrittenExport {
                            path: run.path,
                            summary: written,
                        });
                    }
                    None => self.push_toast(FeedbackLevel::Success, written, run.path.display().to_string()),
                }
            }
            (ExportEnd::Failed(message), Some(panel)) => panel.error = Some(plain_reason(&message)),
            (ExportEnd::Failed(message), None) => {
                self.push_toast(FeedbackLevel::Error, "Export failed", plain_reason(&message));
            }
            (ExportEnd::Stopped, Some(panel)) => panel.stopped = true,
            (ExportEnd::Stopped, None) => {
                self.push_toast(FeedbackLevel::Info, "Export stopped", "No file was written.");
            }
        }
    }

    /// `Export setup: 12 selected rows · CSV · Not written`
    pub(crate) fn export_status_summary(&self, cx: &App) -> Option<String> {
        if let Some(run) = &self.export_run {
            return Some(run.progress_label());
        }
        let panel = self.visible_export_panel()?;
        if let Some(written) = &panel.written {
            return Some(written.summary.clone());
        }
        let rows = self.export_rows(cx)?;
        Some(format!(
            "Export setup: {} · {} · Not written",
            rows.describe(panel.scope),
            panel.settings.format.label()
        ))
    }
}

#[cfg(test)]
#[path = "tests/export_run_tests.rs"]
mod tests;
