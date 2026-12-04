use gpui_kit::component::{
    ActiveTheme as _, Disableable as _,
    button::{Button, ButtonVariants},
    label::Label,
    scroll::ScrollableElement as _,
    tab::{Tab, TabBar},
};
use gpui_kit::{AnyElement, Context, IntoElement, ParentElement as _, Render, Styled as _, Window, div, px};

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
            .min_h(px(0.))
            .gap_3()
            .child(self.render_header(cx))
            .child(self.render_section_tabs(cx))
            .child(self.render_feedback(cx))
            .child(self.render_confirmation(cx))
            .child(
                div()
                    .flex_1()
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
            .items_center()
            .justify_between()
            .gap_2()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(div().text_size(px(16.)).child(Label::new("Database objects")))
                    .child(muted(
                        "PostgreSQL-only administration · sensitive options and connection strings are redacted"
                            .to_owned(),
                        cx,
                    )),
            )
            .child(
                Button::new("db-objects-refresh")
                    .secondary()
                    .label(if loading { "Refreshing…" } else { "Refresh" })
                    .disabled(loading || !self.supports_database_objects())
                    .on_click(cx.listener(|this, _, _, cx| this.refresh_active(cx))),
            )
            .into_any_element()
    }

    fn render_section_tabs(&self, cx: &mut Context<Self>) -> AnyElement {
        let selected = DbObjectsSection::ALL
            .iter()
            .position(|section| *section == self.active_section)
            .unwrap_or_default();
        TabBar::new("db-objects-sections")
            .segmented()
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
            }))
            .into_any_element()
    }

    fn render_feedback(&self, cx: &Context<Self>) -> AnyElement {
        let mut feedback = div().flex().flex_col().gap_1();
        if let Some(error) = &self.error {
            feedback = feedback.child(
                div()
                    .text_color(cx.theme().danger)
                    .child(Label::new(error.clone()).text_color(cx.theme().danger)),
            );
        }
        if self.action_request.is_some() {
            feedback = feedback.child(muted("Applying database object change…".to_owned(), cx));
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
            .border_1()
            .border_color(cx.theme().warning)
            .child(Label::new(pending.prompt()))
            .child(div().text_size(px(12.)).child(Label::new(pending.sql().to_owned())))
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(
                        Button::new("db-objects-confirm")
                            .danger()
                            .label(pending.confirm_label())
                            .disabled(self.action_request.is_some())
                            .on_click(cx.listener(|this, _, _, cx| this.confirm_action(cx))),
                    )
                    .child(
                        Button::new("db-objects-dismiss")
                            .secondary()
                            .label("Cancel")
                            .on_click(cx.listener(|this, _, _, cx| this.dismiss_confirmation(cx))),
                    ),
            )
            .into_any_element()
    }

    fn render_body(&self, cx: &mut Context<Self>) -> AnyElement {
        if !self.supports_database_objects() {
            let driver = &self.connection.driver;
            return section("Unsupported provider".to_owned())
                .child(muted(
                    format!(
                        "FDW servers, logical replication and event triggers are PostgreSQL-only. {driver} connections are not supported."
                    ),
                    cx,
                ))
                .into_any_element();
        }
        match self.active_section {
            DbObjectsSection::Fdw => self.render_fdw(cx),
            DbObjectsSection::Replication => self.render_replication(cx),
            DbObjectsSection::EventTriggers => self.render_event_triggers(cx),
        }
    }

    pub(super) fn active_inventory_loading(&self) -> bool {
        match self.active_section {
            DbObjectsSection::Fdw => self.fdw_request.is_some(),
            DbObjectsSection::Replication => self.replication_request.is_some(),
            DbObjectsSection::EventTriggers => self.event_trigger_request.is_some(),
        }
    }
}

pub(super) fn section(title: String) -> gpui_kit::Div {
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(div().text_size(px(14.)).child(Label::new(title)))
}

pub(super) fn muted(text: String, cx: &Context<DbObjectsPanel>) -> AnyElement {
    div()
        .text_size(px(12.))
        .text_color(cx.theme().muted_foreground)
        .child(Label::new(text).text_color(cx.theme().muted_foreground))
        .into_any_element()
}

pub(super) fn object_row() -> gpui_kit::Div {
    div().flex().items_center().gap_2().flex_wrap().w_full().p_2()
}

pub(super) fn shown_total_hint(cap: usize, total: usize) -> Option<String> {
    (total > cap).then(|| format!("Showing {cap} of {total}"))
}
