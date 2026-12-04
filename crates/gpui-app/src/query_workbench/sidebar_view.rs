//! Left-hand schema explorer: filter, virtualized table list and selected table details.

use gpui_kit::component::{
    button::{Button, ButtonVariants},
    input::{Input, InputEvent, InputState},
    label::Label,
    v_virtual_list, ActiveTheme as _, Disableable as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{
    div, px, size, AnyElement, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement as _,
    ParentElement as _, StatefulInteractiveElement as _, Styled as _, Subscription, Window,
};
use std::rc::Rc;

use super::sidebar_objects::ObjectKind;
use super::QueryWorkbench;

const ROW_HEIGHT: f32 = 28.;

#[derive(Default)]
pub(super) struct SchemaSidebar {
    pub(super) kind: ObjectKind,
    filter: Option<(Entity<InputState>, Subscription)>,
}

impl QueryWorkbench {
    pub(super) fn ensure_sidebar_filter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.sidebar.filter.is_some() {
            return;
        }
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Filter by name"));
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
            .child(self.render_schema_control(cx))
            .child(self.render_object_kinds(cx));
        if let Some((filter, _)) = &self.sidebar.filter {
            sidebar = sidebar.child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(div().flex_1().min_w(px(0.)).child(Input::new(filter)))
                    .child(self.render_schema_reload(cx)),
            );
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
        sidebar.child(self.render_schema_overview_action(cx)).into_any_element()
    }

    fn sidebar_filter_text(&self, cx: &Context<Self>) -> String {
        self.sidebar
            .filter
            .as_ref()
            .map(|(filter, _)| filter.read(cx).value().trim().to_lowercase())
            .unwrap_or_default()
    }

    fn render_schema_reload(&self, cx: &mut Context<Self>) -> AnyElement {
        let loading = self.active_tab().query_schema.request_id.is_some();
        Button::new("reload-schema")
            .ghost()
            .label(if loading { "Loading…" } else { "Reload" })
            .disabled(loading)
            .on_click(cx.listener(|this, _, _, cx| {
                let bridge = this.bridge.clone();
                let connection = this.connection.clone();
                this.active_tab_mut().query_schema.reload(&bridge, &connection);
                cx.notify();
            }))
            .into_any_element()
    }

    fn render_table_list(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(summary) = self.active_tab().query_schema.summary.clone() else {
            return div().flex_1().into_any_element();
        };
        let query = self.sidebar_filter_text(cx);
        let visible = summary
            .table_details
            .iter()
            .enumerate()
            .filter(|(_, table)| {
                format!("{}.{}", table.schema, table.name)
                    .to_lowercase()
                    .contains(&query)
            })
            .map(|(index, _)| index)
            .collect::<Vec<_>>();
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
        let sizes = Rc::new(vec![size(px(0.), px(ROW_HEIGHT)); visible.len()]);
        let rows = v_virtual_list(cx.entity(), "sidebar-tables", sizes, move |_, range, _, cx| {
            range
                .map(|row| {
                    let table = &summary.table_details[visible[row]];
                    let name = format!("{}.{}", table.schema, table.name);
                    let is_selected = selected.as_deref() == Some(name.as_str());
                    let target = name.clone();
                    let colors = cx.theme().colors;
                    div()
                        .id(format!("sidebar-table-{name}"))
                        .flex()
                        .items_center()
                        .h(px(ROW_HEIGHT))
                        .w_full()
                        .px_2()
                        .rounded(px(6.))
                        .text_size(px(13.))
                        .cursor_pointer()
                        .when(is_selected, |row| row.bg(colors.secondary))
                        .hover(|row| row.bg(colors.secondary_hover))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.select_sidebar_table(&target, window, cx);
                        }))
                        .child(div().truncate().child(Label::new(name)))
                })
                .collect::<Vec<_>>()
        });
        div().flex_1().min_h(px(80.)).child(rows).into_any_element()
    }

    fn select_sidebar_table(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(selector) = self.active_tab().query_schema.table_selector.clone() {
            let value = name.to_owned();
            selector.update(cx, |selector, cx| selector.set_selected_value(&value, window, cx));
            cx.notify();
        }
    }
}
