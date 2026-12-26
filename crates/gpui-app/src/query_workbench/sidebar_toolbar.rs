//! Header, connection card and footer of the schema explorer.

use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    menu::{DropdownMenu as _, PopupMenu, PopupMenuItem},
    ActiveTheme as _, Disableable as _, Icon, Sizable as _, StyledExt as _,
};
use gpui_kit::{div, AnyElement, Context, IntoElement as _, ParentElement as _, Styled as _, WeakEntity, Window};

use super::{QueryWorkbench, WorkbenchEvent};
use crate::app::theme::{driver_accent_color, driver_short_tag, object_kind_color, surface_lowest, ObjectKindToken};
use crate::app::tokens;
use crate::app::workspace_section::WorkspaceSection;

const ADD_DRIVER_ITEMS: [&str; 6] = [
    "PostgreSQL (5432)",
    "MySQL / MariaDB (3306)",
    "Microsoft SQL Server (1433)",
    "SQLite (Local File)",
    "Oracle Database (1521)",
    "MongoDB (27017)",
];

type MenuHandler = fn(&mut QueryWorkbench, &mut Window, &mut Context<QueryWorkbench>);

/// A menu entry that runs `handler` on the workbench.
fn action_item(
    workbench: &WeakEntity<QueryWorkbench>,
    label: &'static str,
    icon: LucideIcon,
    handler: MenuHandler,
) -> PopupMenuItem {
    let workbench = workbench.clone();
    PopupMenuItem::new(label).icon(icon).on_click(move |_, window, cx| {
        let _ = workbench.update(cx, |this, cx| {
            handler(this, window, cx);
            cx.notify();
        });
    })
}

impl QueryWorkbench {
    pub(super) fn render_explorer_title(&self, cx: &mut Context<Self>) -> AnyElement {
        let loading = self.active_tab().query_schema.request_id.is_some();
        div()
            .flex()
            .items_center()
            .gap_0p5()
            .h_10()
            .flex_shrink_0()
            .px_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(tokens::text_caption())
                    .font_medium()
                    .text_color(cx.theme().muted_foreground)
                    .child("DATABASE EXPLORER"),
            )
            .child(
                Button::new("explorer-new-query")
                    .outline()
                    .xsmall()
                    .icon(Icon::new(LucideIcon::SquarePen).text_color(cx.theme().info))
                    .tooltip("New query")
                    .on_click(cx.listener(|this, _, window, cx| this.open_sql("", window, cx))),
            )
            .child(
                Button::new("explorer-refresh")
                    .ghost()
                    .xsmall()
                    .icon(LucideIcon::RefreshCw)
                    .loading(loading)
                    .disabled(loading)
                    .tooltip("Refresh schema")
                    .on_click(cx.listener(|this, _, _, cx| this.reload_sidebar_schema(cx))),
            )
            .child(self.render_explorer_add_menu(cx))
            .child(self.render_explorer_more_menu(cx))
            .into_any_element()
    }

    fn render_explorer_add_menu(&self, cx: &mut Context<Self>) -> AnyElement {
        let workbench = cx.weak_entity();
        Button::new("explorer-add")
            .ghost()
            .xsmall()
            .icon(LucideIcon::Plus)
            .tooltip("New data source or group")
            .dropdown_menu(move |menu: PopupMenu, _, _| {
                let menu = ADD_DRIVER_ITEMS.into_iter().fold(menu, |menu, label| {
                    menu.item(action_item(&workbench, label, LucideIcon::Database, |_, _, cx| {
                        cx.emit(WorkbenchEvent::NewDataSource);
                    }))
                });
                menu.separator()
                    .item(action_item(
                        &workbench,
                        "From URL / Clipboard…",
                        LucideIcon::Copy,
                        |_, _, cx| cx.emit(WorkbenchEvent::NewDataSourceFromClipboard),
                    ))
                    .item(action_item(
                        &workbench,
                        "New Virtual Group…",
                        LucideIcon::FolderPlus,
                        |this, window, cx| this.open_vgroup_dialog(Vec::new(), window, cx),
                    ))
            })
            .into_any_element()
    }

    /// Everything the design leaves out of the header but the app already offers.
    fn render_explorer_more_menu(&self, cx: &mut Context<Self>) -> AnyElement {
        let workbench = cx.weak_entity();
        let collapsed = self.sidebar_all_collapsed();
        Button::new("explorer-more")
            .ghost()
            .xsmall()
            .icon(LucideIcon::Ellipsis)
            .tooltip("More explorer actions")
            .dropdown_menu(move |menu: PopupMenu, _, _| {
                let item = |label, icon, handler: MenuHandler| action_item(&workbench, label, icon, handler);
                let (toggle_label, toggle_icon) = if collapsed {
                    ("Expand All", LucideIcon::ChevronsUpDown)
                } else {
                    ("Collapse All", LucideIcon::ChevronsDownUp)
                };
                menu.item(item(toggle_label, toggle_icon, |this, _, cx| {
                    this.toggle_all_sidebar_nodes(cx);
                }))
                .item(item(
                    "Table Name Filters…",
                    LucideIcon::ListFilter,
                    |this, window, cx| this.open_persistent_filter_patterns(window, cx),
                ))
                .separator()
                .item(item(
                    "Browse Routines…",
                    LucideIcon::SquareFunction,
                    |this, window, cx| this.open_routines_browser(window, cx),
                ))
                .separator()
                .item(item("Schema Overview", LucideIcon::Network, |this, _, _| {
                    this.show_schema_overview = this.active_tab().query_schema.summary.is_some();
                }))
                .item(item("Schema Diff", LucideIcon::ArrowLeftRight, |_, _, cx| {
                    cx.emit(WorkbenchEvent::SwitchSection(WorkspaceSection::Compare));
                }))
            })
            .into_any_element()
    }

    fn render_connection_label(&self, cx: &Context<Self>) -> AnyElement {
        let theme = cx.theme();
        div()
            .flex()
            .items_center()
            .w_full()
            .min_w_0()
            .gap_2()
            .text_size(tokens::text_ui())
            .child(div().size_2().flex_shrink_0().rounded_full().bg(theme.success))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_left()
                    .font_medium()
                    .child(self.connection.name.clone()),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .font_family(theme.mono_font_family.clone())
                    .text_size(tokens::text_badge())
                    .text_color(driver_accent_color(&self.connection.driver, theme))
                    .child(driver_short_tag(&self.connection.driver)),
            )
            .child(
                Icon::new(LucideIcon::ChevronsUpDown)
                    .xsmall()
                    .text_color(theme.muted_foreground),
            )
            .into_any_element()
    }

    /// The open connection, with the actions that apply to it as a whole.
    pub(super) fn render_connection_card(&self, cx: &mut Context<Self>) -> AnyElement {
        let workbench = cx.weak_entity();
        let theme = cx.theme();
        Button::new("explorer-connection")
            .outline()
            .w_full()
            .h_8()
            .px_2p5()
            .bg(surface_lowest(theme))
            .accessibility_label(format!("Connection {}", self.connection.name))
            .child(self.render_connection_label(cx))
            .dropdown_menu(move |menu: PopupMenu, _, _| {
                menu.item(action_item(
                    &workbench,
                    "Connection Properties…",
                    LucideIcon::Settings2,
                    |_, _, cx| cx.emit(WorkbenchEvent::OpenConnectionProperties),
                ))
                .item(action_item(
                    &workbench,
                    "New Connection…",
                    LucideIcon::Plus,
                    |_, _, cx| cx.emit(WorkbenchEvent::NewDataSource),
                ))
                .separator()
                .item(action_item(&workbench, "Disconnect", LucideIcon::Unplug, |_, _, cx| {
                    cx.emit(WorkbenchEvent::DisconnectWorkspace)
                }))
            })
            .into_any_element()
    }

    pub(super) fn render_explorer_footer(&self, cx: &mut Context<Self>) -> AnyElement {
        let has_schema = self.active_tab().query_schema.summary.is_some();
        let purple = object_kind_color(ObjectKindToken::Function, cx.theme());
        let cyan = object_kind_color(ObjectKindToken::View, cx.theme());
        div()
            .flex()
            .items_center()
            .flex_shrink_0()
            .gap_2()
            .px_2()
            .py_1p5()
            .border_t_1()
            .border_color(cx.theme().border)
            .child(
                Button::new("explorer-schema-er")
                    .ghost()
                    .small()
                    .flex_1()
                    .icon(Icon::new(LucideIcon::Network).text_color(purple))
                    .label("Schema ER")
                    .disabled(!has_schema)
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(schema) = this.current_sidebar_schema(cx) {
                            this.open_schema_er(&schema);
                        }
                        cx.notify();
                    })),
            )
            .child(
                Button::new("explorer-settings")
                    .ghost()
                    .small()
                    .flex_1()
                    .icon(Icon::new(LucideIcon::SlidersHorizontal).text_color(cyan))
                    .label("Settings")
                    .on_click(cx.listener(|_, _, _, cx| {
                        cx.emit(WorkbenchEvent::SwitchSection(WorkspaceSection::Settings));
                    })),
            )
            .into_any_element()
    }
}
