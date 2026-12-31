//! Database Explorer sidebar: filter, saved data sources, empty state and quick links.

use db_pro_core::domain::cloud_presets::CloudProvider;
use db_pro_protocol::{UiConnectionSummary, UiDriver};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    input::Input,
    menu::{ContextMenuExt as _, DropdownMenu as _, PopupMenu, PopupMenuItem},
    scroll::ScrollableElement as _,
    tooltip::Tooltip,
    ActiveTheme as _, Icon, Sizable as _, StyledExt as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{
    div, px, AnyElement, Context, InteractiveElement as _, IntoElement as _, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _,
};

use super::connection_menu::{connection_menu_entries, ConnectionMenuState, MenuEntry};
use super::islands_shell::LEFT_ISLAND_WIDTH;
use super::islands_welcome_center::{
    button_label, mono_hint, render_icon_tile, saved_connection_target, shortcut_label,
};
use super::preferences::pinned_default_connection_id;
use super::theme::{driver_accent_color, driver_short_tag, surface_lowest, IslandsPalette};
use super::tokens;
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
    pub(super) fn render_left_explorer(&self, palette: IslandsPalette, cx: &mut Context<Self>) -> AnyElement {
        div()
            .w(px(LEFT_ISLAND_WIDTH))
            .flex_shrink_0()
            .h_full()
            .min_h_0()
            .flex()
            .flex_col()
            .bg(cx.theme().sidebar)
            .border_r_1()
            .border_color(cx.theme().border)
            .child(self.render_explorer_header(cx))
            .child(self.render_explorer_body(palette, cx))
            .child(self.render_explorer_footer(cx))
            .into_any_element()
    }

    fn render_explorer_header(&self, cx: &mut Context<Self>) -> AnyElement {
        let shell = cx.entity().downgrade();
        div()
            .flex()
            .items_center()
            .h_10()
            .flex_shrink_0()
            .px_4()
            .gap_1()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .flex_1()
                    .text_size(tokens::welcome_caption())
                    .font_medium()
                    .text_color(cx.theme().muted_foreground)
                    .child("DATABASE EXPLORER"),
            )
            .child(
                Button::new("explorer-tb-add")
                    .ghost()
                    .xsmall()
                    .icon(Icon::new(LucideIcon::Plus).text_color(cx.theme().info))
                    .tooltip("New Data Source or Scratch")
                    .dropdown_menu(move |menu: PopupMenu, _, _| build_explorer_add_menu(menu, &shell)),
            )
            .child(
                Button::new("explorer-tb-open")
                    .ghost()
                    .xsmall()
                    .icon(LucideIcon::FolderOpen)
                    .tooltip("Open local SQLite file")
                    .on_click(cx.listener(|this, _, window, cx| this.open_local_database(window, cx))),
            )
            .child(
                Button::new("explorer-tb-refresh")
                    .ghost()
                    .xsmall()
                    .icon(LucideIcon::RefreshCw)
                    .tooltip("Refresh Data Sources")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.reload_connections();
                        cx.notify();
                    })),
            )
            .into_any_element()
    }

    fn render_explorer_body(&self, palette: IslandsPalette, cx: &mut Context<Self>) -> AnyElement {
        let query = self.explorer_filter.read(cx).value().trim().to_lowercase();
        // `None` means still loading, which is not the same as having no data sources.
        let no_sources = self.connections.as_ref().is_some_and(Vec::is_empty);
        let visible: Vec<UiConnectionSummary> = self
            .connections
            .iter()
            .flatten()
            .filter(|conn| conn.name.to_lowercase().contains(&query))
            .cloned()
            .collect();

        div()
            .flex_1()
            .min_h_0()
            .overflow_y_scrollbar()
            .p_4()
            .flex()
            .flex_col()
            .gap_6()
            .child(
                div()
                    .h_9()
                    .flex()
                    .items_center()
                    .pl_2p5()
                    .rounded(cx.theme().radius_lg)
                    .border_1()
                    .border_color(cx.theme().border)
                    .bg(surface_lowest(cx.theme()))
                    .text_size(tokens::welcome_ui())
                    .child(
                        Icon::new(LucideIcon::Search)
                            .small()
                            .text_color(cx.theme().muted_foreground),
                    )
                    .child(
                        div().flex_1().child(
                            Input::new(&self.explorer_filter)
                                .appearance(false)
                                .text_size(tokens::welcome_ui()),
                        ),
                    ),
            )
            .when_some(self.error.as_ref(), |this, err| {
                this.child(render_explorer_error(err, cx))
            })
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .when(no_sources, |this| this.child(self.render_no_sources_card(cx)))
                    .when(!visible.is_empty(), |this| {
                        this.child(self.render_saved_connections_section(&visible, palette, cx))
                    })
                    .child(self.render_explorer_quick_links(cx)),
            )
            .into_any_element()
    }

    fn render_no_sources_card(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .gap_2()
            .p_4()
            .rounded(cx.theme().radius_lg)
            .border_1()
            .border_color(cx.theme().border)
            .bg(surface_lowest(cx.theme()))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(render_icon_tile(LucideIcon::Network, cx.theme().info, cx))
                    .child(
                        div()
                            .text_size(tokens::welcome_ui())
                            .font_semibold()
                            .child("No data sources"),
                    ),
            )
            .child(
                div()
                    .text_size(tokens::welcome_ui())
                    .text_color(cx.theme().muted_foreground)
                    .child("Add a database to inspect schemas, tables, and views."),
            )
            .child(
                Button::new("explorer-new-data-source")
                    .primary()
                    .w_full()
                    .h_9()
                    .px_3()
                    .rounded(cx.theme().radius_lg)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .w_full()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(Icon::new(LucideIcon::Plus).small())
                                    .child(button_label("New Data Source")),
                            )
                            .child(mono_hint(shortcut_label("connection.new", cx), cx)),
                    )
                    .on_click(cx.listener(|this, _, window, cx| this.open_new_connection(window, cx))),
            )
            .into_any_element()
    }

    fn render_explorer_quick_links(&self, cx: &mut Context<Self>) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let link = move |id: &'static str, icon: Icon, label: &'static str| {
            Button::new(id).ghost().w_full().h_8().px_2().child(
                div()
                    .flex()
                    .items_center()
                    .w_full()
                    .gap_2()
                    .text_size(tokens::welcome_ui())
                    .text_color(muted)
                    .child(icon.small())
                    .child(label),
            )
        };
        div()
            .flex()
            .flex_col()
            .gap_1()
            .px_1()
            .child(
                link(
                    "explorer-open-file",
                    Icon::new(LucideIcon::FolderOpen).text_color(cx.theme().warning),
                    "Open local file",
                )
                .on_click(cx.listener(|this, _, window, cx| this.open_local_database(window, cx))),
            )
            .child(
                link(
                    "explorer-load-sample",
                    Icon::new(LucideIcon::Play).text_color(cx.theme().success),
                    "Load sample SQLite",
                )
                .on_click(cx.listener(|this, _, _, cx| this.launch_demo_sqlite(cx))),
            )
            .into_any_element()
    }

    fn render_explorer_footer(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .items_center()
            .flex_shrink_0()
            .gap_2()
            .px_4()
            .pt_2()
            .pb_4()
            .border_t_1()
            .border_color(cx.theme().border)
            .child(
                Button::new("explorer-files")
                    .ghost()
                    .small()
                    .flex_1()
                    .child(Icon::new(LucideIcon::Folder).xsmall())
                    .child(button_label("Files"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.right_island_open = !this.right_island_open;
                        cx.notify();
                    })),
            )
            .child(self.render_settings_entry_dropdown(cx))
            .into_any_element()
    }

    fn render_saved_connections_section(
        &self,
        connections: &[UiConnectionSummary],
        palette: IslandsPalette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let pinned_id = pinned_default_connection_id(cx);
        let mut list = div().flex().flex_col().gap_1p5();
        for conn in connections {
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
        let tooltip = format!("{} · {}", conn.name, saved_connection_target(conn));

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
            .tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx))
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
                            .text_size(tokens::welcome_ui())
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
                            .text_size(tokens::welcome_caption())
                            .text_color(cx.theme().muted_foreground)
                            .child(driver_short_tag(&conn.driver)),
                    )
                    .child(self.render_delete_action(&conn.id, cx)),
            )
            .into_any_element()
    }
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
    menu = menu.separator();
    for (label, provider, driver) in [
        ("Google Cloud", CloudProvider::GcpCloudSql, UiDriver::Postgres),
        ("AWS", CloudProvider::AwsRds, UiDriver::Postgres),
        ("Azure", CloudProvider::AzureDatabase, UiDriver::SqlServer),
    ] {
        let s = shell.clone();
        menu = menu.item(
            PopupMenuItem::new(label)
                .icon(LucideIcon::Server)
                .on_click(move |_, window, cx| {
                    let _ = s.update(cx, |this, cx| {
                        this.open_new_cloud_connection(provider, driver, window, cx);
                    });
                }),
        );
    }
    menu = menu.separator();
    for (label, driver) in [("Demo PostgreSQL", UiDriver::Postgres), ("Demo MySQL", UiDriver::Mysql)] {
        let s = shell.clone();
        menu = menu.item(
            PopupMenuItem::new(label)
                .icon(LucideIcon::Database)
                .on_click(move |_, window, cx| {
                    let _ = s.update(cx, |this, cx| {
                        this.open_new_connection_with_driver(driver, Some(label), window, cx);
                    });
                }),
        );
    }
    let s_clip = shell.clone();
    menu = menu.item(
        PopupMenuItem::new("From URL / Clipboard\u{2026}")
            .icon(LucideIcon::Copy)
            .on_click(move |_, window, cx| {
                let _ = s_clip.update(cx, |this, cx| this.open_new_connection_from_clipboard(window, cx));
            }),
    );
    let s_scratch = shell.clone();
    menu.item(
        PopupMenuItem::new("New Scratch SQL File")
            .icon(LucideIcon::FileCode)
            .on_click(move |_, _, cx| {
                let _ = s_scratch.update(cx, |this, cx| this.new_welcome_scratch(cx));
            }),
    )
}

fn render_section_heading(title: impl Into<gpui_kit::SharedString>, cx: &Context<MigrationShell>) -> AnyElement {
    div()
        .text_size(tokens::welcome_caption())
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
        .text_size(tokens::welcome_caption())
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
