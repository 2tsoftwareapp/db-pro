use db_pro_core::domain::{audit::AuditFilter, pg_settings::PgSettingsSnapshot};
use db_pro_protocol::{RequestId, TaskBridgeSender, UiCommand, UiConnectionSummary, UiEvent};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{App, AppContext as _, Context, Entity, Subscription, Window};
use std::collections::HashSet;

pub(crate) mod audit_export;
mod audit_view;
mod settings_view;
mod view;

const CHANNEL_CLOSED: &str = "Runtime command channel is closed";
const AUDIT_FETCH_LIMIT: usize = 100;

pub(crate) struct ServerAdminPanel {
    bridge: TaskBridgeSender,
    connection: UiConnectionSummary,
    pg_settings: Option<PgSettingsSnapshot>,
    pg_settings_request: Option<RequestId>,
    setting_action_request: Option<RequestId>,
    editing_setting: Option<String>,
    reset_confirmation: Option<String>,
    settings_error: Option<String>,
    audit_page: Option<db_pro_core::domain::audit::AuditPage>,
    audit_request: Option<RequestId>,
    audit_request_filter: Option<AuditFilter>,
    audit_applied_filter: Option<AuditFilter>,
    audit_page_index: usize,
    audit_error: Option<String>,
    audit_selected: HashSet<String>,
    audit_bookmarks: HashSet<String>,
    audit_export_pending: bool,
    notice: Option<String>,
    settings_filter: Option<Entity<InputState>>,
    setting_value: Option<Entity<InputState>>,
    audit_text_filter: Option<Entity<InputState>>,
    audit_database_filter: Option<Entity<InputState>>,
    audit_username_filter: Option<Entity<InputState>>,
    audit_severity_filter: Option<Entity<InputState>>,
    input_subscriptions: Vec<Subscription>,
}

impl ServerAdminPanel {
    pub(crate) fn new(bridge: TaskBridgeSender, connection: UiConnectionSummary) -> Self {
        Self {
            bridge,
            connection,
            pg_settings: None,
            pg_settings_request: None,
            setting_action_request: None,
            editing_setting: None,
            reset_confirmation: None,
            settings_error: None,
            audit_page: None,
            audit_request: None,
            audit_request_filter: None,
            audit_applied_filter: None,
            audit_page_index: 0,
            audit_error: None,
            audit_selected: HashSet::new(),
            audit_bookmarks: HashSet::new(),
            audit_export_pending: false,
            notice: None,
            settings_filter: None,
            setting_value: None,
            audit_text_filter: None,
            audit_database_filter: None,
            audit_username_filter: None,
            audit_severity_filter: None,
            input_subscriptions: Vec::new(),
        }
    }

    /// Loads the first settings snapshot and audit page when the panel is shown.
    pub(crate) fn mutation_busy(&self) -> bool {
        self.setting_action_request.is_some()
    }

    pub(crate) fn ensure_loaded(&mut self, cx: &mut Context<Self>) {
        if !self.supports_postgres() {
            return;
        }
        if self.pg_settings.is_none() && self.pg_settings_request.is_none() {
            self.refresh_settings(cx);
        }
        if self.audit_page.is_none() && self.audit_request.is_none() {
            self.refresh_audit(cx);
        }
    }

    fn supports_postgres(&self) -> bool {
        self.connection.driver == "PostgreSQL"
    }

    fn refresh_settings(&mut self, cx: &mut Context<Self>) {
        if self.pg_settings_request.is_some() || !self.supports_postgres() {
            return;
        }
        let request_id = self.bridge.next_request_id();
        let command = UiCommand::ListPgSettings {
            request_id,
            connection_id: self.connection.id.clone(),
        };
        self.settings_error = None;
        match self.bridge.send(command) {
            Ok(()) => self.pg_settings_request = Some(request_id),
            Err(_) => self.settings_error = Some(CHANNEL_CLOSED.to_owned()),
        }
        cx.notify();
    }

    fn refresh_audit(&mut self, cx: &mut Context<Self>) {
        if self.audit_request.is_some() || !self.supports_postgres() {
            return;
        }
        let filter = self.audit_filter(cx);
        let request_id = self.bridge.next_request_id();
        let command = UiCommand::AuditEventsLoad {
            request_id,
            connection_id: self.connection.id.clone(),
            filter: filter.clone(),
            limit: Some(AUDIT_FETCH_LIMIT),
        };
        self.audit_error = None;
        match self.bridge.send(command) {
            Ok(()) => {
                self.audit_request = Some(request_id);
                self.audit_request_filter = Some(filter);
            }
            Err(_) => self.audit_error = Some(CHANNEL_CLOSED.to_owned()),
        }
        cx.notify();
    }

    fn audit_filter(&self, cx: &App) -> AuditFilter {
        let value = |input: &Option<Entity<InputState>>| {
            input
                .as_ref()
                .map(|input| input.read(cx).value().to_string())
                .unwrap_or_default()
        };
        AuditFilter {
            text: value(&self.audit_text_filter),
            database: value(&self.audit_database_filter),
            username: value(&self.audit_username_filter),
            severity: value(&self.audit_severity_filter),
            command_tag: String::new(),
        }
    }

    fn set_session_setting(&mut self, name: String, value: String, cx: &mut Context<Self>) {
        if self.setting_action_request.is_some() {
            return;
        }
        if let Err(error) = db_pro_core::domain::pg_settings::preview_session_set(&name, &value) {
            self.settings_error = Some(error);
            cx.notify();
            return;
        }
        let request_id = self.bridge.next_request_id();
        let command = UiCommand::SetPgSettingSession {
            request_id,
            connection_id: self.connection.id.clone(),
            name,
            value,
        };
        self.settings_error = None;
        match self.bridge.send(command) {
            Ok(()) => self.setting_action_request = Some(request_id),
            Err(_) => self.settings_error = Some(CHANNEL_CLOSED.to_owned()),
        }
        cx.notify();
    }

    fn confirm_reset(&mut self, cx: &mut Context<Self>) {
        if self.setting_action_request.is_some() {
            return;
        }
        let Some(name) = self.reset_confirmation.take() else {
            return;
        };
        let request_id = self.bridge.next_request_id();
        let command = UiCommand::ResetPgSettingSession {
            request_id,
            connection_id: self.connection.id.clone(),
            name,
        };
        self.settings_error = None;
        match self.bridge.send(command) {
            Ok(()) => self.setting_action_request = Some(request_id),
            Err(_) => self.settings_error = Some(CHANNEL_CLOSED.to_owned()),
        }
        cx.notify();
    }

    pub(crate) fn on_event(&mut self, event: &UiEvent, cx: &mut Context<Self>) -> bool {
        let handled = match event {
            UiEvent::PgSettingsLoaded {
                request_id,
                connection_id,
                snapshot,
            } if self.pg_settings_request == Some(*request_id) && connection_id == &self.connection.id => {
                self.pg_settings_request = None;
                self.pg_settings = Some(snapshot.clone());
                true
            }
            UiEvent::AuditPageLoaded {
                request_id,
                connection_id,
                page,
            } if self.audit_request == Some(*request_id) && connection_id == &self.connection.id => {
                self.audit_request = None;
                self.audit_selected
                    .retain(|selected| page.events.iter().any(|event| event.id == *selected));
                self.audit_bookmarks
                    .retain(|bookmarked| page.events.iter().any(|event| event.id == *bookmarked));
                self.audit_page = Some(page.clone());
                self.audit_page_index = 0;
                self.audit_applied_filter = self.audit_request_filter.take();
                true
            }
            UiEvent::PgSettingActionCompleted {
                request_id,
                action,
                name,
            } if self.setting_action_request == Some(*request_id) => {
                self.setting_action_request = None;
                self.editing_setting = None;
                self.reset_confirmation = None;
                self.notice = Some(format!("{action} completed for session setting {name}."));
                self.refresh_settings(cx);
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
        if self.pg_settings_request == Some(request_id) {
            self.pg_settings_request = None;
            self.settings_error = Some(message.to_owned());
        } else if self.setting_action_request == Some(request_id) {
            self.setting_action_request = None;
            self.settings_error = Some(message.to_owned());
        } else if self.audit_request == Some(request_id) {
            self.audit_request = None;
            self.audit_request_filter = None;
            self.audit_error = Some(message.to_owned());
        } else {
            return false;
        }
        true
    }

    fn new_input(
        placeholder: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Entity<InputState>, Subscription) {
        let state = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        let subscription = cx.subscribe(&state, |_, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        });
        (state, subscription)
    }

    fn ensure_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        Self::ensure_input_slot(
            &mut self.settings_filter,
            &mut self.input_subscriptions,
            "name, category, or source",
            window,
            cx,
        );
        Self::ensure_input_slot(
            &mut self.setting_value,
            &mut self.input_subscriptions,
            "New session value",
            window,
            cx,
        );
        Self::ensure_input_slot(
            &mut self.audit_text_filter,
            &mut self.input_subscriptions,
            "message or query",
            window,
            cx,
        );
        Self::ensure_input_slot(
            &mut self.audit_database_filter,
            &mut self.input_subscriptions,
            "database",
            window,
            cx,
        );
        Self::ensure_input_slot(
            &mut self.audit_username_filter,
            &mut self.input_subscriptions,
            "username",
            window,
            cx,
        );
        Self::ensure_input_slot(
            &mut self.audit_severity_filter,
            &mut self.input_subscriptions,
            "severity",
            window,
            cx,
        );
    }

    fn ensure_input_slot(
        slot: &mut Option<Entity<InputState>>,
        subscriptions: &mut Vec<Subscription>,
        placeholder: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if slot.is_none() {
            let (state, subscription) = Self::new_input(placeholder, window, cx);
            *slot = Some(state);
            subscriptions.push(subscription);
        }
    }
}
