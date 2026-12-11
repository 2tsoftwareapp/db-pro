// cc-scan:allow-file HUGE_FUNCTION,LONG_FUNCTION,HARD_COMPLEXITY,COMPLEXITY,DEEP_NESTING
// cc-scan:allow-file HARD_PARAMS,TOO_MANY_PARAMS,DUPLICATE_BLOCK
// egui painter/view file: fns are linear layout code; branches are per-state paint variants.
//! Primary left sidebar shell: exact-width panel, padded content, and resize grip.
use super::*;

#[path = "sidebar_surface_view.rs"]
mod sidebar_surface_view;

/// Activity content stays in the root adapter; shell geometry lives in the surface module.
///
/// Sidebar content is clipped to the shell surface.
/// The surface preserves the original clipping and resize behavior.
impl DbProApp {
    pub(super) fn draw_sidebar(&mut self, ui: &mut egui::Ui) {
        let active_name = if self.connection.lifecycle.active_connection_id().is_some() {
            self.active_connection_name().to_owned()
        } else {
            "DB Pro".to_owned()
        };
        let command_palette_shortcut = Self::format_shortcut(&["Shift", "P"]);
        let new_connection_shortcut = Self::format_shortcut(&["N"]);
        let new_query_shortcuts = Self::shortcut_parts(&["T"]);
        let context = sidebar_surface_view::SidebarSurfaceContext {
            theme: self.theme,
            sidebar_width: self.workspace.sidebar_width.clamp(SIDEBAR_MIN_WIDTH, SIDEBAR_MAX_WIDTH),
            active_name: &active_name,
            command_palette_shortcut: &command_palette_shortcut,
            new_connection_shortcut: &new_connection_shortcut,
            new_query_shortcuts: &new_query_shortcuts,
            show_new_query: !self.connection.lifecycle.is_connected() || !self.active_driver().eq_ignore_ascii_case("MongoDB"),
        };
        for action in sidebar_surface_view::draw(&context, ui, |ui| self.draw_sidebar_activity_content(ui)) {
            match action {
                sidebar_surface_view::SidebarSurfaceAction::Chrome(action) => match action {
                    sidebar_chrome_view::SidebarChromeAction::OpenCommandPalette => {
                        self.palette.open(PaletteMode::Commands)
                    }
                    sidebar_chrome_view::SidebarChromeAction::NewConnection => self.connection.open_new(),
                    sidebar_chrome_view::SidebarChromeAction::NewQuery => {
                        self.new_query_document();
                        self.workspace.active_tab = WorkspaceTab::Query;
                    }
                },
                sidebar_surface_view::SidebarSurfaceAction::Resize(width) => {
                    self.workspace.set_sidebar_width(width);
                }
            }
        }
    }

    fn draw_sidebar_activity_content(&mut self, ui: &mut egui::Ui) {
        if self.connection.lifecycle.is_connected() && self.active_driver().eq_ignore_ascii_case("MongoDB") {
            ui.heading("MongoDB documents");
            ui.add_space(SPACE_SM);
            ui.label("Browse databases and collections in the document workspace.");
            return;
        }
        if self.workspace.activity == Activity::Explorer {
            self.draw_explorer_sub_panes(ui);
            return;
        }
        // The scroll body must use the visible sidebar width. A wider max rect
        // lets rows lay out past the clip, which is what cut Target/Format.
        let scroll_h = ui.available_height();
        let scroll = ScrollArea::new(self.theme)
            .scrollbars(true)
            .id_salt("sidebar_scroll")
            .auto_shrink([false, false])
            .max_height(scroll_h)
            .show_with_output(ui, |ui| {
                let content_width = ui.available_width().min(ui.clip_rect().width()).max(1.0);
                ui.set_max_width(content_width);
                ui.add_space(SPACE_XS);
                self.draw_sidebar_activity_body(ui);
            });
        crate::components::name_scroll_bars(ui.ctx(), scroll.id, "Sidebar");
    }

    fn draw_sidebar_activity_body(&mut self, ui: &mut egui::Ui) {
        match self.workspace.activity {
            Activity::Tools => self.draw_tools_hub_activity(ui),
            Activity::Queries => self.draw_queries(ui),
            Activity::Files => self.draw_files_activity(ui),
            Activity::Data => self.draw_data_activity(ui),
            Activity::History => self.draw_history(ui),
            Activity::Problems => self.draw_problems(ui),
            Activity::Transfers => self.draw_transfers_activity(ui),
            Activity::Monitor => self.draw_monitor_activity(ui),
            Activity::Security => self.draw_security_activity(ui),
            Activity::Settings => self.draw_settings(ui),
            Activity::Diagram => {
                if navigation_view::draw_diagram_sidebar(ui, self.theme, &self.schema.explorer.schema) {
                    self.workspace.activity = Activity::Explorer;
                    self.workspace.sidebar_open = true;
                }
            }
            Activity::Schema => self.draw_schema_workbench_sidebar(ui),
            Activity::Compare => {
                let action = {
                    let connection_name = self.active_connection_name().to_owned();
                    let active_schema = self.active_schema().to_owned();
                    let driver = self.active_driver().to_owned();
                    let mut context = schema_compare_view::SchemaCompareViewContext {
                        theme: self.theme,
                        compare: &mut self.schema.compare,
                        schema: &self.schema.explorer.schema,
                        connection_name: &connection_name,
                        active_schema: &active_schema,
                        driver: &driver,
                        feedback: &mut self.feedback,
                    };
                    schema_compare_view::draw_schema_compare_sidebar(&mut context, ui)
                };
                if let Some(action) = action {
                    self.apply_schema_compare_action(action);
                }
            }
            Activity::Tasks => self.draw_tasks_activity(ui),
            Activity::Explorer => unreachable!(),
        }
    }
    fn draw_tools_hub_activity(&mut self, ui: &mut egui::Ui) {
        let driver = self.active_driver().to_owned();
        let mut context = tools_hub_surface_view::ToolsHubContext {
            theme: self.theme,
            active_activity: self.workspace.activity,
            search_query: &mut self.schema.explorer.explorer_search,
            driver: &driver,
        };
        for action in context.draw(ui) {
            match action {
                tools_hub_surface_view::ToolsHubAction::SchemaCompare => {
                    self.workspace.activity = Activity::Compare;
                    self.workspace.active_tab = WorkspaceTab::SchemaCompare;
                }
                tools_hub_surface_view::ToolsHubAction::SchemaWorkbench => {
                    self.workspace.activity = Activity::Schema;
                    self.workspace.active_tab = WorkspaceTab::SchemaWorkbench;
                }
                tools_hub_surface_view::ToolsHubAction::Diagram => {
                    self.workspace.activity = Activity::Diagram;
                    self.workspace.active_tab = WorkspaceTab::Diagram;
                }
                tools_hub_surface_view::ToolsHubAction::Monitor => {
                    self.workspace.activity = Activity::Monitor;
                }
                tools_hub_surface_view::ToolsHubAction::Security => {
                    self.workspace.activity = Activity::Security;
                }
                tools_hub_surface_view::ToolsHubAction::Transfers => {
                    self.workspace.activity = Activity::Transfers;
                }
                tools_hub_surface_view::ToolsHubAction::Tasks => {
                    self.workspace.activity = Activity::Tasks;
                }
                tools_hub_surface_view::ToolsHubAction::History => {
                    self.workspace.activity = Activity::History;
                }
                tools_hub_surface_view::ToolsHubAction::Problems => {
                    self.workspace.activity = Activity::Problems;
                }
            }
        }
    }

    fn draw_security_activity(&mut self, ui: &mut egui::Ui) {
        let connected =
            self.connection.lifecycle.is_connected() && self.connection.lifecycle.active_connection_id().is_some();
        let driver = self.active_driver().to_owned();
        let mut command_dispatcher = command_dispatch::RuntimeCommandDispatcher::new(&mut self.task_bridge);
        security_activity_view::SecurityActivityContext {
            theme: self.theme,
            state: &mut self.management.security,
            table_state: &mut self.table.state,
            connected,
            is_postgres: driver.eq_ignore_ascii_case("postgresql") || driver.eq_ignore_ascii_case("postgres"),
            connection_id: self.connection.lifecycle.active_connection_id(),
            command_dispatcher: &mut command_dispatcher,
            feedback: &mut self.feedback,
        }
        .draw(ui);
    }

    fn draw_monitor_activity(&mut self, ui: &mut egui::Ui) {
        let connected =
            self.connection.lifecycle.is_connected() && self.connection.lifecycle.active_connection_id().is_some();
        let driver = self.active_driver().to_owned();
        let connection_name = self.active_connection_name().to_owned();
        let effects = {
            let mut command_dispatcher = command_dispatch::RuntimeCommandDispatcher::new(&mut self.task_bridge);
            monitoring_activity_view::MonitoringActivityContext {
                theme: self.theme,
                state: &mut self.management.monitoring,
                connected,
                driver: &driver,
                connection_name: &connection_name,
                connection_id: self.connection.lifecycle.active_connection_id(),
                command_dispatcher: &mut command_dispatcher,
                feedback: &mut self.feedback,
            }
            .draw(ui)
        };
        for effect in effects {
            match effect {
                monitoring_activity_view::MonitoringActivityEffect::OpenQuery(query) => {
                    self.open_query_document_with(query, None);
                }
            }
        }

        if self.management.monitoring.monitoring_snapshot.is_some() {
            self.draw_monitor_auxiliary_surfaces(ui);
        }
    }

    fn draw_monitor_auxiliary_surfaces(&mut self, ui: &mut egui::Ui) {
        self.draw_audit_surface(ui);
        let driver = self.active_driver().to_owned();
        let mut command_dispatcher = command_dispatch::RuntimeCommandDispatcher::new(&mut self.task_bridge);
        fdw_activity_view::FdwActivityContext {
            theme: self.theme,
            state: &mut self.management.fdw,
            connection_id: self.connection.lifecycle.active_connection_id(),
            driver: &driver,
            command_dispatcher: &mut command_dispatcher,
            feedback: &mut self.feedback,
        }
        .draw(ui);
        replication_activity_view::ReplicationActivityContext {
            theme: self.theme,
            state: &mut self.management.replication,
            connection_id: self.connection.lifecycle.active_connection_id(),
            driver: &driver,
            command_dispatcher: &mut command_dispatcher,
            feedback: &mut self.feedback,
        }
        .draw(ui);
        event_trigger_activity_view::EventTriggerActivityContext {
            theme: self.theme,
            state: &mut self.management.event_trigger,
            connection_id: self.connection.lifecycle.active_connection_id(),
            driver: &driver,
            command_dispatcher: &mut command_dispatcher,
            feedback: &mut self.feedback,
        }
        .draw(ui);
        pg_settings_activity_view::PgSettingsActivityContext {
            theme: self.theme,
            state: &mut self.management.pg_settings,
            connection_id: self.connection.lifecycle.active_connection_id(),
            driver: &driver,
            command_dispatcher: &mut command_dispatcher,
            feedback: &mut self.feedback,
        }
        .draw(ui);
        if let Some(action) = maintenance_activity_view::draw_maintenance_activity(
            ui,
            self.theme,
            &mut self.management.monitoring.monitoring_maintenance_schema,
            &mut self.management.monitoring.monitoring_maintenance_table,
        ) {
            self.management.monitoring.monitoring_maintenance_confirm = Some(action);
        }
    }

    fn draw_audit_surface(&mut self, ui: &mut egui::Ui) {
        let audit_effect = {
            let mut command_dispatcher = command_dispatch::RuntimeCommandDispatcher::new(&mut self.task_bridge);
            audit_activity_view::AuditActivityContext {
                theme: self.theme,
                state: &mut self.management.audit,
                connection_id: self.connection.lifecycle.active_connection_id(),
                command_dispatcher: &mut command_dispatcher,
                feedback: &mut self.feedback,
            }
            .draw(ui)
        };
        if let Some(audit_activity_view::AuditActivityEffect::OpenQuery(query)) = audit_effect {
            self.open_query_document_with(query, None);
        }
    }
}
