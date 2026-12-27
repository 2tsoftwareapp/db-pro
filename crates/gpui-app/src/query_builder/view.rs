use crate::app::tokens;
use crate::ui::scoped;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    alert::Alert,
    button::{Button, ButtonVariants},
    checkbox::Checkbox,
    empty::{Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyMediaVariant, EmptyTitle},
    group_box::{GroupBox, GroupBoxVariants as _},
    label::Label,
    scroll::ScrollableElement as _,
    select::Select,
    spinner::Spinner,
    tag::Tag,
    ActiveTheme as _, Disableable as _, Icon, Sizable as _, StyledExt as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::InteractiveElement as _;
use gpui_kit::SharedString;
use gpui_kit::{div, px, AnyElement, Context, IntoElement, ParentElement as _, Render, Styled as _, Window};

use super::catalog;
use super::inputs::InputField;
use super::QueryBuilderPanel;

impl Render for QueryBuilderPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.ensure_loaded(cx);
        self.ensure_inputs(window, cx);
        self.ensure_review_inputs(window, cx);
        catalog::ensure_selector(&self.catalog, &mut self.schema_selector, window, cx);
        div()
            .flex()
            .flex_col()
            .flex_1()
            .w_full()
            .h_full()
            .min_w(px(0.))
            .min_h(px(0.))
            .p_3()
            .gap_3()
            .child(self.render_header(cx))
            .child(self.render_feedback(cx))
            .child(self.render_confirmation(cx))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .min_h(px(0.))
                    .overflow_y_scrollbar()
                    .child(self.render_builder(cx)),
            )
    }
}

impl QueryBuilderPanel {
    fn render_header_title(&self, cx: &Context<Self>) -> AnyElement {
        let dialect = self.supported_dialect().map(|d| format!("{d:?}"));
        let subtitle = format!("{} · {}", self.connection.name, self.connection.driver);
        let mut title_row = div().flex().items_center().gap_2().child(
            div()
                .text_size(tokens::text_panel_title())
                .font_semibold()
                .child(Label::new("Visual query builder")),
        );
        if let Some(tag) = dialect {
            title_row = title_row.child(Tag::info().outline().xsmall().child(tag));
        }
        div()
            .flex()
            .flex_col()
            .gap_0p5()
            .min_w(px(0.))
            .child(title_row)
            .child(
                div()
                    .text_size(tokens::text_caption())
                    .text_color(cx.theme().muted_foreground)
                    .child(Label::new(subtitle).text_color(cx.theme().muted_foreground)),
            )
            .into_any_element()
    }

    fn render_header(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_3()
            .pb_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(self.render_header_title(cx))
            .child(self.render_header_actions(cx))
            .into_any_element()
    }

    fn render_header_actions(&self, cx: &mut Context<Self>) -> AnyElement {
        let loading = self.schema_request.is_some();
        div()
            .flex()
            .items_center()
            .gap_2()
            .when(loading && self.schema.is_some(), |actions| {
                actions
                    .child(Spinner::new().xsmall().color(cx.theme().primary))
                    .child(Label::new("Refreshing…").text_color(cx.theme().muted_foreground))
            })
            .child(
                Button::new("query-builder-refresh-schema")
                    .secondary()
                    .small()
                    .icon(LucideIcon::RefreshCw)
                    .label(if loading { "Loading…" } else { "Refresh schema" })
                    .disabled(loading || self.supported_dialect().is_none())
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.schema_attempted = true;
                        this.request_schema(true);
                        cx.notify();
                    })),
            )
            .into_any_element()
    }

    fn render_feedback(&self, cx: &Context<Self>) -> AnyElement {
        let mut feedback = div().flex().flex_col().gap_1p5();
        if self.supported_dialect().is_none() {
            let msg = format!(
                "SQL generation supports PostgreSQL and SQLite. {} is not supported.",
                self.connection.driver
            );
            feedback = feedback.child(Alert::warning("qb-unsupported", msg).small());
        } else if self.schema_request.is_some() && self.schema.is_none() {
            feedback = feedback.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(Spinner::new().xsmall().color(cx.theme().primary))
                    .child(Label::new("Loading tables and views…").text_color(cx.theme().muted_foreground)),
            );
        }
        if let Some(error) = &self.schema_error {
            feedback = feedback.child(Alert::error("qb-schema-error", error.clone()).small());
        }
        if let Some(error) = &self.builder_error {
            feedback = feedback.child(Alert::error("qb-builder-error", error.clone()).small());
        }
        if let Some(notice) = &self.notice {
            feedback = feedback.child(
                div()
                    .text_size(tokens::text_caption())
                    .child(Label::new(notice.clone()).text_color(cx.theme().muted_foreground)),
            );
        }
        feedback.into_any_element()
    }

    fn render_confirmation(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(pending) = &self.pending_change else {
            return div().into_any_element();
        };
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_3()
            .p_3()
            .rounded(cx.theme().radius_lg)
            .border_1()
            .border_color(cx.theme().warning)
            .bg(cx.theme().colors.table)
            .child(Label::new(pending.prompt(&self.connection.name)).text_color(cx.theme().warning))
            .child(
                div()
                    .flex()
                    .items_center()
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
            return Empty::new()
                .min_h(px(180.))
                .header(
                    EmptyHeader::new()
                        .media(
                            EmptyMedia::new().with_variant(EmptyMediaVariant::Icon).child(
                                Icon::new(LucideIcon::Blocks)
                                    .size(px(20.))
                                    .text_color(cx.theme().muted_foreground),
                            ),
                        )
                        .title(EmptyTitle::new().child(Label::new("Builder unavailable for this provider")))
                        .description(EmptyDescription::new().child(Label::new(
                            "Switch to a PostgreSQL or SQLite connection to compose queries visually.",
                        ))),
                )
                .into_any_element();
        }
        div()
            .flex()
            .flex_col()
            .gap_3()
            .pr_2()
            .child(self.render_source(cx))
            .child(self.render_joins(cx))
            .child(self.render_columns(cx))
            .child(self.render_filters(cx))
            .child(self.render_order_limit(cx))
            .child(self.render_preview(cx))
            .child(self.render_review(cx))
            .into_any_element()
    }

    fn render_source(&self, cx: &mut Context<Self>) -> AnyElement {
        let selected = catalog::selected_choice(&self.catalog, &self.schema_selector, cx);
        let editing_disabled = self.pending_change.is_some();
        let mut group = GroupBox::new().outline().title("FROM source");
        let mut picker_row = div().flex().flex_wrap().items_center().gap_2();
        if let Some(selector) = &self.schema_selector {
            picker_row = picker_row.child(
                div().w(px(280.)).child(
                    Select::new(selector)
                        .placeholder("Select a table or view")
                        .accessibility_label("Query builder table or view"),
                ),
            );
        } else if self.schema.is_some() && self.catalog.is_empty() {
            group = group
                .child(Label::new("No visible tables or views were found.").text_color(cx.theme().muted_foreground));
        }
        picker_row = picker_row.child(
            Button::new("query-builder-add-from")
                .secondary()
                .label("Add as FROM")
                .disabled(editing_disabled || self.draft.table.is_some() || selected.is_none())
                .on_click(cx.listener(|this, _, _, cx| this.add_from(cx))),
        );
        group = group.child(picker_row);
        if let Some(table) = &self.draft.table {
            group = group.child(self.render_selected_from(table, editing_disabled, cx));
        }
        group.into_any_element()
    }

    fn render_selected_from(
        &self,
        table: &super::model::BuilderTable,
        editing_disabled: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_2()
            .px_2p5()
            .py_1p5()
            .rounded(cx.theme().radius)
            .bg(cx.theme().secondary)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(Tag::info().outline().xsmall().child("FROM"))
                    .child(Label::new(format!(
                        "{} AS {}",
                        qualify(&table.schema, &table.name),
                        table.alias
                    ))),
            )
            .child(
                Button::new("query-builder-remove-from")
                    .ghost()
                    .small()
                    .label("Remove")
                    .disabled(editing_disabled)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.request_remove_from();
                        cx.notify();
                    })),
            )
            .into_any_element()
    }

    fn render_joins(&self, cx: &mut Context<Self>) -> AnyElement {
        let editing_disabled = self.pending_change.is_some();
        let selected = catalog::selected_choice(&self.catalog, &self.schema_selector, cx);
        let mut group = GroupBox::new().outline().title("INNER JOIN").child(
            div().text_size(tokens::text_caption()).child(
                Label::new("Choose the join table above, then enter both alias.column references.")
                    .text_color(cx.theme().muted_foreground),
            ),
        );
        group = group.child(
            div()
                .flex()
                .flex_wrap()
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
                        .small()
                        .label("FK join hint")
                        .disabled(editing_disabled || self.draft.table.is_none())
                        .on_click(cx.listener(|this, _, _, cx| this.add_fk_join(cx))),
                ),
        );
        for (index, join) in self.draft.joins.iter().enumerate() {
            group = group.child(scoped(
                ("qb-join", index),
                self.join_row(index, join, editing_disabled, cx),
            ));
        }
        group.into_any_element()
    }

    fn render_columns(&self, cx: &mut Context<Self>) -> AnyElement {
        let editing_disabled = self.pending_change.is_some();
        let mut group = GroupBox::new().outline().title("Columns");
        group = group.child(self.render_column_tick_cards(editing_disabled, cx));
        group = group.child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(
                    Button::new("query-builder-toggle-star")
                        .secondary()
                        .small()
                        .label(if self.draft.select_star {
                            "SELECT *: on"
                        } else {
                            "SELECT *: off"
                        })
                        .disabled(editing_disabled || self.draft.table.is_none())
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_select_star(cx))),
                )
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
            group = group.child(scoped(
                ("qb-column", index),
                self.column_row(index, column, editing_disabled, cx),
            ));
        }
        group.into_any_element()
    }

    /// One card per table in the draft (FROM, then each JOIN), each listing
    /// its known columns as ticks that add or remove a plain `alias.column`
    /// selection — the Stitch "tick columns on the table card" control.
    fn render_column_tick_cards(&self, editing_disabled: bool, cx: &mut Context<Self>) -> AnyElement {
        let Some(schema) = &self.schema else {
            return div().into_any_element();
        };
        let mut tables = Vec::new();
        if let Some(table) = &self.draft.table {
            tables.push(table.clone());
        }
        tables.extend(self.draft.joins.iter().map(|join| join.table.clone()));
        if tables.is_empty() {
            return div().into_any_element();
        }
        let mut row = div().flex().flex_wrap().items_start().gap_2();
        for table in &tables {
            row = row.child(self.column_tick_card(table, schema, editing_disabled, cx));
        }
        row.into_any_element()
    }

    fn column_tick_card(
        &self,
        table: &super::model::BuilderTable,
        schema: &db_pro_protocol::UiSchemaSummary,
        editing_disabled: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let columns = catalog::columns_for(schema, &table.schema, &table.name);
        let mut card = div()
            .id(SharedString::from(format!("qb-tick-card-{}", table.alias)))
            .flex()
            .flex_col()
            .gap_1()
            .min_w(px(220.))
            .p_2()
            .rounded(cx.theme().radius)
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().colors.table)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .child(Tag::info().outline().xsmall().child(format!("AS {}", table.alias)))
                    .child(Label::new(qualify(&table.schema, &table.name)).text_color(cx.theme().muted_foreground)),
            );
        if columns.is_empty() {
            card =
                card.child(Label::new("No column metadata for this relation.").text_color(cx.theme().muted_foreground));
            return card.into_any_element();
        }
        for column in columns {
            let alias = table.alias.clone();
            let name = column.name.clone();
            let ticked = self.draft.columns.iter().any(|selected| {
                selected.table_alias == table.alias
                    && selected.column == column.name
                    && selected.aggregate.is_none()
                    && selected.alias.is_none()
            });
            card = card.child(
                div()
                    .id(SharedString::from(column.name.clone()))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        Checkbox::new(format!("query-builder-tick-{}-{}", table.alias, column.name))
                            .label(format!("{}.{}", table.alias, column.name))
                            .checked(ticked)
                            .disabled(editing_disabled)
                            .on_change(cx.listener(move |this, _value, _, cx| {
                                this.toggle_column_tick(alias.clone(), name.clone(), cx);
                            })),
                    )
                    .child(
                        div()
                            .text_size(tokens::text_caption())
                            .text_color(cx.theme().muted_foreground)
                            .child(Label::new(column.data_type.clone())),
                    ),
            );
        }
        card.into_any_element()
    }
}

fn qualify(schema: &str, name: &str) -> String {
    if schema.is_empty() {
        name.to_owned()
    } else {
        format!("{schema}.{name}")
    }
}
