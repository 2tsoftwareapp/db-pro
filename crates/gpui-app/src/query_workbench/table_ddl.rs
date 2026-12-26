//! Loading the DDL of the open table, and keeping it in step with the database.

use db_pro_core::domain::schema::{DdlSource, RelationDdl};
use db_pro_core::domain::sql_syntax::SqlSyntaxDialect;
use db_pro_protocol::{RequestId, UiCommand, UiEvent};
use gpui_kit::component::input::EditorState;
use gpui_kit::{AppContext as _, Context, Entity, Window};

use super::highlighter::sql_highlighter_factory;
use super::tab_state::dialect_language_name;
use super::table_data_preview::TablePreviewMode;
use super::table_tabs::TableTabKey;
use super::QueryWorkbench;

#[derive(Default)]
pub(super) struct TableDdl {
    pub(super) request: Option<RequestId>,
    pub(super) loaded: Option<RelationDdl>,
    pub(super) error: Option<String>,
    /// The schema was read again after `loaded` was built.
    stale: bool,
    viewer: Option<DdlViewer>,
}

struct DdlViewer {
    editor: Entity<EditorState>,
    text: String,
}

impl TableDdl {
    /// Takes the answer to this table's own request; any other event is left alone.
    pub(super) fn on_event(&mut self, event: &UiEvent) -> bool {
        match event {
            UiEvent::TableDdlLoaded { request_id, ddl } if self.request == Some(*request_id) => {
                self.request = None;
                self.loaded = Some(ddl.clone());
                self.error = None;
                true
            }
            UiEvent::QueryFailed { request_id, message } if self.request == Some(*request_id) => {
                self.request = None;
                // Nothing may be copied that is no longer on screen.
                self.loaded = None;
                self.error = Some(message.clone());
                true
            }
            _ => false,
        }
    }

    /// Whether showing the DDL needs a request that is not already running.
    fn needs_load(&self) -> bool {
        self.request.is_none() && (self.stale || (self.loaded.is_none() && self.error.is_none()))
    }

    /// Drops an answer still on its way, because it may describe the schema from before the refresh.
    pub(super) fn mark_stale(&mut self) {
        self.request = None;
        self.stale = true;
    }

    pub(super) fn viewer(&self) -> Option<&Entity<EditorState>> {
        self.viewer.as_ref().map(|viewer| &viewer.editor)
    }

    fn sync_viewer(&mut self, driver: &str, window: &mut Window, cx: &mut Context<QueryWorkbench>) {
        let Some(ddl) = &self.loaded else {
            return;
        };
        let text = ddl_document(ddl, driver).trim_end().to_owned();
        match &mut self.viewer {
            Some(viewer) if viewer.text == text => {}
            Some(viewer) => {
                viewer
                    .editor
                    .update(cx, |editor, cx| editor.set_value(text.clone(), window, cx));
                viewer.text = text;
            }
            None => {
                let dialect = SqlSyntaxDialect::from_driver_name(driver);
                let editor = cx.new(|cx| {
                    let mut editor = EditorState::new(window, cx)
                        .language(dialect_language_name(dialect))
                        .line_number(false)
                        .indent_guides(false)
                        .soft_wrap(true)
                        .default_value(text.clone());
                    editor.set_highlighter_factory(sql_highlighter_factory(dialect), cx);
                    editor
                });
                self.viewer = Some(DdlViewer { editor, text });
            }
        }
    }
}

/// The text on screen, which is also what Copy SQL and Open in Query hand over. Rebuilt DDL carries
/// its own warning, so a copy pasted elsewhere is not taken for a backup.
pub(super) fn ddl_document(ddl: &RelationDdl, driver: &str) -> String {
    let sql = ddl.sql.trim_end();
    match ddl.source {
        DdlSource::Stored => format!("{sql}\n"),
        DdlSource::Reconstructed => format!(
            "-- Reconstructed {driver} definition from database metadata.\n\
             -- Not the original source or a database backup.\n\n{sql}\n"
        ),
    }
}

impl QueryWorkbench {
    pub(super) fn load_table_ddl(&mut self) {
        let Some(preview) = &mut self.table_preview else {
            return;
        };
        if preview.ddl.request.is_some() {
            return;
        }
        preview.ddl.error = None;
        preview.ddl.stale = false;
        let request_id = self.bridge.next_request_id();
        let command = UiCommand::LoadTableDdl {
            request_id,
            connection_id: self.connection.id.clone(),
            schema: preview.schema.clone(),
            table: preview.table.clone(),
        };
        match self.bridge.send(command) {
            Ok(()) => preview.ddl.request = Some(request_id),
            Err(_) => preview.ddl.error = Some("Runtime command channel is closed".to_owned()),
        }
    }

    /// Loads the DDL when its view is on screen and has nothing current to show.
    pub(super) fn ensure_table_ddl(&mut self) {
        let needed = self
            .table_preview
            .as_ref()
            .is_some_and(|preview| preview.mode == TablePreviewMode::Ddl && preview.ddl.needs_load());
        if needed {
            self.load_table_ddl();
        }
    }

    /// Whether the open table `key` is showing its DDL.
    pub(super) fn shows_ddl(&self, key: &TableTabKey) -> bool {
        self.all_table_previews()
            .any(|preview| preview.mode == TablePreviewMode::Ddl && preview.schema == key.0 && preview.table == key.1)
    }

    pub(super) fn is_refreshing_ddl(&self) -> bool {
        self.active_tab().query_schema.request_id.is_some()
            || self
                .table_preview
                .as_ref()
                .is_some_and(|preview| preview.ddl.request.is_some())
    }

    /// The DDL of every open table was built from the schema that has just been replaced.
    pub(super) fn on_schema_replaced(&mut self) {
        for preview in self.table_preview.iter_mut().chain(&mut self.parked_previews) {
            preview.ddl.mark_stale();
        }
        self.ensure_table_ddl();
    }

    pub(super) fn sync_ddl_viewer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(preview) = &mut self.table_preview {
            if preview.mode == TablePreviewMode::Ddl {
                preview.ddl.sync_viewer(&self.connection.driver, window, cx);
            }
        }
    }
}

#[cfg(test)]
#[path = "tests/table_ddl_tests.rs"]
mod tests;
