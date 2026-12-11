//! Pinned tables section and Locate Active Tab helper for the schema explorer sidebar.

use std::collections::HashSet;

use db_pro_protocol::UiSchemaSummary;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    ActiveTheme as _, Icon, Sizable as _, StyledExt as _,
};
use gpui_kit::{
    div, px, AnyElement, Context, InteractiveElement as _, IntoElement as _, ParentElement as _, ScrollStrategy,
    StatefulInteractiveElement as _, Styled as _, Window,
};

use super::sidebar_model::{locate_table_in_sql, toggle_pinned_table, SidebarCursor, SidebarRow};
use super::sidebar_objects::ObjectKind;
use super::sidebar_rows::spaced_uppercase;
use super::{QueryWorkbench, WorkbenchEvent};
use crate::app::notifications::FeedbackLevel;
use crate::app::theme::{object_kind_color, ObjectKindToken};
use crate::app::tokens;

const PIN_ROW_HEIGHT: f32 = 24.;

impl QueryWorkbench {
    pub(super) fn is_sidebar_table_pinned(&self, table_id: &str) -> bool {
        self.sidebar.pinned_tables.iter().any(|id| id == table_id)
    }

    pub(super) fn toggle_sidebar_pin(&mut self, table_id: &str, cx: &mut Context<Self>) {
        let pinned = toggle_pinned_table(&mut self.sidebar.pinned_tables, table_id);
        cx.emit(WorkbenchEvent::SavePinnedTables {
            connection_id: self.connection.id.clone(),
            tables: self.sidebar.pinned_tables.clone(),
        });
        let title = if pinned { "Pinned table" } else { "Unpinned table" };
        self.push_toast(FeedbackLevel::Info, title, table_id.to_owned());
        cx.notify();
    }

    pub(super) fn render_pinned_tables(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let summary = self.active_tab().query_schema.summary.as_deref()?;
        let available: Vec<(String, String, String)> = self
            .sidebar
            .pinned_tables
            .iter()
            .filter_map(|id| {
                summary.table_details.iter().find_map(|table| {
                    let key = format!("{}.{}", table.schema, table.name);
                    (key == *id).then(|| (key, table.schema.clone(), table.name.clone()))
                })
            })
            .collect();
        if available.is_empty() {
            return None;
        }
        let multi_schema = summary
            .table_details
            .iter()
            .map(|t| t.schema.as_str())
            .collect::<HashSet<_>>()
            .len()
            > 1;
        let collapsed = self.sidebar.pinned_collapsed;
        let mut section = div()
            .flex()
            .flex_col()
            .gap_0p5()
            .mx_1()
            .px_1()
            .py_1()
            .rounded(tokens::radius_sm())
            .bg(cx.theme().secondary.opacity(0.32))
            .child(self.render_pinned_header(collapsed, available.len(), cx));
        if !collapsed {
            for (key, schema, name) in available {
                section = section.child(self.render_pinned_row(key, schema, name, multi_schema, cx));
            }
        }
        Some(section.into_any_element())
    }

    fn render_pinned_header(&self, collapsed: bool, count: usize, cx: &mut Context<Self>) -> AnyElement {
        div()
            .id("sidebar-pinned-header")
            .flex()
            .items_center()
            .justify_between()
            .px_1p5()
            .py_0p5()
            .rounded(tokens::radius_xs())
            .text_size(tokens::text_caption())
            .font_semibold()
            .text_color(cx.theme().muted_foreground)
            .cursor_pointer()
            .hover(|row| row.bg(cx.theme().secondary_hover))
            .on_click(cx.listener(|this, _, _, cx| {
                this.sidebar.pinned_collapsed = !this.sidebar.pinned_collapsed;
                cx.notify();
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(
                        Icon::new(if collapsed {
                            LucideIcon::ChevronRight
                        } else {
                            LucideIcon::ChevronDown
                        })
                        .xsmall(),
                    )
                    .child(Icon::new(LucideIcon::Pin).xsmall())
                    .child(spaced_uppercase("Pinned")),
            )
            .child(count.to_string())
            .into_any_element()
    }

    fn render_pinned_row(
        &self,
        key: String,
        schema: String,
        name: String,
        multi_schema: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let open_schema = schema.clone();
        let open_name = name.clone();
        let unpin_key = key.clone();
        let display = if multi_schema && !schema.is_empty() {
            format!("{schema}.{name}")
        } else {
            name
        };
        div()
            .id(format!("sidebar-pinned-{key}"))
            .flex()
            .items_center()
            .h(px(PIN_ROW_HEIGHT))
            .px_1p5()
            .gap_1()
            .rounded(tokens::radius_sm())
            .text_size(tokens::text_caption())
            .cursor_pointer()
            .hover(|row| row.bg(cx.theme().secondary_hover))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.open_table_preview(open_schema.clone(), open_name.clone(), window, cx);
            }))
            .child(
                Icon::new(LucideIcon::Table)
                    .size(super::sidebar_rows::OBJECT_ICON_SIZE)
                    .text_color(object_kind_color(ObjectKindToken::Table, cx.theme())),
            )
            .child(div().flex_1().min_w(px(0.)).truncate().child(display))
            .child(
                Button::new(format!("sidebar-unpin-{key}"))
                    .ghost()
                    .xsmall()
                    .icon(LucideIcon::X)
                    .tooltip("Unpin table")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.toggle_sidebar_pin(&unpin_key, cx);
                    })),
            )
            .into_any_element()
    }

    /// Locates the active Table Preview (or table under the SQL editor caret) in the sidebar tree,
    /// expands its schema group, selects it, and scrolls it into view.
    pub(super) fn locate_active_table_in_sidebar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(summary) = self.active_tab().query_schema.summary.clone() else {
            return;
        };
        let target_id = self.resolve_active_table_id(&summary, cx);
        let Some(table_id) = target_id else {
            self.push_toast(
                FeedbackLevel::Info,
                "Locate table",
                "No active table found in the current tab or SQL editor.",
            );
            cx.notify();
            return;
        };
        self.locate_table_by_id(&table_id, window, cx);
    }

    /// Expands the schema containing `table_id`, clears the filter if hidden, selects it, and
    /// scrolls it into view.
    pub(super) fn locate_table_by_id(&mut self, table_id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(summary) = self.active_tab().query_schema.summary.clone() else {
            return;
        };
        let schema_name = table_id.split('.').next().unwrap_or("").to_owned();
        self.sidebar.expanded_groups.insert(ObjectKind::Tables);
        let mut expanded = self.sidebar_expanded_schemas(&summary, cx);
        if !schema_name.is_empty() {
            expanded.insert(schema_name);
        }
        self.sidebar.expanded_schemas = Some(expanded);
        self.clear_sidebar_filter_if_hidden(&summary, table_id, window, cx);
        let rows = self.sidebar_rows(&summary, cx);
        if let Some(index) = rows
            .iter()
            .position(|row| matches!(row, SidebarRow::Table { id, .. } if id == table_id))
        {
            self.place_sidebar_cursor(SidebarCursor::Table(table_id.to_owned()), window, cx);
            self.select_sidebar_table(table_id, window, cx);
            self.sidebar.table_scroll.scroll_to_item(index, ScrollStrategy::Center);
        }
        cx.notify();
    }

    fn resolve_active_table_id(&self, summary: &UiSchemaSummary, cx: &Context<Self>) -> Option<String> {
        if let Some(preview) = &self.table_preview {
            return Some(format!("{}.{}", preview.schema, preview.table));
        }
        if let Some((schema, name)) = &self.schema_diagram_focus {
            return Some(format!("{schema}.{name}"));
        }
        let editor = self.active_tab().editor.read(cx);
        let sql = editor.value();
        let offset = editor.cursor();
        locate_table_in_sql(&sql, offset, &summary.table_details)
    }

    fn clear_sidebar_filter_if_hidden(
        &mut self,
        summary: &UiSchemaSummary,
        table_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let rows = self.sidebar_rows(summary, cx);
        let visible = rows
            .iter()
            .any(|row| matches!(row, SidebarRow::Table { id, .. } if id == table_id));
        if !visible {
            if let Some(filter) = self.sidebar.filter.as_ref().map(|(input, _)| input.clone()) {
                filter.update(cx, |input, cx| input.set_value(String::new(), window, cx));
            }
        }
    }
}
