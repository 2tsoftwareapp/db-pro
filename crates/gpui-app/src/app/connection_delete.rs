use db_pro_protocol::{RequestId, UiCommand};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    Disableable as _, Sizable as _,
};
use gpui_kit::{div, AnyElement, Context, IntoElement as _, ParentElement as _, Styled as _};

use super::MigrationShell;

#[derive(Default)]
pub(super) struct ConnectionDelete {
    pub(super) confirming: Option<String>,
    pending: Option<(RequestId, String)>,
    pub(super) error: Option<String>,
}

impl ConnectionDelete {
    pub(super) fn is_pending(&self) -> bool {
        self.pending.is_some()
    }
}

impl MigrationShell {
    pub(super) fn request_delete_connection(&mut self, connection_id: String, cx: &mut Context<Self>) {
        // An open workspace owns a live session and possibly unsaved SQL.
        if self
            .workspaces
            .iter()
            .any(|workspace| workspace.connection.id == connection_id)
        {
            self.delete.error = Some("Close this connection's workspace before deleting it.".to_owned());
        } else {
            self.delete.confirming = Some(connection_id);
            self.delete.error = None;
        }
        cx.notify();
    }

    fn confirm_delete_connection(&mut self, cx: &mut Context<Self>) {
        let Some(connection_id) = self.delete.confirming.take() else {
            return;
        };
        let request_id = self.bridge.next_request_id();
        let command = UiCommand::DeleteConnection {
            request_id,
            connection_id: connection_id.clone(),
        };
        match self.bridge.send(command) {
            Ok(()) => self.delete.pending = Some((request_id, connection_id)),
            Err(_) => self.delete.error = Some("Runtime command channel is closed".to_owned()),
        }
        cx.notify();
    }

    pub(super) fn finish_delete(&mut self, request_id: RequestId, operation: &str) -> bool {
        if operation != "connection.deleted" || !self.delete.pending.as_ref().is_some_and(|(id, _)| *id == request_id) {
            return false;
        }
        self.delete.pending = None;
        self.reload_connections();
        true
    }

    pub(super) fn fail_delete(&mut self, request_id: RequestId, message: &str) -> bool {
        if !self.delete.pending.as_ref().is_some_and(|(id, _)| *id == request_id) {
            return false;
        }
        self.delete.pending = None;
        self.delete.error = Some(format!("Could not delete connection: {message}"));
        true
    }

    pub(super) fn render_delete_action(&self, connection_id: &str, cx: &mut Context<Self>) -> AnyElement {
        let target = connection_id.to_owned();
        if self.delete.confirming.as_deref() != Some(connection_id) {
            return Button::new(format!("delete-{connection_id}"))
                .ghost()
                .xsmall()
                .icon(LucideIcon::Trash)
                .tooltip("Delete connection")
                .disabled(self.delete.is_pending())
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.request_delete_connection(target.clone(), cx);
                }))
                .into_any_element();
        }
        div()
            .flex()
            .items_center()
            .gap_1()
            .child(
                Button::new(format!("confirm-delete-{connection_id}"))
                    .danger()
                    .xsmall()
                    .label("Delete")
                    .on_click(cx.listener(|this, _, _, cx| {
                        cx.stop_propagation();
                        this.confirm_delete_connection(cx);
                    })),
            )
            .child(
                Button::new(format!("cancel-delete-{connection_id}"))
                    .secondary()
                    .xsmall()
                    .label("Keep")
                    .on_click(cx.listener(|this, _, _, cx| {
                        cx.stop_propagation();
                        this.delete.confirming = None;
                        cx.notify();
                    })),
            )
            .into_any_element()
    }
}
