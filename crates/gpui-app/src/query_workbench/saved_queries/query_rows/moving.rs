use super::QueryWorkbench;
use db_pro_protocol::UiSavedQuerySummary;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _,
    button::{Button, ButtonVariants},
    label::Label,
};
use gpui_kit::{Context, IntoElement, ParentElement as _, Styled as _, div};

impl QueryWorkbench {
    pub(super) fn render_move_saved_query(
        &self,
        query: &UiSavedQuerySummary,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let mut targets = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_1()
            .child(Label::new(format!("Move ‘{}’ to:", query.name)).text_color(cx.theme().foreground));
        if query.folder.is_some() {
            targets = targets.child(
                Button::new(format!("move-query-{}-unfiled", query.id))
                    .secondary()
                    .label("Unfiled")
                    .disabled(self.move_saved_query_request.is_some())
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.move_saved_query(None);
                        cx.notify();
                    })),
            );
        }
        if let Some(folders) = &self.query_folders {
            for folder in folders
                .iter()
                .filter(|folder| query.folder.as_deref() != Some(&folder.name))
            {
                let id = folder.id.clone();
                let name = folder.name.clone();
                targets = targets.child(
                    Button::new(format!("move-query-{}-{}", query.id, id))
                        .secondary()
                        .label(name.clone())
                        .disabled(self.move_saved_query_request.is_some())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.move_saved_query(Some(name.clone()));
                            cx.notify();
                        })),
                );
            }
        }
        targets.child(
            Button::new(format!("cancel-move-query-{}", query.id))
                .secondary()
                .label("Cancel")
                .disabled(self.move_saved_query_request.is_some())
                .on_click(cx.listener(|this, _, _, cx| {
                    this.cancel_move_saved_query();
                    cx.notify();
                })),
        )
    }
}
