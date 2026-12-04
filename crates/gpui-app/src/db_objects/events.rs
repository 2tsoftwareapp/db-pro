use db_pro_protocol::{RequestId, UiEvent};
use gpui_kit::Context;

use super::DbObjectsPanel;

impl DbObjectsPanel {
    pub(crate) fn on_event(&mut self, event: &UiEvent, cx: &mut Context<Self>) -> bool {
        let handled = match event {
            UiEvent::FdwInventoryLoaded {
                request_id,
                connection_id,
                inventory,
            } if self.fdw_request == Some(*request_id) && connection_id == &self.connection.id => {
                self.fdw_request = None;
                self.fdw_inventory = Some(inventory.clone());
                true
            }
            UiEvent::ReplicationInventoryLoaded {
                request_id,
                connection_id,
                inventory,
            } if self.replication_request == Some(*request_id) && connection_id == &self.connection.id => {
                self.replication_request = None;
                self.replication_inventory = Some(inventory.clone());
                true
            }
            UiEvent::EventTriggerInventoryLoaded {
                request_id,
                connection_id,
                inventory,
            } if self.event_trigger_request == Some(*request_id) && connection_id == &self.connection.id => {
                self.event_trigger_request = None;
                self.event_trigger_inventory = Some(inventory.clone());
                true
            }
            UiEvent::FdwActionCompleted {
                request_id,
                action,
                name,
            } if self.action_request == Some(*request_id) => {
                self.action_request = None;
                self.notice = Some(format!("{} completed for `{name}`.", action.replace('_', " ")));
                self.refresh_fdw(cx);
                true
            }
            UiEvent::ReplicationActionCompleted {
                request_id,
                action,
                name,
            } if self.action_request == Some(*request_id) => {
                self.action_request = None;
                self.notice = Some(format!("{} completed for `{name}`.", action.replace('_', " ")));
                self.refresh_replication(cx);
                true
            }
            UiEvent::EventTriggerActionCompleted {
                request_id,
                action,
                name,
            } if self.action_request == Some(*request_id) => {
                self.action_request = None;
                self.notice = Some(format!("{} completed for `{name}`.", action.replace('_', " ")));
                self.refresh_event_triggers(cx);
                true
            }
            UiEvent::QueryFailed { request_id, message } => self.on_failure(*request_id, message),
            _ => false,
        };
        if handled {
            cx.notify();
        }
        handled
    }

    fn on_failure(&mut self, request_id: RequestId, message: &str) -> bool {
        let mut handled = false;
        if self.fdw_request == Some(request_id) {
            self.fdw_request = None;
            handled = true;
        }
        if self.replication_request == Some(request_id) {
            self.replication_request = None;
            handled = true;
        }
        if self.event_trigger_request == Some(request_id) {
            self.event_trigger_request = None;
            handled = true;
        }
        if self.action_request == Some(request_id) {
            self.action_request = None;
            handled = true;
        }
        if handled {
            self.error = Some(message.to_owned());
        }
        handled
    }
}
