//! The Properties view of a table: its definition, statistics and privileges in seven sections.
//!
//! Every edit is staged first. The staged changes of all sections are reviewed as one script and
//! applied together.

use std::rc::Rc;

use db_pro_core::domain::connection::DriverType;
use db_pro_core::domain::table_design::{DesignFailure, TableSection};
use db_pro_core::domain::table_properties::TableProperties;
use db_pro_protocol::{RequestId, UiCommand, UiEvent};
use gpui_kit::component::input::InputState;
use gpui_kit::{Context, Entity, Subscription, Window};

use self::form_state::FormState;
use self::model::{server_spec, ObjectId, ObjectKey, Staging};
use self::review::Review;
use self::table_list::ListTables;
use super::table_data_preview::TablePreviewMode;
use super::{driver_type, QueryWorkbench};
use crate::app::notifications::FeedbackLevel;

mod apply;
mod editing;
mod facts;
mod form_state;
mod format;
mod forms;
mod inspector;
mod model;
mod reports;
mod review;
mod rows;
mod table_list;
mod toolbar;
mod view;

const CHANNEL_CLOSED: &str = "Runtime command channel is closed";

/// Everything the Properties view keeps for one open table.
#[derive(Default)]
pub(super) struct TablePropertiesState {
    request: Option<RequestId>,
    error: Option<String>,
    loaded: Option<Rc<TableProperties>>,
    section: TableSection,
    staging: Staging,
    selected: Option<ObjectKey>,
    form: Option<FormState>,
    /// Why the last action was refused.
    notice: Option<String>,
    group: Option<String>,
    filter: Option<(Entity<InputState>, Subscription)>,
    lists: ListTables,
    review: Option<Review>,
    run: Option<Run>,
    /// The columns changed, so the row grid has to start over with the new ones.
    grid_stale: bool,
}

/// A statement of this view that is running on the server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Run {
    request_id: RequestId,
    analyze: bool,
}

impl TablePropertiesState {
    pub(super) fn staged_count(&self) -> usize {
        self.staging.len()
    }

    pub(super) fn is_running(&self) -> bool {
        self.run.is_some()
    }

    pub(super) fn has_unsaved_changes(&self) -> bool {
        !self.staging.is_empty() || self.is_running() || self.has_open_edits()
    }

    fn has_open_edits(&self) -> bool {
        self.form.as_ref().is_some_and(FormState::is_dirty)
    }

    pub(super) fn owns_request(&self, request_id: RequestId) -> bool {
        self.request == Some(request_id) || self.run.is_some_and(|run| run.request_id == request_id)
    }

    /// Shows why the table cannot be left. A form with edits is named, as it is the first to settle.
    pub(super) fn refuse_leaving(&mut self) {
        self.notice = Some(if self.is_running() {
            "Wait for the running table change to finish before leaving.".to_owned()
        } else {
            "Apply or discard the staged table changes before leaving.".to_owned()
        });
    }

    pub(super) fn status_summary(&self) -> Option<String> {
        (!self.staging.is_empty()).then(|| format!("{} · Not yet applied", self.staging.summary()))
    }

    fn finish_load(&mut self, properties: TableProperties) {
        self.request = None;
        self.error = None;
        // The selected object may be gone, and its form shows the old definition.
        self.form = None;
        self.selected = self.selected.take().filter(|key| object_exists(&properties, key));
        self.loaded = Some(Rc::new(properties));
        self.lists.mark_stale();
    }

    fn discard_edits(&mut self) {
        self.staging.clear();
        self.form = None;
        self.notice = None;
        self.selected = self.selected.take().filter(|key| !key.is_new());
        self.lists.mark_stale();
    }
}

fn object_exists(table: &TableProperties, key: &ObjectKey) -> bool {
    let ObjectId::Existing(id) = &key.id else {
        return false;
    };
    server_spec(table, key).is_some()
        || match key.list {
            model::ObjectList::Statistics => table.statistics.iter().any(|item| item.column == *id),
            model::ObjectList::Inbound => table.inbound.iter().any(|item| rows::reports::inbound_id(item) == *id),
            _ => false,
        }
}

impl QueryWorkbench {
    fn properties_mut(&mut self) -> Option<&mut TablePropertiesState> {
        self.table_preview.as_mut().map(|preview| &mut preview.properties)
    }

    /// The runtime names drivers in text; an unknown one can be shown but not edited.
    fn properties_driver(&self) -> Option<DriverType> {
        driver_type(&self.connection.driver)
    }

    /// Loads the properties the first time the view is shown.
    pub(super) fn ensure_table_properties(&mut self) {
        let missing = self.table_preview.as_ref().is_some_and(|preview| {
            preview.mode == TablePreviewMode::Properties
                && preview.properties.loaded.is_none()
                && preview.properties.error.is_none()
                && preview.properties.request.is_none()
        });
        if missing {
            self.load_table_properties();
        }
    }

    fn load_table_properties(&mut self) {
        let Some(preview) = &mut self.table_preview else {
            return;
        };
        let request_id = self.bridge.next_request_id();
        let sent = self.bridge.send(UiCommand::LoadTableProperties {
            request_id,
            connection_id: self.connection.id.clone(),
            schema: preview.schema.clone(),
            table: preview.table.clone(),
        });
        let state = &mut preview.properties;
        state.error = None;
        match sent {
            Ok(()) => state.request = Some(request_id),
            Err(_) => state.error = Some(CHANNEL_CLOSED.to_owned()),
        }
    }

    pub(super) fn on_table_properties_event(&mut self, event: &UiEvent) -> bool {
        let Some(state) = self.properties_mut() else {
            return false;
        };
        let running = state.run;
        let is_run = |id: &RequestId| running.is_some_and(|run| run.request_id == *id);
        match event {
            UiEvent::TablePropertiesLoaded {
                request_id, properties, ..
            } if state.request == Some(*request_id) => state.finish_load((**properties).clone()),
            UiEvent::QueryFailed { request_id, message } if state.request == Some(*request_id) => {
                state.request = None;
                state.loaded = None;
                state.error = Some(message.clone());
            }
            UiEvent::TableDesignApplied { request_id } if is_run(request_id) => self.finish_design(Ok(())),
            UiEvent::TableDesignFailed { request_id, failure } if is_run(request_id) => {
                self.finish_design(Err(failure.clone()));
            }
            UiEvent::QueryFailed { request_id, message } if is_run(request_id) => {
                self.finish_design(Err(DesignFailure::nothing_applied(message)));
            }
            _ => return false,
        }
        true
    }

    fn finish_design(&mut self, outcome: Result<(), DesignFailure>) {
        let Some(preview) = &mut self.table_preview else {
            return;
        };
        let subject = format!("{}.{}", preview.schema, preview.table);
        let state = &mut preview.properties;
        let Some(run) = state.run.take() else {
            return;
        };
        match outcome {
            Err(failure) if failure.applied == 0 => {
                // Nothing changed, so everything stays staged for another try.
                match &mut state.review {
                    Some(review) => review.error = Some(failure.message),
                    None => state.notice = Some(failure.message),
                }
                return;
            }
            Err(failure) => {
                state.notice = Some(format!(
                    "{} applied before this failed: {} The staged list was cleared because it no longer matches \
                     the table.",
                    format::plural(failure.applied, "statement was", "statements were"),
                    sentence(&failure.message),
                ));
                self.push_toast(FeedbackLevel::Error, "Table changes partly applied", subject);
            }
            Ok(()) if run.analyze => {
                self.push_toast(FeedbackLevel::Success, "Statistics refreshed", subject);
                self.load_table_properties();
                return;
            }
            Ok(()) => self.push_toast(FeedbackLevel::Success, "Table changes applied", subject),
        }
        self.reload_after_design();
    }

    /// Reads everything again that a structure change can touch.
    fn reload_after_design(&mut self) {
        if let Some(preview) = &mut self.table_preview {
            let state = &mut preview.properties;
            let notice = state.notice.take();
            state.discard_edits();
            state.notice = notice;
            state.review = None;
            state.grid_stale = true;
            preview.ddl_sql = None;
            preview.ddl_error = None;
        }
        self.load_table_properties();
        self.reload_all_schemas();
    }

    /// Restarts the row grid once the new columns are known. Filters and sorting go, because they
    /// can name a column that no longer exists.
    pub(super) fn refresh_stale_grid(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(preview) = &mut self.table_preview else {
            return;
        };
        if !preview.properties.grid_stale || preview.properties.request.is_some() {
            return;
        }
        preview.properties.grid_stale = false;
        if let Some(table) = &preview.properties.loaded {
            let columns: Vec<_> = table.columns.iter().map(|column| grid_column(table, column)).collect();
            preview.filter = super::table_data_filter::TableDataFilterState::new(
                &self.connection.driver,
                &preview.table,
                &columns,
                window,
                cx,
            );
        }
        preview.offset = 0;
        self.reload_table_preview();
    }
}

fn grid_column(
    table: &TableProperties,
    column: &db_pro_core::domain::table_properties::ColumnSpec,
) -> db_pro_protocol::UiSchemaColumn {
    use db_pro_core::domain::table_properties::ConstraintKind;
    db_pro_protocol::UiSchemaColumn {
        name: column.name.clone(),
        data_type: column.data_type.clone(),
        nullable: column.nullable,
        is_primary_key: table.constraints.iter().any(|constraint| {
            constraint.spec.kind == ConstraintKind::PrimaryKey && constraint.spec.columns.contains(&column.name)
        }),
    }
}

/// Server messages come with and without a full stop.
fn sentence(message: &str) -> String {
    format!("{}.", message.trim_end().trim_end_matches('.'))
}

#[cfg(test)]
#[path = "table_properties/tests/fixture.rs"]
mod fixture;

#[cfg(test)]
#[path = "table_properties/tests/state_tests.rs"]
mod tests;
