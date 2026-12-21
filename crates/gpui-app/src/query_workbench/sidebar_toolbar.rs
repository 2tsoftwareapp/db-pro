//! Connected DataGrip-style 10-icon Database Explorer toolbar.

use db_pro_core::domain::history::{SidebarDensity, SidebarObjectInfoMode};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    menu::{DropdownMenu as _, PopupMenu, PopupMenuItem},
    ActiveTheme as _, Disableable as _, Icon, Sizable as _, StyledExt as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{
    div, px, AnyElement, Context, InteractiveElement as _, IntoElement as _, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _,
};

use super::sidebar_model::SidebarSortOrder;
use super::sidebar_objects::ObjectKind;
use super::{QueryWorkbench, WorkbenchEvent};
use crate::app::theme::islands_palette;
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

impl QueryWorkbench {
    pub(super) fn render_explorer_toolbar(&self, cx: &mut Context<Self>) -> AnyElement {
        let palette = islands_palette(cx.theme());
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_0p5()
            .px_1p5()
            .py_1()
            .border_b_1()
            .border_color(palette.island_border)
            .child(self.render_tb_add_dropdown(cx))
            .child(self.render_tb_props(cx))
            .child(self.render_tb_refresh(cx))
            .child(self.render_tb_deactivate(cx))
            .child(toolbar_sep(palette.island_border))
            .child(self.render_tb_console(cx))
            .child(self.render_tb_open_data(cx))
            .child(self.render_tb_open_ddl(palette.button_bg, cx))
            .child(self.render_tb_schema_diff(cx))
            .child(toolbar_sep(palette.island_border))
            .child(self.render_tb_view_options(cx))
            .child(self.render_tb_more_options(cx))
            .into_any_element()
    }

    fn render_tb_add_dropdown(&self, cx: &mut Context<Self>) -> AnyElement {
        let wb = cx.weak_entity();
        Button::new("connected-tb-add")
            .ghost()
            .xsmall()
            .icon(LucideIcon::Plus)
            .tooltip("New Data Source, Console, or Group")
            .dropdown_menu(move |mut menu: PopupMenu, _, _| {
                for label in ADD_DRIVER_ITEMS {
                    let wb_drv = wb.clone();
                    menu = menu.item(
                        PopupMenuItem::new(label)
                            .icon(LucideIcon::Database)
                            .on_click(move |_, _, cx| {
                                let _ = wb_drv.update(cx, |_, cx| cx.emit(WorkbenchEvent::NewDataSource));
                            }),
                    );
                }
                let wb_clip = wb.clone();
                let wb_console = wb.clone();
                let wb_group = wb.clone();
                menu.separator()
                    .item(
                        PopupMenuItem::new("From URL / Clipboard…")
                            .icon(LucideIcon::Copy)
                            .on_click(move |_, _, cx| {
                                let _ = wb_clip.update(cx, |_, cx| cx.emit(WorkbenchEvent::NewDataSourceFromClipboard));
                            }),
                    )
                    .item(PopupMenuItem::new("New Query Console").icon(LucideIcon::Code).on_click(
                        move |_, window, cx| {
                            let _ = wb_console.update(cx, |this, cx| this.open_sql("", window, cx));
                        },
                    ))
                    .item(
                        PopupMenuItem::new("New Virtual Group…")
                            .icon(LucideIcon::FolderPlus)
                            .on_click(move |_, window, cx| {
                                let _ = wb_group.update(cx, |this, cx| {
                                    this.open_vgroup_dialog(Vec::new(), window, cx);
                                });
                            }),
                    )
            })
            .into_any_element()
    }

    fn render_tb_props(&self, cx: &mut Context<Self>) -> AnyElement {
        Button::new("connected-tb-props")
            .ghost()
            .xsmall()
            .icon(LucideIcon::Settings2)
            .tooltip("Data Source Properties (⌘;)")
            .on_click(cx.listener(|_, _, _, cx| cx.emit(WorkbenchEvent::OpenConnectionProperties)))
            .into_any_element()
    }

    fn render_tb_refresh(&self, cx: &mut Context<Self>) -> AnyElement {
        let loading = self.active_tab().query_schema.request_id.is_some();
        Button::new("connected-tb-refresh")
            .ghost()
            .xsmall()
            .icon(LucideIcon::RefreshCw)
            .loading(loading)
            .disabled(loading)
            .tooltip("Refresh Schema (⌘R)")
            .on_click(cx.listener(|this, _, _, cx| this.reload_sidebar_schema(cx)))
            .into_any_element()
    }

    fn render_tb_deactivate(&self, cx: &mut Context<Self>) -> AnyElement {
        let busy = self.active_tab().running_request.is_some();
        let color = if busy {
            cx.theme().muted_foreground.opacity(0.45)
        } else {
            cx.theme().danger
        };
        Button::new("connected-tb-stop")
            .ghost()
            .xsmall()
            .icon(Icon::new(LucideIcon::Square).text_color(color))
            .tooltip("Deactivate / Disconnect")
            .on_click(cx.listener(|_, _, _, cx| cx.emit(WorkbenchEvent::DisconnectWorkspace)))
            .into_any_element()
    }

    fn render_tb_console(&self, cx: &mut Context<Self>) -> AnyElement {
        Button::new("connected-tb-console")
            .ghost()
            .xsmall()
            .icon(LucideIcon::Code)
            .tooltip("Open Query Console")
            .on_click(cx.listener(|this, _, window, cx| this.open_sql("", window, cx)))
            .into_any_element()
    }

    fn render_tb_open_data(&self, cx: &mut Context<Self>) -> AnyElement {
        let has_tables = self.query_summary_table_pair(0).is_some();
        Button::new("connected-tb-data")
            .ghost()
            .xsmall()
            .icon(LucideIcon::Table)
            .disabled(!has_tables)
            .tooltip("Open Table Data (F4)")
            .on_click(cx.listener(|this, _, window, cx| this.open_selected_or_first_table_data(window, cx)))
            .into_any_element()
    }

    fn render_tb_open_ddl(&self, hover_bg: gpui_kit::Hsla, cx: &mut Context<Self>) -> AnyElement {
        div()
            .id("connected-tb-ddl")
            .px_1()
            .py_0p5()
            .rounded(px(4.))
            .cursor_pointer()
            .hover(move |s| s.bg(hover_bg))
            .text_size(tokens::text_badge())
            .font_semibold()
            .text_color(cx.theme().muted_foreground)
            .child("DDL")
            .on_click(cx.listener(|this, _, window, cx| {
                let target = this
                    .active_tab()
                    .query_schema
                    .selected_table(cx)
                    .map(|t| (t.schema.clone(), t.name.clone()))
                    .or_else(|| this.query_summary_table_pair(0));
                if let Some((schema, table)) = target {
                    this.open_table_ddl_preview(&schema, &table, window, cx);
                } else {
                    cx.emit(WorkbenchEvent::SwitchSection(WorkspaceSection::Objects));
                }
            }))
            .into_any_element()
    }

    fn render_tb_schema_diff(&self, cx: &mut Context<Self>) -> AnyElement {
        Button::new("connected-tb-diff")
            .ghost()
            .xsmall()
            .icon(LucideIcon::ArrowLeftRight)
            .tooltip("Schema Diff")
            .on_click(cx.listener(|_, _, _, cx| cx.emit(WorkbenchEvent::SwitchSection(WorkspaceSection::Compare))))
            .into_any_element()
    }

    fn render_tb_view_options(&self, cx: &mut Context<Self>) -> AnyElement {
        let wb = cx.weak_entity();
        let prefs = self.sidebar.preferences.clone();
        let sort_order = self.sidebar.sort_order;
        let visible_kinds = self.sidebar.visible_kinds.clone();
        Button::new("connected-tb-eye")
            .ghost()
            .xsmall()
            .icon(LucideIcon::Eye)
            .tooltip("View Options")
            .dropdown_menu(move |menu: PopupMenu, _, _| {
                let menu = append_info_mode_items(menu, prefs.info_mode, wb.clone());
                let menu = append_density_item(menu, prefs.density, wb.clone());
                let menu = append_kind_items(menu, &visible_kinds, wb.clone());
                append_sort_items(menu, sort_order, wb.clone())
            })
            .into_any_element()
    }

    fn render_tb_more_options(&self, cx: &mut Context<Self>) -> AnyElement {
        let active = !self.sidebar.persistent_filter.is_empty()
            || !self.sidebar.preferences.hidden_table_prefixes.is_empty()
            || self.sidebar.filter_dialog.is_some();
        Button::new("connected-tb-more")
            .ghost()
            .xsmall()
            .icon(LucideIcon::SlidersHorizontal)
            .tooltip("Table Name & Filter Options")
            .when(active, |btn| btn.text_color(cx.theme().primary))
            .on_click(cx.listener(|this, _, window, cx| {
                if this.sidebar.filter_dialog.is_some() {
                    this.close_table_filter_dialog(cx);
                } else {
                    this.open_persistent_filter_patterns(window, cx);
                }
            }))
            .into_any_element()
    }
}

fn toolbar_sep(color: gpui_kit::Hsla) -> AnyElement {
    div().w(px(1.)).h(px(13.)).bg(color).into_any_element()
}

fn checked_item(label: &'static str, checked: bool) -> PopupMenuItem {
    let item = PopupMenuItem::new(label);
    if checked {
        item.icon(LucideIcon::Check)
    } else {
        item
    }
}

fn append_info_mode_items(
    menu: PopupMenu,
    mode: SidebarObjectInfoMode,
    wb: gpui_kit::WeakEntity<QueryWorkbench>,
) -> PopupMenu {
    let modes = [
        ("Show Row Counts", SidebarObjectInfoMode::RowCount),
        ("Show Column Counts", SidebarObjectInfoMode::ColumnCount),
        ("Hide Object Counts", SidebarObjectInfoMode::Hidden),
    ];
    modes.into_iter().fold(menu, |menu, (label, target)| {
        let wb = wb.clone();
        menu.item(checked_item(label, mode == target).on_click(move |_, _, cx| {
            let _ = wb.update(cx, |this, cx| {
                this.update_sidebar_preferences(|p| p.info_mode = target, cx);
            });
        }))
    })
}

fn append_density_item(
    menu: PopupMenu,
    density: SidebarDensity,
    wb: gpui_kit::WeakEntity<QueryWorkbench>,
) -> PopupMenu {
    menu.separator().item(
        checked_item("Compact Density", density == SidebarDensity::Compact).on_click(move |_, _, cx| {
            let _ = wb.update(cx, |this, cx| this.cycle_sidebar_density(cx));
        }),
    )
}

fn append_kind_items(
    menu: PopupMenu,
    visible_kinds: &std::collections::HashSet<ObjectKind>,
    wb: gpui_kit::WeakEntity<QueryWorkbench>,
) -> PopupMenu {
    let kinds = [
        ("Show Tables", ObjectKind::Tables),
        ("Show Views", ObjectKind::Views),
        ("Show Functions", ObjectKind::Functions),
        ("Show Triggers", ObjectKind::Triggers),
    ];
    let mut menu = menu.separator();
    for (label, kind) in kinds {
        let wb = wb.clone();
        let active = visible_kinds.is_empty() || visible_kinds.contains(&kind);
        menu = menu.item(checked_item(label, active).on_click(move |_, _, cx| {
            let _ = wb.update(cx, |this, cx| this.toggle_sidebar_visible_kind(kind, cx));
        }));
    }
    menu
}

fn append_sort_items(
    menu: PopupMenu,
    sort_order: SidebarSortOrder,
    wb: gpui_kit::WeakEntity<QueryWorkbench>,
) -> PopupMenu {
    let sorts = [
        ("Sort: Default Order", SidebarSortOrder::Default),
        ("Sort: Name A–Z", SidebarSortOrder::Asc),
        ("Sort: Name Z–A", SidebarSortOrder::Desc),
    ];
    let mut menu = menu.separator();
    for (label, order) in sorts {
        let wb = wb.clone();
        menu = menu.item(checked_item(label, sort_order == order).on_click(move |_, _, cx| {
            let _ = wb.update(cx, |this, cx| this.set_sidebar_sort_order(order, cx));
        }));
    }
    menu
}
