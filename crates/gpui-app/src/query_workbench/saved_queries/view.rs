use super::QueryWorkbench;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _,
    button::{Button, ButtonVariants},
    input::Input,
    label::Label,
};
use gpui_kit::{Context, IntoElement, ParentElement as _, Styled as _, div, px};

impl QueryWorkbench {
    pub(in crate::query_workbench) fn render_saved_queries(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let query_count = self.saved_queries.as_ref().map_or(0, Vec::len);
        let section = div()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .w_full()
            .border_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        Button::new("toggle-saved-queries")
                            .secondary()
                            .label(if self.saved_queries_expanded {
                                format!("Hide saved queries · {query_count}")
                            } else {
                                format!("Saved queries · {query_count}")
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.saved_queries_expanded = !this.saved_queries_expanded;
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("reload-saved-queries")
                            .secondary()
                            .label("Reload")
                            .disabled(self.saved_queries_request.is_some())
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.reload_saved_queries();
                                cx.notify();
                            })),
                    ),
            );
        if self.saved_queries_expanded {
            section
                .child(self.render_query_folder_controls(cx))
                .child(self.render_saved_query_state(cx))
        } else {
            section
        }
    }

    fn render_saved_query_state(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut state = div().flex().flex_col().gap_2();
        if let Some(error) = &self.saved_queries_error {
            state = state.child(div().text_color(cx.theme().danger).child(Label::new(error.clone())));
        }
        if self.saved_queries_request.is_some() {
            state = state.child(
                div()
                    .text_color(cx.theme().muted_foreground)
                    .child(Label::new("Loading saved queries…")),
            );
        }
        if let Some(queries) = &self.saved_queries {
            if queries.is_empty() && self.saved_queries_request.is_none() {
                state = state.child(
                    div()
                        .text_color(cx.theme().muted_foreground)
                        .child(Label::new("No saved queries for this connection.")),
                );
            } else if !queries.is_empty() {
                state = state.child(self.render_saved_query_rows(queries, cx));
            }
        }
        if let Some(query) = &self.delete_saved_query_confirmation {
            state = state.child(self.render_delete_confirmation(query, cx));
        }
        state.into_any_element()
    }

    pub(in crate::query_workbench) fn render_save_query(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .items_center()
            .gap_2()
            .child(div().w(px(280.)).child(Input::new(&self.saved_query_name)))
            .child(
                Button::new("save-query")
                    .secondary()
                    .label(if self.save_query_request.is_some() {
                        "Saving…"
                    } else {
                        "Save query"
                    })
                    .disabled(self.save_query_request.is_some())
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.save_query(cx);
                        cx.notify();
                    })),
            )
    }
}
