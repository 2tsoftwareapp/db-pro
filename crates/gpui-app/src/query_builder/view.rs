use super::catalog;
use super::inputs::InputField;
use super::QueryBuilderPanel;
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    label::Label,
    scroll::ScrollableElement as _,
    select::Select,
    ActiveTheme as _, Disableable as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{div, px, AnyElement, Context, IntoElement, ParentElement as _, Render, Styled as _, Window};

impl Render for QueryBuilderPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.ensure_loaded(cx);
        self.ensure_inputs(window, cx);
        catalog::ensure_selector(&self.catalog, &mut self.schema_selector, window, cx);
        div()
            .flex()
            .flex_col()
            .flex_1()
            .w_full()
            .h_full()
            .min_h(px(0.))
            .gap_3()
            .child(self.render_header(cx))
            .child(self.render_feedback(cx))
            .child(self.render_confirmation(cx))
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.))
                    .overflow_y_scrollbar()
                    .child(self.render_builder(cx)),
            )
    }
}

impl QueryBuilderPanel {
    fn render_header(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_3()
            .child(div().text_size(px(16.)).child(Label::new("Visual query builder")))
            .child(Label::new(self.connection.name.clone()).text_color(cx.theme().muted_foreground))
            .when(self.schema_request.is_some() && self.schema.is_some(), |header| {
                header.child(Label::new("Refreshing schema…").text_color(cx.theme().muted_foreground))
            })
            .child(
                Button::new("query-builder-refresh-schema")
                    .secondary()
                    .label(if self.schema_request.is_some() {
                        "Loading…"
                    } else {
                        "Refresh schema"
                    })
                    .disabled(self.schema_request.is_some() || self.supported_dialect().is_none())
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.schema_attempted = true;
                        this.request_schema(true);
                        cx.notify();
                    })),
            )
            .into_any_element()
    }

    fn render_feedback(&self, cx: &Context<Self>) -> AnyElement {
        let mut feedback = div().flex().flex_col().gap_1();
        if self.supported_dialect().is_none() {
            feedback = feedback.child(
                Label::new(format!(
                    "SQL generation supports PostgreSQL and SQLite. {} is not supported.",
                    self.connection.driver
                ))
                .text_color(cx.theme().warning),
            );
        } else if self.schema_request.is_some() && self.schema.is_none() {
            feedback = feedback.child(Label::new("Loading tables and views…").text_color(cx.theme().muted_foreground));
        }
        if let Some(error) = &self.schema_error {
            feedback = feedback.child(Label::new(error.clone()).text_color(cx.theme().danger));
        }
        if let Some(error) = &self.builder_error {
            feedback = feedback.child(Label::new(error.clone()).text_color(cx.theme().danger));
        }
        if let Some(notice) = &self.notice {
            feedback = feedback.child(Label::new(notice.clone()).text_color(cx.theme().muted_foreground));
        }
        feedback.into_any_element()
    }

    fn render_confirmation(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(pending) = &self.pending_change else {
            return div().into_any_element();
        };
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_3()
            .child(Label::new(pending.prompt(&self.connection.name)).text_color(cx.theme().warning))
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(
                        Button::new("query-builder-confirm-change")
                            .primary()
                            .label("Confirm")
                            .on_click(cx.listener(|this, _, _, cx| this.confirm_pending_change(cx))),
                    )
                    .child(
                        Button::new("query-builder-cancel-change")
                            .secondary()
                            .label("Keep draft")
                            .on_click(cx.listener(|this, _, _, cx| this.cancel_pending_change(cx))),
                    ),
            )
            .into_any_element()
    }

    fn render_builder(&self, cx: &mut Context<Self>) -> AnyElement {
        if self.supported_dialect().is_none() {
            return div().into_any_element();
        }
        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(self.render_source(cx))
            .child(self.render_joins(cx))
            .child(self.render_columns(cx))
            .child(self.render_filters(cx))
            .child(self.render_order_limit(cx))
            .child(self.render_preview(cx))
            .into_any_element()
    }

    fn render_source(&self, cx: &mut Context<Self>) -> AnyElement {
        let selected = catalog::selected_choice(&self.catalog, &self.schema_selector, cx);
        let editing_disabled = self.pending_change.is_some();
        let mut section = section("FROM source");
        if let Some(selector) = &self.schema_selector {
            section = section.child(
                Select::new(selector)
                    .placeholder("Select a table or view")
                    .accessibility_label("Query builder table or view"),
            );
        } else if self.schema.is_some() && self.catalog.is_empty() {
            section = section
                .child(Label::new("No visible tables or views were found.").text_color(cx.theme().muted_foreground));
        }
        section = section.child(
            Button::new("query-builder-add-from")
                .secondary()
                .label("Add as FROM")
                .disabled(editing_disabled || self.draft.table.is_some() || selected.is_none())
                .on_click(cx.listener(|this, _, _, cx| this.add_from(cx))),
        );
        if let Some(table) = &self.draft.table {
            section = section.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(Label::new(format!(
                        "{} AS {}",
                        qualify(&table.schema, &table.name),
                        table.alias
                    )))
                    .child(
                        Button::new("query-builder-remove-from")
                            .ghost()
                            .label("Remove")
                            .disabled(editing_disabled)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.request_remove_from();
                                cx.notify();
                            })),
                    ),
            );
        }
        section.into_any_element()
    }

    fn render_joins(&self, cx: &mut Context<Self>) -> AnyElement {
        let editing_disabled = self.pending_change.is_some();
        let selected = catalog::selected_choice(&self.catalog, &self.schema_selector, cx);
        let mut section = section("INNER JOIN");
        section = section.child(
            Label::new("Choose the join table above, then enter both alias.column references.")
                .text_color(cx.theme().muted_foreground),
        );
        section = section.child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(self.input(InputField::JoinLeft, 180.))
                .child(self.input(InputField::JoinRight, 180.))
                .child(
                    Button::new("query-builder-add-join")
                        .secondary()
                        .label("Add JOIN")
                        .disabled(editing_disabled || self.draft.table.is_none() || selected.is_none())
                        .on_click(cx.listener(|this, _, _, cx| this.add_join(cx))),
                )
                .child(
                    Button::new("query-builder-fk-join-hint")
                        .ghost()
                        .label("FK join hint")
                        .disabled(editing_disabled || self.draft.table.is_none())
                        .on_click(cx.listener(|this, _, _, cx| this.add_fk_join(cx))),
                ),
        );
        for (index, join) in self.draft.joins.iter().enumerate() {
            section = section.child(self.join_row(index, join, editing_disabled, cx));
        }
        section.into_any_element()
    }

    fn render_columns(&self, cx: &mut Context<Self>) -> AnyElement {
        let editing_disabled = self.pending_change.is_some();
        let mut section = section("Columns");
        section = section.child(
            Button::new("query-builder-toggle-star")
                .secondary()
                .label(if self.draft.select_star {
                    "SELECT *: on"
                } else {
                    "SELECT *: off"
                })
                .disabled(editing_disabled || self.draft.table.is_none())
                .on_click(cx.listener(|this, _, _, cx| this.toggle_select_star(cx))),
        );
        section = section.child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(self.input(InputField::Column, 170.))
                .child(self.input(InputField::ColumnAlias, 150.))
                .child(self.input(InputField::Aggregate, 180.))
                .child(
                    Button::new("query-builder-add-column")
                        .secondary()
                        .label("Add column")
                        .disabled(editing_disabled || self.draft.table.is_none())
                        .on_click(cx.listener(|this, _, _, cx| this.add_column(cx))),
                ),
        );
        for (index, column) in self.draft.columns.iter().enumerate() {
            section = section.child(self.column_row(index, column, editing_disabled, cx));
        }
        section.into_any_element()
    }
}

fn section(title: &str) -> gpui_kit::Div {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(div().text_size(px(14.)).child(Label::new(title)))
}

fn qualify(schema: &str, name: &str) -> String {
    if schema.is_empty() {
        name.to_owned()
    } else {
        format!("{schema}.{name}")
    }
}
