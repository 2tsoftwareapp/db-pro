use super::QueryWorkbench;
use db_pro_protocol::UiSavedQuerySummary;
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    label::Label,
    ActiveTheme as _, Disableable as _,
};
use gpui_kit::{div, Context, IntoElement, ParentElement as _, Styled as _};

impl QueryWorkbench {
    pub(in crate::query_workbench::saved_queries) fn render_delete_confirmation(
        &self,
        query: &UiSavedQuerySummary,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let pending = self.delete_saved_query_request.is_some();
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .p_2()
            .border_1()
            .border_color(cx.theme().danger)
            .child(Label::new(format!("Delete saved query ‘{}’?", query.name)))
            .child(self.render_delete_saved_query_buttons(pending, cx))
    }

    fn render_delete_saved_query_buttons(&self, pending: bool, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .items_center()
            .gap_1()
            .child(
                Button::new("confirm-delete-saved-query")
                    .danger()
                    .label(if pending { "Deleting…" } else { "Delete" })
                    .disabled(pending)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.delete_saved_query();
                        cx.notify();
                    })),
            )
            .child(
                Button::new("cancel-delete-saved-query")
                    .secondary()
                    .label("Cancel")
                    .disabled(pending)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.delete_saved_query_confirmation = None;
                        this.saved_queries_error = None;
                        cx.notify();
                    })),
            )
    }
}
