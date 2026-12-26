use db_pro_protocol::{RequestId, UiEvent};
use gpui_kit::Context;

use super::SecurityPanel;

impl SecurityPanel {
    pub(crate) fn on_event(&mut self, event: &UiEvent, cx: &mut Context<Self>) -> bool {
        let handled = match event {
            UiEvent::UsersLoaded {
                request_id,
                connection_id,
                users,
            } if self.users_request == Some(*request_id) && connection_id == &self.connection.id => {
                self.handle_users_loaded(users);
                true
            }
            UiEvent::PrivilegesLoaded {
                request_id,
                connection_id,
                privileges,
                ..
            } if self.privileges_request == Some(*request_id) && connection_id == &self.connection.id => {
                self.privileges_request = None;
                self.privileges = Some(privileges.clone());
                true
            }
            UiEvent::EffectivePrivilegesLoaded {
                request_id,
                connection_id,
                privileges,
                ..
            } if self.effective_privileges_request == Some(*request_id) && connection_id == &self.connection.id => {
                self.effective_privileges_request = None;
                self.effective_privileges = Some(privileges.clone());
                true
            }
            UiEvent::MembershipsLoaded {
                request_id,
                connection_id,
                memberships,
                ..
            } if self.memberships_request == Some(*request_id) && connection_id == &self.connection.id => {
                self.memberships_request = None;
                self.memberships = Some(memberships.clone());
                true
            }
            UiEvent::TableRlsLoaded {
                request_id,
                connection_id,
                state,
            } if self.rls_request == Some(*request_id) && connection_id == &self.connection.id => {
                self.rls_request = None;
                self.rls_state = Some(state.clone());
                true
            }
            UiEvent::OperationCompleted { request_id, operation }
                if self.action_request == Some(*request_id) && is_security_operation(operation) =>
            {
                self.handle_security_operation_completed(operation, cx);
                true
            }
            UiEvent::DdlCompleted { request_id, .. } if self.action_request == Some(*request_id) => {
                self.complete_rls_mutation(cx);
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

    fn handle_users_loaded(&mut self, users: &[super::DatabaseUser]) {
        self.users_request = None;
        self.users = Some(users.to_vec());
        if self
            .selected_role
            .as_ref()
            .is_some_and(|role| !users.iter().any(|user| user.name.as_str() == role.as_str()))
        {
            self.selected_role = None;
            self.privileges = None;
            self.effective_privileges = None;
            self.memberships = None;
        }
    }

    fn handle_security_operation_completed(&mut self, operation: &str, cx: &mut Context<Self>) {
        self.action_request = None;
        self.notice = Some(format!("{} completed.", operation.replace('_', " ")));
        self.refresh(cx);
        if let Some(role) = self.selected_role.clone() {
            self.load_role_details(&role, cx);
        }
    }

    fn on_failure(&mut self, request_id: RequestId, message: &str) -> bool {
        let mut handled = false;
        if self.users_request == Some(request_id) {
            self.users_request = None;
            handled = true;
        }
        if self.privileges_request == Some(request_id) {
            self.privileges_request = None;
            handled = true;
        }
        if self.effective_privileges_request == Some(request_id) {
            self.effective_privileges_request = None;
            handled = true;
        }
        if self.memberships_request == Some(request_id) {
            self.memberships_request = None;
            handled = true;
        }
        if self.rls_request == Some(request_id) {
            self.rls_request = None;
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

fn is_security_operation(operation: &str) -> bool {
    matches!(
        operation,
        "create_role"
            | "drop_role"
            | "alter_role"
            | "update_role_password"
            | "grant_membership"
            | "revoke_membership"
            | "grant_privilege"
            | "revoke_privilege"
    )
}
