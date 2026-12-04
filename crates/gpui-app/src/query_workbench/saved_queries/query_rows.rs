use super::QueryWorkbench;
use db_pro_protocol::UiSavedQuerySummary;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _,
    button::{Button, ButtonVariants},
    input::Input,
    label::Label,
    scroll::ScrollableElement as _,
};
use gpui_kit::{Context, IntoElement, ParentElement as _, Styled as _, div, px};

mod delete_confirmation;
mod moving;

impl QueryWorkbench {
    pub(super) fn render_saved_query_rows(
        &self,
        queries: &[UiSavedQuerySummary],
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let mut items = div().flex().flex_col().gap_1();
        let visible = queries
            .iter()
            .filter(|query| {
                self.selected_saved_query_folder
                    .as_ref()
                    .is_none_or(|folder| query.folder.as_ref() == Some(folder))
            })
            .cloned()
            .collect::<Vec<_>>();
        for query in visible.iter().cloned() {
            let name = match query.folder.as_deref() {
                Some(folder) => format!("{} · {}", folder, query.name),
                None => query.name.clone(),
            };
            items = items.child(self.render_saved_query_row(query.clone(), name, cx));
        }
        if visible.is_empty() {
            let message = self.selected_saved_query_folder.as_ref().map_or_else(
                || "No saved queries for this connection.".to_owned(),
                |folder| format!("No saved queries in ‘{folder}’."),
            );
            return div()
                .text_color(cx.theme().muted_foreground)
                .child(Label::new(message).text_color(cx.theme().muted_foreground))
                .into_any_element();
        }
        div()
            .max_h(px(120.))
            .overflow_y_scrollbar()
            .child(items)
            .into_any_element()
    }

    fn render_saved_query_row(
        &self,
        query: UiSavedQuerySummary,
        name: String,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        if self
            .moving_saved_query
            .as_ref()
            .is_some_and(|moving| moving.id == query.id)
        {
            return self.render_move_saved_query(&query, cx).into_any_element();
        }
        if self.rename_saved_query_id.as_deref() == Some(&query.id) {
            return div()
                .flex()
                .items_center()
                .gap_2()
                .child(div().w(px(260.)).child(Input::new(&self.rename_query_name)))
                .child(
                    Button::new(format!("save-renamed-query-{}", query.id))
                        .primary()
                        .label(if self.rename_saved_query_request.is_some() {
                            "Renaming…"
                        } else {
                            "Save name"
                        })
                        .disabled(self.rename_saved_query_request.is_some())
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.rename_saved_query(cx);
                            cx.notify();
                        })),
                )
                .child(
                    Button::new(format!("cancel-rename-query-{}", query.id))
                        .secondary()
                        .label("Cancel")
                        .disabled(self.rename_saved_query_request.is_some())
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.cancel_rename_saved_query();
                            cx.notify();
                        })),
                )
                .into_any_element();
        }
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .child(
                Button::new(format!("saved-query-{}", query.id))
                    .secondary()
                    .label(name)
                    .on_click(cx.listener({
                        let query = query.clone();
                        move |this, _, window, cx| {
                            this.open_saved_query(&query, window, cx);
                            cx.notify();
                        }
                    })),
            )
            .child(self.render_saved_query_actions(query, cx))
            .into_any_element()
    }

    fn render_saved_query_actions(&self, query: UiSavedQuerySummary, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .items_center()
            .gap_1()
            .child(
                Button::new(format!("move-saved-query-{}", query.id))
                    .secondary()
                    .label("Move")
                    .disabled(self.move_saved_query_request.is_some())
                    .on_click(cx.listener({
                        let query = query.clone();
                        move |this, _, _, cx| {
                            this.begin_move_saved_query(&query);
                            cx.notify();
                        }
                    })),
            )
            .child(
                Button::new(format!("rename-saved-query-{}", query.id))
                    .secondary()
                    .label("Rename")
                    .on_click(cx.listener({
                        let query = query.clone();
                        move |this, _, window, cx| {
                            this.begin_rename_saved_query(&query, window, cx);
                            cx.notify();
                        }
                    })),
            )
            .child(
                Button::new(format!("delete-saved-query-{}", query.id))
                    .danger()
                    .label("Delete")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.request_delete_saved_query(&query);
                        cx.notify();
                    })),
            )
    }
}
