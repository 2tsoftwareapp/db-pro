// cc-scan:allow-file HUGE_FUNCTION,LONG_FUNCTION,HARD_COMPLEXITY,COMPLEXITY,DEEP_NESTING
// cc-scan:allow-file HARD_PARAMS,TOO_MANY_PARAMS,DUPLICATE_BLOCK
// egui painter/view file: fns are linear layout code; branches are per-state paint variants.
//! Queries / Data / Problems / History sidebar activities.
use db_pro_core::application::driver_dialect::driver_type_from_name;
use super::sidebar_data_view::{SidebarDataAction, SidebarDataContext};
use super::sidebar_problems_view::{SidebarProblemsAction, SidebarProblemsContext};
use super::sidebar_queries_surface_view::{SidebarQueriesSurfaceAction, SidebarQueriesSurfaceContext};
use super::sidebar_query_library_view::SidebarQueryLibraryAction;
use super::*;

impl DbProApp {
    /// The queries/history surfaces read the same session slices; build the
    /// context once here so the two draw paths cannot drift apart.
    fn queries_surface_context(&self) -> SidebarQueriesSurfaceContext<'_> {
        SidebarQueriesSurfaceContext {
            theme: self.theme,
            documents: &self.query.session.documents,
            active_tab: self.workspace.active_tab,
            active_document_index: self.query.session.active_document_index,
            saved_queries: &self.query.library.saved_queries,
            query_folders: &self.query.library.query_folders,
            history: &self.query.editor.query_history,
            history_entries: &self.query.editor.query_history_entries,
            catalog: &self.connection.catalog,
            history_outcome_filter: self.query.editor.history_outcome_filter,
            history_selected_id: self.query.editor.history_selected_id.as_deref(),
            saved_query_delete_id: self.overlay.saved_query_delete_id.as_deref(),
        }
    }

    pub(super) fn draw_queries(&mut self, ui: &mut egui::Ui) {
        let actions = self.queries_surface_context().draw(ui);
        for action in actions {
            match action {
                SidebarQueriesSurfaceAction::OpenQuery(action) => self.apply_sidebar_query_action(action),
                SidebarQueriesSurfaceAction::Library(action) => self.apply_sidebar_query_library_action(ui, action),
                SidebarQueriesSurfaceAction::Shortcut(action) => self.apply_sidebar_query_shortcut_action(action),
                SidebarQueriesSurfaceAction::History(action) => self.apply_sidebar_history_action(ui, action),
            }
        }
    }

    fn apply_sidebar_query_action(&mut self, action: sidebar_queries_view::SidebarQueriesAction) {
        match action {
            sidebar_queries_view::SidebarQueriesAction::NewQuery => self.new_query_document(),
            sidebar_queries_view::SidebarQueriesAction::NewScratch => self.new_scratch_query_document(),
            sidebar_queries_view::SidebarQueriesAction::Select(index) => {
                self.switch_query_document(index);
                self.workspace.active_tab = WorkspaceTab::Query;
            }
            sidebar_queries_view::SidebarQueriesAction::Duplicate(index) => self.duplicate_query_document(index),
            sidebar_queries_view::SidebarQueriesAction::Rename(index) => self.rename_query_document_inline(index),
            sidebar_queries_view::SidebarQueriesAction::Close(index) => self.request_close_query_document(index),
        }
    }

    fn apply_sidebar_query_shortcut_action(
        &mut self,
        action: sidebar_query_shortcuts_view::SidebarQueryShortcutAction,
    ) {
        match action {
            sidebar_query_shortcuts_view::SidebarQueryShortcutAction::InsertSnippet(snippet) => {
                self.insert_snippet(&snippet);
                self.workspace.active_tab = WorkspaceTab::Query;
                self.workspace.activity = Activity::Queries;
            }
            sidebar_query_shortcuts_view::SidebarQueryShortcutAction::NewScratch => {
                self.new_scratch_query_document();
            }
        }
    }

    pub(super) fn draw_data_activity(&mut self, ui: &mut egui::Ui) {
        let actions = {
            let context = SidebarDataContext {
                theme: self.theme,
                pinned_tables: &self.schema.explorer.pinned_tables,
                recent_tables: &self.schema.explorer.recent_tables,
                selected_table: self.schema.explorer.selected_table.as_deref(),
            };
            context.draw(ui)
        };
        for action in actions {
            match action {
                SidebarDataAction::OpenData(table) => {
                    self.open_table(table);
                    self.table.state.table_view = TableView::Data;
                }
                SidebarDataAction::OpenStructure(table) => self.open_table_from_palette(table),
            SidebarDataAction::OpenQuery(table) => {
                let schema = self.active_schema().to_owned();
                let driver = driver_type_from_name(self.active_driver());
                let query = result_grid_export::select_table_snippet(driver, &schema, &table, 100);
                self.open_query_document_with(query, None);
                self.feedback.runtime_message = t!("sidebar.query_ready", table = table.as_str()).into_owned();
            }
                SidebarDataAction::TogglePinned(table) => self.toggle_pinned_table(table),
                SidebarDataAction::RemoveRecent(table) => {
                    self.schema.explorer.remove_recent_table(&table);
                    self.feedback.runtime_message = t!("sidebar.removed_recent", table = table.as_str()).into_owned();
                }
            }
        }
    }

    pub(super) fn draw_problems(&mut self, ui: &mut egui::Ui) {
        let entries = self.collect_problem_entries();
        let actions = {
            let context = SidebarProblemsContext {
                theme: self.theme,
                entries: &entries,
                severity_filter: self.query.editor.problems_severity_filter,
                source_filter: self.query.editor.problems_source_filter,
                selected: self
                    .query
                    .editor
                    .problems_selected
                    .as_ref()
                    .map(|(document_id, index)| (document_id.as_str(), *index)),
            };
            context.draw(ui)
        };
        for action in actions {
            match action {
                SidebarProblemsAction::SetSeverityFilter(filter) => {
                    self.query.editor.problems_severity_filter = filter;
                }
                SidebarProblemsAction::SetSourceFilter(filter) => {
                    self.query.editor.problems_source_filter = filter;
                }
                SidebarProblemsAction::Select(entry) => {
                    self.query.editor.problems_selected = Some((entry.document_id.clone(), entry.diagnostic_index));
                    if entry.document_index == crate::app::problems_view::FILE_BACKED_DOCUMENT_INDEX {
                        self.open_workspace_sql_file(entry.document_title.clone());
                        self.workspace.files.select_panel_tab(FilesPanelTab::Search);
                    } else {
                        self.navigate_to_problem(&entry);
                    }
                }
                SidebarProblemsAction::QuickFix(entry) => {
                    self.apply_problem_fix(&entry);
                }
            }
        }
    }

    pub(super) fn draw_history(&mut self, ui: &mut egui::Ui) {
        if self.changes_pane(ui) { return; }
        for action in self.queries_surface_context().draw_history(ui) {
            match action {
                SidebarQueriesSurfaceAction::History(action) => self.apply_sidebar_history_action(ui, action),
                SidebarQueriesSurfaceAction::Library(action) => self.apply_sidebar_query_library_action(ui, action),
                SidebarQueriesSurfaceAction::OpenQuery(action) => self.apply_sidebar_query_action(action),
                SidebarQueriesSurfaceAction::Shortcut(action) => self.apply_sidebar_query_shortcut_action(action),
            }
        }
    }

    fn apply_sidebar_history_action(
        &mut self,
        ui: &mut egui::Ui,
        action: sidebar_history_view::SidebarHistoryAction,
    ) {
        match action {
            sidebar_history_view::SidebarHistoryAction::SetOutcomeFilter(filter) => {
                self.query.editor.history_outcome_filter = filter;
            }
            sidebar_history_view::SidebarHistoryAction::Select(id) => {
                self.query.editor.history_selected_id = id;
            }
            sidebar_history_view::SidebarHistoryAction::OpenAsNewQuery(sql) => {
                self.open_sql_document(t!("sidebar.history_replay_title").as_ref(), sql);
            }
            sidebar_history_view::SidebarHistoryAction::CopySql(sql) => {
                ui.output_mut(|output| output.commands.push(egui::OutputCommand::CopyText(sql)));
                self.feedback.runtime_message = t!("sidebar.copied_sql").into_owned();
            }
        }
    }

    fn apply_sidebar_query_library_action(&mut self, ui: &mut egui::Ui, action: SidebarQueryLibraryAction) {
        match action {
            SidebarQueryLibraryAction::NewQuery => self.new_query_document(),
            SidebarQueryLibraryAction::OpenQuery(sql) => {
                self.open_sql_document(t!("sidebar.saved_query_title").as_ref(), sql);
            }
            SidebarQueryLibraryAction::OpenHistory(sql) => {
                self.open_sql_document(t!("sidebar.history_replay_title").as_ref(), sql);
            }
            SidebarQueryLibraryAction::InsertSql(sql) => {
                self.insert_snippet(&sql);
                self.workspace.active_tab = WorkspaceTab::Query;
            }
            SidebarQueryLibraryAction::CopySql { name, sql } => {
                ui.output_mut(|output| output.commands.push(egui::OutputCommand::CopyText(sql)));
                self.feedback.runtime_message = t!("sidebar.copied_sql_named", name = name.as_str()).into_owned();
            }
            SidebarQueryLibraryAction::Rename(query) => self.rename_saved_query(&query),
            SidebarQueryLibraryAction::RequestDelete(id) => {
                self.overlay.saved_query_delete_id = Some(id);
            }
            SidebarQueryLibraryAction::ConfirmDelete(id) => {
                let request_id = self.next_request_id();
                if self.dispatch_command(query_save_commands::delete_query_command(request_id, id)) {
                    self.overlay.saved_query_delete_id = None;
                }
            }
            SidebarQueryLibraryAction::CancelDelete => {
                self.overlay.saved_query_delete_id = None;
            }
            SidebarQueryLibraryAction::RequestDeleteFolder(id) => {
                self.overlay.folder_delete_confirmation = id;
            }
        }
    }

    /// New untitled query document carrying `sql`, bound to the active
    /// connection/schema and focused. Shared by history replay and saved-query
    /// open so both paths stay identical.
    fn open_sql_document(&mut self, title: &str, sql: String) {
        self.open_query_document_with(sql, None);
        if let Some(document) = self
            .query
            .session
            .documents
            .get_mut(self.query.session.active_document_index)
        {
            document.title = title.to_owned();
        }
    }

    fn rename_saved_query(&mut self, query: &UiSavedQuerySummary) {
        let request_id = self.next_request_id();
        let name = if self.query.library.query_folder.trim().is_empty() {
            t!("sidebar.renamed_suffix", name = query.name.as_str()).into_owned()
        } else {
            self.query.library.query_folder.trim().to_owned()
        };
        self.dispatch_command(query_save_commands::rename_query_command(
            request_id,
            query.id.clone(),
            name,
        ));
    }
}
