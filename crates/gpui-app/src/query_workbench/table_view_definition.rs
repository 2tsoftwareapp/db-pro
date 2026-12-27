//! Editable SQL body for `TablePreviewMode::Definition` (view / materialized
//! view). Validate and Preview delegate to the Query Editor's own, already
//! tested, Explain/Run machinery instead of duplicating it: both open the
//! view's SQL (wrapped for Preview) in a new query tab and run it there.

use db_pro_core::domain::sql_syntax::SqlSyntaxDialect;
use db_pro_core::domain::view_plan::{plan_view_definition, ViewDefinitionPlanRequest};
use db_pro_protocol::{RequestId, UiCommand, UiEvent};
use gpui_kit::component::input::EditorState;
use gpui_kit::{App, AppContext as _, Context, Entity, Window};

use super::highlighter::sql_highlighter_factory;
use super::QueryWorkbench;
use crate::app::notifications::FeedbackLevel;

pub(super) struct ViewDefinitionEditor {
    pub(super) editor: Entity<EditorState>,
    pub(super) materialized: bool,
    /// The SQL body as last loaded from, or saved to, the database.
    loaded_sql: String,
    /// Generated DDL for the text currently in `editor`, from "Preview Changes".
    pub(super) plan: Option<Result<String, String>>,
    /// The editor text `plan` was generated from, so a later edit can be
    /// detected and the stale plan/confirmation invalidated before Apply.
    planned_source_sql: Option<String>,
    pub(super) confirmed: bool,
    pub(super) apply_request: Option<RequestId>,
    pub(super) apply_error: Option<String>,
}

fn is_stale_source(planned: Option<&str>, current: &str) -> bool {
    planned.is_some_and(|planned| planned != current)
}

impl ViewDefinitionEditor {
    fn new(sql: &str, materialized: bool, driver: &str, window: &mut Window, cx: &mut Context<QueryWorkbench>) -> Self {
        let dialect = SqlSyntaxDialect::from_driver_name(driver);
        let editor = cx.new(|cx| {
            let mut editor = EditorState::new(window, cx)
                .placeholder("Write the view's SELECT statement.")
                .default_value(sql);
            editor.set_highlighter_factory(sql_highlighter_factory(dialect), cx);
            editor
        });
        Self {
            editor,
            materialized,
            loaded_sql: sql.to_owned(),
            plan: None,
            planned_source_sql: None,
            confirmed: false,
            apply_request: None,
            apply_error: None,
        }
    }

    pub(super) fn is_dirty(&self, cx: &App) -> bool {
        self.editor.read(cx).value() != self.loaded_sql
    }

    fn sql(&self, cx: &App) -> String {
        self.editor.read(cx).value().to_string()
    }

    /// A plan exists but the editor text no longer matches what produced it.
    pub(super) fn is_plan_stale(&self, cx: &App) -> bool {
        is_stale_source(self.planned_source_sql.as_deref(), &self.sql(cx))
    }
}

impl QueryWorkbench {
    /// Lazily seeds the Definition editor from the view's current SQL body
    /// (`pg_get_viewdef`, already loaded with the schema summary). Only ever
    /// called once per tab; later edits live in `editor` until applied.
    pub(super) fn ensure_view_definition_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(preview) = &self.table_preview else {
            return;
        };
        if preview.view_definition.is_some() {
            return;
        }
        let (schema, table) = (preview.schema.clone(), preview.table.clone());
        let materialized =
            self.preview_relation_kind() == Some(db_pro_core::domain::schema::RelationKind::MaterializedView);
        let seed_sql = self
            .active_tab()
            .query_schema
            .summary
            .as_ref()
            .and_then(|summary| {
                summary
                    .views
                    .iter()
                    .find(|view| view.schema == schema && view.name == table)
            })
            .map(|view| view.definition.clone())
            .unwrap_or_default();
        let driver = self.connection.driver.clone();
        let editor = ViewDefinitionEditor::new(&seed_sql, materialized, &driver, window, cx);
        if let Some(preview) = &mut self.table_preview {
            preview.view_definition = Some(editor);
        }
    }

    /// The object kind of the open tab, from the schema summary's view list.
    /// `None` means it is a plain table (tables are never listed there).
    pub(super) fn preview_relation_kind(&self) -> Option<db_pro_core::domain::schema::RelationKind> {
        let preview = self.table_preview.as_ref()?;
        self.active_tab()
            .query_schema
            .summary
            .as_ref()?
            .views
            .iter()
            .find(|view| view.schema == preview.schema && view.name == preview.table)
            .map(|view| view.kind)
    }

    /// Opens the view's SQL in a new query tab and runs EXPLAIN on it (safe,
    /// never executes the statement) — the same check "Explain" already does
    /// for hand-typed SQL.
    pub(super) fn validate_view_definition(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(sql) = self.view_definition_sql(cx) else {
            return;
        };
        if sql.trim().is_empty() {
            return;
        }
        self.open_sql(&sql, window, cx);
        self.explain(false, cx);
    }

    /// Opens `SELECT * FROM (<body>) LIMIT 50` in a new query tab and runs it,
    /// reusing the Query Editor's own result grid and pagination.
    pub(super) fn preview_view_definition(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(sql) = self.view_definition_sql(cx) else {
            return;
        };
        if sql.trim().is_empty() {
            return;
        }
        self.open_sql(&wrap_preview_sql(&sql), window, cx);
        self.run_script(cx);
    }

    fn view_definition_sql(&self, cx: &App) -> Option<String> {
        Some(self.table_preview.as_ref()?.view_definition.as_ref()?.sql(cx))
    }

    /// Builds the `CREATE OR REPLACE VIEW` / `DROP` + `CREATE` DDL for the
    /// text currently in the editor, without running it.
    pub(super) fn plan_view_definition_change(&mut self, cx: &mut Context<Self>) {
        let Some(preview) = &self.table_preview else {
            return;
        };
        let Some(editor) = &preview.view_definition else {
            return;
        };
        let source_sql = editor.sql(cx);
        let plan = plan_view_definition(ViewDefinitionPlanRequest {
            schema: &preview.schema,
            name: &preview.table,
            select_sql: &source_sql,
            materialized: editor.materialized,
            driver: &self.connection.driver,
        });
        if let Some(preview) = &mut self.table_preview {
            if let Some(editor) = &mut preview.view_definition {
                editor.plan = Some(plan);
                editor.planned_source_sql = Some(source_sql);
                editor.confirmed = false;
                editor.apply_error = None;
            }
        }
    }

    pub(super) fn set_view_definition_confirmed(&mut self, confirmed: bool) {
        if let Some(preview) = &mut self.table_preview {
            if let Some(editor) = &mut preview.view_definition {
                editor.confirmed = confirmed;
            }
        }
    }

    /// Sends the previewed statements. Requires an explicit confirmation
    /// first — this can drop and recreate the object (materialized views, or
    /// a plain view when its column set changed). If the editor text changed
    /// since "Preview Changes" built `plan`, the plan is stale: refuse to
    /// apply it and ask for a fresh preview instead.
    pub(super) fn apply_view_definition_change(&mut self, cx: &App) {
        if self.connection.readonly {
            return;
        }
        let Some(preview) = &self.table_preview else {
            return;
        };
        let Some(editor) = &preview.view_definition else {
            return;
        };
        if !editor.confirmed || editor.apply_request.is_some() {
            return;
        }
        if editor.is_plan_stale(cx) {
            if let Some(preview) = &mut self.table_preview {
                if let Some(editor) = &mut preview.view_definition {
                    editor.plan = None;
                    editor.planned_source_sql = None;
                    editor.confirmed = false;
                    editor.apply_error =
                        Some("The SQL changed since Preview Changes. Preview the new statement again.".to_owned());
                }
            }
            return;
        }
        let Some(Ok(sql)) = editor.plan.clone() else {
            return;
        };
        let request_id = self.bridge.next_request_id();
        let sent = self
            .bridge
            .send(UiCommand::ExecuteDdl {
                request_id,
                connection_id: self.connection.id.clone(),
                sql,
            })
            .is_ok();
        let Some(preview) = &mut self.table_preview else {
            return;
        };
        let Some(editor) = &mut preview.view_definition else {
            return;
        };
        if sent {
            editor.apply_request = Some(request_id);
            editor.apply_error = None;
        } else {
            editor.apply_error = Some("Runtime command channel is closed".to_owned());
        }
    }

    pub(super) fn on_view_definition_event(&mut self, event: &UiEvent) -> bool {
        let Some(request_id) = self
            .table_preview
            .as_ref()
            .and_then(|preview| preview.view_definition.as_ref())
            .and_then(|editor| editor.apply_request)
        else {
            return false;
        };
        match event {
            UiEvent::DdlCompleted { request_id: id, .. } if *id == request_id => {
                self.finish_view_definition_apply(None);
                true
            }
            UiEvent::QueryFailed {
                request_id: id,
                message,
            } if *id == request_id => {
                self.finish_view_definition_apply(Some(message.clone()));
                true
            }
            _ => false,
        }
    }

    fn finish_view_definition_apply(&mut self, error: Option<String>) {
        let subject = self
            .table_preview
            .as_ref()
            .map(|preview| format!("{}.{}", preview.schema, preview.table))
            .unwrap_or_default();
        if let Some(preview) = &mut self.table_preview {
            if let Some(editor) = &mut preview.view_definition {
                editor.apply_request = None;
                editor.apply_error = error.clone();
            }
            if error.is_none() {
                // The applied text is now the database's own. Update `loaded_sql` in
                // place instead of dropping the editor: `reload_all_schemas` below is
                // async, so dropping it here would let the very next render frame
                // re-seed the editor from the not-yet-refreshed schema summary and
                // revert the just-applied edit. The old plan/confirmation no longer
                // describe the (now matching) editor text, so clear both.
                if let Some(editor) = &mut preview.view_definition {
                    if let Some(applied_sql) = editor.planned_source_sql.take() {
                        editor.loaded_sql = applied_sql;
                    }
                    editor.plan = None;
                    editor.confirmed = false;
                }
                preview.ddl.mark_stale();
            }
        }
        if error.is_none() {
            self.ensure_table_ddl();
            self.push_toast(
                FeedbackLevel::Success,
                "Definition applied",
                format!("Updated {subject}."),
            );
            self.reload_all_schemas();
        }
    }
}

/// Matches `view_plan::strip_trailing_semicolon`'s behavior: the view body
/// (loaded from `pg_get_viewdef`, or hand-typed) commonly ends with `;`,
/// which would otherwise land inside the wrapping derived-table SQL below.
fn strip_trailing_semicolon(select_sql: &str) -> &str {
    select_sql.strip_suffix(';').map_or(select_sql, str::trim_end)
}

/// `SELECT * FROM (<body>) LIMIT 50`, aliased so every dialect accepts the
/// derived table.
fn wrap_preview_sql(sql: &str) -> String {
    format!(
        "SELECT * FROM (\n{}\n) AS view_preview LIMIT 50",
        strip_trailing_semicolon(sql.trim())
    )
}

#[cfg(test)]
#[path = "tests/table_view_definition_tests.rs"]
mod tests;
