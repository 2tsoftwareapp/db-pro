use super::QueryWorkbench;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::{div, Context, IntoElement, ParentElement as _, Styled as _};

impl QueryWorkbench {
    pub(super) fn render_query_library(&self, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.saved_queries_expanded && !self.query_history_expanded {
            return div().into_any_element();
        }
        let mut drawer = div()
            .flex()
            .flex_col()
            .gap_2()
            .mx_4()
            .my_2()
            .p_2()
            .rounded(cx.theme().radius)
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().group_box);
        if self.saved_queries_expanded {
            drawer = drawer.child(self.render_saved_queries(cx));
        }
        if self.query_history_expanded {
            drawer = drawer.child(self.render_query_history(cx));
        }
        drawer.into_any_element()
    }
}
