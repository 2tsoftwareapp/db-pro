//! Left-hand schema explorer: filter, virtualized expandable table list and selected table details.

use std::collections::HashSet;
use std::rc::Rc;

use db_pro_protocol::{UiSchemaColumn, UiTableSummary};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    input::{Input, InputEvent, InputState},
    label::Label,
    tag::Tag,
    v_virtual_list, ActiveTheme as _, Disableable as _, Icon, Sizable as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{
    div, px, size, AnyElement, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement as _,
    ParentElement as _, StatefulInteractiveElement as _, Styled as _, Subscription, Window,
};

use super::sidebar_objects::ObjectKind;
use super::QueryWorkbench;

const ROW_HEIGHT: f32 = 28.;
const COLUMN_ROW_HEIGHT: f32 = 22.;

#[derive(Default)]
pub(super) struct SchemaSidebar {
    pub(super) kind: ObjectKind,
    filter: Option<(Entity<InputState>, Subscription)>,
    pub(super) expanded_tables: HashSet<String>,
}

impl QueryWorkbench {
    pub(super) fn ensure_sidebar_filter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.sidebar.filter.is_some() {
            return;
        }
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Filter objects…"));
        let subscription = cx.subscribe(&input, |_, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        });
        self.sidebar.filter = Some((input, subscription));
    }

    pub(super) fn render_sidebar(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut sidebar = div()
            .flex()
            .flex_col()
            .size_full()
            .min_h(px(0.))
            .gap_2()
            .pr_2()
            .child(self.render_sidebar_header(cx))
            .child(self.render_object_kinds(cx));
        if let Some((filter, _)) = &self.sidebar.filter {
            sidebar = sidebar.child(Input::new(filter).xsmall());
        }
        sidebar = if self.sidebar.kind == ObjectKind::Tables {
            sidebar
                .child(self.render_table_list(cx))
                .child(self.render_table_columns(cx))
        } else {
            let sidebar = sidebar.child(self.render_object_list(&self.sidebar_filter_text(cx), cx));
            if self.sidebar.kind == ObjectKind::Functions {
                sidebar.child(self.render_routine_debug(cx))
            } else {
                sidebar
            }
        };
        sidebar.into_any_element()
    }

    fn render_sidebar_header(&self, cx: &mut Context<Self>) -> AnyElement {
        let loading = self.active_tab().query_schema.request_id.is_some();
        div()
            .flex()
            .items_center()
            .gap_1()
            .child(div().flex_1().min_w(px(0.)).child(self.render_schema_control(cx)))
            .child(
                Button::new("reload-schema")
                    .ghost()
                    .xsmall()
                    .icon(LucideIcon::RefreshCw)
                    .tooltip(if loading { "Loading schema…" } else { "Reload schema" })
                    .disabled(loading)
                    .on_click(cx.listener(|this, _, _, cx| {
                        let bridge = this.bridge.clone();
                        let connection = this.connection.clone();
                        this.active_tab_mut().query_schema.reload(&bridge, &connection);
                        cx.notify();
                    })),
            )
            .child(self.render_schema_overview_action(cx))
            .into_any_element()
    }

    fn sidebar_filter_text(&self, cx: &Context<Self>) -> String {
        self.sidebar
            .filter
            .as_ref()
            .map(|(filter, _)| filter.read(cx).value().trim().to_lowercase())
            .unwrap_or_default()
    }

    fn render_table_list(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(summary) = self.active_tab().query_schema.summary.clone() else {
            return div().flex_1().into_any_element();
        };
        let query = self.sidebar_filter_text(cx);
        let visible: Vec<usize> = summary
            .table_details
            .iter()
            .enumerate()
            .filter(|(_, table)| {
                format!("{}.{}", table.schema, table.name)
                    .to_lowercase()
                    .contains(&query)
            })
            .map(|(index, _)| index)
            .collect();
        if visible.is_empty() {
            let message = if summary.table_details.is_empty() {
                "No tables found."
            } else {
                "No matching tables."
            };
            return div()
                .flex_1()
                .text_size(px(12.))
                .text_color(cx.theme().muted_foreground)
                .child(Label::new(message).text_color(cx.theme().muted_foreground))
                .into_any_element();
        }
        let selected = self
            .active_tab()
            .query_schema
            .selected_table(cx)
            .map(|table| format!("{}.{}", table.schema, table.name));
        let expanded = self.sidebar.expanded_tables.clone();
        let sizes = Rc::new(
            visible
                .iter()
                .map(|&idx| {
                    let table = &summary.table_details[idx];
                    let key = format!("{}.{}", table.schema, table.name);
                    let extra = if expanded.contains(&key) {
                        table.columns.len() as f32 * COLUMN_ROW_HEIGHT + 4.
                    } else {
                        0.
                    };
                    size(px(0.), px(ROW_HEIGHT + extra))
                })
                .collect::<Vec<_>>(),
        );
        let rows = v_virtual_list(cx.entity(), "sidebar-tables", sizes, move |_, range, _, cx| {
            range
                .map(|row| {
                    let table = &summary.table_details[visible[row]];
                    let key = format!("{}.{}", table.schema, table.name);
                    let is_selected = selected.as_deref() == Some(key.as_str());
                    let is_expanded = expanded.contains(&key);
                    render_sidebar_table_entry(table, key, is_selected, is_expanded, cx)
                })
                .collect::<Vec<_>>()
        });
        div().flex_1().min_h(px(80.)).child(rows).into_any_element()
    }

    pub(super) fn select_sidebar_table(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(selector) = self.active_tab().query_schema.table_selector.clone() {
            let value = name.to_owned();
            selector.update(cx, |selector, cx| selector.set_selected_value(&value, window, cx));
            cx.notify();
        }
    }

    fn toggle_sidebar_table_expanded(&mut self, key: &str, cx: &mut Context<Self>) {
        if !self.sidebar.expanded_tables.remove(key) {
            self.sidebar.expanded_tables.insert(key.to_owned());
        }
        cx.notify();
    }

    fn insert_sidebar_column(&mut self, column_name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let escaped = column_name.replace('$', "\\$");
        self.insert_snippet_template(&escaped, window, cx);
    }
}

fn render_sidebar_table_entry(
    table: &UiTableSummary,
    key: String,
    is_selected: bool,
    is_expanded: bool,
    cx: &mut Context<QueryWorkbench>,
) -> AnyElement {
    let toggle_key = key.clone();
    let select_key = key.clone();
    let preview_schema = table.schema.clone();
    let preview_name = table.name.clone();
    let colors = cx.theme().colors;
    let chevron = if is_expanded {
        LucideIcon::ChevronDown
    } else {
        LucideIcon::ChevronRight
    };

    let header = div()
        .id(format!("sidebar-table-{key}"))
        .flex()
        .items_center()
        .gap_1()
        .h(px(ROW_HEIGHT))
        .w_full()
        .px_1p5()
        .rounded(px(6.))
        .text_size(px(12.))
        .cursor_pointer()
        .when(is_selected, |row| row.bg(colors.list_active))
        .hover(|row| row.bg(colors.secondary_hover))
        .on_click(cx.listener(move |this, _, window, cx| {
            this.select_sidebar_table(&select_key, window, cx);
        }))
        .child(
            div()
                .on_mouse_down(gpui_kit::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    Button::new(format!("toggle-table-cols-{key}"))
                        .ghost()
                        .xsmall()
                        .icon(chevron)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.toggle_sidebar_table_expanded(&toggle_key, cx);
                        })),
                ),
        )
        .child(
            Icon::new(LucideIcon::Table)
                .xsmall()
                .text_color(colors.muted_foreground),
        )
        .child(div().flex_1().min_w(px(0.)).truncate().child(table.name.clone()))
        .when_some(table.row_count, |row, count| {
            row.child(
                div()
                    .text_size(px(11.))
                    .font_family(cx.theme().mono_font_family.clone())
                    .text_color(colors.muted_foreground)
                    .child(count.to_string()),
            )
        })
        .when(is_selected, |row| {
            row.child(
                div()
                    .on_mouse_down(gpui_kit::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(
                        Button::new(format!("sidebar-preview-{key}"))
                            .ghost()
                            .xsmall()
                            .icon(LucideIcon::Eye)
                            .tooltip("View rows")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.open_table_preview(preview_schema.clone(), preview_name.clone(), window, cx);
                                cx.notify();
                            })),
                    ),
            )
        });

    let mut container = div().flex().flex_col().w_full().child(header);
    if is_expanded {
        let fk_cols: HashSet<&str> = table
            .foreign_keys
            .iter()
            .flat_map(|fk| fk.from_columns.iter().map(String::as_str))
            .collect();
        let cols =
            table
                .columns
                .iter()
                .enumerate()
                .fold(div().flex().flex_col().pl_5().pr_1().pb_1(), |list, (idx, col)| {
                    let is_fk = fk_cols.contains(col.name.as_str());
                    list.child(render_sidebar_column_row(&key, idx, col, is_fk, cx))
                });
        container = container.child(cols);
    }
    container.into_any_element()
}

fn render_sidebar_column_row(
    table_key: &str,
    index: usize,
    column: &UiSchemaColumn,
    is_fk: bool,
    cx: &mut Context<QueryWorkbench>,
) -> AnyElement {
    let col_name = column.name.clone();
    div()
        .id(format!("sidebar-col-{table_key}-{index}"))
        .flex()
        .items_center()
        .justify_between()
        .gap_1p5()
        .h(px(COLUMN_ROW_HEIGHT))
        .w_full()
        .px_1p5()
        .rounded(px(4.))
        .text_size(px(11.))
        .cursor_pointer()
        .hover(|row| row.bg(cx.theme().colors.secondary_hover))
        .on_click(cx.listener(move |this, _, window, cx| {
            this.insert_sidebar_column(&col_name, window, cx);
        }))
        .child(
            div()
                .flex()
                .items_center()
                .gap_1()
                .min_w(px(0.))
                .flex_1()
                .when(column.is_primary_key, |row| {
                    row.child(Tag::warning().outline().xsmall().child("PK"))
                })
                .when(is_fk, |row| row.child(Tag::info().outline().xsmall().child("FK")))
                .child(
                    div()
                        .truncate()
                        .text_color(cx.theme().foreground)
                        .child(column.name.clone()),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .flex_shrink_0()
                .gap_1()
                .child(
                    div()
                        .font_family(cx.theme().mono_font_family.clone())
                        .text_color(cx.theme().muted_foreground)
                        .child(column.data_type.clone()),
                )
                .when(column.nullable, |row| {
                    row.child(
                        div()
                            .text_size(px(10.))
                            .text_color(cx.theme().muted_foreground)
                            .child("?"),
                    )
                }),
        )
        .into_any_element()
}
