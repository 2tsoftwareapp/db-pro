// cc-scan:allow-file HUGE_FUNCTION,LONG_FUNCTION,HARD_COMPLEXITY,COMPLEXITY,DEEP_NESTING
// cc-scan:allow-file HARD_PARAMS,TOO_MANY_PARAMS,DUPLICATE_BLOCK
// egui painter/view file: fns are linear layout code; branches are per-state paint variants.
use db_pro_core::domain::connection::DriverType;
use db_pro_core::domain::sql_dialect::quote_sql_identifier;
use super::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum WorkspaceTabsAction {
    ActivateTab(WorkspaceTab),
    ActivateWelcome,
    CloseWelcome,
    CloseAllTabs,
    SwitchQuery(usize),
    RequestCloseQuery(usize),
    DuplicateQuery(usize),
    CloseOtherQueries(usize),
    CloseQueriesToRight(usize),
    RunQuery(usize),
    CloseWorkspaceTab(WorkspaceTab),
    RefreshTable,
    NewQuery,
}

pub(super) struct WorkspaceTabsViewContext<'a> {
    driver: DriverType,
    pub(super) theme: DbProTheme,
    pub(super) workspace: &'a WorkspaceFeatureState,
    pub(super) query: &'a QueryFeatureState,
    pub(super) schema: &'a SchemaWorkspaceState,
    pub(super) table: &'a TableEditorState,
    actions: Vec<WorkspaceTabsAction>,
    scroll_active_tab: bool,
}

impl<'a> WorkspaceTabsViewContext<'a> {
    pub(super) fn new(
        driver: DriverType,
        theme: DbProTheme,
        workspace: &'a WorkspaceFeatureState,
        query: &'a QueryFeatureState,
        schema: &'a SchemaWorkspaceState,
        table: &'a TableEditorState,
    ) -> Self {
        Self {
            driver,
            theme,
            workspace,
            query,
            schema,
            table,
            actions: Vec::new(),
            scroll_active_tab: false,
        }
    }

    pub(super) fn draw_workspace_tabs(&mut self, ui: &mut egui::Ui) -> Vec<WorkspaceTabsAction> {
        let modifier = Self::primary_modifier_label();
        let active_tab_id = match self.workspace.active_tab {
            WorkspaceTab::Welcome => 0,
            WorkspaceTab::Query => 1,
            WorkspaceTab::Table => 2,
            WorkspaceTab::SchemaObject => 3,
            WorkspaceTab::Results => 4,
            WorkspaceTab::Diagram => 5,
            WorkspaceTab::SchemaWorkbench => 6,
            WorkspaceTab::SchemaCompare => 7,
            WorkspaceTab::ComponentGallery => 8,
        };
        let mut active_target = egui::Id::unique("workspace-tabs-active-target").with(active_tab_id);
        if self.workspace.active_tab == WorkspaceTab::Query {
            if let Some(document) = self.query.session.active_document() {
                active_target = active_target.with(document.id.as_str());
            }
        }
        self.scroll_active_tab = active_tab_target_changed(ui.ctx(), active_target);
        // Keep a small gutter around the strip and between independent tab targets.
        let tabs_width = ui.available_width();
        ui.set_min_width(tabs_width);
        shell_surface_frame(
            self.theme,
            ShellSurface::Panel,
            egui::Margin::symmetric(SPACE_SM as i8, SPACE_XS as i8),
            false,
        )
        .show(ui, |ui| {
            let inner = ui.max_rect();
            ui.set_min_size(egui::vec2(
                inner.width(),
                ui.min_rect().height().max(DOCUMENT_TAB_HEIGHT),
            ));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(SPACE_XS, 0.0);

                ScrollArea::new(self.theme)
                    .horizontal(true)
                    .vertical(false)
                    .id_salt("workspace-tabs-scroll")
                    // Take full width; shrink height to the tab row (not the whole panel).
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing = egui::vec2(SPACE_XS, 0.0);

                            let mut close_all_requested = false;
                            self.draw_welcome_tab(ui, &mut close_all_requested);
                            self.draw_query_tabs(ui, modifier, &mut close_all_requested);
                            self.draw_table_tab(ui);
                            self.draw_schema_object_tab(ui);
                            self.draw_static_tab(ui, WorkspaceTab::Results, Icon::Table2, &t!("workspace.tab_results"));
                            self.draw_static_tab(
                                ui,
                                WorkspaceTab::Diagram,
                                Icon::ArrowRightLeft,
                                &t!("workspace.tab_diagram"),
                            );
                            self.draw_static_tab(
                                ui,
                                WorkspaceTab::SchemaWorkbench,
                                Icon::Boxes,
                                &t!("workspace.tab_schema_workbench"),
                            );
                            self.draw_static_tab(
                                ui,
                                WorkspaceTab::SchemaCompare,
                                Icon::GitCompare,
                                &t!("workspace.tab_schema_compare"),
                            );
                            self.draw_static_tab(
                                ui,
                                WorkspaceTab::ComponentGallery,
                                Icon::Palette,
                                &t!("workspace.tab_component_gallery"),
                            );
                            // 7. Plus Button for New Query
                            ui.add_space(SPACE_XS);
                            if Button::new(self.theme)
                                .icon(Icon::Plus)
                                .variant(ButtonVariant::Ghost)
                                .size(ButtonSize::IconSm)
                                .tooltip(t!("workspace.new_query_tab_tip", key = modifier).into_owned())
                                .access_label(t!("workspace.new_query_tab_tip", key = modifier).into_owned())
                                .show(ui)
                                .clicked()
                            {
                                self.new_query_document();
                            }
                        });
                    });
            });
        });

        std::mem::take(&mut self.actions)
    }

    fn draw_welcome_tab(&mut self, ui: &mut egui::Ui, close_all_requested: &mut bool) {
        let mut close_welcome_requested = false;
        // 1. Welcome Tab
        if self.workspace.welcome_open {
            let welcome_selected = self.workspace.active_tab == WorkspaceTab::Welcome;
            let welcome_action = draw_document_tab(
                ui,
                self.theme,
                DocumentTabItem {
                    selected: welcome_selected,
                    icon: Icon::House,
                    title: &t!("workspace.tab_welcome"),
                    unsaved: false,
                    show_close: true,
                },
                |ui, close_menu| {
                    ui.label(
                        RichText::new(t!("workspace.tab_welcome"))
                            .font(font_ui_label())
                            .strong()
                            .color(self.theme.text_primary),
                    );
                    Separator::horizontal(self.theme).show(ui);
                    if ctx_menu_item(
                        ui,
                        Some(Icon::X),
                        &t!("workspace.close_tab"),
                        None,
                        self.theme.text_primary,
                        self.theme,
                    )
                    .clicked()
                    {
                        close_welcome_requested = true;
                        *close_menu = true;
                    }
                    if ctx_menu_item(
                        ui,
                        Some(Icon::Layers),
                        &t!("workspace.close_all_tabs"),
                        None,
                        self.theme.text_primary,
                        self.theme,
                    )
                    .clicked()
                    {
                        *close_all_requested = true;
                        *close_menu = true;
                    }
                },
            );
            if welcome_selected && self.scroll_active_tab {
                ui.scroll_to_cursor(None);
            }
            if welcome_action.close_clicked {
                close_welcome_requested = true;
            } else if welcome_action.clicked {
                self.activate_welcome_tab();
            }
        }
        if close_welcome_requested {
            self.close_welcome_tab();
        }
    }

    fn draw_query_tabs(&mut self, ui: &mut egui::Ui, modifier: &str, close_all_requested: &mut bool) {
        // 2. Query Documents Tabs
        let documents: Vec<(usize, String, String)> = self
            .query
            .session
            .documents
            .iter()
            .enumerate()
            .map(|(index, doc)| (index, doc.title.clone(), doc.content().to_owned()))
            .collect();

        let mut switch_query_idx = None;
        let mut close_query_idx = None;
        let mut duplicate_query_idx = None;
        let mut close_others_idx = None;
        let mut close_right_idx = None;
        let mut run_query_idx = None;

        for (index, title, content) in &documents {
            let idx = *index;
            let selected =
                self.workspace.active_tab == WorkspaceTab::Query && self.query.session.active_document_index == idx;
            let is_running = self
                .query
                .session
                .documents
                .get(idx)
                .is_some_and(|doc| matches!(doc.execution_state, QueryExecutionState::Running(_)));
            let unsaved = self
                .query
                .session
                .documents
                .get(idx)
                .is_some_and(QueryDocument::is_dirty);
            let icon = if is_running { Icon::Loader } else { Icon::FileCode2 };

            let action = draw_document_tab(
                ui,
                self.theme,
                DocumentTabItem {
                    selected,
                    icon,
                    title,
                    unsaved,
                    show_close: true,
                },
                |ui, close_menu| {
                    ui.label(
                        RichText::new(title)
                            .font(font_ui_label())
                            .strong()
                            .color(self.theme.text_primary),
                    );
                    Separator::horizontal(self.theme).show(ui);
                    if ctx_menu_item(
                        ui,
                        Some(Icon::X),
                        &t!("workspace.close_tab_tip", key = modifier).into_owned(),
                        None,
                        self.theme.text_primary,
                        self.theme,
                    )
                    .clicked()
                    {
                        close_query_idx = Some(idx);
                        *close_menu = true;
                    }
                    if ctx_menu_item(
                        ui,
                        Some(Icon::Layers),
                        &t!("workspace.close_other_tabs"),
                        None,
                        self.theme.text_primary,
                        self.theme,
                    )
                    .clicked()
                    {
                        close_others_idx = Some(idx);
                        *close_menu = true;
                    }
                    if idx + 1 < self.query.session.documents.len()
                        && ctx_menu_item(
                            ui,
                            Some(Icon::ArrowRight),
                            &t!("workspace.close_tabs_right"),
                            None,
                            self.theme.text_primary,
                            self.theme,
                        )
                        .clicked()
                    {
                        close_right_idx = Some(idx);
                        *close_menu = true;
                    }
                    if ctx_menu_item(
                        ui,
                        Some(Icon::Layers),
                        &t!("workspace.close_all_tabs"),
                        None,
                        self.theme.text_primary,
                        self.theme,
                    )
                    .clicked()
                    {
                        *close_all_requested = true;
                        *close_menu = true;
                    }
                    Separator::horizontal(self.theme).show(ui);
                    if ctx_menu_item(
                        ui,
                        Some(Icon::Copy),
                        &t!("workspace.duplicate_tab"),
                        None,
                        self.theme.text_primary,
                        self.theme,
                    )
                    .clicked()
                    {
                        duplicate_query_idx = Some(idx);
                        *close_menu = true;
                    }
                    if ctx_menu_item(
                        ui,
                        Some(Icon::FileCode2),
                        &t!("workspace.copy_sql_content"),
                        None,
                        self.theme.text_primary,
                        self.theme,
                    )
                    .clicked()
                    {
                        ui.output_mut(|o| o.commands.push(egui::OutputCommand::CopyText(content.clone())));
                        *close_menu = true;
                    }
                    if ctx_menu_item(
                        ui,
                        Some(Icon::FileText),
                        &t!("workspace.copy_title"),
                        None,
                        self.theme.text_primary,
                        self.theme,
                    )
                    .clicked()
                    {
                        ui.output_mut(|o| o.commands.push(egui::OutputCommand::CopyText(title.to_string())));
                        *close_menu = true;
                    }
                    Separator::horizontal(self.theme).show(ui);
                    if ctx_menu_item(
                        ui,
                        Some(Icon::Play),
                        &t!("workspace.run_query_tip", key = modifier).into_owned(),
                        None,
                        self.theme.accent,
                        self.theme,
                    )
                    .clicked()
                    {
                        run_query_idx = Some(idx);
                        *close_menu = true;
                    }
                },
            );
            if selected && self.scroll_active_tab {
                ui.scroll_to_cursor(None);
            }

            if action.close_clicked {
                close_query_idx = Some(idx);
            } else if action.clicked {
                switch_query_idx = Some(idx);
            }
        }

        if let Some(idx) = switch_query_idx {
            self.switch_query_document(idx);
            self.activate_tab(WorkspaceTab::Query);
        }
        if let Some(idx) = close_query_idx {
            self.request_close_query_document(idx);
        }
        if let Some(idx) = duplicate_query_idx {
            self.duplicate_query_document(idx);
        }
        if let Some(idx) = close_others_idx {
            self.close_other_query_documents(idx);
        }
        if let Some(idx) = close_right_idx {
            self.close_query_documents_to_right(idx);
        }
        if let Some(idx) = run_query_idx {
            self.switch_query_document(idx);
            self.activate_tab(WorkspaceTab::Query);
            self.run_query(idx);
        }
        if *close_all_requested {
            self.close_all_tabs();
        }
    }

    fn draw_table_tab(&mut self, ui: &mut egui::Ui) {
        // 3. Table Tab
        if let Some(table_name) = self.schema.explorer.selected_table.clone() {
            let selected = self.workspace.active_tab == WorkspaceTab::Table;
            let unsaved = !self.table.mutation.staged_changes.is_empty();
            let mut close_table = false;
            let mut refresh_table = false;
            let table_action = draw_document_tab(
                ui,
                self.theme,
                DocumentTabItem {
                    selected,
                    icon: Icon::Table2,
                    title: &table_name,
                    unsaved,
                    show_close: true,
                },
                |ui, close_menu| {
                    ui.label(
                        RichText::new(&table_name)
                            .font(font_ui_label())
                            .strong()
                            .color(self.theme.text_primary),
                    );
                    Separator::horizontal(self.theme).show(ui);
                    if ctx_menu_item(
                        ui,
                        Some(Icon::X),
                        &t!("workspace.close_tab"),
                        None,
                        self.theme.text_primary,
                        self.theme,
                    )
                    .clicked()
                    {
                        close_table = true;
                        *close_menu = true;
                    }
                    Separator::horizontal(self.theme).show(ui);
                    if ctx_menu_item(
                        ui,
                        Some(Icon::RefreshCw),
                        &t!("workspace.refresh_data"),
                        None,
                        self.theme.text_primary,
                        self.theme,
                    )
                    .clicked()
                    {
                        refresh_table = true;
                        *close_menu = true;
                    }
                    if ctx_menu_item(
                        ui,
                        Some(Icon::Copy),
                        &t!("workspace.copy_table_name"),
                        None,
                        self.theme.text_primary,
                        self.theme,
                    )
                    .clicked()
                    {
                        ui.output_mut(|o| o.commands.push(egui::OutputCommand::CopyText(table_name.clone())));
                        *close_menu = true;
                    }
                    if ctx_menu_item(
                        ui,
                        Some(Icon::FileCode2),
                        &t!("workspace.copy_select_query"),
                        None,
                        self.theme.text_primary,
                        self.theme,
                    )
                    .clicked()
                    {
                        let select_sql = format!(
                            "SELECT * FROM {} LIMIT 100;",
                            quote_sql_identifier(self.driver, &table_name)
                        );
                        ui.output_mut(|o| o.commands.push(egui::OutputCommand::CopyText(select_sql)));
                        *close_menu = true;
                    }
                },
            );
            if selected && self.scroll_active_tab {
                ui.scroll_to_cursor(None);
            }

            if table_action.close_clicked || close_table {
                self.request_close_workspace_tab(WorkspaceTab::Table);
            } else if table_action.clicked {
                self.activate_tab(WorkspaceTab::Table);
            }
            if refresh_table {
                self.request_table_data();
            }
        }
    }

    fn draw_schema_object_tab(&mut self, ui: &mut egui::Ui) {
        // 4. Schema Object Tab (View, Trigger, Function)
        if let Some(selection) = self.schema.explorer.selected_schema_object.clone() {
            let (icon, name) = match &selection {
                SchemaObjectSelection::View(name) => (Icon::Eye, name.clone()),
                SchemaObjectSelection::Trigger(name) => (Icon::Zap, name.clone()),
                SchemaObjectSelection::Function { name, .. } => (Icon::Code2, name.clone()),
            };
            let selected = self.workspace.active_tab == WorkspaceTab::SchemaObject;
            let mut close_obj = false;
            let obj_action = draw_document_tab(
                ui,
                self.theme,
                DocumentTabItem {
                    selected,
                    icon,
                    title: &name,
                    unsaved: false,
                    show_close: true,
                },
                |ui, close_menu| {
                    ui.label(
                        RichText::new(&name)
                            .font(font_ui_label())
                            .strong()
                            .color(self.theme.text_primary),
                    );
                    Separator::horizontal(self.theme).show(ui);
                    if ctx_menu_item(
                        ui,
                        Some(Icon::X),
                        &t!("workspace.close_tab"),
                        None,
                        self.theme.text_primary,
                        self.theme,
                    )
                    .clicked()
                    {
                        close_obj = true;
                        *close_menu = true;
                    }
                    if ctx_menu_item(
                        ui,
                        Some(Icon::Copy),
                        &t!("workspace.copy_name"),
                        None,
                        self.theme.text_primary,
                        self.theme,
                    )
                    .clicked()
                    {
                        ui.output_mut(|o| o.commands.push(egui::OutputCommand::CopyText(name.clone())));
                        *close_menu = true;
                    }
                },
            );
            if selected && self.scroll_active_tab {
                ui.scroll_to_cursor(None);
            }

            if obj_action.close_clicked || close_obj {
                self.request_close_workspace_tab(WorkspaceTab::SchemaObject);
            } else if obj_action.clicked {
                self.activate_tab(WorkspaceTab::SchemaObject);
            }
        }
    }

    fn draw_static_tab(&mut self, ui: &mut egui::Ui, tab: WorkspaceTab, icon: Icon, title: &str) {
        let pinned = match tab {
            WorkspaceTab::Diagram => self.workspace.diagram_open,
            WorkspaceTab::Results => self.workspace.results_open,
            _ => false,
        };
        if self.workspace.active_tab != tab && !pinned {
            return;
        }

        let mut close_requested = false;
        let action = draw_document_tab(
            ui,
            self.theme,
            DocumentTabItem {
                selected: self.workspace.active_tab == tab,
                icon,
                title,
                unsaved: false,
                show_close: true,
            },
            |ui, close_menu| {
                ui.label(
                    RichText::new(title)
                        .font(font_ui_label())
                        .strong()
                        .color(self.theme.text_primary),
                );
                Separator::horizontal(self.theme).show(ui);
                if ctx_menu_item(
                    ui,
                    Some(Icon::X),
                    &t!("workspace.close_tab"),
                    None,
                    self.theme.text_primary,
                    self.theme,
                )
                .clicked()
                {
                    close_requested = true;
                    *close_menu = true;
                }
            },
        );
        if self.workspace.active_tab == tab && self.scroll_active_tab {
            ui.scroll_to_cursor(None);
        }
        if action.close_clicked || close_requested {
            self.request_close_workspace_tab(tab);
        } else if action.clicked && self.workspace.active_tab != tab {
            self.activate_tab(tab);
        }
    }
    fn emit(&mut self, action: WorkspaceTabsAction) {
        self.actions.push(action);
    }

    fn activate_tab(&mut self, tab: WorkspaceTab) {
        self.emit(WorkspaceTabsAction::ActivateTab(tab));
    }

    fn activate_welcome_tab(&mut self) {
        self.emit(WorkspaceTabsAction::ActivateWelcome);
    }

    fn close_welcome_tab(&mut self) {
        self.emit(WorkspaceTabsAction::CloseWelcome);
    }

    fn close_all_tabs(&mut self) {
        self.emit(WorkspaceTabsAction::CloseAllTabs);
    }

    fn switch_query_document(&mut self, index: usize) {
        self.emit(WorkspaceTabsAction::SwitchQuery(index));
    }

    fn request_close_query_document(&mut self, index: usize) {
        self.emit(WorkspaceTabsAction::RequestCloseQuery(index));
    }

    fn duplicate_query_document(&mut self, index: usize) {
        self.emit(WorkspaceTabsAction::DuplicateQuery(index));
    }

    fn close_other_query_documents(&mut self, index: usize) {
        self.emit(WorkspaceTabsAction::CloseOtherQueries(index));
    }

    fn close_query_documents_to_right(&mut self, index: usize) {
        self.emit(WorkspaceTabsAction::CloseQueriesToRight(index));
    }

    fn run_query(&mut self, index: usize) {
        self.emit(WorkspaceTabsAction::RunQuery(index));
    }

    fn request_close_workspace_tab(&mut self, tab: WorkspaceTab) {
        self.emit(WorkspaceTabsAction::CloseWorkspaceTab(tab));
    }

    fn request_table_data(&mut self) {
        self.emit(WorkspaceTabsAction::RefreshTable);
    }

    fn new_query_document(&mut self) {
        self.emit(WorkspaceTabsAction::NewQuery);
    }

    fn primary_modifier_label() -> &'static str {
        if cfg!(target_os = "macos") {
            "⌘"
        } else {
            "Ctrl"
        }
    }
}
fn active_tab_target_changed(ctx: &egui::Context, active_target: egui::Id) -> bool {
    let scroll_key = egui::Id::unique("workspace-tabs-last-active-target");
    ctx.data_mut(|data| {
        let previous = data.get_temp::<egui::Id>(scroll_key);
        data.insert_temp(scroll_key, active_target);
        previous != Some(active_target)
    })
}

#[cfg(test)]
#[path = "tests/workspace_tabs_surface_view_tests.rs"]
mod tests;
