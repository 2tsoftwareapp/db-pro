use db_pro_protocol::UiConnectionSummary;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    label::Label,
    menu::{PopupMenu, PopupMenuItem},
    tab::{Tab, TabBar},
    ActiveTheme as _, Disableable as _, Sizable as _,
};
use gpui_kit::{
    div, prelude::FluentBuilder as _, px, AnyElement, Context, IntoElement, ParentElement as _, Styled as _, WeakEntity,
};

use crate::app::tokens;

use super::connection_menu::{connection_menu_entries, ConnectionMenuState, MenuEntry};
use super::i18n::tr;
use super::preferences::pinned_default_connection_id;
use super::theme::driver_accent_color;
use super::workspace::ConnectionWorkspace;
use super::MigrationShell;

fn populate_workspace_context_menu(
    mut menu: PopupMenu,
    connection: &UiConnectionSummary,
    is_pinned: bool,
    busy: bool,
    shell: &WeakEntity<MigrationShell>,
) -> PopupMenu {
    let entries = connection_menu_entries(ConnectionMenuState {
        is_open: true,
        is_pinned,
        busy,
    });
    for entry in entries {
        match entry {
            MenuEntry::Separator => menu = menu.separator(),
            MenuEntry::Item {
                action,
                label,
                icon,
                danger,
                enabled,
            } => {
                let mut item = PopupMenuItem::new(label);
                if let Some(icon) = icon {
                    item = item.icon(icon);
                }
                if danger {
                    item = item.danger();
                }
                item = item.disabled(!enabled);
                let connection = connection.clone();
                let shell = shell.clone();
                menu = menu.item(item.on_click(move |_, window, cx| {
                    let _ = shell.update(cx, |this, cx| {
                        this.run_connection_menu_action(action, &connection, window, cx);
                    });
                }));
            }
        }
    }
    menu
}

impl MigrationShell {
    fn build_workspace_tab(
        &self,
        workspace: &ConnectionWorkspace,
        pinned_id: Option<&str>,
        close_tooltip: &str,
        cx: &mut Context<Self>,
    ) -> Tab {
        let dot_color = driver_accent_color(&workspace.connection.driver, cx.theme());
        let is_pinned = pinned_id == Some(workspace.connection.id.as_str());
        let close_id = workspace.connection.id.clone();
        let pin_id = workspace.connection.id.clone();
        let pin_color = cx.theme().primary;
        let prefix = div()
            .flex()
            .items_center()
            .gap_1()
            .child(div().size(px(7.)).rounded(tokens::radius_xs()).bg(dot_color))
            .when(is_pinned, |row| {
                row.child(
                    Button::new(format!("unpin-workspace-{pin_id}"))
                        .ghost()
                        .xsmall()
                        .w(px(16.))
                        .h(px(16.))
                        .text_color(pin_color)
                        .icon(LucideIcon::Pin)
                        .tooltip("Pinned as startup connection (click to unpin)")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.toggle_pinned_default_connection(pin_id.clone(), cx);
                            cx.notify();
                        })),
                )
            });
        let close_btn = Button::new(format!("close-workspace-{close_id}"))
            .ghost()
            .xsmall()
            .w(px(18.))
            .h(px(18.))
            .icon(LucideIcon::X)
            .tooltip(close_tooltip.to_string())
            .disabled(self.pending_disconnect.is_some())
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.request_close_workspace(close_id.clone(), cx);
                cx.notify();
            }));
        Tab::new()
            .prefix(prefix)
            .label(workspace.connection.name.clone())
            .suffix(close_btn)
    }

    pub(super) fn render_workspace_tabs(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let selected_index = self
            .workspaces
            .iter()
            .position(|workspace| Some(workspace.connection.id.as_str()) == self.active_workspace_id.as_deref())
            .unwrap_or_default();
        let close_tooltip = tr("gpui.status_close_workspace");
        let pinned_id = pinned_default_connection_id(cx);
        let tabs = self
            .workspaces
            .iter()
            .map(|workspace| self.build_workspace_tab(workspace, pinned_id.as_deref(), &close_tooltip, cx))
            .collect::<Vec<_>>();

        let tab_connections = self
            .workspaces
            .iter()
            .map(|workspace| {
                let is_pinned = pinned_id.as_deref() == Some(workspace.connection.id.as_str());
                (workspace.connection.clone(), is_pinned)
            })
            .collect::<Vec<_>>();
        let busy = self.pending_connect.is_some()
            || self.pending_editor_load_request.is_some()
            || self.delete.is_pending()
            || self.pending_disconnect.is_some();
        let shell = cx.entity().downgrade();

        TabBar::new("connection-workspace-tabs")
            .folder()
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
            .context_menu(move |index, menu: PopupMenu, _, _| {
                let Some((connection, is_pinned)) = tab_connections.get(index) else {
                    return menu;
                };
                populate_workspace_context_menu(menu, connection, *is_pinned, busy, &shell)
            })
    }

    pub(super) fn render_workspace_feedback(&self, cx: &mut Context<Self>) -> AnyElement {
        if self.pending_disconnect.is_some() {
            return self.render_workspace_message("Disconnecting connection…", cx.theme().muted_foreground);
        }
        if let Some((_, message)) = &self.workspace_close_error {
            return self.render_close_notice(message, cx.theme().danger, false, cx);
        }
        if self.workspace_close_when_done.is_some() {
            return self.render_close_notice(
                "This connection will close once the current work finishes.",
                cx.theme().muted_foreground,
                false,
                cx,
            );
        }
        // The notice disappears on its own once the blocking work has finished.
        if let Some(message) = self
            .workspace_close_blocked
            .as_deref()
            .and_then(|id| self.close_blocker(id, cx))
        {
            return self.render_close_notice(message, cx.theme().warning, true, cx);
        }
        let Some(connection_id) = self.workspace_close_confirmation.as_deref() else {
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

    fn render_close_notice(
        &self,
        message: &str,
        color: gpui_kit::Hsla,
        offer_close_when_done: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut actions = div().flex().items_center().gap_1();
        if offer_close_when_done {
            actions = actions.child(
                Button::new("close-workspace-when-done")
                    .outline()
                    .small()
                    .label("Close when done")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.close_workspace_when_done();
                        cx.notify();
                    })),
            );
        }
        actions = actions.child(
            Button::new("dismiss-workspace-close-notice")
                .ghost()
                .small()
                .icon(LucideIcon::X)
                .tooltip("Dismiss")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.dismiss_close_notice();
                    cx.notify();
                })),
        );
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .px_3()
            .py_1()
            .border_b_1()
            .border_color(color)
            .text_size(tokens::text_caption())
            .child(Label::new(message.to_owned()).text_color(color))
            .child(actions)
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
                    .label("Disconnect and discard")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.confirm_close_workspace(cx);
                        cx.notify();
                    })),
            )
            .child(
                Button::new("keep-connection-workspace")
                    .secondary()
                    .label("Keep workspace")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.cancel_close_workspace();
                        cx.notify();
                    })),
            )
            .into_any_element()
    }
}
