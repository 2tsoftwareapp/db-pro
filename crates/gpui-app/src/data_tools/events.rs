//! Runtime event reducers, keyed by tracked request ids.

use db_pro_protocol::{RequestId, UiCell, UiEvent, UiQueryResult};
use gpui_kit::Context;

use super::masking::{self, MaskChoice};
use super::plan;
use super::{DataToolsPanel, MAX_EXPORT_ROWS};

impl DataToolsPanel {
    pub(crate) fn on_event(&mut self, event: &UiEvent, cx: &mut Context<Self>) -> bool {
        if self.on_copy_connections(event) {
            cx.notify();
            return false;
        }
        let handled = match event {
            UiEvent::SchemaLoaded { request_id, schema } if self.schema_request == Some(*request_id) => {
                self.schema_request = None;
                self.schema = Some(schema.clone());
                self.schema_error = None;
                self.table_selector = None;
                true
            }
            UiEvent::QueryMultiCompleted { request_id, output } if self.write_request == Some(*request_id) => {
                self.handle_write_completed(output);
                true
            }
            UiEvent::QueryCompleted { request_id, result, .. } if self.export_query_request == Some(*request_id) => {
                self.handle_export_query_completed(result);
                true
            }
            UiEvent::FilePicked { request_id, path, .. } if self.export_path_request == Some(*request_id) => {
                self.export_path_request = None;
                match path {
                    Some(path) => self.write_export_file(path),
                    None => self.notice = Some("Export file picking cancelled".to_owned()),
                }
                true
            }
            UiEvent::QueryFailed { request_id, message } => self.query_failed(*request_id, message),
            UiEvent::QueryFailedDetailed {
                request_id, message, ..
            } => self.query_failed(*request_id, message),
            _ => false,
        };
        if handled {
            cx.notify();
        }
        handled
    }

    fn handle_write_completed(&mut self, output: &db_pro_protocol::UiQueryExecutionOutput) {
        self.write_request = None;
        let was_import = self.import_write_pending;
        self.import_write_pending = false;
        if let Some(statement) = output.statements.iter().find(|s| s.error.is_some()) {
            let error = statement
                .error
                .as_ref()
                .map(|error| error.message.clone())
                .unwrap_or_default();
            self.error = Some(format!(
                "Write failed at statement {}: {error}",
                statement.statement_index + 1
            ));
            self.notice = None;
            return;
        }
        let affected = output
            .statements
            .iter()
            .filter_map(|statement| statement.affected_rows)
            .sum::<u64>();
        self.notice = Some(format!(
            "Write completed · {affected} rows affected in {} ms",
            output.total_duration_ms
        ));
        self.error = None;
        self.insert_sql.clear();
        self.sql_output_rows = 0;
        self.insert_target = None;
        // The rows just written must not stay re-applicable from a stale wizard.
        if was_import {
            self.invalidate_import_parse();
        }
    }

    fn handle_export_query_completed(&mut self, result: &UiQueryResult) {
        self.export_query_request = None;
        let row_total = result.rows.len();
        let mut row_note = String::new();
        let rows = result.rows.iter().take(MAX_EXPORT_ROWS).cloned().collect();
        if row_total > MAX_EXPORT_ROWS {
            row_note = format!(" · truncated to first {MAX_EXPORT_ROWS} rows");
        }
        let truncated_result = UiQueryResult {
            columns: result.columns.clone(),
            rows,
            row_count: result.row_count,
            duration_ms: result.duration_ms,
        };
        self.render_export_result(truncated_result, format!("{row_total} rows{row_note}"));
    }

    /// Masks first, so unmasked values never reach the preview or the file.
    fn render_export_result(&mut self, mut result: UiQueryResult, summary: String) {
        let Some((csv, choice, columns)) = self.export_applied.clone() else {
            return;
        };
        let transport_truncated = result.rows.iter().flatten().any(UiCell::is_truncated);
        let masked = if choice == MaskChoice::Off {
            Ok(Vec::new())
        } else {
            masking::key_material(&db_pro_runtime::resolve_data_dir())
                .and_then(|key| masking::apply_mask(&mut result, &columns, choice, &key))
        };
        match masked {
            Ok(masked) => {
                self.export_text = plan::render_export(&result, csv).0;
                self.export_truncated_transport = transport_truncated;
                self.export_error = None;
                let note = if masked.is_empty() {
                    String::new()
                } else {
                    format!(" · masked: {}", masked.join(", "))
                };
                self.notice = Some(format!("Export ready · {summary}{note}"));
            }
            Err(error) => {
                self.export_text.clear();
                self.export_error = Some(error);
                self.notice = None;
            }
        }
    }

    fn query_failed(&mut self, request_id: RequestId, message: &str) -> bool {
        if self.schema_request == Some(request_id) {
            self.schema_request = None;
            self.schema_error = Some(message.to_owned());
            return true;
        }
        if self.write_request == Some(request_id) {
            self.write_request = None;
            self.import_write_pending = false;
            self.error = Some(format!("Write failed: {message}"));
            return true;
        }
        if self.export_query_request == Some(request_id) {
            self.export_query_request = None;
            self.export_error = Some(message.to_owned());
            return true;
        }
        if self.export_path_request == Some(request_id) {
            self.export_path_request = None;
            self.export_error = Some(message.to_owned());
            return true;
        }
        false
    }

    /// Writes the rendered export to the picked path. Mirrors the egui harness
    /// hardening: owner-only permissions on Unix because exports can hold real
    /// data (#422).
    fn write_export_file(&mut self, path: &str) {
        match std::fs::write(path, &self.export_text) {
            Ok(()) => {
                restrict_owner_only(std::path::Path::new(path));
                self.notice = Some(format!("Export written to {path}"));
                self.export_error = None;
            }
            Err(error) => {
                self.export_error = Some(format!("Could not write export file: {error}"));
            }
        }
    }
}

fn restrict_owner_only(path: &std::path::Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        if let Ok(metadata) = std::fs::metadata(path) {
            let _ = std::fs::set_permissions(
                path,
                std::fs::Permissions::from_mode(metadata.permissions().mode() & 0o700 | 0o600),
            );
        }
    }
}
