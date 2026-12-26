//! What the shell (activity rail, status bar) reads from and asks of the workbench.

use db_pro_protocol::UiSchemaSummary;
use gpui_kit::{App, Context};

use super::QueryWorkbench;
use crate::app::i18n::tr;
use crate::app::notifications::FeedbackLevel;

/// The history tab, or the drawer of saved queries above the SQL editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LibraryPanel {
    History,
    SavedQueries,
}

/// The part of the workbench the user is looking at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WorkbenchSurface {
    Editor,
    Library(LibraryPanel),
    Diagram,
}

impl QueryWorkbench {
    pub(crate) fn surface(&self) -> WorkbenchSurface {
        if self.schema_diagram_focus.is_some() {
            return WorkbenchSurface::Diagram;
        }
        if self.shows_history() {
            return WorkbenchSurface::Library(LibraryPanel::History);
        }
        // The drawer belongs to the SQL editor, which a table or the overview covers.
        if self.show_schema_overview || self.table_preview.is_some() {
            return WorkbenchSurface::Editor;
        }
        if self.saved_queries_expanded {
            WorkbenchSurface::Library(LibraryPanel::SavedQueries)
        } else {
            WorkbenchSurface::Editor
        }
    }

    /// Leaves the history, the drawer and the diagram; an open table stays open.
    pub(crate) fn show_editor(&mut self, cx: &mut Context<Self>) {
        self.history.step_back();
        self.saved_queries_expanded = false;
        self.schema_diagram_focus = None;
        self.show_schema_overview = false;
        cx.notify();
    }

    /// Opens `panel`, or closes it when `may_close` and it is already on screen.
    pub(crate) fn toggle_library_panel(&mut self, panel: LibraryPanel, may_close: bool, cx: &mut Context<Self>) {
        cx.notify();
        if self.surface() == WorkbenchSurface::Library(panel) {
            if may_close {
                match panel {
                    LibraryPanel::History => self.close_history(),
                    LibraryPanel::SavedQueries => self.saved_queries_expanded = false,
                }
            }
            return;
        }
        if panel == LibraryPanel::History {
            self.open_history();
            return;
        }
        self.schema_diagram_focus = None;
        self.show_schema_overview = false;
        self.close_table_preview();
        // A table with staged edits refuses to be hidden and explains why itself.
        if self.table_preview.is_none() {
            self.history.step_back();
            self.saved_queries_expanded = true;
        }
    }

    /// Opens the ER diagram around the current table, or closes it when `may_close`.
    pub(crate) fn toggle_schema_diagram(&mut self, may_close: bool, cx: &mut Context<Self>) {
        cx.notify();
        if self.schema_diagram_focus.is_some() {
            if may_close {
                self.schema_diagram_focus = None;
            }
            return;
        }
        match self.diagram_focus_candidate(cx) {
            Some((schema, table)) => self.open_schema_diagram(schema, table),
            None => self.push_toast(
                FeedbackLevel::Info,
                tr("gpui.rail_schema_er"),
                tr("gpui.er_needs_tables"),
            ),
        }
    }

    fn diagram_focus_candidate(&self, cx: &App) -> Option<(String, String)> {
        let schema = &self.active_tab().query_schema;
        self.active_table_key()
            .or_else(|| {
                schema
                    .selected_table(cx)
                    .map(|table| (table.schema.clone(), table.name.clone()))
            })
            .or_else(|| first_table(schema.summary.as_deref()?, schema.selected(cx).as_deref()))
    }

    pub(crate) fn cursor_statement(&self, cx: &App) -> Option<usize> {
        let tab = self.active_tab();
        (tab.sections.len() > 1)
            .then(|| tab.current_section(cx).map(|section| section.number))
            .flatten()
    }

    /// `schema · N tables · N views · N functions` for the status bar, once introspected.
    pub(crate) fn schema_status_summary(&self, cx: &App) -> Option<String> {
        let schema = &self.active_tab().query_schema;
        let summary = schema.summary.as_deref()?;
        let selected = schema.selected(cx);
        Some(format!(
            "{} · {}",
            schema.active_schema_label(cx),
            object_counts(summary, selected.as_deref())
        ))
    }
}

/// The first table of `schema`, or of the whole database when no schema is selected.
fn first_table(summary: &UiSchemaSummary, schema: Option<&str>) -> Option<(String, String)> {
    summary
        .table_details
        .iter()
        .find(|table| schema.is_none_or(|name| table.schema == name))
        .map(|table| (table.schema.clone(), table.name.clone()))
}

/// Object counts of `schema` (or of every schema); kinds without objects are left out.
fn object_counts(summary: &UiSchemaSummary, schema: Option<&str>) -> String {
    let within = |name: &str| schema.is_none_or(|selected| selected == name);
    let tables = summary.table_details.iter().filter(|t| within(&t.schema)).count();
    let views = summary.views.iter().filter(|v| within(&v.schema)).count();
    let functions = summary.functions.iter().filter(|f| within(&f.schema)).count();
    let mut parts = vec![count_label(tables, "table")];
    if views > 0 {
        parts.push(count_label(views, "view"));
    }
    if functions > 0 {
        parts.push(count_label(functions, "function"));
    }
    parts.join(" · ")
}

fn count_label(count: usize, noun: &str) -> String {
    let plural = if count == 1 { "" } else { "s" };
    format!("{count} {noun}{plural}")
}

#[cfg(test)]
#[path = "tests/shell_surface_tests.rs"]
mod tests;
