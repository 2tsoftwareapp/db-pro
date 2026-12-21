//! Database Explorer left island: 10-icon DataGrip toolbar, saved data sources,
//! driver catalog, cloud provider presets, and demo databases.

use db_pro_core::domain::cloud_presets::CloudProvider;
use db_pro_protocol::{UiCommand, UiConnectionSummary, UiDriver};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    menu::{ContextMenuExt as _, DropdownMenu as _, PopupMenu, PopupMenuItem},
    scroll::ScrollableElement as _,
    ActiveTheme as _, Icon, Sizable as _, StyledExt as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{
    div, px, AnyElement, Context, InteractiveElement as _, IntoElement as _, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _,
};

use super::connection_menu::{connection_menu_entries, ConnectionMenuState, MenuEntry};
use super::demo_db::create_new_scratch_file;
use super::islands_shell::{ISLAND_RADIUS, LEFT_ISLAND_WIDTH};
use super::preferences::pinned_default_connection_id;
use super::theme::{driver_accent_color, driver_short_tag, IslandsPalette};
use super::tokens;
use super::workspace_section::WorkspaceSection;
use super::MigrationShell;

pub(super) const ALL_DRIVERS: [(&str, UiDriver); 6] = [
    ("PostgreSQL (5432)", UiDriver::Postgres),
    ("MySQL / MariaDB (3306)", UiDriver::Mysql),
    ("Microsoft SQL Server (1433)", UiDriver::SqlServer),
    ("SQLite (Local File)", UiDriver::Sqlite),
    ("Oracle Database (1521)", UiDriver::Oracle),
    ("MongoDB (27017)", UiDriver::MongoDb),
];

impl MigrationShell {
    pub(super) fn render_left_explorer_island(&self, palette: IslandsPalette, cx: &mut Context<Self>) -> AnyElement {
        let saved_connections = self.connections.as_deref().unwrap_or(&[]);

        div()
            .w(px(LEFT_ISLAND_WIDTH))
            .flex_shrink_0()
            .h_full()
            .min_h(px(0.))
            .rounded(px(ISLAND_RADIUS))
            .bg(palette.island_bg)
            .border_1()
            .border_color(palette.island_border)
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(
                div()
                    .px_3p5()
                    .py_2p5()
                    .border_b_1()
                    .border_color(palette.island_border)
                    .text_size(tokens::text_ui())
                    .font_semibold()
                    .text_color(cx.theme().foreground)
                    .child("Database Explorer"),
            )
            .child(self.render_explorer_toolbar(palette, cx))
            .child(self.render_explorer_body(saved_connections, palette, cx))
            .into_any_element()
    }

    fn render_explorer_body(
        &self,
        saved_connections: &[UiConnectionSummary],
        palette: IslandsPalette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .flex_1()
            .min_h(px(0.))
            .overflow_y_scrollbar()
            .px_3()
            .py_3()
            .flex()
            .flex_col()
            .gap_4()
            .when_some(self.error.as_ref(), |this, err| {
                this.child(render_explorer_error(err, cx))
            })
            .when(!saved_connections.is_empty() && self.show_saved_in_explorer, |this| {
                this.child(self.render_saved_connections_section(saved_connections, palette, cx))
            })
            .when(self.show_create_section, |this| {
                this.child(self.render_create_data_source_section(palette, cx))
            })
            .when(self.show_cloud_section, |this| {
                this.child(self.render_cloud_provider_section(palette, cx))
            })
            .when(self.show_demo_section, |this| {
                this.child(self.render_demo_databases_section(palette, cx))
            })
            .into_any_element()
    }

    fn render_explorer_toolbar(&self, palette: IslandsPalette, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .items_center()
            .gap_0p5()
            .px_2()
            .py_1p5()
            .border_b_1()
            .border_color(palette.island_border)
            .child(self.render_explorer_add_dropdown(cx))
            .child(self.render_explorer_props_button(cx))
            .child(self.render_explorer_refresh_button(cx))
            .child(self.render_explorer_stop_button(cx))
            .child(div().w(px(1.)).h(px(14.)).mx_0p5().bg(palette.island_border))
            .child(self.render_explorer_console_button(cx))
            .child(self.render_explorer_table_button(cx))
            .child(self.render_explorer_ddl_button(palette, cx))
            .child(self.render_explorer_sync_button(cx))
            .child(div().w(px(1.)).h(px(14.)).mx_0p5().bg(palette.island_border))
            .child(self.render_explorer_view_options_dropdown(cx))
            .child(
                Button::new("explorer-tb-options")
                    .ghost()
                    .xsmall()
                    .icon(LucideIcon::SlidersHorizontal)
                    .tooltip("Explorer Options")
                    .on_click(cx.listener(|this, _, _, cx| this.open_hub_settings(cx))),
            )
            .into_any_element()
    }

    fn render_explorer_stop_button(&self, cx: &mut Context<Self>) -> AnyElement {
        let color = if self.active_workspace().is_some() {
            cx.theme().danger
        } else {
            cx.theme().muted_foreground.opacity(0.4)
        };
        Button::new("explorer-tb-stop")
            .ghost()
            .xsmall()
            .icon(Icon::new(LucideIcon::Square).text_color(color))
            .tooltip("Disconnect Active Data Source")
            .on_click(cx.listener(|this, _, _, cx| {
                this.request_close_active_workspace(cx);
                cx.notify();
            }))
            .into_any_element()
    }

    fn render_explorer_table_button(&self, cx: &mut Context<Self>) -> AnyElement {
        Button::new("explorer-tb-table")
            .ghost()
            .xsmall()
            .icon(LucideIcon::Table)
            .tooltip("Jump to Tables & Data")
            .on_click(cx.listener(|this, _, window, cx| this.open_command_palette(window, cx)))
            .into_any_element()
    }

    fn render_explorer_sync_button(&self, cx: &mut Context<Self>) -> AnyElement {
        Button::new("explorer-tb-sync")
            .ghost()
            .xsmall()
            .icon(LucideIcon::ArrowLeftRight)
            .tooltip("Schema Compare")
            .on_click(cx.listener(|this, _, window, cx| {
                if this.active_workspace().is_some() {
                    this.show_section(WorkspaceSection::Compare, cx);
                } else {
                    this.open_command_palette(window, cx);
                }
            }))
            .into_any_element()
    }

    fn render_explorer_add_dropdown(&self, cx: &mut Context<Self>) -> AnyElement {
        let shell = cx.entity().downgrade();
        Button::new("explorer-tb-add")
            .ghost()
            .xsmall()
            .icon(LucideIcon::Plus)
            .tooltip("New Data Source or Scratch")
            .dropdown_menu(move |menu: PopupMenu, _, _| build_explorer_add_menu(menu, &shell))
            .into_any_element()
    }

    fn render_explorer_props_button(&self, cx: &mut Context<Self>) -> AnyElement {
        Button::new("explorer-tb-props")
            .ghost()
            .xsmall()
            .icon(LucideIcon::Database)
            .tooltip("Data Source Properties (⌘;)")
            .on_click(cx.listener(|this, _, window, cx| {
                let target_id = this
                    .active_workspace_id
                    .clone()
                    .or_else(|| this.connections.as_ref().and_then(|c| c.first()).map(|c| c.id.clone()));
                if let Some(id) = target_id {
                    this.open_edit_connection(id, cx);
                } else {
                    this.open_new_connection(window, cx);
                }
            }))
            .into_any_element()
    }

    fn render_explorer_refresh_button(&self, cx: &mut Context<Self>) -> AnyElement {
        Button::new("explorer-tb-refresh")
            .ghost()
            .xsmall()
            .icon(LucideIcon::RefreshCw)
            .tooltip("Refresh Data Sources & Schema")
            .on_click(cx.listener(|this, _, _, cx| {
                this.reload_connections();
                if let Some(conn_id) = this.active_workspace_id.clone() {
                    let request_id = this.bridge.next_request_id();
                    let _ = this.bridge.send(UiCommand::IntrospectSchema {
                        request_id,
                        connection_id: conn_id,
                        force_refresh: true,
                        invalidate_cache: true,
                    });
                }
                cx.notify();
            }))
            .into_any_element()
    }

    fn render_explorer_console_button(&self, cx: &mut Context<Self>) -> AnyElement {
        Button::new("explorer-tb-console")
            .ghost()
            .xsmall()
            .icon(LucideIcon::Code)
            .tooltip("Jump to Query Console")
            .on_click(cx.listener(|this, _, window, cx| {
                if let Some(ws) = this.active_workspace() {
                    let query = ws.query.clone();
                    query.update(cx, |q, cx| q.open_sql("", window, cx));
                    this.show_section(WorkspaceSection::Query, cx);
                } else if let Some(first) = this.connections.as_ref().and_then(|c| c.first()).cloned() {
                    this.open_connection(first, cx);
                } else {
                    this.launch_demo_sqlite(cx);
                }
            }))
            .into_any_element()
    }

    fn render_explorer_ddl_button(&self, palette: IslandsPalette, cx: &mut Context<Self>) -> AnyElement {
        div()
            .id("explorer-tb-ddl")
            .px_1()
            .py_0p5()
            .rounded(px(4.))
            .cursor_pointer()
            .hover(|s| s.bg(palette.button_bg))
            .text_size(tokens::text_badge())
            .text_color(cx.theme().muted_foreground)
            .child("DDL")
            .on_click(cx.listener(|this, _, window, cx| {
                if this.active_workspace().is_some() {
                    this.show_section(WorkspaceSection::Objects, cx);
                } else {
                    this.open_command_palette(window, cx);
                }
            }))
            .into_any_element()
    }

    fn render_explorer_view_options_dropdown(&self, cx: &mut Context<Self>) -> AnyElement {
        let shell = cx.entity().downgrade();
        let flags = [
            ("Saved Data Sources", self.show_saved_in_explorer, 0u8),
            ("Create Data Source", self.show_create_section, 1u8),
            ("Connect to Cloud Provider", self.show_cloud_section, 2u8),
            ("Explore Demo Databases", self.show_demo_section, 3u8),
        ];

        Button::new("explorer-tb-eye")
            .ghost()
            .xsmall()
            .icon(LucideIcon::Eye)
            .tooltip("Explorer View Options")
            .dropdown_menu(move |mut menu: PopupMenu, _, _| {
                for (name, enabled, idx) in flags {
                    menu = append_explorer_toggle_item(menu, name, enabled, idx, &shell);
                }
                menu
            })
            .into_any_element()
    }

    pub(super) fn toggle_explorer_section(&mut self, idx: u8, cx: &mut Context<Self>) {
        match idx {
            0 => self.show_saved_in_explorer = !self.show_saved_in_explorer,
            1 => self.show_create_section = !self.show_create_section,
            2 => self.show_cloud_section = !self.show_cloud_section,
            _ => self.show_demo_section = !self.show_demo_section,
        }
        cx.notify();
    }

    fn render_saved_connections_section(
        &self,
        connections: &[UiConnectionSummary],
        palette: IslandsPalette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let pinned_id = pinned_default_connection_id(cx);
        let mut list = div().flex().flex_col().gap_1p5();
        for conn in connections.iter().take(6) {
            list = list.child(self.render_saved_connection_row(conn, pinned_id.as_deref(), palette, cx));
        }

        div()
            .flex()
            .flex_col()
            .gap_1p5()
            .child(render_section_heading(
                format!("Saved Data Sources ({})", connections.len()),
                cx,
            ))
            .child(list)
            .into_any_element()
    }

    fn render_saved_connection_row(
        &self,
        conn: &UiConnectionSummary,
        pinned_id: Option<&str>,
        palette: IslandsPalette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let accent = driver_accent_color(&conn.driver, cx.theme());
        let is_open = self.workspaces.iter().any(|ws| ws.connection.id == conn.id);
        let entries = connection_menu_entries(ConnectionMenuState {
            is_open,
            is_pinned: pinned_id == Some(conn.id.as_str()),
            busy: self.pending_connect.is_some()
                || self.pending_editor_load_request.is_some()
                || self.delete.is_pending()
                || self.pending_disconnect.is_some(),
        });
        let selected = conn.clone();
        let menu_conn = conn.clone();
        let shell = cx.entity().downgrade();

        div()
            .id(format!("explorer-saved-{}", conn.id))
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .px_2p5()
            .py_1p5()
            .rounded(px(6.))
            .bg(palette.button_bg)
            .border_1()
            .border_color(palette.button_border)
            .cursor_pointer()
            .hover(|s| s.bg(palette.button_hover_bg))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.open_connection(selected.clone(), cx);
            }))
            .context_menu(move |mut menu, _, _| {
                for entry in &entries {
                    menu = append_connection_menu_entry(menu, entry, &menu_conn, &shell);
                }
                menu
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .min_w(px(0.))
                    .child(Icon::new(LucideIcon::Database).size(px(14.)).text_color(accent))
                    .child(
                        div()
                            .truncate()
                            .text_size(tokens::text_ui())
                            .text_color(cx.theme().foreground)
                            .child(conn.name.clone()),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .flex_shrink_0()
                    .child(
                        div()
                            .text_size(tokens::text_badge())
                            .text_color(cx.theme().muted_foreground)
                            .child(driver_short_tag(&conn.driver)),
                    )
                    .child(self.render_delete_action(&conn.id, cx)),
            )
            .into_any_element()
    }

    fn render_create_data_source_section(&self, palette: IslandsPalette, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .gap_1p5()
            .child(render_section_heading("Create Data Source", cx))
            .child(self.render_explorer_action_row(
                "ds-postgres",
                LucideIcon::Database,
                cx.theme().blue,
                "PostgreSQL",
                palette,
                cx.listener(|this, _, window, cx| {
                    this.open_new_connection_with_driver(UiDriver::Postgres, None, window, cx);
                }),
                cx,
            ))
            .child(self.render_explorer_action_row(
                "ds-mysql",
                LucideIcon::Database,
                cx.theme().cyan,
                "MySQL",
                palette,
                cx.listener(|this, _, window, cx| {
                    this.open_new_connection_with_driver(UiDriver::Mysql, None, window, cx);
                }),
                cx,
            ))
            .child(self.render_explorer_action_row(
                "ds-mssql",
                LucideIcon::Server,
                cx.theme().warning,
                "Microsoft SQL Server",
                palette,
                cx.listener(|this, _, window, cx| {
                    this.open_new_connection_with_driver(UiDriver::SqlServer, None, window, cx);
                }),
                cx,
            ))
            .child(self.render_all_data_sources_dropdown(palette, cx))
            .into_any_element()
    }

    fn render_all_data_sources_dropdown(&self, palette: IslandsPalette, cx: &mut Context<Self>) -> AnyElement {
        Button::new("ds-all")
            .ghost()
            .w_full()
            .h(px(34.))
            .px_3()
            .rounded(px(6.))
            .bg(palette.button_bg)
            .border_1()
            .border_color(palette.button_border)
            .child(render_all_sources_trigger_content(cx))
            .on_click(cx.listener(|this, _, window, cx| {
                this.open_all_data_sources_modal(window, cx);
            }))
            .into_any_element()
    }

    fn render_cloud_provider_section(&self, palette: IslandsPalette, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .gap_1p5()
            .child(render_section_heading("Connect to Cloud Provider", cx))
            .child(self.render_explorer_action_row(
                "cloud-gcp",
                LucideIcon::Server,
                cx.theme().blue,
                "Google Cloud",
                palette,
                cx.listener(|this, _, window, cx| {
                    this.open_new_cloud_connection(CloudProvider::GcpCloudSql, UiDriver::Postgres, window, cx);
                }),
                cx,
            ))
            .child(self.render_explorer_action_row(
                "cloud-aws",
                LucideIcon::Server,
                cx.theme().warning,
                "AWS",
                palette,
                cx.listener(|this, _, window, cx| {
                    this.open_new_cloud_connection(CloudProvider::AwsRds, UiDriver::Postgres, window, cx);
                }),
                cx,
            ))
            .child(self.render_explorer_action_row(
                "cloud-azure",
                LucideIcon::Server,
                cx.theme().cyan,
                "Azure Cloud Explorer",
                palette,
                cx.listener(|this, _, window, cx| {
                    this.open_new_cloud_connection(CloudProvider::AzureDatabase, UiDriver::SqlServer, window, cx);
                }),
                cx,
            ))
            .into_any_element()
    }

    fn render_demo_databases_section(&self, palette: IslandsPalette, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .gap_1p5()
            .child(render_section_heading("Explore Demo Databases", cx))
            .child(self.render_explorer_action_row(
                "demo-pg",
                LucideIcon::Database,
                cx.theme().blue,
                "Demo PostgreSQL",
                palette,
                cx.listener(|this, _, window, cx| {
                    this.open_new_connection_with_driver(UiDriver::Postgres, Some("Demo PostgreSQL"), window, cx);
                }),
                cx,
            ))
            .child(self.render_explorer_action_row(
                "demo-mysql",
                LucideIcon::Database,
                cx.theme().cyan,
                "Demo MySQL",
                palette,
                cx.listener(|this, _, window, cx| {
                    this.open_new_connection_with_driver(UiDriver::Mysql, Some("Demo MySQL"), window, cx);
                }),
                cx,
            ))
            .child(self.render_explorer_action_row(
                "demo-sqlite",
                LucideIcon::Database,
                cx.theme().info,
                "Demo SQLite",
                palette,
                cx.listener(|this, _, _, cx| this.launch_demo_sqlite(cx)),
                cx,
            ))
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn render_explorer_action_row(
        &self,
        id: &'static str,
        icon: LucideIcon,
        icon_color: gpui_kit::Hsla,
        label: &'static str,
        _palette: IslandsPalette,
        on_click: impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
        cx: &Context<Self>,
    ) -> AnyElement {
        Button::new(id)
            .secondary()
            .w_full()
            .h(px(34.))
            .on_click(on_click)
            .child(
                div()
                    .flex()
                    .items_center()
                    .w_full()
                    .gap_2p5()
                    .child(Icon::new(icon).size(px(14.)).text_color(icon_color))
                    .child(
                        div()
                            .text_size(tokens::text_ui())
                            .text_color(cx.theme().foreground)
                            .child(label),
                    ),
            )
            .into_any_element()
    }
}

fn render_all_sources_trigger_content(cx: &Context<MigrationShell>) -> AnyElement {
    div()
        .flex()
        .items_center()
        .justify_between()
        .w_full()
        .child(
            div()
                .flex()
                .items_center()
                .gap_2p5()
                .child(
                    Icon::new(LucideIcon::Ellipsis)
                        .size(px(14.))
                        .text_color(cx.theme().muted_foreground),
                )
                .child(
                    div()
                        .text_size(tokens::text_ui())
                        .text_color(cx.theme().foreground)
                        .child("All Data Sources"),
                ),
        )
        .child(
            Icon::new(LucideIcon::ChevronRight)
                .size(px(13.))
                .text_color(cx.theme().muted_foreground),
        )
        .into_any_element()
}

fn build_explorer_add_menu(mut menu: PopupMenu, shell: &gpui_kit::WeakEntity<MigrationShell>) -> PopupMenu {
    for (label, driver) in ALL_DRIVERS {
        let s = shell.clone();
        menu = menu.item(
            PopupMenuItem::new(label)
                .icon(LucideIcon::Database)
                .on_click(move |_, window, cx| {
                    let _ = s.update(cx, |this, cx| {
                        this.open_new_connection_with_driver(driver, None, window, cx);
                    });
                }),
        );
    }
    let s_clip = shell.clone();
    menu = menu.separator().item(
        PopupMenuItem::new("From URL / Clipboard…")
            .icon(LucideIcon::Copy)
            .on_click(move |_, window, cx| {
                let _ = s_clip.update(cx, |this, cx| this.open_new_connection_from_clipboard(window, cx));
            }),
    );
    let s_demo = shell.clone();
    menu = menu.item(
        PopupMenuItem::new("Launch Demo SQLite")
            .icon(LucideIcon::Play)
            .on_click(move |_, _, cx| {
                let _ = s_demo.update(cx, |this, cx| this.launch_demo_sqlite(cx));
            }),
    );
    let s_scratch = shell.clone();
    menu.item(
        PopupMenuItem::new("New Scratch SQL File")
            .icon(LucideIcon::FileCode)
            .on_click(move |_, _, cx| {
                let _ = s_scratch.update(cx, |this, cx| {
                    if let Some(path) = create_new_scratch_file() {
                        this.feedback
                            .notify_success("Scratch created", path.display().to_string());
                        cx.notify();
                    }
                });
            }),
    )
}

fn append_explorer_toggle_item(
    menu: PopupMenu,
    name: &'static str,
    enabled: bool,
    idx: u8,
    shell: &gpui_kit::WeakEntity<MigrationShell>,
) -> PopupMenu {
    let s = shell.clone();
    let prefix = if enabled { "✓" } else { "  " };
    menu.item(
        PopupMenuItem::new(format!("{prefix} {name}")).on_click(move |_, _, cx| {
            let _ = s.update(cx, |this, cx| this.toggle_explorer_section(idx, cx));
        }),
    )
}

fn render_section_heading(title: impl Into<gpui_kit::SharedString>, cx: &Context<MigrationShell>) -> AnyElement {
    div()
        .text_size(tokens::text_caption())
        .text_color(cx.theme().muted_foreground)
        .child(title.into())
        .into_any_element()
}

fn render_explorer_error(err: &str, cx: &Context<MigrationShell>) -> AnyElement {
    div()
        .px_2p5()
        .py_1p5()
        .rounded(px(6.))
        .border_1()
        .border_color(cx.theme().danger)
        .text_size(tokens::text_caption())
        .text_color(cx.theme().danger)
        .child(err.to_owned())
        .into_any_element()
}

fn append_connection_menu_entry(
    menu: PopupMenu,
    entry: &MenuEntry,
    connection: &UiConnectionSummary,
    shell: &gpui_kit::WeakEntity<MigrationShell>,
) -> PopupMenu {
    match entry {
        MenuEntry::Separator => menu.separator(),
        MenuEntry::Item {
            action,
            label,
            icon,
            danger,
            enabled,
        } => {
            let mut item = PopupMenuItem::new(*label);
            if let Some(icon) = icon {
                item = item.icon(*icon);
            }
            if *danger {
                item = item.danger();
            }
            item = item.disabled(!*enabled);
            let action = *action;
            let connection = connection.clone();
            let shell = shell.clone();
            menu.item(item.on_click(move |_, window, cx| {
                let _ = shell.update(cx, |this, cx| {
                    this.run_connection_menu_action(action, &connection, window, cx);
                });
            }))
        }
    }
}
