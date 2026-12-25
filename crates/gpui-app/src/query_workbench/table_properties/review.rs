//! The dialog that shows the whole script before any of it runs.

use db_pro_core::domain::connection::ConnectionEnvironment;
use db_pro_core::domain::table_design::DesignPlan;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    checkbox::Checkbox,
    ActiveTheme as _, Disableable as _, Sizable as _, StyledExt as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{
    div, AnyElement, ClipboardItem, Context, FocusHandle, InteractiveElement as _, IntoElement as _, KeyDownEvent,
    MouseButton, ParentElement as _, Styled as _, Window,
};

use super::super::sidebar_destroy::notice;
use super::view::sql_box;
use super::QueryWorkbench;
use crate::app::{notifications::FeedbackLevel, theme::error_accent, tokens};

pub(super) struct Review {
    /// Opened with Preview SQL: shows the script without offering to run it.
    pub(super) read_only: bool,
    pub(super) cascade: bool,
    pub(super) error: Option<String>,
    pub(super) focus: FocusHandle,
}

impl QueryWorkbench {
    fn close_properties_review(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(state) = self.properties_mut() {
            state.review = None;
        }
        self.sidebar.tree_focus.focus(window, cx);
        cx.notify();
    }

    pub(in crate::query_workbench) fn render_properties_review(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let review = self.table_preview.as_ref()?.properties.review.as_ref()?;
        Some(
            div()
                .id("properties-review-backdrop")
                .track_focus(&review.focus)
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .p_4()
                .bg(cx.theme().background.opacity(0.62))
                .occlude()
                .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                    if event.keystroke.key == "escape" {
                        this.close_properties_review(window, cx);
                    }
                    cx.stop_propagation();
                }))
                .child(self.render_review_card(review, cx))
                .into_any_element(),
        )
    }

    fn render_review_card(&self, review: &Review, cx: &mut Context<Self>) -> AnyElement {
        let colors = cx.theme().colors;
        let running = self.is_table_design_running();
        let blocker = (!running && !review.read_only)
            .then(|| self.properties_apply_blocker())
            .flatten();
        let plan = self.properties_review_plan();
        let script = match &plan {
            Ok(plan) => sql_box(&plan.script(), &self.connection.driver, cx)
                .max_h(tokens::properties_review_sql_height())
                .into_any_element(),
            Err(reason) => notice(reason.clone(), error_accent(cx.theme())),
        };
        let notes = plan.as_ref().map(plan_notes).unwrap_or_default();
        div()
            .id("properties-review")
            .w(tokens::properties_review_width())
            .max_w_full()
            .flex()
            .flex_col()
            .gap_3()
            .p_4()
            .rounded(tokens::radius_md())
            .border_1()
            .border_color(colors.border)
            .bg(colors.popover)
            .text_color(colors.popover_foreground)
            .text_size(tokens::text_ui())
            .shadow_lg()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(self.render_review_heading(cx))
            .child(script)
            .children(notes.into_iter().map(|note| notice(note, colors.warning)))
            .children(self.render_review_cascade(review, running, cx))
            .children(blocker.map(|reason| notice(reason.to_owned(), colors.warning)))
            .children(
                review
                    .error
                    .clone()
                    .map(|error| notice(error, error_accent(cx.theme()))),
            )
            .child(self.render_review_buttons(review, plan.ok(), cx))
            .into_any_element()
    }

    fn render_review_heading(&self, cx: &Context<Self>) -> AnyElement {
        let colors = cx.theme().colors;
        let production = self.connection.environment == ConnectionEnvironment::Production;
        let preview = self.table_preview.as_ref();
        let summary = preview.map(|preview| preview.properties.staging.summary());
        let place = preview.map(|preview| format!("{}.{} on {}", preview.schema, preview.table, self.connection.name));
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(div().font_semibold().children(summary))
            .child(
                div()
                    .flex()
                    .gap_1p5()
                    .text_size(tokens::text_caption())
                    .text_color(colors.muted_foreground)
                    .children(place)
                    .when(production, |row| {
                        row.child(
                            div()
                                .font_semibold()
                                .text_color(colors.danger)
                                .child("Production connection"),
                        )
                    }),
            )
            .into_any_element()
    }

    fn render_review_cascade(&self, review: &Review, running: bool, cx: &mut Context<Self>) -> Option<AnyElement> {
        use db_pro_core::domain::connection::DriverType;
        let staging = &self.table_preview.as_ref()?.properties.staging;
        let offered = staging.has_drops() && self.properties_driver() == Some(DriverType::Postgres);
        offered.then(|| {
            Checkbox::new("properties-cascade")
                .label("CASCADE: also drop everything that depends on the dropped objects")
                .checked(review.cascade)
                .disabled(running)
                .on_change(cx.listener(|this, checked, _, cx| {
                    if let Some(review) = this.properties_mut().and_then(|state| state.review.as_mut()) {
                        review.cascade = *checked;
                        review.error = None;
                    }
                    cx.notify();
                }))
                .into_any_element()
        })
    }

    fn render_review_buttons(&self, review: &Review, plan: Option<DesignPlan>, cx: &mut Context<Self>) -> AnyElement {
        let running = self.is_table_design_running();
        let blocked = running || plan.is_none() || self.properties_apply_blocker().is_some();
        let destructive = plan.as_ref().is_some_and(|plan| plan.destructive);
        let script = plan.map(|plan| plan.script());
        let apply = Button::new("properties-apply")
            .small()
            .label("Apply Changes")
            .loading(running)
            .disabled(blocked)
            .on_click(cx.listener(|this, _, _, cx| this.apply_properties_changes(cx)));
        div()
            .flex()
            .items_center()
            .gap_2()
            .children(script.map(|script| {
                Button::new("properties-copy-script")
                    .ghost()
                    .small()
                    .label("Copy SQL")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(script.clone()));
                        this.push_toast(FeedbackLevel::Info, "Copied", "Copied the script to the clipboard.");
                        cx.notify();
                    }))
            }))
            .child(div().flex_1())
            .child(
                Button::new("properties-review-close")
                    .secondary()
                    .small()
                    .label(if running || review.read_only { "Close" } else { "Cancel" })
                    .on_click(cx.listener(|this, _, window, cx| this.close_properties_review(window, cx))),
            )
            .when(!review.read_only, |row| {
                row.child(if destructive { apply.danger() } else { apply.primary() })
            })
            .into_any_element()
    }
}

/// The planner's notes, and how much of the script is undone when a statement fails.
fn plan_notes(plan: &DesignPlan) -> Vec<String> {
    let mut notes = plan.notes.clone();
    if !plan.standalone.is_empty() {
        notes.push(
            "Statements marked CONCURRENTLY cannot be in a transaction. They run last, one at a time, and what ran \
             before a failure stays applied."
                .to_owned(),
        );
    }
    notes
}
