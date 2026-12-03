use super::QueryWorkbench;
use db_pro_protocol::UiQueryFolderSummary;
use gpui_kit::component::{
    Disableable as _,
    button::{Button, ButtonVariants},
    label::Label,
};
use gpui_kit::{Context, IntoElement, ParentElement as _, Styled as _, div};

impl QueryWorkbench {
    pub(super) fn render_selected_folder_actions(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(folder) = self.query_folders.as_ref().and_then(|folders| {
            folders
                .iter()
                .find(|folder| Some(folder.name.as_str()) == self.selected_saved_query_folder.as_deref())
        }) else {
            return div().into_any_element();
        };
        let folder = folder.clone();
        let has_queries = self.saved_queries.as_ref().is_none_or(|queries| {
            queries
                .iter()
                .any(|query| query.folder.as_deref() == Some(&folder.name))
        });
        let unique_name = self
            .query_folders
            .as_ref()
            .is_some_and(|folders| folders.iter().filter(|candidate| candidate.name == folder.name).count() == 1);
        if self
            .delete_query_folder_confirmation
            .as_ref()
            .is_some_and(|pending| pending.id == folder.id)
        {
            return self.render_folder_delete_confirmation(&folder, cx).into_any_element();
        }
        self.render_delete_action(folder, has_queries, unique_name, cx)
            .into_any_element()
    }

    fn render_folder_delete_confirmation(
        &self,
        folder: &UiQueryFolderSummary,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let pending = self.delete_query_folder_request.is_some();
        div()
            .flex()
            .items_center()
            .gap_2()
            .child(Label::new(format!("Delete empty folder ‘{}’?", folder.name)))
            .child(
                Button::new("confirm-delete-query-folder")
                    .danger()
                    .label(if pending { "Deleting…" } else { "Delete folder" })
                    .disabled(pending)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.delete_query_folder();
                        cx.notify();
                    })),
            )
            .child(
                Button::new("cancel-delete-query-folder")
                    .secondary()
                    .label("Cancel")
                    .disabled(pending)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.cancel_delete_query_folder();
                        cx.notify();
                    })),
            )
    }

    fn render_delete_action(
        &self,
        folder: UiQueryFolderSummary,
        has_queries: bool,
        unique_name: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let label = if has_queries {
            "Move queries out before deleting"
        } else {
            "Delete empty folder"
        };
        div().flex().items_center().gap_2().child(
            Button::new(format!("delete-query-folder-{}", folder.id))
                .danger()
                .label(label)
                .disabled(has_queries || !unique_name || self.delete_query_folder_request.is_some())
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.request_delete_query_folder(&folder);
                    cx.notify();
                })),
        )
    }
}
