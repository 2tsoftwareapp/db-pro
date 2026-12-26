//! Data transfer (import/export) and synthetic data tools for one connection.
//!
//! Port of the egui transfer activity surface (`crates/app/src/tools/transfer_*.rs`,
//! `synthetic_data*.rs`). Unlike the egui demo harnesses — which ran transfer
//! jobs on in-process worker threads — this panel only talks to the runtime
//! through the task bridge, so every database write goes out as a reviewed
//! `RunQueryMulti` script behind an inline confirmation that shows the exact
//! target and the exact SQL.

use db_pro_core::domain::connection::ConnectionEnvironment;
use db_pro_core::domain::synthetic_data::SyntheticPreview;
use db_pro_protocol::{RequestId, TaskBridgeSender, UiCommand, UiConnectionSummary, UiSchemaSummary};
use gpui_kit::component::input::{InputState, TextareaState};
use gpui_kit::component::{searchable_list::SearchableVec, select::SelectState};
use gpui_kit::{Context, Entity, Subscription};

mod actions;
mod copy;
mod events;
mod file_load;
mod import_wizard;
mod inputs;
mod masking;
mod plan;
mod transfer_view;
mod view;
mod write_view;

/// The import wizard's three steps, left to right like the Stitch design
/// (Source File → Mapping & Validation → Review & Run).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum ImportStep {
    #[default]
    Source,
    Mapping,
    Review,
}

const CHANNEL_CLOSED: &str = "Runtime command channel is closed";
/// Synthetic seeds and CSV imports build one multi-statement INSERT script;
/// the cap mirrors the egui synthetic export limit (#233).
pub(super) const MAX_WRITE_ROWS: usize = 500;
/// Export rendering caps rows so a large result cannot stall the UI thread.
pub(super) const MAX_EXPORT_ROWS: usize = 5_000;

/// A database write staged behind the inline confirmation card. The exact
/// target identity and the exact SQL are reviewable before dispatch.
#[derive(Debug, Clone)]
pub(super) struct PendingWrite {
    pub(super) kind_label: &'static str,
    pub(super) target_label: String,
    pub(super) row_count: usize,
    pub(super) sql: String,
}

pub(crate) struct DataToolsPanel {
    bridge: TaskBridgeSender,
    connection: UiConnectionSummary,
    schema_request: Option<RequestId>,
    schema_attempted: bool,
    schema: Option<UiSchemaSummary>,
    schema_error: Option<String>,
    table_selector: Option<Entity<SelectState<SearchableVec<String>>>>,
    synth_rows: Option<Entity<InputState>>,
    synth_seed: Option<Entity<InputState>>,
    synth_null_pct: Option<Entity<InputState>>,
    import_table: Option<Entity<InputState>>,
    import_csv: Option<Entity<TextareaState>>,
    export_sql_input: Option<Entity<TextareaState>>,
    copy: copy::CopyState,
    input_subscriptions: Vec<Subscription>,
    synthetic_preview: Option<SyntheticPreview>,
    synthetic_error: Option<String>,
    insert_sql: String,
    sql_output_rows: usize,
    /// Identity of the target the built INSERT script writes to, captured at
    /// build time. The confirmation card must describe the exact SQL being
    /// run, never a target the user edited afterwards.
    insert_target: Option<(String, String)>,
    exported_sql: Option<String>,
    synth_live_confirm: bool,
    synth_production_confirm: bool,
    import_header: bool,
    import_error: Option<String>,
    import_step: ImportStep,
    /// Parsed source columns (header names, or synthetic `col N` names) for
    /// the current staged CSV — the mapping step's left-hand list.
    import_columns: Vec<String>,
    /// Data rows (header row already removed when present).
    import_data_rows: Vec<Vec<String>>,
    import_mapping: Vec<plan::MappingEntry>,
    /// `schema.table` captured when the source was parsed, independent of
    /// whatever the target input holds by the time the wizard reaches Review.
    import_target: String,
    /// Set while a confirmed write came from this wizard, so a successful
    /// write resets the wizard instead of leaving stale mapping state around.
    import_write_pending: bool,
    export_format_csv: bool,
    mask_choice: masking::MaskChoice,
    mask_columns: Option<Entity<InputState>>,
    /// Format and masking of the rendered export, so a later change cannot be saved by mistake.
    export_applied: Option<(bool, masking::MaskChoice, String)>,
    export_text: String,
    export_error: Option<String>,
    export_truncated_transport: bool,
    export_query_request: Option<RequestId>,
    export_path_request: Option<RequestId>,
    pending_write: Option<PendingWrite>,
    write_request: Option<RequestId>,
    notice: Option<String>,
    error: Option<String>,
}

impl DataToolsPanel {
    pub(crate) fn new(bridge: TaskBridgeSender, connection: UiConnectionSummary) -> Self {
        Self {
            bridge,
            connection,
            schema_request: None,
            schema_attempted: false,
            schema: None,
            schema_error: None,
            table_selector: None,
            synth_rows: None,
            synth_seed: None,
            synth_null_pct: None,
            import_table: None,
            import_csv: None,
            export_sql_input: None,
            copy: Default::default(),
            input_subscriptions: Vec::new(),
            synthetic_preview: None,
            synthetic_error: None,
            insert_sql: String::new(),
            sql_output_rows: 0,
            insert_target: None,
            exported_sql: None,
            synth_live_confirm: false,
            synth_production_confirm: false,
            import_header: true,
            import_error: None,
            import_step: ImportStep::Source,
            import_columns: Vec::new(),
            import_data_rows: Vec::new(),
            import_mapping: Vec::new(),
            import_target: String::new(),
            import_write_pending: false,
            export_format_csv: true,
            mask_choice: masking::MaskChoice::Off,
            mask_columns: None,
            export_applied: None,
            export_text: String::new(),
            export_error: None,
            export_truncated_transport: false,
            export_query_request: None,
            export_path_request: None,
            pending_write: None,
            write_request: None,
            notice: None,
            error: None,
        }
    }

    /// Loads schema metadata once so table pickers and column inference work;
    /// later reloads are explicit through the refresh button.
    pub(crate) fn ensure_loaded(&mut self, cx: &mut Context<Self>) {
        if !self.supported_driver() || self.schema.is_some() || self.schema_request.is_some() || self.schema_attempted {
            return;
        }
        self.schema_attempted = true;
        self.request_schema(false);
        cx.notify();
    }

    /// INSERT SQL produced by "Export SQL" for the integrator to route into a
    /// query tab, mirroring the egui "Export SQL → Query" action. Returned at
    /// most once, like `QueryBuilderPanel::take_sql`.
    pub(crate) fn take_sql(&mut self) -> Option<String> {
        self.exported_sql.take()
    }

    pub(super) fn supported_driver(&self) -> bool {
        matches!(
            self.connection.driver.trim().to_ascii_lowercase().as_str(),
            "postgres" | "postgresql" | "sqlite" | "sqlite3"
        )
    }

    pub(crate) fn is_busy(&self) -> bool {
        self.write_request.is_some() || self.copy.running_target.is_some()
    }

    /// Whether a table copy is currently writing into `connection_id`.
    pub(crate) fn is_copying_into(&self, connection_id: &str) -> bool {
        self.copy.running_target.as_deref() == Some(connection_id)
    }

    pub(super) fn is_production(&self) -> bool {
        self.connection.environment == ConnectionEnvironment::Production
    }

    pub(super) fn request_schema(&mut self, force_refresh: bool) {
        if self.schema_request.is_some() || !self.supported_driver() {
            return;
        }
        let request_id = self.bridge.next_request_id();
        match self.bridge.send(UiCommand::IntrospectSchema {
            request_id,
            connection_id: self.connection.id.clone(),
            force_refresh,
            invalidate_cache: force_refresh,
        }) {
            Ok(()) => {
                self.schema_request = Some(request_id);
                self.schema_error = None;
            }
            Err(_) => self.schema_error = Some(CHANNEL_CLOSED.to_owned()),
        }
    }

    pub(super) fn dispatch(&mut self, command: UiCommand) -> bool {
        match self.bridge.send(command) {
            Ok(()) => true,
            Err(_) => {
                self.error = Some(CHANNEL_CLOSED.to_owned());
                false
            }
        }
    }

    /// `schema.table` display identity of the write target, with the
    /// connection name and environment — the exact identity the inline
    /// confirmation must show before any database write.
    pub(super) fn target_label(&self, schema: &str, table: &str) -> String {
        let qualified = if schema.is_empty() {
            table.to_owned()
        } else {
            format!("{schema}.{table}")
        };
        format!(
            "{} on {} · {}",
            qualified,
            self.connection.name,
            self.connection.environment.as_label()
        )
    }
}
