use super::QueryBuilderPanel;
use super::inputs::InputField;
use super::model::{BuilderColumn, BuilderJoin, BuilderPredicate};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _,
    button::{Button, ButtonVariants},
    input::Input,
    label::Label,
    scroll::ScrollableElement as _,
};
use gpui_kit::{AnyElement, Context, IntoElement, ParentElement as _, Styled as _, div, px};

impl QueryBuilderPanel {
    pub(super) fn render_filters(&self, cx: &mut Context<Self>) -> AnyElement {
        let editing_disabled = self.pending_change.is_some();
        let mut section = div().flex().flex_col().gap_2().child(section_header("WHERE filters"));
        section = section.child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(self.input(InputField::FilterLeft, 170.))
                .child(self.input(InputField::FilterOperator, 120.))
                .child(self.input(InputField::FilterValue, 190.))
                .child(
                    Button::new("query-builder-add-filter")
                        .secondary()
                        .label("Add filter")
                        .disabled(editing_disabled || self.draft.table.is_none())
                        .on_click(cx.listener(|this, _, _, cx| this.add_filter(cx))),
                ),
        );
        for (index, filter) in self.draft.predicates.iter().enumerate() {
            section = section.child(self.filter_row(index, filter, editing_disabled, cx));
        }
        section.into_any_element()
    }

    pub(super) fn render_order_limit(&self, cx: &mut Context<Self>) -> AnyElement {
        let editing_disabled = self.pending_change.is_some();
        let mut section = div()
            .flex()
            .flex_col()
            .gap_2()
            .child(section_header("Order and page size"));
        section = section
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(self.input(InputField::OrderBy, 180.))
                    .child(
                        Button::new("query-builder-add-order-asc")
                            .secondary()
                            .label("Add ASC")
                            .disabled(editing_disabled || self.draft.table.is_none())
                            .on_click(cx.listener(|this, _, _, cx| this.add_order(false, cx))),
                    )
                    .child(
                        Button::new("query-builder-add-order-desc")
                            .ghost()
                            .label("Add DESC")
                            .disabled(editing_disabled || self.draft.table.is_none())
                            .on_click(cx.listener(|this, _, _, cx| this.add_order(true, cx))),
                    )
                    .child(Label::new("LIMIT"))
                    .child(self.input(InputField::Limit, 100.))
                    .child(Label::new("OFFSET"))
                    .child(self.input(InputField::Offset, 100.))
                    .child(
                        Button::new("query-builder-apply-limit")
                            .ghost()
                            .label("Apply LIMIT/OFFSET")
                            .disabled(editing_disabled || self.draft.table.is_none())
                            .on_click(cx.listener(|this, _, _, cx| this.apply_limit_offset(cx))),
                    ),
            )
            .children(self.draft.order_by.iter().enumerate().map(|(index, item)| {
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(Label::new(format!(
                        "{}.{} {}",
                        item.alias,
                        item.column,
                        if item.descending { "DESC" } else { "ASC" }
                    )))
                    .child(
                        Button::new(format!("query-builder-remove-order-{index}"))
                            .ghost()
                            .label("Remove")
                            .disabled(editing_disabled)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.request_remove_order(index);
                                cx.notify();
                            })),
                    )
            }));
        section.into_any_element()
    }

    pub(super) fn render_preview(&self, cx: &mut Context<Self>) -> AnyElement {
        let editing_disabled = self.pending_change.is_some();
        let mut section = div().flex().flex_col().gap_2().child(section_header("Generated SQL"));
        section = section.child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(
                    Button::new("query-builder-use-sql")
                        .primary()
                        .label("Use generated SQL")
                        .disabled(editing_disabled || self.sql_preview.is_empty())
                        .on_click(cx.listener(|this, _, _, cx| this.use_generated_sql(cx))),
                )
                .child(
                    Button::new("query-builder-clear-draft")
                        .ghost()
                        .label("Clear draft")
                        .disabled(editing_disabled || self.draft.is_empty())
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.request_clear_draft();
                            cx.notify();
                        })),
                )
                .child(
                    Label::new("Generated only; this panel never runs SQL.").text_color(cx.theme().muted_foreground),
                ),
        );
        section = section.child(
            div()
                .max_h(px(170.))
                .overflow_y_scrollbar()
                .child(if self.sql_preview.is_empty() {
                    Label::new("Add a FROM source to build a SELECT query.").text_color(cx.theme().muted_foreground)
                } else {
                    Label::new(self.sql_preview.clone())
                }),
        );
        section.into_any_element()
    }

    pub(super) fn join_row(
        &self,
        index: usize,
        join: &BuilderJoin,
        disabled: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .flex()
            .items_center()
            .gap_2()
            .child(Label::new(format!(
                "INNER JOIN {} AS {} ON {}.{} = {}.{}",
                qualify(&join.table.schema, &join.table.name),
                join.table.alias,
                join.left_alias,
                join.left_column,
                join.right_alias,
                join.right_column
            )))
            .child(
                Button::new(format!("query-builder-remove-join-{index}"))
                    .ghost()
                    .label("Remove")
                    .disabled(disabled)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.request_remove_join(index);
                        cx.notify();
                    })),
            )
            .into_any_element()
    }

    pub(super) fn column_row(
        &self,
        index: usize,
        column: &BuilderColumn,
        disabled: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let expression = match (&column.aggregate, &column.alias) {
            (Some(aggregate), Some(alias)) => {
                format!("{aggregate}({}.{}) AS {alias}", column.table_alias, column.column)
            }
            (Some(aggregate), None) => format!("{aggregate}({}.{})", column.table_alias, column.column),
            (None, Some(alias)) => format!("{}.{} AS {alias}", column.table_alias, column.column),
            (None, None) => format!("{}.{}", column.table_alias, column.column),
        };
        div()
            .flex()
            .items_center()
            .gap_2()
            .child(Label::new(expression))
            .child(
                Button::new(format!("query-builder-remove-column-{index}"))
                    .ghost()
                    .label("Remove")
                    .disabled(disabled)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.request_remove_column(index);
                        cx.notify();
                    })),
            )
            .into_any_element()
    }

    fn filter_row(
        &self,
        index: usize,
        filter: &BuilderPredicate,
        disabled: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let value = if filter.is_null_check {
            String::new()
        } else {
            format!(" {}", filter.value)
        };
        div()
            .flex()
            .items_center()
            .gap_2()
            .child(Label::new(format!(
                "{}.{} {}{}",
                filter.left_alias, filter.left_column, filter.op, value
            )))
            .child(
                Button::new(format!("query-builder-remove-filter-{index}"))
                    .ghost()
                    .label("Remove")
                    .disabled(disabled)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.request_remove_filter(index);
                        cx.notify();
                    })),
            )
            .into_any_element()
    }

    pub(super) fn input(&self, field: InputField, width: f32) -> AnyElement {
        match self.inputs.entity(field) {
            Some(state) => div().w(px(width)).child(Input::new(&state)).into_any_element(),
            None => div().into_any_element(),
        }
    }
}

fn section_header(title: &str) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(div().text_size(px(14.)).child(Label::new(title)))
        .into_any_element()
}

fn qualify(schema: &str, name: &str) -> String {
    if schema.is_empty() {
        name.to_owned()
    } else {
        format!("{schema}.{name}")
    }
}
