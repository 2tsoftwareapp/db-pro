//! Read and replace one tab's text on behalf of the Agent.

use gpui_kit::{App, Context, Window};

use super::QueryWorkbench;

impl QueryWorkbench {
    /// A tab holds or is opening a transaction, so other work on this connection must wait.
    pub(crate) fn holds_transaction(&self) -> bool {
        self.tabs
            .iter()
            .any(|tab| tab.in_transaction || tab.pending_transaction.is_some())
    }

    pub(crate) fn active_document(&self, cx: &App) -> (String, String) {
        let tab = self.active_tab();
        (tab.id.clone(), tab.editor.read(cx).value().to_string())
    }

    pub(crate) fn agent_schema_context(&self, cx: &App) -> Option<(String, String)> {
        let schema = &self.active_tab().query_schema;
        let summary = schema.summary.as_ref()?;
        let active_schema = schema.selected(cx);
        let tables: Vec<String> = summary
            .table_details
            .iter()
            .filter(|t| active_schema.as_deref().is_none_or(|s| t.schema == s))
            .take(40)
            .map(|t| format!("{}.{} ({} cols)", t.schema, t.name, t.columns.len()))
            .collect();
        let label = active_schema.as_deref().map_or_else(
            || format!("Schema ({} tables)", summary.table_details.len()),
            |s| format!("Schema: {s}"),
        );
        let detail = format!("Tables: {}", tables.join(", "));
        Some((label, detail))
    }

    pub(crate) fn agent_selected_table_context(&self, cx: &App) -> Option<(String, String)> {
        if let Some(preview) = &self.table_preview {
            let label = format!("DDL: {}.{}", preview.schema, preview.table);
            if let Some(ddl) = &preview.ddl.loaded {
                return Some((label, ddl.sql.clone()));
            }
        }
        let table = self
            .active_tab()
            .query_schema
            .selected_table(cx)
            .or_else(|| self.active_tab().query_schema.summary.as_ref()?.table_details.first())?;
        let cols = table
            .columns
            .iter()
            .map(|c| {
                let pk = if c.is_primary_key { " PRIMARY KEY" } else { "" };
                let nn = if c.nullable { "" } else { " NOT NULL" };
                format!("  {} {}{}{}", c.name, c.data_type, nn, pk)
            })
            .collect::<Vec<_>>()
            .join(",\n");
        let label = format!("DDL: {}.{}", table.schema, table.name);
        let detail = format!("CREATE TABLE {}.{} (\n{}\n);", table.schema, table.name, cols);
        Some((label, detail))
    }

    /// Replaces the text only if it still equals `expected`; the tab stays unsaved.
    pub(crate) fn replace_document(
        &mut self,
        tab_id: &str,
        expected: &str,
        sql: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(index) = self.tab_index(tab_id) else {
            return false;
        };
        let editor = self.tabs[index].editor.clone();
        if editor.read(cx).value() != expected {
            return false;
        }
        let tab = &mut self.tabs[index];
        tab.snippet = None;
        tab.suppress_change_hooks = true;
        editor.update(cx, |editor, cx| editor.set_value(sql, window, cx));
        let tab = &mut self.tabs[index];
        tab.suppress_change_hooks = false;
        tab.last_known_sql = sql.to_owned();
        tab.on_text_changed(cx);
        tab.refresh_lint(cx);
        cx.notify();
        true
    }
}
