use db_pro_core::domain::user::{Privilege, PrivilegeObjectKind, RoleAttributes};
use db_pro_protocol::UiCommand;
use gpui_kit::{Context, Window};

use super::{SecurityConfirmation, SecurityPanel};

impl SecurityPanel {
    pub(super) fn select_role(&mut self, role: String, cx: &mut Context<Self>) {
        self.selected_role = Some(role.clone());
        self.confirmation = None;
        self.notice = None;
        self.load_role_details(&role, cx);
    }

    pub(super) fn load_role_details(&mut self, role: &str, cx: &mut Context<Self>) {
        self.privileges = None;
        self.effective_privileges = None;
        self.memberships = None;
        self.privileges_request = None;
        self.effective_privileges_request = None;
        self.memberships_request = None;
        let privileges_request = self.bridge.next_request_id();
        if self.dispatch(UiCommand::ListPrivileges {
            request_id: privileges_request,
            connection_id: self.connection.id.clone(),
            role_name: role.to_owned(),
        }) {
            self.privileges_request = Some(privileges_request);
        }
        let effective_request = self.bridge.next_request_id();
        if self.dispatch(UiCommand::ListEffectivePrivileges {
            request_id: effective_request,
            connection_id: self.connection.id.clone(),
            role_name: role.to_owned(),
        }) {
            self.effective_privileges_request = Some(effective_request);
        }
        let memberships_request = self.bridge.next_request_id();
        if self.dispatch(UiCommand::ListMemberships {
            request_id: memberships_request,
            connection_id: self.connection.id.clone(),
            member: role.to_owned(),
        }) {
            self.memberships_request = Some(memberships_request);
        }
        cx.notify();
    }

    pub(super) fn create_role(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(input) = self.new_role.clone() else {
            return;
        };
        let name = input.read(cx).value().trim().to_owned();
        if name.is_empty() {
            self.error = Some("Enter a role name.".to_owned());
            cx.notify();
            return;
        }
        let request_id = self.bridge.next_request_id();
        if self.send_mutation(
            request_id,
            UiCommand::CreateRole {
                request_id,
                connection_id: self.connection.id.clone(),
                name,
                login: self.new_role_login,
            },
        ) {
            Self::clear_input(&input, window, cx);
        }
        cx.notify();
    }

    pub(super) fn request_drop_role(&mut self, role: String, cx: &mut Context<Self>) {
        self.confirmation = Some(SecurityConfirmation::DropRole { role });
        self.notice = None;
        cx.notify();
    }

    pub(super) fn alter_role(&mut self, attributes: RoleAttributes, cx: &mut Context<Self>) {
        let Some(role) = self.selected_role.clone() else {
            return;
        };
        if attributes.createdb == Some(true) || attributes.createrole == Some(true) {
            self.confirmation = Some(SecurityConfirmation::EnableAttribute { role, attributes });
            cx.notify();
            return;
        }
        self.send_alter_role(role, attributes, cx);
    }

    fn send_alter_role(&mut self, role: String, attributes: RoleAttributes, cx: &mut Context<Self>) {
        let request_id = self.bridge.next_request_id();
        self.send_mutation(
            request_id,
            UiCommand::AlterRole {
                request_id,
                connection_id: self.connection.id.clone(),
                name: role,
                attributes,
            },
        );
        cx.notify();
    }

    pub(super) fn update_password(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(role) = self.selected_role.clone() else {
            return;
        };
        let Some(input) = self.password.clone() else {
            return;
        };
        let password = input.read(cx).value().to_string();
        if password.is_empty() {
            self.error = Some("Enter a password.".to_owned());
            cx.notify();
            return;
        }
        let request_id = self.bridge.next_request_id();
        if self.send_mutation(
            request_id,
            UiCommand::UpdateRolePassword {
                request_id,
                connection_id: self.connection.id.clone(),
                name: role,
                password,
            },
        ) {
            input.update(cx, |input, cx| {
                input.set_value("", window, cx);
                input.set_masked(true, window, cx);
            });
        }
        cx.notify();
    }

    pub(super) fn grant_membership(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(member) = self.selected_role.clone() else {
            return;
        };
        let Some(input) = self.membership_role.clone() else {
            return;
        };
        let role = input.read(cx).value().trim().to_owned();
        if role.is_empty() {
            self.error = Some("Enter the role to grant.".to_owned());
            cx.notify();
            return;
        }
        let request_id = self.bridge.next_request_id();
        if self.send_mutation(
            request_id,
            UiCommand::GrantMembership {
                request_id,
                connection_id: self.connection.id.clone(),
                role,
                member,
            },
        ) {
            Self::clear_input(&input, window, cx);
        }
        cx.notify();
    }

    pub(super) fn request_revoke_membership(&mut self, role: String, member: String, cx: &mut Context<Self>) {
        self.confirmation = Some(SecurityConfirmation::RevokeMembership { role, member });
        self.notice = None;
        cx.notify();
    }

    /// Opens the grant preflight (Stitch screen 71): the statement only runs
    /// once the user reviews it and confirms, mirroring `request_drop_role`
    /// and friends instead of granting immediately.
    pub(super) fn request_grant_privilege(&mut self, cx: &mut Context<Self>) {
        let Some(role) = self.selected_role.clone() else {
            return;
        };
        let schema = Self::input_value(&self.grant_schema, cx).trim().to_owned();
        let object_name = Self::input_value(&self.grant_object, cx).trim().to_owned();
        let privilege = Self::input_value(&self.grant_privilege, cx).trim().to_owned();
        if object_name.is_empty() || privilege.is_empty() {
            self.error = Some("Enter an object name and privilege.".to_owned());
            cx.notify();
            return;
        }
        if matches!(
            self.grant_kind,
            PrivilegeObjectKind::Table | PrivilegeObjectKind::Sequence
        ) && schema.is_empty()
        {
            self.error = Some("Enter a schema for table and sequence privileges.".to_owned());
            cx.notify();
            return;
        }
        self.error = None;
        self.notice = None;
        self.confirmation = Some(SecurityConfirmation::GrantPrivilege {
            role,
            object_kind: self.grant_kind,
            schema,
            object_name,
            privilege,
            with_grant_option: self.grant_with_option,
        });
        cx.notify();
    }

    pub(super) fn request_revoke_privilege(&mut self, role: String, privilege: Privilege, cx: &mut Context<Self>) {
        self.confirmation = Some(SecurityConfirmation::RevokePrivilege { role, privilege });
        self.notice = None;
        cx.notify();
    }

    pub(super) fn dismiss_confirmation(&mut self, cx: &mut Context<Self>) {
        self.confirmation = None;
        cx.notify();
    }

    pub(super) fn confirm_action(&mut self, cx: &mut Context<Self>) {
        let Some(pending) = self.confirmation.take() else {
            return;
        };
        let request_id = self.bridge.next_request_id();
        let connection_id = self.connection.id.clone();
        let command = match pending {
            SecurityConfirmation::DropRole { role } => UiCommand::DropRole {
                request_id,
                connection_id,
                name: role,
            },
            SecurityConfirmation::EnableAttribute { role, attributes } => UiCommand::AlterRole {
                request_id,
                connection_id,
                name: role,
                attributes,
            },
            SecurityConfirmation::RevokeMembership { role, member } => UiCommand::RevokeMembership {
                request_id,
                connection_id,
                role,
                member,
            },
            SecurityConfirmation::RevokePrivilege { role, privilege } => UiCommand::RevokePrivilege {
                request_id,
                connection_id,
                role_name: role,
                object_kind: privilege.object_kind,
                schema: privilege.schema,
                object_name: privilege.object_name,
                privilege: privilege.privilege_type,
            },
            SecurityConfirmation::GrantPrivilege {
                role,
                object_kind,
                schema,
                object_name,
                privilege,
                with_grant_option,
            } => UiCommand::GrantPrivilege {
                request_id,
                connection_id,
                role_name: role,
                object_kind,
                schema,
                object_name,
                privilege,
                with_grant_option,
            },
        };
        self.send_mutation(request_id, command);
        cx.notify();
    }
}
