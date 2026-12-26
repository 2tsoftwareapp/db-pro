//! Per-connection security administration: roles, memberships and privileges.

use db_pro_core::domain::rls::TableRlsState;
use db_pro_core::domain::user::{
    DatabaseUser, EffectivePrivilege, Privilege, PrivilegeObjectKind, RoleAttributes, RoleMembership,
};
use db_pro_protocol::{RequestId, TaskBridgeSender, UiCommand, UiConnectionSummary};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{App, AppContext as _, Context, Entity, Subscription, Window};

mod actions;
mod details_view;
mod events;
mod rls_actions;
mod rls_plan;
mod rls_view;
mod roles_view;
mod view;

const CHANNEL_CLOSED: &str = "Runtime command channel is closed";

#[derive(Clone, PartialEq, Eq)]
enum SecurityConfirmation {
    DropRole {
        role: String,
    },
    EnableAttribute {
        role: String,
        attributes: RoleAttributes,
    },
    RevokeMembership {
        role: String,
        member: String,
    },
    RevokePrivilege {
        role: String,
        privilege: Privilege,
    },
    GrantPrivilege {
        role: String,
        object_kind: PrivilegeObjectKind,
        schema: String,
        object_name: String,
        privilege: String,
        with_grant_option: bool,
    },
}

impl SecurityConfirmation {
    fn prompt(&self) -> String {
        match self {
            Self::DropRole { role } => format!("Drop role `{role}`? This cannot be undone."),
            Self::EnableAttribute { role, attributes } => {
                let flag = if attributes.createdb == Some(true) {
                    "CREATEDB"
                } else {
                    "CREATEROLE"
                };
                format!("Enable {flag} for `{role}`? This grants broad database administration capability.")
            }
            Self::RevokeMembership { role, member } => {
                format!("Revoke membership in `{role}` from `{member}`?")
            }
            Self::RevokePrivilege { role, privilege } => format!(
                "Revoke {} on {} from `{role}`?",
                privilege.privilege_type,
                privilege_target(privilege),
            ),
            Self::GrantPrivilege { .. } => "Review the generated statement, then execute the grant.".to_owned(),
        }
    }

    fn confirm_label(&self) -> &'static str {
        match self {
            Self::DropRole { .. } => "Drop role",
            Self::EnableAttribute { .. } => "Enable attribute",
            Self::RevokeMembership { .. } | Self::RevokePrivilege { .. } => "Revoke",
            Self::GrantPrivilege { .. } => "Execute grant",
        }
    }

    /// Preview of the `GRANT` statement the server will run. Display only —
    /// the server-side implementation does its own identifier quoting.
    fn grant_preview_sql(&self) -> Option<String> {
        let Self::GrantPrivilege {
            role,
            object_kind,
            schema,
            object_name,
            privilege,
            with_grant_option,
        } = self
        else {
            return None;
        };
        let object_name_is_empty = object_name.trim().is_empty();
        let schema = quote_preview_identifier(schema);
        let object_name = quote_preview_identifier(object_name);
        let role = quote_preview_identifier(role);
        let target = match object_kind {
            PrivilegeObjectKind::Table => format!("TABLE {schema}.{object_name}"),
            PrivilegeObjectKind::Sequence => format!("SEQUENCE {schema}.{object_name}"),
            PrivilegeObjectKind::Schema => {
                let schema_name = if object_name_is_empty { &schema } else { &object_name };
                format!("SCHEMA {schema_name}")
            }
            PrivilegeObjectKind::Database => format!("DATABASE {object_name}"),
        };
        let suffix = if *with_grant_option { " WITH GRANT OPTION" } else { "" };
        Some(format!("GRANT {privilege} ON {target} TO {role}{suffix};"))
    }
}

/// Quotes an identifier for display in the grant preview the same way
/// `PostgresUserManager::grant_privilege` quotes it server-side (double quotes,
/// doubling any embedded `"`), so the preview stays faithful for mixed-case or
/// special-character identifiers.
fn quote_preview_identifier(value: &str) -> String {
    format!(r#""{}""#, value.replace('"', "\"\""))
}

fn privilege_target(privilege: &Privilege) -> String {
    match privilege.object_kind {
        PrivilegeObjectKind::Database | PrivilegeObjectKind::Schema => privilege.object_name.clone(),
        PrivilegeObjectKind::Table | PrivilegeObjectKind::Sequence => {
            format!("{}.{}", privilege.schema, privilege.object_name)
        }
    }
}

pub(crate) struct SecurityPanel {
    bridge: TaskBridgeSender,
    connection: UiConnectionSummary,
    users: Option<Vec<DatabaseUser>>,
    selected_role: Option<String>,
    privileges: Option<Vec<Privilege>>,
    effective_privileges: Option<Vec<EffectivePrivilege>>,
    effective_privileges_request: Option<RequestId>,
    memberships: Option<Vec<RoleMembership>>,
    rls_state: Option<TableRlsState>,
    rls_request: Option<RequestId>,
    rls_schema: Option<Entity<InputState>>,
    rls_table: Option<Entity<InputState>>,
    rls_policy_name: Option<Entity<InputState>>,
    rls_command: Option<Entity<InputState>>,
    rls_roles: Option<Entity<InputState>>,
    rls_using: Option<Entity<InputState>>,
    rls_with_check: Option<Entity<InputState>>,
    rls_preview_sql: String,
    rls_preview_target: Option<String>,
    rls_confirm_apply: bool,
    rls_restrictive: bool,
    users_request: Option<RequestId>,
    privileges_request: Option<RequestId>,
    memberships_request: Option<RequestId>,
    action_request: Option<RequestId>,
    confirmation: Option<SecurityConfirmation>,
    show_system_roles: bool,
    new_role: Option<Entity<InputState>>,
    new_role_login: bool,
    password: Option<Entity<InputState>>,
    membership_role: Option<Entity<InputState>>,
    grant_kind: PrivilegeObjectKind,
    grant_schema: Option<Entity<InputState>>,
    grant_object: Option<Entity<InputState>>,
    grant_privilege: Option<Entity<InputState>>,
    grant_with_option: bool,
    input_subscriptions: Vec<Subscription>,
    notice: Option<String>,
    error: Option<String>,
}

impl SecurityPanel {
    pub(crate) fn new(bridge: TaskBridgeSender, connection: UiConnectionSummary) -> Self {
        Self {
            bridge,
            connection,
            users: None,
            selected_role: None,
            privileges: None,
            effective_privileges: None,
            effective_privileges_request: None,
            memberships: None,
            rls_state: None,
            rls_request: None,
            rls_schema: None,
            rls_table: None,
            rls_policy_name: None,
            rls_command: None,
            rls_roles: None,
            rls_using: None,
            rls_with_check: None,
            rls_preview_sql: String::new(),
            rls_preview_target: None,
            rls_confirm_apply: false,
            rls_restrictive: false,
            users_request: None,
            privileges_request: None,
            memberships_request: None,
            action_request: None,
            confirmation: None,
            show_system_roles: false,
            new_role: None,
            new_role_login: true,
            password: None,
            membership_role: None,
            grant_kind: PrivilegeObjectKind::Table,
            grant_schema: None,
            grant_object: None,
            grant_privilege: None,
            grant_with_option: false,
            input_subscriptions: Vec::new(),
            notice: None,
            error: None,
        }
    }

    /// Loads roles when the panel is first shown; later reloads are explicit.
    pub(crate) fn ensure_loaded(&mut self, cx: &mut Context<Self>) {
        if self.supports_security() && self.users.is_none() {
            self.refresh(cx);
        }
    }

    fn ensure_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.ensure_role_inputs(window, cx);
        self.ensure_rls_inputs(window, cx);
    }

    fn ensure_role_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        Self::ensure_input_slot(
            &mut self.new_role,
            &mut self.input_subscriptions,
            window,
            cx,
            |window, cx| InputState::new(window, cx).placeholder("Role name"),
        );
        Self::ensure_input_slot(
            &mut self.password,
            &mut self.input_subscriptions,
            window,
            cx,
            |window, cx| InputState::new(window, cx).placeholder("New password").masked(true),
        );
        Self::ensure_input_slot(
            &mut self.membership_role,
            &mut self.input_subscriptions,
            window,
            cx,
            |window, cx| InputState::new(window, cx).placeholder("Role to grant"),
        );
        Self::ensure_input_slot(
            &mut self.grant_schema,
            &mut self.input_subscriptions,
            window,
            cx,
            |window, cx| InputState::new(window, cx).placeholder("Schema"),
        );
        Self::ensure_input_slot(
            &mut self.grant_object,
            &mut self.input_subscriptions,
            window,
            cx,
            |window, cx| InputState::new(window, cx).placeholder("Object name"),
        );
        Self::ensure_input_slot(
            &mut self.grant_privilege,
            &mut self.input_subscriptions,
            window,
            cx,
            |window, cx| {
                InputState::new(window, cx)
                    .placeholder("Privilege (SELECT/USAGE/CONNECT/…)")
                    .default_value("SELECT")
            },
        );
    }

    fn ensure_rls_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        Self::ensure_input_slot(
            &mut self.rls_schema,
            &mut self.input_subscriptions,
            window,
            cx,
            |window, cx| {
                InputState::new(window, cx)
                    .placeholder("Schema")
                    .default_value("public")
            },
        );
        Self::ensure_input_slot(
            &mut self.rls_table,
            &mut self.input_subscriptions,
            window,
            cx,
            |window, cx| InputState::new(window, cx).placeholder("Table"),
        );
        Self::ensure_input_slot(
            &mut self.rls_policy_name,
            &mut self.input_subscriptions,
            window,
            cx,
            |window, cx| InputState::new(window, cx).placeholder("Policy name"),
        );
        Self::ensure_input_slot(
            &mut self.rls_command,
            &mut self.input_subscriptions,
            window,
            cx,
            |window, cx| {
                InputState::new(window, cx)
                    .placeholder("Command (ALL/SELECT/INSERT/UPDATE/DELETE)")
                    .default_value("SELECT")
            },
        );
        Self::ensure_input_slot(
            &mut self.rls_roles,
            &mut self.input_subscriptions,
            window,
            cx,
            |window, cx| InputState::new(window, cx).placeholder("Roles (comma; empty=PUBLIC)"),
        );
        Self::ensure_input_slot(
            &mut self.rls_using,
            &mut self.input_subscriptions,
            window,
            cx,
            |window, cx| InputState::new(window, cx).placeholder("USING expression"),
        );
        Self::ensure_input_slot(
            &mut self.rls_with_check,
            &mut self.input_subscriptions,
            window,
            cx,
            |window, cx| InputState::new(window, cx).placeholder("WITH CHECK expression"),
        );
    }

    fn ensure_input_slot(
        slot: &mut Option<Entity<InputState>>,
        subscriptions: &mut Vec<Subscription>,
        window: &mut Window,
        cx: &mut Context<Self>,
        build: impl FnOnce(&mut Window, &mut Context<InputState>) -> InputState,
    ) {
        if slot.is_none() {
            let state = cx.new(|cx| build(window, cx));
            let subscription = cx.subscribe(&state, |_, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            });
            *slot = Some(state);
            subscriptions.push(subscription);
        }
    }

    pub(super) fn supports_security(&self) -> bool {
        self.connection.driver == "PostgreSQL"
    }

    pub(super) fn refresh(&mut self, cx: &mut Context<Self>) {
        if self.users_request.is_some() {
            return;
        }
        let request_id = self.bridge.next_request_id();
        let command = UiCommand::ListUsers {
            request_id,
            connection_id: self.connection.id.clone(),
        };
        if self.dispatch(command) {
            self.users_request = Some(request_id);
        }
        cx.notify();
    }

    pub(super) fn dispatch(&mut self, command: UiCommand) -> bool {
        self.error = None;
        match self.bridge.send(command) {
            Ok(()) => true,
            Err(_) => {
                self.error = Some(CHANNEL_CLOSED.to_owned());
                false
            }
        }
    }

    pub(super) fn input_value(input: &Option<Entity<InputState>>, cx: &App) -> String {
        input
            .as_ref()
            .map(|input| input.read(cx).value().to_string())
            .unwrap_or_default()
    }

    pub(super) fn clear_input(input: &Entity<InputState>, window: &mut Window, cx: &mut Context<Self>) {
        input.update(cx, |input, cx| input.set_value("", window, cx));
    }

    pub(super) fn send_mutation(&mut self, request_id: RequestId, command: UiCommand) -> bool {
        if self.action_request.is_some() {
            return false;
        }
        if !self.dispatch(command) {
            return false;
        }
        self.action_request = Some(request_id);
        self.notice = None;
        true
    }

    pub(crate) fn mutation_busy(&self) -> bool {
        self.action_request.is_some()
    }
}
