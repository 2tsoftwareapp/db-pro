use super::QueryWorkbench;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _,
    button::{Button, ButtonVariants},
    input::Input,
    label::Label,
    scroll::ScrollableElement as _,
};
use gpui_kit::{Context, IntoElement, ParentElement as _, Styled as _, div, prelude::FluentBuilder, px};

mod delete;

impl QueryWorkbench {
    pub(in crate::query_workbench) fn render_query_folder_controls(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut controls = div()
            .flex()
            .flex_col()
            .gap_1()
            .child(self.render_folder_filter_row(cx))
            .child(self.render_folder_target_row(cx))
            .child(self.render_selected_folder_actions(cx));
        if self.query_folders_request.is_some() && self.query_folders.is_none() {
            controls = controls.child(Label::new("Loading folders…").text_color(cx.theme().muted_foreground));
        }
        if self.create_query_folder_visible {
            controls = controls.child(self.render_create_folder_form(cx));
        }
        controls.into_any_element()
    }

    fn render_folder_filter_row(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut filters = div().flex().gap_1().overflow_x_scrollbar().child(
            Button::new("saved-query-folder-all")
                .when(self.selected_saved_query_folder.is_none(), Button::primary)
                .when(self.selected_saved_query_folder.is_some(), Button::secondary)
                .label("All queries")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.selected_saved_query_folder = None;
                    cx.notify();
                })),
        );
        if let Some(folders) = &self.query_folders {
            for folder in folders {
                let selected = self.selected_saved_query_folder.as_deref() == Some(&folder.name);
                let folder_name = folder.name.clone();
                filters = filters.child(
                    Button::new(format!("saved-query-folder-{}", folder.id))
                        .when(selected, Button::primary)
                        .when(!selected, Button::secondary)
                        .label(folder.name.clone())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.selected_saved_query_folder = Some(folder_name.clone());
                            cx.notify();
                        })),
                );
            }
        }
        filters
    }

    fn render_folder_target_row(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .items_center()
            .justify_between()
            .child(
                Label::new(format!(
                    "New queries save to {}",
                    self.selected_saved_query_folder.as_deref().unwrap_or("Unfiled")
                ))
                .text_color(cx.theme().muted_foreground),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(
                        Button::new("reload-query-folders")
                            .secondary()
                            .label("Reload folders")
                            .disabled(self.query_folders_request.is_some())
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.reload_query_folders();
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("new-query-folder")
                            .secondary()
                            .label("New folder")
                            .disabled(self.query_folders.is_none() || self.query_folders_request.is_some())
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.show_create_query_folder(window, cx);
                                cx.notify();
                            })),
                    ),
            )
    }

    fn render_create_folder_form(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .items_center()
            .gap_2()
            .child(div().w(px(240.)).child(Input::new(&self.new_query_folder_name)))
            .child(
                Button::new("create-query-folder")
                    .primary()
                    .label(if self.create_query_folder_request.is_some() {
                        "Creating…"
                    } else {
                        "Create folder"
                    })
                    .disabled(self.create_query_folder_request.is_some())
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.create_query_folder(cx);
                        cx.notify();
                    })),
            )
            .child(
                Button::new("cancel-create-query-folder")
                    .secondary()
                    .label("Cancel")
                    .disabled(self.create_query_folder_request.is_some())
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.cancel_create_query_folder();
                        cx.notify();
                    })),
            )
    }
}
