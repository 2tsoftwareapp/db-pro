//! Schema drift and keyed row comparison with SQL preview and editor handoff.

use db_pro_core::application::{placeholder_remains, MigrationPlanner};
use db_pro_core::domain::migration::{MigrationPlan, MigrationRisk};
use db_pro_protocol::{RequestId, TaskBridgeSender, UiCommand, UiConnectionSummary, UiEvent, UiSchemaSummary};
use gpui_kit::component::input::InputEvent;
use gpui_kit::{AppContext as _, Context, Subscription};

mod data;
mod report;
mod snapshot;
mod view;

use data::DataCompare;
use report::ReportFormat;
use snapshot::{CompareScope, DiffState, SchemaComparison, SchemaSnapshot};

const CHANNEL_CLOSED: &str = "Runtime command channel is closed.";

#[derive(Clone, Copy, PartialEq, Eq)]
enum SchemaRequest {
    Load,
    Compare,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Confirmation {
    ReplaceSnapshot,
    MigrationSql,
    DataSql,
}

pub(crate) struct SchemaComparePanel {
    bridge: TaskBridgeSender,
    connection: UiConnectionSummary,
    started: bool,
    schema_request: Option<(RequestId, SchemaRequest)>,
    schema: Option<UiSchemaSummary>,
    schema_error: Option<String>,
    snapshot: Option<SchemaSnapshot>,
    scope: CompareScope,
    comparison: Option<SchemaComparison>,
    diff_filter: Option<DiffState>,
    object_filter: Option<gpui_kit::Entity<gpui_kit::component::input::InputState>>,
    object_filter_subscription: Option<Subscription>,
    selected_object: Option<usize>,
    migration: Option<MigrationPlan>,
    data: DataCompare,
    confirmation: Option<Confirmation>,
    pending_sql: Option<String>,
    report: report::ReportPanel,
}

impl SchemaComparePanel {
    pub(crate) fn is_busy(&self) -> bool {
        self.schema_request.is_some()
    }

    pub(crate) fn new(bridge: TaskBridgeSender, connection: UiConnectionSummary) -> Self {
        Self {
            bridge,
            connection,
            started: false,
            schema_request: None,
            schema: None,
            schema_error: None,
            snapshot: None,
            scope: CompareScope::default(),
            comparison: None,
            diff_filter: None,
            object_filter: None,
            object_filter_subscription: None,
            selected_object: None,
            migration: None,
            data: DataCompare::default(),
            confirmation: None,
            pending_sql: None,
            report: report::ReportPanel::default(),
        }
    }

    pub(crate) fn ensure_loaded(&mut self, cx: &mut Context<Self>) {
        if self.started || provider(&self.connection).is_none() {
            return;
        }
        self.started = true;
        self.request_schema(SchemaRequest::Load);
        self.data.load_connections(&self.bridge);
        cx.notify();
    }

    pub(crate) fn on_event(&mut self, event: &UiEvent, cx: &mut Context<Self>) -> bool {
        let handled = match event {
            UiEvent::SchemaLoaded { request_id, schema }
                if self.schema_request.is_some_and(|(id, _)| id == *request_id) =>
            {
                if let Some((_, SchemaRequest::Compare)) = self.schema_request.take() {
                    self.selected_object = None;
                    self.comparison = self
                        .snapshot
                        .as_ref()
                        .map(|snapshot| snapshot.compare(schema, self.scope));
                }
                self.schema = Some(schema.clone());
                true
            }
            UiEvent::QueryFailed { request_id, message }
                if self.schema_request.is_some_and(|(id, _)| id == *request_id) =>
            {
                self.schema_request = None;
                self.schema_error = Some(message.clone());
                true
            }
            _ => self.data.on_event(event, &self.connection.id),
        };
        if handled {
            cx.notify();
        }
        handled
    }

    /// Returns the SQL queued for the editor by an explicit user action.
    pub(crate) fn take_sql(&mut self) -> Option<String> {
        self.pending_sql.take()
    }

    fn request_schema(&mut self, purpose: SchemaRequest) {
        if self.schema_request.is_some() || provider(&self.connection).is_none() {
            return;
        }
        self.schema_error = None;
        if purpose == SchemaRequest::Compare {
            if self.snapshot.is_none() {
                return;
            }
            self.clear_comparison();
        }
        let request_id = self.bridge.next_request_id();
        let force_refresh = purpose == SchemaRequest::Compare;
        match self.bridge.send(UiCommand::IntrospectSchema {
            request_id,
            connection_id: self.connection.id.clone(),
            force_refresh,
            invalidate_cache: force_refresh,
        }) {
            Ok(()) => self.schema_request = Some((request_id, purpose)),
            Err(_) => self.schema_error = Some(CHANNEL_CLOSED.to_owned()),
        }
    }

    fn ensure_filter_input(&mut self, window: &mut gpui_kit::Window, cx: &mut Context<Self>) {
        if self.object_filter.is_none() {
            let state =
                cx.new(|cx| gpui_kit::component::input::InputState::new(window, cx).placeholder("Filter object…"));
            self.object_filter_subscription = Some(cx.subscribe(&state, |_, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            }));
            self.object_filter = Some(state);
        }
    }

    fn request_snapshot(&mut self) {
        if self.snapshot.is_some() {
            self.confirmation = Some(Confirmation::ReplaceSnapshot);
        } else {
            self.capture_snapshot();
        }
    }

    fn capture_snapshot(&mut self) {
        if let Some(schema) = &self.schema {
            self.snapshot = Some(SchemaSnapshot::new(schema));
            self.clear_comparison();
        }
    }

    fn clear_comparison(&mut self) {
        self.comparison = None;
        self.migration = None;
        self.confirmation = None;
        self.pending_sql = None;
        self.diff_filter = None;
        self.selected_object = None;
    }

    /// Scope only changes which categories are compared, not which schemas were
    /// fetched, so toggling it recomputes locally instead of re-introspecting.
    fn set_scope(&mut self, scope: CompareScope) {
        self.scope = scope;
        self.selected_object = None;
        if let (Some(snapshot), Some(schema)) = (&self.snapshot, &self.schema) {
            if self.comparison.is_some() {
                self.comparison = Some(snapshot.compare(schema, self.scope));
                self.migration = None;
                self.pending_sql = None;
            }
        }
    }

    fn select_object(&mut self, index: usize) {
        self.selected_object = if self.selected_object == Some(index) {
            None
        } else {
            Some(index)
        };
    }

    fn set_report_format(&mut self, format: ReportFormat) {
        self.report.format = format;
    }

    fn toggle_report_matched(&mut self) {
        self.report.include_matched = !self.report.include_matched;
    }

    fn report_text(&self) -> Option<String> {
        let snapshot = self.snapshot.as_ref()?;
        let comparison = self.comparison.as_ref()?;
        let context = report::ReportContext {
            connection: &connection_label(&self.connection),
            captured_at: &snapshot.captured_at,
            scope: self.scope,
            objects: &comparison.objects,
        };
        Some(report::build_report(
            self.report.format,
            self.report.include_matched,
            &context,
        ))
    }

    fn copy_report(&mut self, cx: &mut Context<Self>) {
        if let Some(text) = self.report_text() {
            cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(text));
            self.report.error = None;
            self.report.notice = Some("Report copied to the clipboard.".to_owned());
            cx.notify();
        }
    }

    fn save_report(&mut self, cx: &mut Context<Self>) {
        let Some(text) = self.report_text() else { return };
        if self.report.saving {
            return;
        }
        self.report.saving = true;
        self.report.error = None;
        self.report.notice = None;
        let file_name = report::default_file_name(self.report.format);
        let extension = self.report.format.extension();
        cx.spawn(async move |this, cx| {
            let outcome = pick_and_write_report(text, file_name, extension, cx).await;
            let _ = this.update(cx, move |this, cx| {
                this.report.saving = false;
                match outcome {
                    Ok(Some(path)) => this.report.notice = Some(format!("Report saved to {}.", path.display())),
                    Ok(None) => this.report.notice = Some("Report save cancelled — no file chosen.".to_owned()),
                    Err(error) => this.report.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn generate_migration(&mut self) {
        self.pending_sql = None;
        self.migration = self
            .snapshot
            .as_ref()
            .zip(self.comparison.as_ref().filter(|diff| diff.migration_blocker.is_none()))
            .zip(provider(&self.connection))
            .map(|((snapshot, comparison), driver)| snapshot.migration_to(comparison, driver));
    }

    fn migration_sql(&self) -> Option<String> {
        let plan = self.migration.as_ref()?;
        let sql = MigrationPlanner::preview_sql(plan, false);
        (!sql.trim().is_empty() && !placeholder_remains(&sql)).then_some(sql)
    }

    fn request_migration_sql(&mut self) {
        if self.migration.as_ref().is_some_and(|plan| {
            plan.operations
                .iter()
                .any(|op| op.provider_supported && op.risk == MigrationRisk::Destructive)
        }) {
            self.confirmation = Some(Confirmation::MigrationSql);
        } else {
            self.pending_sql = self.migration_sql();
        }
    }

    fn accept_confirmation(&mut self, expected: Confirmation) {
        if self.confirmation != Some(expected) {
            return;
        }
        self.confirmation = None;
        match expected {
            Confirmation::ReplaceSnapshot => self.capture_snapshot(),
            Confirmation::MigrationSql => self.pending_sql = self.migration_sql(),
            Confirmation::DataSql => self.pending_sql = self.data.sync_sql(),
        }
    }
}

async fn pick_and_write_report(
    text: String,
    file_name: String,
    extension: &'static str,
    cx: &gpui_kit::AsyncApp,
) -> Result<Option<std::path::PathBuf>, String> {
    let Some(file) = rfd::AsyncFileDialog::new()
        .set_title("Save schema comparison report")
        .add_filter(extension, &[extension])
        .set_file_name(&file_name)
        .save_file()
        .await
    else {
        return Ok(None);
    };
    let path = file.path().to_path_buf();
    let write_path = path.clone();
    cx.background_executor()
        .spawn(async move {
            crate::server_admin::audit_export::write_file_atomically(&write_path, text.as_bytes())
                .map(|()| path)
                .map_err(|error| format!("Report write failed for {}: {error}", write_path.display()))
        })
        .await
        .map(Some)
}

fn provider(connection: &UiConnectionSummary) -> Option<&'static str> {
    match connection.driver.trim().to_ascii_lowercase().as_str() {
        "postgresql" | "postgres" => Some("PostgreSQL"),
        "sqlite" => Some("SQLite"),
        _ => None,
    }
}

fn connection_label(connection: &UiConnectionSummary) -> String {
    format!("{} ({}, {})", connection.name, connection.database, connection.id)
}

fn qualified(schema: &str, name: &str) -> String {
    if schema.is_empty() {
        format!("{name:?}")
    } else {
        format!("{schema:?}.{name:?}")
    }
}
