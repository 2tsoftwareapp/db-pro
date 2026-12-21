//! Connection menu action dispatch and connection filter state.

use db_pro_protocol::UiConnectionSummary;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{AppContext as _, ClipboardItem, Context, Entity, Subscription, Window};

use super::connection_menu::{connection_uri, ConnectionMenuAction};
use super::i18n::tr;
use super::workspace_section::WorkspaceSection;
use super::MigrationShell;

#[derive(Default)]
pub(super) struct ConnectionFilter {
    search: Option<(Entity<InputState>, Subscription)>,
}

impl MigrationShell {
    pub(super) fn ensure_connection_filter_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.connection_filter.search.is_some() {
            return;
        }
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(tr("gpui.connections_filter_placeholder")));
        let subscription = cx.subscribe(&input, |_, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        });
        self.connection_filter.search = Some((input, subscription));
    }

    pub(super) fn run_connection_menu_action(
        &mut self,
        action: ConnectionMenuAction,
        connection: &UiConnectionSummary,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use ConnectionMenuAction as Action;

        match action {
            Action::Open | Action::GoTo => self.open_connection(connection.clone(), cx),
            Action::NewQuery => {
                if let Some(query) = self
                    .workspaces
                    .iter()
                    .find(|workspace| workspace.connection.id == connection.id)
                    .map(|workspace| workspace.query.clone())
                {
                    self.select_workspace(&connection.id);
                    query.update(cx, |query, cx| query.open_sql("", window, cx));
                    self.show_section(WorkspaceSection::Query, cx);
                    cx.notify();
                }
            }
            Action::Disconnect => {
                if self
                    .workspaces
                    .iter()
                    .any(|workspace| workspace.connection.id == connection.id)
                {
                    self.select_workspace(&connection.id);
                    self.request_close_active_workspace(cx);
                    cx.notify();
                }
            }
            Action::Edit => self.open_edit_connection(connection.id.clone(), cx),
            Action::Duplicate => self.open_duplicate_connection(connection.id.clone(), cx),
            Action::TogglePin => self.toggle_pinned_default_connection(connection.id.clone(), cx),
            Action::CopyName => cx.write_to_clipboard(ClipboardItem::new_string(connection.name.clone())),
            Action::CopyUri => cx.write_to_clipboard(ClipboardItem::new_string(connection_uri(connection))),
            Action::Delete => self.request_delete_connection(connection.id.clone(), cx),
        }
    }
}
