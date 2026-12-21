//! DataGrip-style left category icon rail and Data Sources / Drivers master list
//! for the "Data Sources and Drivers" dialog.

use db_pro_core::domain::cloud_presets::CloudProvider;
use db_pro_protocol::{UiConnectionSummary, UiDriver};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    input::Input,
    menu::{DropdownMenu as _, PopupMenu, PopupMenuItem},
    scroll::ScrollableElement as _,
    ActiveTheme as _, Icon, Selectable as _, Sizable as _, StyledExt as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{
    div, px, AnyElement, Context, InteractiveElement as _, IntoElement as _, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _,
};

use crate::app::theme::{driver_accent_color, islands_palette};
use crate::app::{tokens, MigrationShell};
use crate::connection_editor::{default_port_for_driver, ConnectionEditor, DialogCategory};

pub(super) const DIALOG_DRIVERS: [(&str, UiDriver); 6] = [
    ("PostgreSQL", UiDriver::Postgres),
    ("MySQL / MariaDB", UiDriver::Mysql),
    ("Microsoft SQL Server", UiDriver::SqlServer),
    ("SQLite", UiDriver::Sqlite),
    ("Oracle", UiDriver::Oracle),
    ("MongoDB", UiDriver::MongoDb),
];

impl MigrationShell {
    pub(super) fn render_dialog_category_rail(&self, editor: &ConnectionEditor, cx: &mut Context<Self>) -> AnyElement {
        let palette = islands_palette(cx.theme());
        let category = editor.category;

        div()
            .w(px(44.))
            .flex_shrink_0()
            .h_full()
            .bg(palette.shell_bg)
            .border_r_1()
            .border_color(palette.island_border)
            .py_2p5()
            .flex()
            .flex_col()
            .items_center()
            .gap_1p5()
            .child(render_rail_icon(
                "ds-rail-sources",
                LucideIcon::Database,
                category == DialogCategory::DataSources,
                "Data Sources",
                cx.listener(|this, _, _, cx| this.set_dialog_category(DialogCategory::DataSources, cx)),
            ))
            .child(render_rail_icon(
                "ds-rail-drivers",
                LucideIcon::Plug,
                category == DialogCategory::Drivers,
                "Drivers",
                cx.listener(|this, _, _, cx| this.set_dialog_category(DialogCategory::Drivers, cx)),
            ))
            .child(render_rail_icon(
                "ds-rail-cloud",
                LucideIcon::Server,
                category == DialogCategory::Cloud,
                "Cloud Providers",
                cx.listener(|this, _, _, cx| this.set_dialog_category(DialogCategory::Cloud, cx)),
            ))
            .child(render_rail_icon(
                "ds-rail-options",
                LucideIcon::SlidersHorizontal,
                category == DialogCategory::Options,
                "Options",
                cx.listener(|this, _, _, cx| this.set_dialog_category(DialogCategory::Options, cx)),
            ))
            .into_any_element()
    }

    pub(super) fn render_dialog_master_list(&self, editor: &ConnectionEditor, cx: &mut Context<Self>) -> AnyElement {
        let palette = islands_palette(cx.theme());
        let title = match editor.category {
            DialogCategory::Drivers => "Drivers",
            DialogCategory::Cloud => "Cloud Data Sources",
            DialogCategory::Options | DialogCategory::DataSources => "Data Sources",
        };
        let mut pane = div()
            .w(px(236.))
            .flex_shrink_0()
            .h_full()
            .min_h(px(0.))
            .bg(palette.island_bg)
            .border_r_1()
            .border_color(palette.island_border)
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(
                div()
                    .px_3()
                    .pt_2p5()
                    .pb_1()
                    .text_size(tokens::text_ui())
                    .font_semibold()
                    .text_color(cx.theme().foreground)
                    .child(title),
            );

        if editor.category == DialogCategory::Drivers {
            pane = pane
                .child(
                    div()
                        .px_2()
                        .pb_1p5()
                        .border_b_1()
                        .border_color(palette.island_border)
                        .child(Input::new(&editor.driver_filter_input).small()),
                )
                .child(self.render_drivers_catalog_rows(editor, cx));
        } else {
            let connections = self.connections.as_deref().unwrap_or(&[]);
            pane = pane
                .child(self.render_master_list_toolbar(editor, cx))
                .child(self.render_master_list_rows(connections, editor, cx));
        }
        pane.into_any_element()
    }

    fn render_drivers_catalog_rows(&self, editor: &ConnectionEditor, cx: &mut Context<Self>) -> AnyElement {
        let filter = editor.driver_filter_input.read(cx).value().trim().to_ascii_lowercase();
        let mut rows = div().flex().flex_col().gap_0p5().p_1p5();
        for (label, driver) in DIALOG_DRIVERS {
            if !filter.is_empty() && !label.to_ascii_lowercase().contains(&filter) {
                continue;
            }
            rows = rows.child(self.render_driver_catalog_row(label, driver, editor.selected_driver == driver, cx));
        }
        div()
            .flex_1()
            .min_h(px(0.))
            .overflow_y_scrollbar()
            .child(rows)
            .into_any_element()
    }

    fn render_driver_catalog_row(
        &self,
        label: &'static str,
        driver: UiDriver,
        selected: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let palette = islands_palette(cx.theme());
        let accent = driver_accent_color(driver_accent_key(driver), cx.theme());
        let port = default_port_for_driver(driver);
        div()
            .id(format!("ds-driver-row-{driver:?}"))
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .px_2p5()
            .py_1p5()
            .rounded(px(6.))
            .cursor_pointer()
            .when(selected, |s| s.bg(cx.theme().list_active))
            .when(!selected, |s| s.hover(|h| h.bg(palette.button_bg)))
            .on_click(cx.listener(move |this, _, window, cx| {
                if let Some(editor) = &mut this.editor {
                    editor.selected_driver = driver;
                    if editor.editing_id.is_none() {
                        editor.switch_driver(driver, window, cx);
                    }
                    cx.notify();
                }
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .min_w(px(0.))
                    .child(Icon::new(LucideIcon::Plug).size(px(14.)).text_color(accent))
                    .child(
                        div()
                            .truncate()
                            .text_size(tokens::text_ui())
                            .text_color(cx.theme().foreground)
                            .child(label),
                    ),
            )
            .when(!port.is_empty(), |el| {
                el.child(
                    div()
                        .text_size(tokens::text_badge())
                        .text_color(cx.theme().muted_foreground)
                        .child(port),
                )
            })
            .into_any_element()
    }

    fn render_master_list_toolbar(&self, editor: &ConnectionEditor, cx: &mut Context<Self>) -> AnyElement {
        let palette = islands_palette(cx.theme());
        let delete_id = editor.editing_id.clone();
        let dup_id = editor.editing_id.clone();

        div()
            .flex()
            .items_center()
            .gap_0p5()
            .px_2()
            .pb_1p5()
            .border_b_1()
            .border_color(palette.island_border)
            .child(self.render_master_add_dropdown(cx))
            .child(toolbar_action_btn(
                "ds-master-delete",
                LucideIcon::Minus,
                "Remove Selected Data Source",
                cx.listener(move |this, _, _, cx| {
                    if let Some(id) = &delete_id {
                        this.request_delete_connection(id.clone(), cx);
                    }
                }),
            ))
            .child(toolbar_action_btn(
                "ds-master-duplicate",
                LucideIcon::Copy,
                "Duplicate Data Source",
                cx.listener(move |this, _, _, cx| {
                    if let Some(id) = &dup_id {
                        this.open_duplicate_connection(id.clone(), cx);
                    }
                }),
            ))
            .child(toolbar_action_btn(
                "ds-master-clipboard",
                LucideIcon::Link2,
                "Import Data Source from Clipboard URL",
                cx.listener(|this, _, window, cx| {
                    this.open_new_connection_from_clipboard(window, cx);
                }),
            ))
            .into_any_element()
    }

    fn render_master_add_dropdown(&self, cx: &mut Context<Self>) -> AnyElement {
        let shell = cx.entity().downgrade();
        Button::new("ds-master-add")
            .ghost()
            .xsmall()
            .icon(LucideIcon::Plus)
            .tooltip("Add Data Source")
            .dropdown_menu(move |menu: PopupMenu, _, _| build_master_add_menu(menu, &shell))
            .into_any_element()
    }

    fn render_master_list_rows(
        &self,
        connections: &[UiConnectionSummary],
        editor: &ConnectionEditor,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let palette = islands_palette(cx.theme());
        let mut rows = div().flex().flex_col().gap_0p5().p_1p5();

        if editor.editing_id.is_none() {
            rows = rows.child(render_draft_row(editor, cx));
        }

        for conn in connections {
            let is_selected = editor.editing_id.as_deref() == Some(conn.id.as_str());
            let accent = driver_accent_color(&conn.driver, cx.theme());
            let edit_id = conn.id.clone();
            rows = rows.child(
                div()
                    .id(format!("ds-master-row-{}", conn.id))
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_2p5()
                    .py_1p5()
                    .rounded(px(6.))
                    .cursor_pointer()
                    .when(is_selected, |s| s.bg(cx.theme().list_active))
                    .when(!is_selected, |s| s.hover(|h| h.bg(palette.button_bg)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.open_edit_connection(edit_id.clone(), cx);
                    }))
                    .child(Icon::new(LucideIcon::Database).size(px(14.)).text_color(accent))
                    .child(
                        div()
                            .truncate()
                            .text_size(tokens::text_ui())
                            .text_color(cx.theme().foreground)
                            .child(conn.name.clone()),
                    ),
            );
        }

        div()
            .flex_1()
            .min_h(px(0.))
            .overflow_y_scrollbar()
            .child(rows)
            .into_any_element()
    }

    fn set_dialog_category(&mut self, category: DialogCategory, cx: &mut Context<Self>) {
        if let Some(editor) = &mut self.editor {
            editor.category = category;
            cx.notify();
        }
    }
}

fn render_draft_row(editor: &ConnectionEditor, cx: &Context<MigrationShell>) -> AnyElement {
    let draft_name = editor.draft(cx).name;
    let label = if draft_name.trim().is_empty() {
        "New Data Source".to_owned()
    } else {
        draft_name
    };
    div()
        .id("ds-master-draft")
        .flex()
        .items_center()
        .gap_2()
        .px_2p5()
        .py_1p5()
        .rounded(px(6.))
        .bg(cx.theme().list_active)
        .child(
            Icon::new(LucideIcon::Database)
                .size(px(14.))
                .text_color(cx.theme().primary),
        )
        .child(
            div()
                .truncate()
                .text_size(tokens::text_ui())
                .font_medium()
                .text_color(cx.theme().foreground)
                .child(label),
        )
        .into_any_element()
}

pub(super) fn driver_accent_key(driver: UiDriver) -> &'static str {
    match driver {
        UiDriver::Postgres => "postgres",
        UiDriver::Mysql => "mysql",
        UiDriver::SqlServer => "sqlserver",
        UiDriver::Sqlite => "sqlite",
        UiDriver::Oracle => "oracle",
        UiDriver::MongoDb => "mongodb",
    }
}

fn build_master_add_menu(mut menu: PopupMenu, shell: &gpui_kit::WeakEntity<MigrationShell>) -> PopupMenu {
    for (label, driver) in DIALOG_DRIVERS {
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
    let clouds: [(&str, CloudProvider, UiDriver); 3] = [
        ("Google Cloud SQL", CloudProvider::GcpCloudSql, UiDriver::Postgres),
        ("AWS RDS", CloudProvider::AwsRds, UiDriver::Postgres),
        ("Azure SQL Database", CloudProvider::AzureDatabase, UiDriver::SqlServer),
    ];
    for (label, provider, driver) in clouds {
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
    let s_clip = shell.clone();
    menu.separator().item(
        PopupMenuItem::new("Import from Clipboard (URL)")
            .icon(LucideIcon::Copy)
            .on_click(move |_, window, cx| {
                let _ = s_clip.update(cx, |this, cx| this.open_new_connection_from_clipboard(window, cx));
            }),
    )
}

fn toolbar_action_btn(
    id: &'static str,
    icon: LucideIcon,
    tooltip: &'static str,
    on_click: impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
) -> AnyElement {
    Button::new(id)
        .ghost()
        .xsmall()
        .icon(icon)
        .tooltip(tooltip)
        .on_click(on_click)
        .into_any_element()
}

fn render_rail_icon(
    id: &'static str,
    icon: LucideIcon,
    active: bool,
    tooltip: &'static str,
    on_click: impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
) -> AnyElement {
    Button::new(id)
        .ghost()
        .small()
        .selected(active)
        .w(px(30.))
        .h(px(30.))
        .icon(icon)
        .tooltip(tooltip)
        .on_click(on_click)
        .into_any_element()
}
