use crate::app::tokens;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    alert::Alert,
    button::{Button, ButtonVariants},
    empty::{Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyMediaVariant, EmptyTitle},
    group_box::{GroupBox, GroupBoxVariants as _},
    label::Label,
    scroll::ScrollableElement as _,
    spinner::Spinner,
    tab::{Tab, TabBar},
    tag::Tag,
    ActiveTheme as _, Disableable as _, Icon, Sizable as _, StyledExt as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{div, px, AnyElement, Context, IntoElement, ParentElement as _, Render, Styled as _, Window};

use super::{DbObjectsPanel, DbObjectsSection};

impl Render for DbObjectsPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.supports_database_objects() {
            self.ensure_inputs(window, cx);
        }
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
            .child(self.render_section_tabs(cx))
            .child(self.render_feedback(cx))
            .child(self.render_confirmation(cx))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .min_h(px(0.))
                    .overflow_y_scrollbar()
                    .child(self.render_body(cx)),
            )
    }
}

impl DbObjectsPanel {
    fn render_header(&self, cx: &mut Context<Self>) -> AnyElement {
        let loading = self.active_inventory_loading();
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_2()
            .pb_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(self.render_header_title(cx))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .when(loading, |row| {
                        row.child(Spinner::new().xsmall().color(cx.theme().primary))
                    })
                    .child(
                        Button::new("db-objects-refresh")
                            .secondary()
                            .small()
                            .icon(LucideIcon::RefreshCw)
                            .label(if loading { "Refreshing…" } else { "Refresh" })
                            .disabled(loading || !self.supports_database_objects())
                            .on_click(cx.listener(|this, _, _, cx| this.refresh_active(cx))),
                    ),
            )
            .into_any_element()
    }

    fn render_header_title(&self, cx: &Context<Self>) -> AnyElement {
        let subtitle = format!(
            "{} · PostgreSQL administration (sensitive options redacted)",
            self.connection.name
        );
        div()
            .flex()
            .flex_col()
            .gap_0p5()
            .min_w(px(0.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .text_size(tokens::text_panel_title())
                            .font_semibold()
                            .child(Label::new("Database objects")),
                    )
                    .child(
                        Tag::secondary()
                            .outline()
                            .xsmall()
                            .child(self.connection.driver.clone()),
                    ),
            )
            .child(muted(subtitle, cx))
            .into_any_element()
    }

    fn render_section_tabs(&self, cx: &mut Context<Self>) -> AnyElement {
        let selected = DbObjectsSection::ALL
            .iter()
            .position(|section| *section == self.active_section)
            .unwrap_or_default();
        div()
            .flex()
            .child(
                TabBar::new("db-objects-sections")
                    .segmented()
                    .small()
                    .selected_index(selected)
                    .children(
                        DbObjectsSection::ALL
                            .iter()
                            .map(|section| Tab::new().label(section.label())),
                    )
                    .on_click(cx.listener(|this, index: &usize, _, cx| {
                        if let Some(section) = DbObjectsSection::ALL.get(*index) {
                            this.select_section(*section, cx);
                        }
                    })),
            )
            .into_any_element()
    }

    fn render_feedback(&self, cx: &Context<Self>) -> AnyElement {
        let mut feedback = div().flex().flex_col().gap_1p5();
        if let Some(error) = &self.error {
            feedback = feedback.child(Alert::error("db-objects-error", error.clone()).small());
        }
        if self.action_request.is_some() {
            feedback = feedback.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(Spinner::new().xsmall().color(cx.theme().primary))
                    .child(muted("Applying database object change…".to_owned(), cx)),
            );
        }
        if let Some(notice) = &self.notice {
            feedback = feedback.child(muted(notice.clone(), cx));
        }
        feedback.into_any_element()
    }

    fn render_confirmation(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(pending) = &self.confirmation else {
            return div().into_any_element();
        };
        div()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .rounded(cx.theme().radius_lg)
            .border_1()
            .border_color(cx.theme().warning)
            .bg(cx.theme().colors.table)
            .child(Label::new(pending.prompt()).text_color(cx.theme().warning))
            .child(
                div()
                    .w_full()
                    .p_2()
                    .rounded(cx.theme().radius)
                    .bg(cx.theme().secondary)
                    .border_1()
                    .border_color(cx.theme().border)
                    .font_family("monospace")
                    .text_size(tokens::text_caption())
                    .child(Label::new(pending.sql().to_owned())),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        Button::new("db-objects-confirm")
                            .danger()
                            .small()
                            .label(pending.confirm_label())
                            .disabled(self.action_request.is_some())
                            .on_click(cx.listener(|this, _, _, cx| this.confirm_action(cx))),
                    )
                    .child(
                        Button::new("db-objects-dismiss")
                            .secondary()
                            .small()
                            .label("Cancel")
                            .on_click(cx.listener(|this, _, _, cx| this.dismiss_confirmation(cx))),
                    ),
            )
            .into_any_element()
    }

    fn render_body(&self, cx: &mut Context<Self>) -> AnyElement {
        if !self.supports_database_objects() {
            let msg = format!(
                "FDW servers, logical replication, and event triggers are PostgreSQL-only. {} is not supported.",
                self.connection.driver
            );
            return div()
                .flex()
                .flex_col()
                .gap_3()
                .child(Alert::warning("db-objects-unsupported", msg).small())
                .child(render_unsupported_empty(cx))
                .into_any_element();
        }
        div()
            .flex()
            .flex_col()
            .pr_2()
            .child(match self.active_section {
                DbObjectsSection::Fdw => self.render_fdw(cx),
                DbObjectsSection::Replication => self.render_replication(cx),
                DbObjectsSection::EventTriggers => self.render_event_triggers(cx),
            })
            .into_any_element()
    }

    pub(super) fn active_inventory_loading(&self) -> bool {
        match self.active_section {
            DbObjectsSection::Fdw => self.fdw_request.is_some(),
            DbObjectsSection::Replication => self.replication_request.is_some(),
            DbObjectsSection::EventTriggers => self.event_trigger_request.is_some(),
        }
    }
}

fn render_unsupported_empty(cx: &Context<DbObjectsPanel>) -> AnyElement {
    Empty::new()
        .min_h(px(180.))
        .header(
            EmptyHeader::new()
                .media(
                    EmptyMedia::new().with_variant(EmptyMediaVariant::Icon).child(
                        Icon::new(LucideIcon::Layers)
                            .size(px(20.))
                            .text_color(cx.theme().muted_foreground),
                    ),
                )
                .title(EmptyTitle::new().child(Label::new("PostgreSQL objects required")))
                .description(EmptyDescription::new().child(Label::new(
                    "Connect to PostgreSQL to inspect and manage FDWs, replication, and event triggers.",
                ))),
        )
        .into_any_element()
}

pub(super) fn section(title: String) -> GroupBox {
    GroupBox::new().outline().title(title)
}

pub(super) fn muted(text: String, cx: &Context<DbObjectsPanel>) -> AnyElement {
    div()
        .text_size(tokens::text_caption())
        .text_color(cx.theme().muted_foreground)
        .child(Label::new(text).text_color(cx.theme().muted_foreground))
        .into_any_element()
}

pub(super) fn object_row() -> gpui_kit::Div {
    div().flex().items_center().gap_2().flex_wrap().w_full().py_2()
}

pub(super) fn render_object_row(
    header: AnyElement,
    detail: String,
    action: AnyElement,
    cx: &Context<DbObjectsPanel>,
) -> AnyElement {
    object_row()
        .border_b_1()
        .border_color(cx.theme().table_row_border)
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(px(0.))
                .gap_1()
                .child(header)
                .child(muted(detail, cx)),
        )
        .child(action)
        .into_any_element()
}

pub(super) fn shown_total_hint(cap: usize, total: usize) -> Option<String> {
    (total > cap).then(|| format!("Showing {cap} of {total}"))
}
