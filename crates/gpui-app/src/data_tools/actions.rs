//! User intents: previews, script building, staged writes and exports.

use super::masking::MaskChoice;
use db_pro_core::domain::history::QuerySource;
use db_pro_core::domain::safety::{classify_script_safety, StatementSafety};
use db_pro_core::domain::synthetic_data::generate_preview;
use db_pro_protocol::UiCommand;
use gpui_kit::Context;

use super::plan;
use super::{DataToolsPanel, PendingWrite};

impl DataToolsPanel {
    pub(super) fn table_details(&self) -> &[db_pro_protocol::UiTableSummary] {
        self.schema
            .as_ref()
            .map(|schema| schema.table_details.as_slice())
            .unwrap_or(&[])
    }

    fn build_plan(&self, cx: &Context<Self>) -> Result<db_pro_core::domain::synthetic_data::SyntheticPlan, String> {
        plan::build_synthetic_plan(
            &self.selected_table(cx).unwrap_or_default(),
            &Self::input_value(&self.synth_rows, cx),
            &Self::input_value(&self.synth_seed, cx),
            &Self::input_value(&self.synth_null_pct, cx),
            self.table_details(),
        )
    }

    pub(super) fn preview_synthetic(&mut self, cx: &mut Context<Self>) {
        match self.build_plan(cx) {
            Ok(plan) => match generate_preview(&plan, 20) {
                Ok(preview) => {
                    self.synthetic_preview = Some(preview);
                    self.synthetic_error = None;
                }
                Err(error) => {
                    self.synthetic_error = Some(error);
                    self.synthetic_preview = None;
                }
            },
            Err(error) => {
                self.synthetic_error = Some(error);
                self.synthetic_preview = None;
            }
        }
        cx.notify();
    }

    /// Builds the INSERT script into the reviewable SQL output. The same
    /// script is what "Apply INSERT" would run — what you review is exactly
    /// what executes. Also offered to the integrator through `take_sql`,
    /// mirroring the egui "Export SQL → Query" handoff.
    pub(super) fn build_insert_sql(&mut self, cx: &mut Context<Self>) {
        let built = self.build_plan(cx).and_then(|seed_plan| {
            let sql = plan::build_synthetic_insert_sql(&seed_plan)?;
            Ok((sql, seed_plan.schema.clone(), seed_plan.table.clone()))
        });
        match built {
            Ok(((sql, count), schema, table)) => {
                self.exported_sql = Some(sql.clone());
                self.insert_sql = sql;
                self.sql_output_rows = count;
                self.insert_target = Some((schema, table));
                self.synthetic_error = None;
                self.notice = Some(format!(
                    "INSERT script for {count} rows ready — review it below before applying"
                ));
            }
            Err(error) => {
                self.synthetic_error = Some(error);
            }
        }
        cx.notify();
    }

    /// Stages the reviewed INSERT script behind the inline confirmation card.
    /// Mirrors the egui confirmation contract: the live-target checkbox is
    /// mandatory, production connections need the second checkbox, and nothing
    /// dispatches before the exact target and SQL are shown.
    pub(super) fn prepare_apply_synthetic(&mut self, cx: &mut Context<Self>) {
        if self.insert_sql.is_empty() {
            self.synthetic_error = Some("Build the INSERT SQL first".to_owned());
            cx.notify();
            return;
        }
        if !self.synth_live_confirm {
            self.synthetic_error = Some("Confirm the connected database target before applying seed INSERT".to_owned());
            cx.notify();
            return;
        }
        if self.is_production() && !self.synth_production_confirm {
            self.synthetic_error = Some("Production confirmation required before applying seed INSERT".to_owned());
            cx.notify();
            return;
        }
        let Some((schema, table)) = self.insert_target.clone() else {
            self.synthetic_error = Some("Build the INSERT SQL first".to_owned());
            cx.notify();
            return;
        };
        self.pending_write = Some(PendingWrite {
            kind_label: "Synthetic seed INSERT",
            target_label: self.target_label(&schema, &table),
            row_count: self.sql_output_rows,
            sql: self.insert_sql.clone(),
        });
        self.synthetic_error = None;
        cx.notify();
    }

    /// Runs the export query through the runtime. Read-only is a hard gate:
    /// an export must never mutate the database (#147 script classification).
    pub(super) fn run_export(&mut self, cx: &mut Context<Self>) {
        let sql = Self::textarea_value(&self.export_sql_input, cx).trim().to_owned();
        if sql.is_empty() {
            self.export_error = Some("enter a SELECT query to export".to_owned());
            cx.notify();
            return;
        }
        if classify_script_safety(&sql) != Some(StatementSafety::Read) {
            self.export_error = Some("Only read-only queries can be exported".to_owned());
            cx.notify();
            return;
        }
        if self.export_query_request.is_some() {
            return;
        }
        let request_id = self.bridge.next_request_id();
        if self.dispatch(UiCommand::RunQuery {
            request_id,
            connection_id: self.connection.id.clone(),
            sql,
            params: Vec::new(),
            max_rows: None,
            schema: None,
            session_id: None,
            source: QuerySource::DataTools,
        }) {
            self.export_query_request = Some(request_id);
            self.export_applied = Some(self.export_settings(cx));
            self.export_text.clear();
            self.export_error = None;
            self.notice = Some("Export query running…".to_owned());
        }
        cx.notify();
    }

    pub(super) fn export_settings(&self, cx: &Context<Self>) -> (bool, MaskChoice, String) {
        let columns = Self::input_value(&self.mask_columns, cx).trim().to_owned();
        (self.export_format_csv, self.mask_choice, columns)
    }

    pub(super) fn save_export(&mut self, cx: &mut Context<Self>) {
        if self.export_applied.as_ref() != Some(&self.export_settings(cx)) {
            self.export_error = Some("Format or masking changed. Run the export query again.".to_owned());
            cx.notify();
            return;
        }
        if self.export_text.is_empty() {
            self.export_error = Some("Run the export query first".to_owned());
            cx.notify();
            return;
        }
        if self.export_path_request.is_some() {
            return;
        }
        let request_id = self.bridge.next_request_id();
        if self.dispatch(UiCommand::PickExportFile { request_id }) {
            self.export_path_request = Some(request_id);
        }
        cx.notify();
    }

    pub(super) fn confirm_write(&mut self, cx: &mut Context<Self>) {
        let Some(pending) = self.pending_write.take() else {
            return;
        };
        if self.write_request.is_some() {
            self.pending_write = Some(pending);
            return;
        }
        let request_id = self.bridge.next_request_id();
        if self.dispatch(UiCommand::RunQueryMulti {
            request_id,
            connection_id: self.connection.id.clone(),
            sql: pending.sql.clone(),
            schema: None,
            session_id: None,
            source: QuerySource::DataTools,
        }) {
            self.write_request = Some(request_id);
            self.notice = Some(format!("{} running…", pending.kind_label));
        } else {
            // Never drop the staged write silently on a dispatch failure.
            self.pending_write = Some(pending);
        }
        cx.notify();
    }

    pub(super) fn cancel_write(&mut self, cx: &mut Context<Self>) {
        self.pending_write = None;
        // `prepare_apply_import` sets this before the confirmation card is even
        // shown; if the user cancels here and later runs an unrelated write
        // (e.g. a synthetic seed), `handle_write_completed` would otherwise
        // still see this as an import and incorrectly reset the import wizard.
        self.import_write_pending = false;
        self.notice = Some("Write cancelled — nothing was executed".to_owned());
        cx.notify();
    }
}
