use db_pro_core::domain::{event_trigger, fdw, replication};
use db_pro_protocol::UiCommand;
use gpui_kit::Context;

use super::{DbObjectsConfirmation, DbObjectsPanel, DbObjectsSection};

impl DbObjectsPanel {
    pub(super) fn select_section(&mut self, section: DbObjectsSection, cx: &mut Context<Self>) {
        self.active_section = section;
        self.confirmation = None;
        self.error = None;
        self.ensure_loaded(cx);
        cx.notify();
    }

    pub(super) fn refresh_active(&mut self, cx: &mut Context<Self>) {
        match self.active_section {
            DbObjectsSection::Fdw => self.refresh_fdw(cx),
            DbObjectsSection::Replication => self.refresh_replication(cx),
            DbObjectsSection::EventTriggers => self.refresh_event_triggers(cx),
        }
    }

    pub(super) fn refresh_fdw(&mut self, cx: &mut Context<Self>) {
        if self.fdw_request.is_some() {
            return;
        }
        let request_id = self.bridge.next_request_id();
        if self.dispatch(UiCommand::ListFdwInventory {
            request_id,
            connection_id: self.connection.id.clone(),
        }) {
            self.fdw_request = Some(request_id);
        }
        cx.notify();
    }

    pub(super) fn refresh_replication(&mut self, cx: &mut Context<Self>) {
        if self.replication_request.is_some() {
            return;
        }
        let request_id = self.bridge.next_request_id();
        if self.dispatch(UiCommand::ListReplicationInventory {
            request_id,
            connection_id: self.connection.id.clone(),
        }) {
            self.replication_request = Some(request_id);
        }
        cx.notify();
    }

    pub(super) fn refresh_event_triggers(&mut self, cx: &mut Context<Self>) {
        if self.event_trigger_request.is_some() {
            return;
        }
        let request_id = self.bridge.next_request_id();
        if self.dispatch(UiCommand::ListEventTriggers {
            request_id,
            connection_id: self.connection.id.clone(),
        }) {
            self.event_trigger_request = Some(request_id);
        }
        cx.notify();
    }

    pub(super) fn prepare_create_fdw_server(&mut self, cx: &mut Context<Self>) {
        let name = Self::input_value(&self.fdw_name, cx).trim().to_owned();
        let fdw_name = Self::input_value(&self.fdw_wrapper, cx).trim().to_owned();
        let host = Self::input_value(&self.fdw_host, cx).trim().to_owned();
        let dbname = Self::input_value(&self.fdw_dbname, cx).trim().to_owned();
        let port = Self::input_value(&self.fdw_port, cx).trim().to_owned();
        match fdw::preview_create_server(&name, &fdw_name, &host, &dbname, &port) {
            Ok(sql) => {
                self.error = None;
                self.notice = None;
                self.confirmation = Some(DbObjectsConfirmation::CreateFdwServer {
                    name,
                    fdw: fdw_name,
                    host,
                    dbname,
                    port,
                    sql,
                });
            }
            Err(message) => self.error = Some(format!("Invalid foreign server: {message}")),
        }
        cx.notify();
    }

    pub(super) fn request_drop_fdw_server(&mut self, name: String, cx: &mut Context<Self>) {
        match fdw::preview_drop_server(&name, true) {
            Ok(sql) => {
                self.error = None;
                self.notice = None;
                self.confirmation = Some(DbObjectsConfirmation::DropFdwServer { name, sql });
            }
            Err(message) => self.error = Some(format!("Invalid foreign server: {message}")),
        }
        cx.notify();
    }

    pub(super) fn prepare_create_publication(&mut self, cx: &mut Context<Self>) {
        let name = Self::input_value(&self.publication_name, cx).trim().to_owned();
        match replication::preview_create_publication_all(&name) {
            Ok(sql) => {
                self.error = None;
                self.notice = None;
                self.confirmation = Some(DbObjectsConfirmation::CreatePublication { name, sql });
            }
            Err(message) => self.error = Some(format!("Invalid publication: {message}")),
        }
        cx.notify();
    }

    pub(super) fn request_drop_publication(&mut self, name: String, cx: &mut Context<Self>) {
        match replication::preview_drop_publication(&name) {
            Ok(sql) => {
                self.error = None;
                self.notice = None;
                self.confirmation = Some(DbObjectsConfirmation::DropPublication { name, sql });
            }
            Err(message) => self.error = Some(format!("Invalid publication: {message}")),
        }
        cx.notify();
    }

    pub(super) fn request_drop_subscription(&mut self, name: String, cx: &mut Context<Self>) {
        match replication::preview_drop_subscription(&name) {
            Ok(sql) => {
                self.error = None;
                self.notice = None;
                self.confirmation = Some(DbObjectsConfirmation::DropSubscription { name, sql });
            }
            Err(message) => self.error = Some(format!("Invalid subscription: {message}")),
        }
        cx.notify();
    }

    pub(super) fn prepare_create_event_trigger(&mut self, cx: &mut Context<Self>) {
        let name = Self::input_value(&self.trigger_name, cx).trim().to_owned();
        let event = Self::input_value(&self.trigger_event, cx).trim().to_owned();
        let function_ref = Self::input_value(&self.trigger_function, cx).trim().to_owned();
        let tags_csv = Self::input_value(&self.trigger_tags, cx).trim().to_owned();
        match event_trigger::preview_create_event_trigger(&name, &event, &function_ref, &tags_csv) {
            Ok(sql) => {
                self.error = None;
                self.notice = None;
                self.confirmation = Some(DbObjectsConfirmation::CreateEventTrigger {
                    name,
                    event,
                    function_ref,
                    tags_csv,
                    sql,
                });
            }
            Err(message) => self.error = Some(format!("Invalid event trigger: {message}")),
        }
        cx.notify();
    }

    pub(super) fn request_alter_event_trigger(&mut self, name: String, mode: &'static str, cx: &mut Context<Self>) {
        match event_trigger::preview_alter_event_trigger(&name, mode) {
            Ok(sql) => {
                self.error = None;
                self.notice = None;
                self.confirmation = Some(DbObjectsConfirmation::AlterEventTrigger {
                    name,
                    mode: mode.to_owned(),
                    sql,
                });
            }
            Err(message) => self.error = Some(format!("Invalid event trigger alter: {message}")),
        }
        cx.notify();
    }

    pub(super) fn request_drop_event_trigger(&mut self, name: String, cx: &mut Context<Self>) {
        match event_trigger::preview_drop_event_trigger(&name) {
            Ok(sql) => {
                self.error = None;
                self.notice = None;
                self.confirmation = Some(DbObjectsConfirmation::DropEventTrigger { name, sql });
            }
            Err(message) => self.error = Some(format!("Invalid event trigger: {message}")),
        }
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
            DbObjectsConfirmation::CreateFdwServer {
                name,
                fdw,
                host,
                dbname,
                port,
                ..
            } => UiCommand::CreateFdwServer {
                request_id,
                connection_id,
                name,
                fdw,
                host,
                dbname,
                port,
                confirmed: true,
            },
            DbObjectsConfirmation::DropFdwServer { name, .. } => UiCommand::DropFdwServer {
                request_id,
                connection_id,
                name,
                cascade: true,
                confirmed: true,
            },
            DbObjectsConfirmation::CreatePublication { name, .. } => UiCommand::CreatePublicationAll {
                request_id,
                connection_id,
                name,
                confirmed: true,
            },
            DbObjectsConfirmation::DropPublication { name, .. } => UiCommand::DropPublication {
                request_id,
                connection_id,
                name,
                confirmed: true,
            },
            DbObjectsConfirmation::DropSubscription { name, .. } => UiCommand::DropSubscription {
                request_id,
                connection_id,
                name,
                confirmed: true,
            },
            DbObjectsConfirmation::CreateEventTrigger {
                name,
                event,
                function_ref,
                tags_csv,
                ..
            } => UiCommand::CreateEventTrigger {
                request_id,
                connection_id,
                name,
                event,
                function_ref,
                tags_csv,
                confirmed: true,
            },
            DbObjectsConfirmation::AlterEventTrigger { name, mode, .. } => UiCommand::AlterEventTrigger {
                request_id,
                connection_id,
                name,
                mode,
                confirmed: true,
            },
            DbObjectsConfirmation::DropEventTrigger { name, .. } => UiCommand::DropEventTrigger {
                request_id,
                connection_id,
                name,
                confirmed: true,
            },
        };
        self.send_mutation(request_id, command);
        cx.notify();
    }
}
