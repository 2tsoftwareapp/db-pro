use crate::app::tokens;
use crate::ui::scoped;
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    group_box::{GroupBox, GroupBoxVariants as _},
    input::Input,
    label::Label,
    scroll::ScrollableElement as _,
    tag::Tag,
    ActiveTheme as _, Disableable as _, Sizable as _,
};
use gpui_kit::{div, px, AnyElement, Context, IntoElement, ParentElement as _, Styled as _};

use super::inputs::InputField;
use super::model::{BuilderColumn, BuilderJoin, BuilderOrder, BuilderPredicate};
use super::QueryBuilderPanel;

impl QueryBuilderPanel {
    pub(super) fn render_filters(&self, cx: &mut Context<Self>) -> AnyElement {
        let editing_disabled = self.pending_change.is_some();
        let mut group = GroupBox::new().outline().title("WHERE group");
        group = group.child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    div().text_size(tokens::text_caption()).child(
                        Label::new("Values below bind as typed placeholders at run time; nothing is inlined.")
                            .text_color(cx.theme().muted_foreground),
                    ),
                )
                .child(
                    Button::new("query-builder-toggle-combinator")
                        .secondary()
                        .small()
                        .label(self.draft.predicate_combinator.label())
                        .disabled(editing_disabled || self.draft.predicates.len() < 2)
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_predicate_combinator(cx))),
                ),
        );
        group = group.child(
            div()
                .flex()
                .flex_wrap()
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
            group = group.child(scoped(
                ("qb-filter", index),
                self.filter_row(index, filter, editing_disabled, cx),
            ));
        }
        group.into_any_element()
    }

    pub(super) fn render_order_limit(&self, cx: &mut Context<Self>) -> AnyElement {
        let editing_disabled = self.pending_change.is_some();
        let mut group = GroupBox::new()
            .outline()
            .title("Order and page size")
            .child(self.render_order_controls(editing_disabled, cx))
            .child(self.render_limit_controls(editing_disabled, cx));
        for (index, item) in self.draft.order_by.iter().enumerate() {
            group = group.child(scoped(
                ("qb-order", index),
                self.order_row((index, editing_disabled), item, cx),
            ));
        }
        group.into_any_element()
    }

    fn render_order_controls(&self, editing_disabled: bool, cx: &mut Context<Self>) -> AnyElement {
        let table_missing = self.draft.table.is_none();
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(self.input(InputField::OrderBy, 180.))
            .child(
                Button::new("query-builder-add-order-asc")
                    .secondary()
                    .label("Add ASC")
                    .disabled(editing_disabled || table_missing)
                    .on_click(cx.listener(|this, _, _, cx| this.add_order(false, cx))),
            )
            .child(
                Button::new("query-builder-add-order-desc")
                    .ghost()
                    .label("Add DESC")
                    .disabled(editing_disabled || table_missing)
                    .on_click(cx.listener(|this, _, _, cx| this.add_order(true, cx))),
            )
            .into_any_element()
    }

    fn render_limit_controls(&self, editing_disabled: bool, cx: &mut Context<Self>) -> AnyElement {
        let table_missing = self.draft.table.is_none();
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(Label::new("LIMIT").text_color(cx.theme().muted_foreground))
            .child(self.input(InputField::Limit, 100.))
            .child(Label::new("OFFSET").text_color(cx.theme().muted_foreground))
            .child(self.input(InputField::Offset, 100.))
            .child(
                Button::new("query-builder-apply-limit")
                    .ghost()
                    .label("Apply LIMIT/OFFSET")
                    .disabled(editing_disabled || table_missing)
                    .on_click(cx.listener(|this, _, _, cx| this.apply_limit_offset(cx))),
            )
            .into_any_element()
    }

    fn order_row(&self, key: (usize, bool), item: &BuilderOrder, cx: &mut Context<Self>) -> AnyElement {
        let (index, disabled) = key;
        let text = format!(
            "{}.{} {}",
            item.alias,
            item.column,
            if item.descending { "DESC" } else { "ASC" }
        );
        clause_row(
            "ORDER",
            text,
            Button::new(format!("query-builder-remove-order-{index}"))
                .ghost()
                .small()
                .label("Remove")
                .disabled(disabled)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.request_remove_order(index);
                    cx.notify();
                })),
            cx,
        )
    }

    pub(super) fn render_preview(&self, cx: &mut Context<Self>) -> AnyElement {
        GroupBox::new()
            .outline()
            .title("Generated SQL")
            .child(self.render_preview_actions(cx))
            .child(self.render_preview_sql_box(cx))
            .into_any_element()
    }

    fn render_preview_actions(&self, cx: &mut Context<Self>) -> AnyElement {
        let editing_disabled = self.pending_change.is_some();
        div()
            .flex()
            .flex_wrap()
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
                Button::new("query-builder-open-review")
                    .secondary()
                    .label("Review & run once")
                    .disabled(editing_disabled || self.sql_preview.is_empty())
                    .on_click(cx.listener(|this, _, _, cx| this.open_review(cx))),
            )
            .child(
                Button::new("query-builder-clear-draft")
                    .ghost()
                    .small()
                    .label("Clear draft")
                    .disabled(editing_disabled || self.draft.is_empty())
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.request_clear_draft();
                        cx.notify();
                    })),
            )
            .child(div().text_size(tokens::text_caption()).child(
                Label::new("Generated only; this panel never runs SQL.").text_color(cx.theme().muted_foreground),
            ))
            .into_any_element()
    }

    fn render_preview_sql_box(&self, cx: &Context<Self>) -> AnyElement {
        div()
            .max_h(px(170.))
            .w_full()
            .p_2p5()
            .rounded(cx.theme().radius)
            .bg(cx.theme().secondary)
            .border_1()
            .border_color(cx.theme().border)
            .overflow_y_scrollbar()
            .font_family("monospace")
            .text_size(tokens::text_caption())
            .child(if self.sql_preview.is_empty() {
                Label::new("Add a FROM source to build a SELECT query.").text_color(cx.theme().muted_foreground)
            } else {
                Label::new(self.sql_preview.clone()).text_color(cx.theme().foreground)
            })
            .into_any_element()
    }

    pub(super) fn join_row(
        &self,
        index: usize,
        join: &BuilderJoin,
        disabled: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let text = format!(
            "{} AS {} ON {}.{} = {}.{}",
            qualify(&join.table.schema, &join.table.name),
            join.table.alias,
            join.left_alias,
            join.left_column,
            join.right_alias,
            join.right_column
        );
        clause_row(
            "INNER JOIN",
            text,
            Button::new(format!("query-builder-remove-join-{index}"))
                .ghost()
                .small()
                .label("Remove")
                .disabled(disabled)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.request_remove_join(index);
                    cx.notify();
                })),
            cx,
        )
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
        let last = self.draft.columns.len().saturating_sub(1);
        let actions = div()
            .flex()
            .items_center()
            .gap_1()
            .child(
                Button::new(format!("query-builder-move-column-up-{index}"))
                    .ghost()
                    .small()
                    .label("↑")
                    .disabled(disabled || index == 0)
                    .on_click(cx.listener(move |this, _, _, cx| this.move_column(index, -1, cx))),
            )
            .child(
                Button::new(format!("query-builder-move-column-down-{index}"))
                    .ghost()
                    .small()
                    .label("↓")
                    .disabled(disabled || index >= last)
                    .on_click(cx.listener(move |this, _, _, cx| this.move_column(index, 1, cx))),
            )
            .child(
                Button::new(format!("query-builder-remove-column-{index}"))
                    .ghost()
                    .small()
                    .label("Remove")
                    .disabled(disabled)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.request_remove_column(index);
                        cx.notify();
                    })),
            );
        clause_row("COL", expression, actions, cx)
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
        let text = format!("{}.{} {}{}", filter.left_alias, filter.left_column, filter.op, value);
        clause_row(
            "WHERE",
            text,
            Button::new(format!("query-builder-remove-filter-{index}"))
                .ghost()
                .small()
                .label("Remove")
                .disabled(disabled)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.request_remove_filter(index);
                    cx.notify();
                })),
            cx,
        )
    }

    pub(super) fn input(&self, field: InputField, width: f32) -> AnyElement {
        match self.inputs.entity(field) {
            Some(state) => div().w(px(width)).child(Input::new(&state)).into_any_element(),
            None => div().into_any_element(),
        }
    }
}

fn clause_row(
    tag: &'static str,
    text: String,
    actions: impl IntoElement,
    cx: &Context<QueryBuilderPanel>,
) -> AnyElement {
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap_2()
        .px_2p5()
        .py_1()
        .rounded(cx.theme().radius)
        .bg(cx.theme().secondary)
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .min_w(px(0.))
                .child(Tag::secondary().outline().xsmall().child(tag))
                .child(Label::new(text)),
        )
        .child(actions)
        .into_any_element()
}

fn qualify(schema: &str, name: &str) -> String {
    if schema.is_empty() {
        name.to_owned()
    } else {
        format!("{schema}.{name}")
    }
}
