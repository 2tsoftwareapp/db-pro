use crate::app::tokens;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    label::Label,
    tab::{Tab, TabBar},
    ActiveTheme as _, Disableable as _, Sizable as _,
};
use gpui_kit::{div, px, AnyElement, Context, IntoElement, ParentElement as _, Styled as _};

use super::i18n::tr;
use super::theme::driver_accent_color;
use super::MigrationShell;

impl MigrationShell {
    pub(super) fn render_workspace_tabs(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let selected_index = self
            .workspaces
            .iter()
            .position(|workspace| Some(workspace.connection.id.as_str()) == self.active_workspace_id.as_deref())
            .unwrap_or_default();
        let pending_disconnect = self.pending_disconnect.is_some();
        let close_tooltip = tr("gpui.status_close_workspace");
        let tabs = self.workspaces.iter().map(|workspace| {
            let dot_color = driver_accent_color(&workspace.connection.driver, cx.theme());
            let close_id = workspace.connection.id.clone();
            let close_btn = Button::new(format!("close-workspace-{close_id}"))
                .ghost()
                .xsmall()
                .w(px(18.))
                .h(px(18.))
                .icon(LucideIcon::X)
                .tooltip(close_tooltip.clone())
                .disabled(pending_disconnect)
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.select_workspace(&close_id);
                    this.request_close_active_workspace(cx);
                    cx.notify();
                }));
            Tab::new()
                .prefix(div().size(px(7.)).rounded(tokens::radius_xs()).bg(dot_color))
                .label(workspace.connection.name.clone())
                .suffix(close_btn)
        });

        TabBar::new("connection-workspace-tabs")
            .folder()
            .menu(true)
            .max_width(px(260.))
            .selected_index(selected_index)
            .children(tabs)
            .on_click(cx.listener(|this, index: &usize, _, cx| {
                if let Some(connection_id) = this
                    .workspaces
                    .get(*index)
                    .map(|workspace| workspace.connection.id.clone())
                {
                    this.select_workspace(&connection_id);
                    cx.notify();
                }
            }))
    }

    pub(super) fn render_workspace_feedback(&self, cx: &mut Context<Self>) -> AnyElement {
        let active_id = self.active_workspace_id.as_deref();
        if let Some((_, connection_id)) = &self.pending_disconnect {
            if active_id == Some(connection_id.as_str()) {
                return self.render_workspace_message("Disconnecting connection…", cx.theme().muted_foreground);
            }
        }
        if let Some((connection_id, message)) = &self.workspace_close_error {
            if active_id == Some(connection_id.as_str()) {
                return self.render_workspace_message(message, cx.theme().danger);
            }
        }
        let Some(connection_id) = self
            .workspace_close_confirmation
            .as_deref()
            .filter(|connection_id| active_id == Some(*connection_id))
        else {
            return div().into_any_element();
        };
        self.render_close_confirmation(connection_id, cx)
    }

    fn render_workspace_message(&self, message: &str, color: gpui_kit::Hsla) -> AnyElement {
        div()
            .px_3()
            .py_1p5()
            .border_b_1()
            .border_color(color)
            .text_size(tokens::text_caption())
            .text_color(color)
            .child(Label::new(message.to_owned()).text_color(color))
            .into_any_element()
    }

    fn render_close_confirmation(&self, connection_id: &str, cx: &mut Context<Self>) -> AnyElement {
        let name = self
            .workspaces
            .iter()
            .find(|workspace| workspace.connection.id == connection_id)
            .map(|workspace| workspace.connection.name.as_str())
            .unwrap_or("This connection");
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .px_3()
            .py_2()
            .border_b_1()
            .border_color(cx.theme().warning)
            .bg(cx.theme().muted)
            .child(Label::new(format!(
                "{name} has unsaved SQL or table edits. Disconnect and discard them?"
            )))
            .child(self.render_close_actions(cx))
            .into_any_element()
    }

    fn render_close_actions(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .items_center()
            .gap_1()
            .child(
                Button::new("discard-and-disconnect")
                    .danger()
                    .xsmall()
                    .label("Disconnect and discard")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.confirm_close_workspace(cx);
                        cx.notify();
                    })),
            )
            .child(
                Button::new("keep-connection-workspace")
                    .secondary()
                    .xsmall()
                    .label("Keep workspace")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.cancel_close_workspace();
                        cx.notify();
                    })),
            )
            .into_any_element()
    }
}
