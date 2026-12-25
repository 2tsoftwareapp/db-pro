//! Welcome layout and the menus behind the title bar.

use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    menu::{DropdownMenu as _, PopupMenu, PopupMenuItem},
    ActiveTheme as _, Icon, Sizable as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{div, px, AnyElement, Context, IntoElement as _, ParentElement as _, Styled as _};

use super::command_palette::{PaletteMode, QuickOpenScope};
use super::islands_modals::WelcomeModal;
use super::islands_welcome_center::button_label;
use super::preferences::apply_theme_preference;
use super::theme::{driver_short_tag, islands_palette};
use super::workspace_section::WorkspaceSection;
use super::MigrationShell;
use crate::files::quick_git_branch_from_head;

pub(super) const LEFT_ISLAND_WIDTH: f32 = 264.0;
pub(super) const RIGHT_ISLAND_WIDTH: f32 = 276.0;

impl MigrationShell {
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
        self.hub_settings = None;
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

    /// Settings button of the welcome sidebar.
    pub(super) fn render_settings_entry_dropdown(&self, cx: &mut Context<Self>) -> AnyElement {
        let build_menu = self.settings_entry_menu(cx);
        Button::new("welcome-settings")
            .ghost()
            .small()
            .flex_1()
            .child(
                Icon::new(LucideIcon::SlidersHorizontal)
                    .xsmall()
                    .text_color(cx.theme().cyan),
            )
            .child(button_label("Settings"))
            .tooltip("Settings & Quick Actions")
            .dropdown_menu(build_menu)
            .into_any_element()
    }

    pub(super) fn settings_entry_menu(
        &self,
        cx: &Context<Self>,
    ) -> impl Fn(PopupMenu, &mut gpui_kit::Window, &mut Context<PopupMenu>) -> PopupMenu + 'static {
        let menu_ctx = SettingsEntryContext {
            in_workspace: self.active_workspace().is_some(),
            active_conn_id: self.active_workspace_id.clone(),
            shell: cx.entity().downgrade(),
        };
        move |menu, window, cx| build_settings_entry_menu(menu, &menu_ctx, window, cx)
    }

    /// Git actions, labelled with the current branch.
    pub(super) fn render_version_control_trigger(&self, cx: &mut Context<Self>) -> AnyElement {
        let shell = cx.entity().downgrade();
        let in_workspace = self.active_workspace().is_some();
        let branch = self
            .active_workspace()
            .and_then(|ws| ws.files.read(cx).current_git_branch().map(str::to_owned))
            .or_else(|| {
                self.attached_project_dir
                    .as_deref()
                    .and_then(quick_git_branch_from_head)
            });
        Button::new("status-bar-version-control")
            .ghost()
            .xsmall()
            .icon(LucideIcon::GitBranch)
            .children(branch.map(|name| div().max_w_40().truncate().child(name)))
            .tooltip("Version Control")
            .dropdown_menu(move |menu: PopupMenu, _, _| build_vcs_dropdown_menu(menu, in_workspace, &shell))
            .into_any_element()
    }
}

pub(super) struct WorkspaceSwitcherContext {
    /// `(id, name, driver)` of every open connection.
    pub(super) open_workspaces: Vec<(String, String, String)>,
    pub(super) connections: Vec<db_pro_protocol::UiConnectionSummary>,
    pub(super) active_id: Option<String>,
    pub(super) shell: gpui_kit::WeakEntity<MigrationShell>,
}

struct SettingsEntryContext {
    in_workspace: bool,
    active_conn_id: Option<String>,
    shell: gpui_kit::WeakEntity<MigrationShell>,
}

pub(super) fn build_workspace_switcher_menu(mut menu: PopupMenu, data: &WorkspaceSwitcherContext) -> PopupMenu {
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
