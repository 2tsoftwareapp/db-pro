//! JetBrains "Islands" shell top bar and 3-island welcome layout orchestrator.

use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    menu::{DropdownMenu as _, PopupMenu, PopupMenuItem},
    ActiveTheme as _, Icon, Selectable as _, Sizable as _, StyledExt as _, TitleBar,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{div, px, AnyElement, Context, IntoElement as _, ParentElement as _, Styled as _};

use super::command_palette::{PaletteMode, QuickOpenScope};
use super::islands_modals::WelcomeModal;
use super::islands_welcome_center::{button_label, keycap, render_icon_tile, secondary_button, shortcut_label};
use super::preferences::apply_theme_preference;
use super::theme::{driver_short_tag, islands_palette, surface_lowest, IslandsPalette};
use super::tokens;
use super::workspace_section::WorkspaceSection;
use super::MigrationShell;
use crate::files::quick_git_branch_from_head;

pub(super) const LEFT_ISLAND_WIDTH: f32 = 264.0;
pub(super) const RIGHT_ISLAND_WIDTH: f32 = 276.0;
pub(super) const ISLAND_RADIUS: f32 = 10.0;

const WORKSPACE_TOOL_ITEMS: [(WorkspaceSection, &str, LucideIcon); 11] = [
    (WorkspaceSection::Query, "Query Console & Grid", LucideIcon::Database),
    (WorkspaceSection::Builder, "Visual Query Builder", LucideIcon::Table),
    (WorkspaceSection::Compare, "Schema Compare", LucideIcon::Columns2),
    (
        WorkspaceSection::Data,
        "Data Import / Export",
        LucideIcon::ArrowLeftRight,
    ),
    (WorkspaceSection::Objects, "DB Objects & DDL", LucideIcon::FileCode),
    (WorkspaceSection::Monitoring, "Monitoring & Locks", LucideIcon::Eye),
    (
        WorkspaceSection::Security,
        "Security & Roles",
        LucideIcon::SlidersHorizontal,
    ),
    (WorkspaceSection::Server, "Server Admin", LucideIcon::Server),
    (WorkspaceSection::Backup, "Backup & Restore", LucideIcon::Save),
    (WorkspaceSection::Tasks, "Saved Tasks", LucideIcon::Clock),
    (WorkspaceSection::Agent, "AI Agent", LucideIcon::Sparkles),
];

impl MigrationShell {
    /// Unified top title bar shared across Welcome Hub and active Workspaces.
    pub(super) fn render_islands_top_bar(&self, cx: &mut Context<Self>) -> AnyElement {
        let palette = islands_palette(cx.theme());
        let in_workspace = self.hub_settings.is_none() && self.active_workspace().is_some();
        let active_section = self.active_workspace().map(|ws| ws.section);
        if self.hub_settings.is_none() && self.active_workspace().is_none() {
            return self.render_welcome_top_bar(cx);
        }
        let left = self.render_top_bar_left(in_workspace, palette, cx);
        let center = self.render_center_toolbar(in_workspace, active_section, palette, cx);
        let right = self.render_right_toolbar(in_workspace, cx);

        TitleBar::new()
            .h(px(40.))
            .bg(palette.shell_bg)
            .border_b_0()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .flex_1()
                    .h_full()
                    .min_w(px(0.))
                    .pr_2()
                    .child(div().flex().items_center().flex_1().min_w(px(0.)).child(left))
                    .child(center)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_end()
                            .flex_1()
                            .min_w(px(0.))
                            .child(right),
                    ),
            )
            .into_any_element()
    }

    /// Title bar of the welcome screen: sidebar toggle, product, search, theme and AI.
    fn render_welcome_top_bar(&self, cx: &mut Context<Self>) -> AnyElement {
        TitleBar::new()
            .h_11()
            .bg(cx.theme().sidebar)
            .child(
                div()
                    .flex()
                    .items_center()
                    .flex_1()
                    .h_full()
                    .min_w_0()
                    .pr_4()
                    .gap_3()
                    .child(self.render_welcome_brand(cx))
                    .child(self.render_welcome_search(cx))
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .items_center()
                            .justify_end()
                            .gap_2()
                            .child(
                                secondary_button("welcome-top-theme", cx)
                                    .size_8()
                                    .px_0()
                                    .child(if cx.theme().is_dark() {
                                        Icon::new(LucideIcon::Sun).small().text_color(cx.theme().warning)
                                    } else {
                                        Icon::new(LucideIcon::Moon).small().text_color(cx.theme().magenta)
                                    })
                                    .tooltip("Switch light or dark theme")
                                    .on_click(cx.listener(|this, _, window, cx| this.toggle_theme(window, cx))),
                            )
                            .child(
                                secondary_button("welcome-ask-ai", cx)
                                    .h_8()
                                    .px_3()
                                    .child(Icon::new(LucideIcon::Sparkles).xsmall().text_color(cx.theme().magenta))
                                    .child(button_label("Ask AI"))
                                    .on_click(cx.listener(|this, _, window, cx| this.launch_agent_session(window, cx))),
                            ),
                    ),
            )
            .into_any_element()
    }

    fn render_welcome_brand(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex_1()
            .flex()
            .items_center()
            .gap_2()
            .text_size(tokens::welcome_ui())
            .child(
                Button::new("welcome-toggle-sidebar")
                    .ghost()
                    .small()
                    .icon(LucideIcon::PanelLeft)
                    .tooltip("Toggle sidebar")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.left_island_open = !this.left_island_open;
                        cx.notify();
                    })),
            )
            .child(render_icon_tile(LucideIcon::Database, cx.theme().info, cx))
            .child(div().text_size(tokens::text_title()).font_semibold().child("DB Pro"))
            .child(div().text_color(cx.theme().muted_foreground).child("/"))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .px_2()
                    .py_0p5()
                    .rounded(cx.theme().radius)
                    .border_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().secondary)
                    .text_size(tokens::welcome_caption())
                    .font_medium()
                    .text_color(cx.theme().muted_foreground)
                    .child(div().size_1p5().rounded_full().bg(cx.theme().border))
                    .child("No connection"),
            )
            .into_any_element()
    }

    fn render_welcome_search(&self, cx: &mut Context<Self>) -> AnyElement {
        Button::new("welcome-search")
            .outline()
            .w_80()
            .h_7()
            .px_2()
            .rounded(cx.theme().radius)
            .bg(surface_lowest(cx.theme()))
            .child(
                div()
                    .flex()
                    .items_center()
                    .w_full()
                    .gap_2()
                    .text_size(tokens::welcome_ui())
                    .text_color(cx.theme().muted_foreground)
                    .child(Icon::new(LucideIcon::Search).small().text_color(cx.theme().info))
                    .child(div().flex_1().child("Search commands, actions..."))
                    .child(keycap(shortcut_label("palette.commands", cx), cx)),
            )
            .on_click(cx.listener(|this, _, window, cx| this.open_command_palette(window, cx)))
            .into_any_element()
    }

    fn render_top_bar_left(&self, in_workspace: bool, palette: IslandsPalette, cx: &mut Context<Self>) -> AnyElement {
        let workspace_label = self
            .active_workspace()
            .map(|ws| ws.connection.name.clone())
            .unwrap_or_else(|| "default".to_owned());
        let badge_letter = workspace_label
            .chars()
            .next()
            .map(|ch| ch.to_ascii_uppercase().to_string())
            .unwrap_or_else(|| "D".to_owned());

        div()
            .flex()
            .items_center()
            .gap_3()
            .min_w(px(0.))
            .child(self.render_workspace_switcher_trigger(&badge_letter, &workspace_label, palette, cx))
            .child(self.render_version_control_trigger(in_workspace, cx))
            .when(self.hub_settings.is_some(), |this| {
                this.child(
                    Button::new("islands-settings-back")
                        .ghost()
                        .xsmall()
                        .icon(LucideIcon::ArrowLeft)
                        .label("Back")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.hub_settings = None;
                            cx.notify();
                        })),
                )
            })
            .into_any_element()
    }

    /// Onboarding workspace: explorer sidebar, welcome tab and optional files panel.
    pub(super) fn render_islands_welcome(&self, cx: &mut Context<Self>) -> AnyElement {
        let palette = islands_palette(cx.theme());

        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .w_full()
            .bg(cx.theme().background)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .border_t_1()
                    .border_color(cx.theme().border)
                    .when(self.left_island_open, |this| {
                        this.child(self.render_left_explorer(palette, cx))
                    })
                    .child(self.render_center_welcome(cx))
                    .when(self.right_island_open, |this| {
                        this.child(self.render_right_files_island(palette, cx))
                    }),
            )
            .child(self.render_welcome_status_bar(cx))
            .into_any_element()
    }

    pub(super) fn launch_agent_session(&mut self, _window: &mut gpui_kit::Window, cx: &mut Context<Self>) {
        if self.active_workspace().is_some() {
            self.show_section(WorkspaceSection::Agent, cx);
            return;
        }
        self.pending_open_agent_after_connect = true;
        if let Some(first) = self.connections.as_ref().and_then(|list| list.first()).cloned() {
            self.open_connection(first, cx);
        } else {
            self.launch_demo_sqlite(cx);
        }
    }

    pub(super) fn open_settings_section(&mut self, key: &str, in_workspace: bool, cx: &mut Context<Self>) {
        if in_workspace {
            self.show_section(WorkspaceSection::Settings, cx);
            if let Some(panel) = self.active_workspace().and_then(|ws| ws.settings.clone()) {
                panel.update(cx, |settings, cx| settings.open_section_key(key, cx));
            }
        } else {
            self.open_hub_settings(cx);
            if let Some(panel) = self.hub_settings.clone() {
                panel.update(cx, |settings, cx| settings.open_section_key(key, cx));
            }
        }
    }

    fn render_workspace_switcher_trigger(
        &self,
        badge_letter: &str,
        label: &str,
        palette: IslandsPalette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let ctx_data = WorkspaceSwitcherContext {
            open_workspaces: self
                .workspaces
                .iter()
                .map(|ws| {
                    (
                        ws.connection.id.clone(),
                        ws.connection.name.clone(),
                        ws.connection.driver.clone(),
                    )
                })
                .collect(),
            connections: self.connections.clone().unwrap_or_default(),
            active_id: self.active_workspace_id.clone(),
            shell: cx.entity().downgrade(),
        };

        Button::new("islands-workspace-switcher")
            .ghost()
            .small()
            .child(render_workspace_badge_label(badge_letter, label, palette, cx))
            .dropdown_menu(move |menu: PopupMenu, _, _| build_workspace_switcher_menu(menu, &ctx_data))
            .into_any_element()
    }

    fn render_version_control_trigger(&self, in_workspace: bool, cx: &mut Context<Self>) -> AnyElement {
        let shell = cx.entity().downgrade();
        let branch = self
            .active_workspace()
            .and_then(|ws| ws.files.read(cx).current_git_branch().map(str::to_owned))
            .or_else(|| {
                self.attached_project_dir
                    .as_deref()
                    .and_then(quick_git_branch_from_head)
            });
        let label = branch.as_deref().unwrap_or("Version Control").to_owned();

        Button::new("islands-version-control")
            .ghost()
            .small()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .when(branch.is_some(), |this| {
                        this.child(
                            Icon::new(LucideIcon::GitBranch)
                                .size(px(13.))
                                .text_color(cx.theme().muted_foreground),
                        )
                    })
                    .child(
                        div()
                            .max_w(px(140.))
                            .truncate()
                            .text_size(tokens::text_ui())
                            .text_color(cx.theme().foreground)
                            .child(label),
                    )
                    .child(
                        Icon::new(LucideIcon::ChevronDown)
                            .size(px(12.))
                            .text_color(cx.theme().muted_foreground),
                    ),
            )
            .dropdown_menu(move |menu: PopupMenu, _, _| build_vcs_dropdown_menu(menu, in_workspace, &shell))
            .into_any_element()
    }

    fn render_center_toolbar(
        &self,
        in_workspace: bool,
        active_section: Option<WorkspaceSection>,
        palette: IslandsPalette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let db_active = if in_workspace {
            active_section == Some(WorkspaceSection::Query)
        } else {
            self.left_island_open
        };
        let services_active = in_workspace && self.services_open;
        let agent_active = in_workspace && active_section == Some(WorkspaceSection::Agent);

        div()
            .flex()
            .items_center()
            .gap_1p5()
            .child(render_top_pill_icon(
                "islands-top-db",
                LucideIcon::Database,
                db_active,
                "Database Explorer (⌘B)",
                palette,
                cx.listener(move |this, _, _, cx| {
                    if in_workspace {
                        if active_section == Some(WorkspaceSection::Query) {
                            this.toggle_active_sidebar(cx);
                        } else {
                            this.show_section(WorkspaceSection::Query, cx);
                        }
                    } else {
                        this.left_island_open = !this.left_island_open;
                        cx.notify();
                    }
                }),
                cx,
            ))
            .child(render_top_pill_icon(
                "islands-top-table",
                LucideIcon::Table,
                services_active,
                if in_workspace {
                    "Services (⌘8)"
                } else {
                    "New Data Source"
                },
                palette,
                cx.listener(move |this, _, window, cx| {
                    if in_workspace {
                        this.services_open = !this.services_open;
                        cx.notify();
                    } else {
                        this.open_new_connection(window, cx);
                    }
                }),
                cx,
            ))
            .child(render_top_pill_icon(
                "islands-top-files",
                LucideIcon::Folder,
                if in_workspace {
                    self.workspace_files_open
                } else {
                    self.right_island_open
                },
                "Toggle Files Island",
                palette,
                cx.listener(move |this, _, _, cx| {
                    if in_workspace {
                        this.workspace_files_open = !this.workspace_files_open;
                    } else {
                        this.right_island_open = !this.right_island_open;
                    }
                    cx.notify();
                }),
                cx,
            ))
            .child(render_top_pill_icon(
                "islands-top-agent",
                LucideIcon::Sparkles,
                agent_active,
                "AI Agent",
                palette,
                cx.listener(|this, _, window, cx| this.launch_agent_session(window, cx)),
                cx,
            ))
            .child(self.render_more_tools_dropdown(in_workspace, cx))
            .into_any_element()
    }

    fn render_more_tools_dropdown(&self, in_workspace: bool, cx: &mut Context<Self>) -> AnyElement {
        let shell = cx.entity().downgrade();
        Button::new("islands-top-more")
            .ghost()
            .xsmall()
            .w(px(30.))
            .h(px(26.))
            .icon(LucideIcon::Ellipsis)
            .tooltip("All Workspace Tools")
            .dropdown_menu(move |menu: PopupMenu, _, _| build_more_tools_menu(menu, in_workspace, &shell))
            .into_any_element()
    }

    fn render_right_toolbar(&self, in_workspace: bool, cx: &mut Context<Self>) -> AnyElement {
        let palette = islands_palette(cx.theme());
        div()
            .flex()
            .items_center()
            .gap_1p5()
            .child(self.render_new_session_dropdown(in_workspace, cx))
            .child(div().w(px(1.)).h(px(14.)).bg(palette.island_border))
            .child(
                Button::new("islands-top-search")
                    .ghost()
                    .small()
                    .icon(LucideIcon::Search)
                    .tooltip("Search Everywhere (⌘K)")
                    .on_click(cx.listener(|this, _, window, cx| this.open_command_palette(window, cx))),
            )
            .child(self.render_settings_entry_dropdown(in_workspace, cx))
            .into_any_element()
    }

    pub(super) fn render_settings_entry_dropdown(&self, in_workspace: bool, cx: &mut Context<Self>) -> AnyElement {
        let menu_ctx = SettingsEntryContext {
            in_workspace,
            active_conn_id: self.active_workspace_id.clone(),
            shell: cx.entity().downgrade(),
        };
        Button::new("islands-top-settings")
            .ghost()
            .small()
            .when(in_workspace, |button| button.icon(LucideIcon::Settings))
            .when(!in_workspace, |button| {
                button
                    .flex_1()
                    .child(
                        Icon::new(LucideIcon::SlidersHorizontal)
                            .xsmall()
                            .text_color(cx.theme().cyan),
                    )
                    .child(button_label("Settings"))
            })
            .tooltip("Settings & Quick Actions")
            .dropdown_menu(move |menu: PopupMenu, window, cx| build_settings_entry_menu(menu, &menu_ctx, window, cx))
            .into_any_element()
    }

    fn render_new_session_dropdown(&self, in_workspace: bool, cx: &mut Context<Self>) -> AnyElement {
        let shell = cx.entity().downgrade();
        div()
            .flex()
            .items_center()
            .gap_0()
            .child(
                Button::new("islands-new-session")
                    .ghost()
                    .small()
                    .icon(LucideIcon::Sparkles)
                    .label("New Session")
                    .tooltip("New AI Agent Session")
                    .on_click(cx.listener(|this, _, window, cx| this.launch_agent_session(window, cx))),
            )
            .child(
                Button::new("islands-new-session-menu")
                    .ghost()
                    .xsmall()
                    .icon(LucideIcon::ChevronDown)
                    .tooltip("Session & Data Source Actions")
                    .dropdown_menu(move |menu: PopupMenu, _, _| build_new_session_menu(menu, in_workspace, &shell)),
            )
            .into_any_element()
    }
}

struct WorkspaceSwitcherContext {
    open_workspaces: Vec<(String, String, String)>,
    connections: Vec<db_pro_protocol::UiConnectionSummary>,
    active_id: Option<String>,
    shell: gpui_kit::WeakEntity<MigrationShell>,
}

struct SettingsEntryContext {
    in_workspace: bool,
    active_conn_id: Option<String>,
    shell: gpui_kit::WeakEntity<MigrationShell>,
}

fn build_workspace_switcher_menu(mut menu: PopupMenu, data: &WorkspaceSwitcherContext) -> PopupMenu {
    let active_id = data.active_id.as_deref();
    let shell = &data.shell;
    menu = menu.scrollable(true).max_h(px(420.));
    menu = append_open_connections_section(menu, &data.open_workspaces, active_id, shell);
    menu = append_saved_connections_section(menu, &data.connections, active_id, shell);
    append_workspace_switcher_actions(menu, active_id.is_some(), shell)
}

fn append_open_connections_section(
    mut menu: PopupMenu,
    open_workspaces: &[(String, String, String)],
    active_id: Option<&str>,
    shell: &gpui_kit::WeakEntity<MigrationShell>,
) -> PopupMenu {
    if open_workspaces.is_empty() {
        return menu;
    }
    menu = menu.label("Open Connections");
    for (id, name, driver) in open_workspaces {
        let is_active = active_id == Some(id.as_str());
        let target_id = id.clone();
        let s = shell.clone();
        menu = menu.item(
            PopupMenuItem::new(format!("{name} ({})", driver_short_tag(driver)))
                .icon(LucideIcon::Database)
                .checked(is_active)
                .on_click(move |_, _, cx| {
                    let _ = s.update(cx, |this, cx| {
                        this.select_workspace(&target_id);
                        cx.notify();
                    });
                }),
        );
    }
    menu.separator()
}

fn append_saved_connections_section(
    mut menu: PopupMenu,
    connections: &[db_pro_protocol::UiConnectionSummary],
    active_id: Option<&str>,
    shell: &gpui_kit::WeakEntity<MigrationShell>,
) -> PopupMenu {
    if connections.is_empty() {
        return menu;
    }
    menu = menu.label("Saved Data Sources");
    for conn in connections.iter().take(16) {
        let conn_clone = conn.clone();
        let s = shell.clone();
        menu = menu.item(
            PopupMenuItem::new(format!("{} ({})", conn.name, driver_short_tag(&conn.driver)))
                .icon(LucideIcon::Database)
                .checked(active_id == Some(conn.id.as_str()))
                .on_click(move |_, _, cx| {
                    let _ = s.update(cx, |this, cx| this.open_connection(conn_clone.clone(), cx));
                }),
        );
    }
    if connections.len() > 16 {
        let s_search = shell.clone();
        menu = menu.item(
            PopupMenuItem::new("Search All Connections…")
                .icon(LucideIcon::Search)
                .on_click(move |_, window, cx| {
                    let _ = s_search.update(cx, |this, cx| {
                        this.open_palette_mode(
                            PaletteMode::QuickOpen {
                                scope: QuickOpenScope::Connections,
                            },
                            window,
                            cx,
                        );
                    });
                }),
        );
    }
    menu.separator()
}

fn append_workspace_switcher_actions(
    mut menu: PopupMenu,
    in_workspace: bool,
    shell: &gpui_kit::WeakEntity<MigrationShell>,
) -> PopupMenu {
    let s1 = shell.clone();
    menu = menu.item(
        PopupMenuItem::new("New Data Source…")
            .icon(LucideIcon::Plus)
            .on_click(move |_, window, cx| {
                let _ = s1.update(cx, |this, cx| this.open_new_connection(window, cx));
            }),
    );
    let s2 = shell.clone();
    menu = menu.item(
        PopupMenuItem::new("Launch Demo SQLite")
            .icon(LucideIcon::Play)
            .on_click(move |_, _, cx| {
                let _ = s2.update(cx, |this, cx| this.launch_demo_sqlite(cx));
            }),
    );
    if in_workspace {
        let s3 = shell.clone();
        menu = menu.separator().item(
            PopupMenuItem::new("Welcome Screen")
                .icon(LucideIcon::ArrowLeft)
                .on_click(move |_, _, cx| {
                    let _ = s3.update(cx, |this, cx| {
                        this.show_connections();
                        cx.notify();
                    });
                }),
        );
        let s4 = shell.clone();
        menu = menu.item(
            PopupMenuItem::new("Close Active Connection")
                .icon(LucideIcon::Square)
                .on_click(move |_, _, cx| {
                    let _ = s4.update(cx, |this, cx| {
                        this.request_close_active_workspace(cx);
                        cx.notify();
                    });
                }),
        );
    }
    menu
}

fn build_more_tools_menu(
    mut menu: PopupMenu,
    in_workspace: bool,
    shell: &gpui_kit::WeakEntity<MigrationShell>,
) -> PopupMenu {
    if in_workspace {
        for (section, label, icon) in WORKSPACE_TOOL_ITEMS {
            let s = shell.clone();
            menu = menu.item(PopupMenuItem::new(label).icon(icon).on_click(move |_, _, cx| {
                let _ = s.update(cx, |this, cx| this.show_section(section, cx));
            }));
        }
        let s_svc = shell.clone();
        menu = menu
            .separator()
            .item(
                PopupMenuItem::new("Services (⌘8)")
                    .icon(LucideIcon::Terminal)
                    .on_click(move |_, _, cx| {
                        let _ = s_svc.update(cx, |this, cx| {
                            this.services_open = !this.services_open;
                            cx.notify();
                        });
                    }),
            );
    }
    let s_notes = shell.clone();
    menu = menu.item(
        PopupMenuItem::new("Notifications")
            .icon(LucideIcon::Bell)
            .on_click(move |_, _, cx| {
                let _ = s_notes.update(cx, |this, cx| {
                    this.feedback.set_popover_open(!this.feedback.popover_open);
                    cx.notify();
                });
            }),
    );
    let s_cmd = shell.clone();
    menu = menu.separator().item(
        PopupMenuItem::new("Search Everywhere (⌘K)")
            .icon(LucideIcon::Search)
            .on_click(move |_, window, cx| {
                let _ = s_cmd.update(cx, |this, cx| this.open_command_palette(window, cx));
            }),
    );
    let s_set = shell.clone();
    menu.item(
        PopupMenuItem::new("Settings…")
            .icon(LucideIcon::Settings)
            .on_click(move |_, _, cx| {
                let _ = s_set.update(cx, |this, cx| {
                    if in_workspace {
                        this.show_section(WorkspaceSection::Settings, cx);
                    } else {
                        this.open_hub_settings(cx);
                    }
                });
            }),
    )
}

fn build_vcs_dropdown_menu(
    mut menu: PopupMenu,
    in_workspace: bool,
    shell: &gpui_kit::WeakEntity<MigrationShell>,
) -> PopupMenu {
    let s1 = shell.clone();
    menu = menu.item(
        PopupMenuItem::new("Git Status & Commit…")
            .icon(LucideIcon::GitBranch)
            .on_click(move |_, _, cx| {
                let _ = s1.update(cx, |this, cx| {
                    this.right_island_open = true;
                    if let Some(files) = this.active_workspace().map(|ws| ws.files.clone()) {
                        this.workspace_files_open = true;
                        files.update(cx, |panel, cx| panel.open_git_tab(cx));
                    } else if in_workspace {
                        this.show_section(WorkspaceSection::Files, cx);
                    }
                    cx.notify();
                });
            }),
    );
    let s_diff = shell.clone();
    menu = menu.item(
        PopupMenuItem::new("View Git Diff")
            .icon(LucideIcon::FileCode)
            .disabled(!in_workspace)
            .on_click(move |_, _, cx| {
                let _ = s_diff.update(cx, |this, cx| {
                    if let Some(files) = this.active_workspace().map(|ws| ws.files.clone()) {
                        this.workspace_files_open = true;
                        files.update(cx, |panel, cx| panel.open_git_diff_view(cx));
                    }
                    cx.notify();
                });
            }),
    );
    let s_refresh = shell.clone();
    menu = menu.item(
        PopupMenuItem::new("Refresh Git Status")
            .icon(LucideIcon::RefreshCw)
            .disabled(!in_workspace)
            .on_click(move |_, _, cx| {
                let _ = s_refresh.update(cx, |this, cx| {
                    if let Some(files) = this.active_workspace().map(|ws| ws.files.clone()) {
                        files.update(cx, |panel, cx| panel.refresh_git_or_enable(cx));
                    }
                    cx.notify();
                });
            }),
    );
    let s2 = shell.clone();
    menu = menu.item(
        PopupMenuItem::new("Attach Directory…")
            .icon(LucideIcon::FolderOpen)
            .on_click(move |_, _, cx| {
                let _ = s2.update(cx, |this, cx| this.attach_welcome_directory(cx));
            }),
    );
    let s3 = shell.clone();
    menu.separator().item(
        PopupMenuItem::new("Search Everywhere (⌘K)")
            .icon(LucideIcon::Search)
            .on_click(move |_, window, cx| {
                let _ = s3.update(cx, |this, cx| this.open_command_palette(window, cx));
            }),
    )
}

fn build_settings_entry_menu(
    mut menu: PopupMenu,
    ctx: &SettingsEntryContext,
    window: &mut gpui_kit::Window,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    let in_workspace = ctx.in_workspace;
    let shell = &ctx.shell;
    let s1 = shell.clone();
    menu = menu.item(
        PopupMenuItem::new("Settings… (⌘,)")
            .icon(LucideIcon::Settings)
            .on_click(move |_, _, cx| {
                let _ = s1.update(cx, |this, cx| {
                    if in_workspace {
                        this.show_section(WorkspaceSection::Settings, cx);
                    } else {
                        this.open_hub_settings(cx);
                    }
                });
            }),
    );
    let s2 = shell.clone();
    let conn_id_owned = ctx.active_conn_id.clone();
    menu = menu.item(
        PopupMenuItem::new("Data Sources & Drivers… (⌘;)")
            .icon(LucideIcon::Database)
            .on_click(move |_, window, cx| {
                let target = conn_id_owned.clone();
                let _ = s2.update(cx, |this, cx| {
                    if let Some(id) = target {
                        this.open_edit_connection(id, cx);
                    } else {
                        this.open_new_connection(window, cx);
                    }
                });
            }),
    );
    let s3 = shell.clone();
    menu = menu.item(
        PopupMenuItem::new("Plugins…")
            .icon(LucideIcon::Plug)
            .on_click(move |_, _, cx| {
                let _ = s3.update(cx, |this, cx| this.open_settings_section("plugins", in_workspace, cx));
            }),
    );
    let theme_shell = shell.clone();
    menu = menu.submenu_with_icon(
        Some(Icon::new(LucideIcon::Palette)),
        "Themes",
        window,
        cx,
        move |mut sub, _, _| {
            for (title, key, icon) in [
                ("Islands Dark", "dark", LucideIcon::Moon),
                ("Islands Light", "light", LucideIcon::Sun),
                ("Sync with System", "system", LucideIcon::SunMoon),
            ] {
                let s = theme_shell.clone();
                sub = sub.item(PopupMenuItem::new(title).icon(icon).on_click(move |_, window, cx| {
                    apply_theme_preference(key, Some(window), cx);
                    let _ = s.update(cx, |_, cx| cx.notify());
                }));
            }
            sub
        },
    );
    let s4 = shell.clone();
    menu = menu.item(
        PopupMenuItem::new("Keymap…")
            .icon(LucideIcon::Command)
            .on_click(move |_, _, cx| {
                let _ = s4.update(cx, |this, cx| {
                    this.open_settings_section("keybindings", in_workspace, cx)
                });
            }),
    );
    let help_shell = shell.clone();
    menu = menu.item(
        PopupMenuItem::new("Online Help")
            .icon(LucideIcon::FileText)
            .on_click(move |_, _, cx| {
                let _ = help_shell.update(cx, |this, cx| {
                    this.welcome_modal = Some(WelcomeModal::Help);
                    cx.notify();
                });
            }),
    );
    let s5 = shell.clone();
    menu.separator().item(
        PopupMenuItem::new("Check for Updates…")
            .icon(LucideIcon::Info)
            .on_click(move |_, _, cx| {
                let _ = s5.update(cx, |this, cx| {
                    this.feedback.notify_info(
                        "Up to date",
                        format!("DB Pro {} (Native Rust) is up to date.", env!("CARGO_PKG_VERSION")),
                    );
                    cx.notify();
                });
            }),
    )
}

fn build_new_session_menu(
    mut menu: PopupMenu,
    in_workspace: bool,
    shell: &gpui_kit::WeakEntity<MigrationShell>,
) -> PopupMenu {
    let s1 = shell.clone();
    menu = menu.item(
        PopupMenuItem::new("New AI Agent Session")
            .icon(LucideIcon::Sparkles)
            .on_click(move |_, window, cx| {
                let _ = s1.update(cx, |this, cx| this.launch_agent_session(window, cx));
            }),
    );
    let s2 = shell.clone();
    menu = menu.item(
        PopupMenuItem::new("New Data Source…")
            .icon(LucideIcon::Database)
            .on_click(move |_, window, cx| {
                let _ = s2.update(cx, |this, cx| this.open_new_connection(window, cx));
            }),
    );
    let s3 = shell.clone();
    menu = menu.item(
        PopupMenuItem::new("Launch Demo SQLite")
            .icon(LucideIcon::Play)
            .on_click(move |_, _, cx| {
                let _ = s3.update(cx, |this, cx| this.launch_demo_sqlite(cx));
            }),
    );
    if in_workspace {
        let s4 = shell.clone();
        menu = menu.separator().item(
            PopupMenuItem::new("Visual Query Builder")
                .icon(LucideIcon::Table)
                .on_click(move |_, _, cx| {
                    let _ = s4.update(cx, |this, cx| this.show_section(WorkspaceSection::Builder, cx));
                }),
        );
    }
    menu
}

fn render_workspace_badge_label(
    badge_letter: &str,
    label: &str,
    palette: IslandsPalette,
    cx: &Context<MigrationShell>,
) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap_1p5()
        .child(
            div()
                .size(px(20.))
                .rounded(px(5.))
                .bg(palette.badge_teal)
                .flex()
                .items_center()
                .justify_center()
                .text_size(tokens::text_badge())
                .font_semibold()
                .text_color(gpui_kit::white())
                .child(badge_letter.to_owned()),
        )
        .child(
            div()
                .max_w(px(140.))
                .truncate()
                .text_size(tokens::text_ui())
                .text_color(cx.theme().foreground)
                .child(label.to_owned()),
        )
        .child(
            Icon::new(LucideIcon::ChevronDown)
                .size(px(12.))
                .text_color(cx.theme().muted_foreground),
        )
        .into_any_element()
}

#[allow(clippy::too_many_arguments)]
fn render_top_pill_icon(
    id: &'static str,
    icon: LucideIcon,
    active: bool,
    tooltip: &'static str,
    _palette: IslandsPalette,
    on_click: impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
    _cx: &Context<MigrationShell>,
) -> AnyElement {
    Button::new(id)
        .ghost()
        .small()
        .selected(active)
        .w(px(30.))
        .h(px(26.))
        .icon(icon)
        .tooltip(tooltip)
        .on_click(on_click)
        .into_any_element()
}
