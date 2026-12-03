use super::QueryWorkbench;
use gpui_kit::{Context, IntoElement, ParentElement as _, Styled as _, div};

impl QueryWorkbench {
    pub(super) fn render_query_library(&self, cx: &mut Context<Self>) -> impl IntoElement {
        if self.saved_queries_expanded || self.query_history_expanded {
            return div()
                .flex()
                .flex_col()
                .gap_2()
                .w_full()
                .child(self.render_saved_queries(cx))
                .child(self.render_query_history(cx));
        }

        div()
            .flex()
            .items_center()
            .gap_4()
            .w_full()
            .child(div().flex_1().child(self.render_saved_queries(cx)))
            .child(div().flex_1().child(self.render_query_history(cx)))
    }
}
