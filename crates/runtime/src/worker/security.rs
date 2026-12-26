use super::*;

pub(super) struct GrantPrivilegeArgs {
    pub(super) request_id: RuntimeRequestId,
    pub(super) connection_id: String,
    pub(super) role_name: String,
    pub(super) object_kind: db_pro_core::domain::user::PrivilegeObjectKind,
    pub(super) schema: String,
    pub(super) object_name: String,
    pub(super) privilege: String,
    pub(super) with_grant_option: bool,
}

pub(super) struct RevokePrivilegeArgs {
    pub(super) request_id: RuntimeRequestId,
    pub(super) connection_id: String,
    pub(super) role_name: String,
    pub(super) object_kind: db_pro_core::domain::user::PrivilegeObjectKind,
    pub(super) schema: String,
    pub(super) object_name: String,
    pub(super) privilege: String,
}

impl Worker {
    pub(super) fn list_users(&self, request_id: RuntimeRequestId, connection_id: String) {
        let user_api = self.runtime.user_api();
        let event_tx = self.event_tx.clone();
        tokio::spawn(async move {
            let event = match user_api.list_users(&connection_id).await {
                Ok(users) => RuntimeEvent::UsersLoaded {
                    request_id,
                    connection_id,
                    users,
                },
                Err(error) => RuntimeEvent::Failed {
                    request_id,
                    message: error.message,
                },
            };
            let _ = event_tx.send(event).await;
        });
    }

    pub(super) fn create_role(&self, request_id: RuntimeRequestId, connection_id: String, name: String, login: bool) {
        let user_api = self.runtime.user_api();
        let event_tx = self.event_tx.clone();
        tokio::spawn(async move {
            let event = match user_api.create_role(&connection_id, &name, login).await {
                Ok(()) => RuntimeEvent::OperationCompleted {
                    request_id,
                    operation: "create_role",
                },
                Err(error) => RuntimeEvent::Failed {
                    request_id,
                    message: error.message,
                },
            };
            let _ = event_tx.send(event).await;
        });
    }

    pub(super) fn drop_role(&self, request_id: RuntimeRequestId, connection_id: String, name: String) {
        let user_api = self.runtime.user_api();
        let event_tx = self.event_tx.clone();
        tokio::spawn(async move {
            let event = match user_api.drop_role(&connection_id, &name).await {
                Ok(()) => RuntimeEvent::OperationCompleted {
                    request_id,
                    operation: "drop_role",
                },
                Err(error) => RuntimeEvent::Failed {
                    request_id,
                    message: error.message,
                },
            };
            let _ = event_tx.send(event).await;
        });
    }

    pub(super) fn list_privileges(&self, request_id: RuntimeRequestId, connection_id: String, role_name: String) {
        let user_api = self.runtime.user_api();
        let event_tx = self.event_tx.clone();
        tokio::spawn(async move {
            let event = match user_api.list_privileges(&connection_id, &role_name).await {
                Ok(privileges) => RuntimeEvent::PrivilegesLoaded {
                    request_id,
                    connection_id,
                    role_name,
                    privileges,
                },
                Err(error) => RuntimeEvent::Failed {
                    request_id,
                    message: error.message,
                },
            };
            let _ = event_tx.send(event).await;
        });
    }

    pub(super) fn list_effective_privileges(
        &self,
        request_id: RuntimeRequestId,
        connection_id: String,
        role_name: String,
    ) {
        let user_api = self.runtime.user_api();
        let event_tx = self.event_tx.clone();
        tokio::spawn(async move {
            let event = match user_api.list_effective_privileges(&connection_id, &role_name).await {
                Ok(privileges) => RuntimeEvent::EffectivePrivilegesLoaded {
                    request_id,
                    connection_id,
                    role_name,
                    privileges,
                },
                Err(error) => RuntimeEvent::Failed {
                    request_id,
                    message: error.message,
                },
            };
            let _ = event_tx.send(event).await;
        });
    }

    pub(super) fn list_table_rls(
        &self,
        request_id: RuntimeRequestId,
        connection_id: String,
        schema: String,
        table: String,
    ) {
        let rls_api = self.runtime.rls_api();
        let event_tx = self.event_tx.clone();
        tokio::spawn(async move {
            let event = match rls_api.table_rls_state(&connection_id, &schema, &table).await {
                Ok(state) => RuntimeEvent::TableRlsLoaded {
                    request_id,
                    connection_id,
                    state,
                },
                Err(error) => RuntimeEvent::Failed {
                    request_id,
                    message: error.message,
                },
            };
            let _ = event_tx.send(event).await;
        });
    }

    pub(super) fn alter_role(
        &self,
        request_id: RuntimeRequestId,
        connection_id: String,
        name: String,
        attributes: db_pro_core::domain::user::RoleAttributes,
    ) {
        let user_api = self.runtime.user_api();
        let event_tx = self.event_tx.clone();
        tokio::spawn(async move {
            let event = match user_api.alter_role(&connection_id, &name, attributes).await {
                Ok(()) => RuntimeEvent::OperationCompleted {
                    request_id,
                    operation: "alter_role",
                },
                Err(error) => RuntimeEvent::Failed {
                    request_id,
                    message: error.message,
                },
            };
            let _ = event_tx.send(event).await;
        });
    }

    pub(super) fn update_role_password(
        &self,
        request_id: RuntimeRequestId,
        connection_id: String,
        name: String,
        password: String,
    ) {
        let user_api = self.runtime.user_api();
        let event_tx = self.event_tx.clone();
        tokio::spawn(async move {
            // Do not include password in any event/log payload.
            let event = match user_api.update_password(&connection_id, &name, &password).await {
                Ok(()) => RuntimeEvent::OperationCompleted {
                    request_id,
                    operation: "update_role_password",
                },
                Err(error) => RuntimeEvent::Failed {
                    request_id,
                    message: error.message,
                },
            };
            drop(password);
            let _ = event_tx.send(event).await;
        });
    }

    pub(super) fn list_memberships(&self, request_id: RuntimeRequestId, connection_id: String, member: String) {
        let user_api = self.runtime.user_api();
        let event_tx = self.event_tx.clone();
        tokio::spawn(async move {
            let event = match user_api.list_memberships(&connection_id, &member).await {
                Ok(memberships) => RuntimeEvent::MembershipsLoaded {
                    request_id,
                    connection_id,
                    member,
                    memberships,
                },
                Err(error) => RuntimeEvent::Failed {
                    request_id,
                    message: error.message,
                },
            };
            let _ = event_tx.send(event).await;
        });
    }

    pub(super) fn grant_membership(
        &self,
        request_id: RuntimeRequestId,
        connection_id: String,
        role: String,
        member: String,
    ) {
        let user_api = self.runtime.user_api();
        let event_tx = self.event_tx.clone();
        tokio::spawn(async move {
            let event = match user_api.grant_membership(&connection_id, &role, &member).await {
                Ok(()) => RuntimeEvent::OperationCompleted {
                    request_id,
                    operation: "grant_membership",
                },
                Err(error) => RuntimeEvent::Failed {
                    request_id,
                    message: error.message,
                },
            };
            let _ = event_tx.send(event).await;
        });
    }

    pub(super) fn revoke_membership(
        &self,
        request_id: RuntimeRequestId,
        connection_id: String,
        role: String,
        member: String,
    ) {
        let user_api = self.runtime.user_api();
        let event_tx = self.event_tx.clone();
        tokio::spawn(async move {
            let event = match user_api.revoke_membership(&connection_id, &role, &member).await {
                Ok(()) => RuntimeEvent::OperationCompleted {
                    request_id,
                    operation: "revoke_membership",
                },
                Err(error) => RuntimeEvent::Failed {
                    request_id,
                    message: error.message,
                },
            };
            let _ = event_tx.send(event).await;
        });
    }

    pub(super) fn grant_privilege(&self, args: GrantPrivilegeArgs) {
        let GrantPrivilegeArgs {
            request_id,
            connection_id,
            role_name,
            object_kind,
            schema,
            object_name,
            privilege,
            with_grant_option,
        } = args;
        let user_api = self.runtime.user_api();
        let event_tx = self.event_tx.clone();
        tokio::spawn(async move {
            let event = match user_api
                .grant_privilege(
                    &connection_id,
                    &role_name,
                    object_kind,
                    &schema,
                    &object_name,
                    &privilege,
                    with_grant_option,
                )
                .await
            {
                Ok(()) => RuntimeEvent::OperationCompleted {
                    request_id,
                    operation: "grant_privilege",
                },
                Err(error) => RuntimeEvent::Failed {
                    request_id,
                    message: error.message,
                },
            };
            let _ = event_tx.send(event).await;
        });
    }

    pub(super) fn revoke_privilege(&self, args: RevokePrivilegeArgs) {
        let RevokePrivilegeArgs {
            request_id,
            connection_id,
            role_name,
            object_kind,
            schema,
            object_name,
            privilege,
        } = args;
        let user_api = self.runtime.user_api();
        let event_tx = self.event_tx.clone();
        tokio::spawn(async move {
            let event = match user_api
                .revoke_privilege(
                    &connection_id,
                    &role_name,
                    object_kind,
                    &schema,
                    &object_name,
                    &privilege,
                )
                .await
            {
                Ok(()) => RuntimeEvent::OperationCompleted {
                    request_id,
                    operation: "revoke_privilege",
                },
                Err(error) => RuntimeEvent::Failed {
                    request_id,
                    message: error.message,
                },
            };
            let _ = event_tx.send(event).await;
        });
    }
}
