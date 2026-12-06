//! Per-connection database object administration: FDW servers, logical replication and event triggers.

use db_pro_protocol::{RequestId, TaskBridgeSender, UiCommand, UiConnectionSummary};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{App, AppContext as _, Context, Entity, Subscription, Window};

mod actions;
mod event_trigger_view;
mod events;
mod fdw_view;
mod replication_view;
mod view;

const CHANNEL_CLOSED: &str = "Runtime command channel is closed";

#[derive(Clone, Copy, PartialEq, Eq)]
enum DbObjectsSection {
    Fdw,
    Replication,
    EventTriggers,
}

impl DbObjectsSection {
    const ALL: [Self; 3] = [Self::Fdw, Self::Replication, Self::EventTriggers];

    fn label(self) -> &'static str {
        match self {
            Self::Fdw => "FDW servers",
            Self::Replication => "Replication",
            Self::EventTriggers => "Event triggers",
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
enum DbObjectsConfirmation {
    CreateFdwServer {
        name: String,
        fdw: String,
        host: String,
        dbname: String,
        port: String,
        sql: String,
    },
    DropFdwServer {
        name: String,
        sql: String,
    },
    CreatePublication {
        name: String,
        sql: String,
    },
    DropPublication {
        name: String,
        sql: String,
    },
    DropSubscription {
        name: String,
        sql: String,
    },
    CreateEventTrigger {
        name: String,
        event: String,
        function_ref: String,
        tags_csv: String,
        sql: String,
    },
    AlterEventTrigger {
        name: String,
        mode: String,
        sql: String,
    },
    DropEventTrigger {
        name: String,
        sql: String,
    },
}

impl DbObjectsConfirmation {
    fn prompt(&self) -> String {
        match self {
            Self::CreateFdwServer { name, .. } => {
                format!(
                    "Create foreign server `{name}`? The server becomes available to foreign tables and user mappings."
                )
            }
            Self::DropFdwServer { name, .. } => {
                format!("Drop foreign server `{name}` CASCADE? Dependent foreign tables and user mappings are removed.")
            }
            Self::CreatePublication { name, .. } => {
                format!("Create publication `{name}` FOR ALL TABLES? Every current and future table is published.")
            }
            Self::DropPublication { name, .. } => {
                format!("Drop publication `{name}`? Subscribers stop receiving its changes.")
            }
            Self::DropSubscription { name, .. } => {
                format!("Drop subscription `{name}`? Replication stops and its connection information is discarded.")
            }
            Self::CreateEventTrigger { name, .. } => {
                format!("Create event trigger `{name}`? This changes database-wide DDL hook behavior.")
            }
            Self::AlterEventTrigger { name, mode, .. } => {
                format!(
                    "Alter event trigger `{name}` with mode `{mode}`? This changes database-wide DDL hook behavior."
                )
            }
            Self::DropEventTrigger { name, .. } => {
                format!("Drop event trigger `{name}`? This changes database-wide DDL hook behavior.")
            }
        }
    }

    fn confirm_label(&self) -> &'static str {
        match self {
            Self::CreateFdwServer { .. } => "Create server",
            Self::DropFdwServer { .. } => "Drop CASCADE",
            Self::CreatePublication { .. } => "Create publication",
            Self::DropPublication { .. } | Self::DropSubscription { .. } | Self::DropEventTrigger { .. } => "Drop",
            Self::CreateEventTrigger { .. } => "Create trigger",
            Self::AlterEventTrigger { .. } => "Apply alter",
        }
    }

    fn sql(&self) -> &str {
        match self {
            Self::CreateFdwServer { sql, .. }
            | Self::DropFdwServer { sql, .. }
            | Self::CreatePublication { sql, .. }
            | Self::DropPublication { sql, .. }
            | Self::DropSubscription { sql, .. }
            | Self::CreateEventTrigger { sql, .. }
            | Self::AlterEventTrigger { sql, .. }
            | Self::DropEventTrigger { sql, .. } => sql,
        }
    }
}

pub(crate) struct DbObjectsPanel {
    bridge: TaskBridgeSender,
    connection: UiConnectionSummary,
    active_section: DbObjectsSection,
    fdw_inventory: Option<db_pro_core::domain::fdw::FdwInventory>,
    replication_inventory: Option<db_pro_core::domain::replication::ReplicationInventory>,
    event_trigger_inventory: Option<db_pro_core::domain::event_trigger::EventTriggerInventory>,
    fdw_request: Option<RequestId>,
    replication_request: Option<RequestId>,
    event_trigger_request: Option<RequestId>,
    action_request: Option<RequestId>,
    confirmation: Option<DbObjectsConfirmation>,
    fdw_name: Option<Entity<InputState>>,
    fdw_wrapper: Option<Entity<InputState>>,
    fdw_host: Option<Entity<InputState>>,
    fdw_dbname: Option<Entity<InputState>>,
    fdw_port: Option<Entity<InputState>>,
    publication_name: Option<Entity<InputState>>,
    trigger_name: Option<Entity<InputState>>,
    trigger_event: Option<Entity<InputState>>,
    trigger_function: Option<Entity<InputState>>,
    trigger_tags: Option<Entity<InputState>>,
    input_subscriptions: Vec<Subscription>,
    notice: Option<String>,
    error: Option<String>,
}

impl DbObjectsPanel {
    pub(crate) fn new(bridge: TaskBridgeSender, connection: UiConnectionSummary) -> Self {
        Self {
            bridge,
            connection,
            active_section: DbObjectsSection::Fdw,
            fdw_inventory: None,
            replication_inventory: None,
            event_trigger_inventory: None,
            fdw_request: None,
            replication_request: None,
            event_trigger_request: None,
            action_request: None,
            confirmation: None,
            fdw_name: None,
            fdw_wrapper: None,
            fdw_host: None,
            fdw_dbname: None,
            fdw_port: None,
            publication_name: None,
            trigger_name: None,
            trigger_event: None,
            trigger_function: None,
            trigger_tags: None,
            input_subscriptions: Vec::new(),
            notice: None,
            error: None,
        }
    }

    /// Loads the visible inventory when the panel is first shown; later reloads are explicit.
    pub(crate) fn is_busy(&self) -> bool {
        self.action_request.is_some()
    }

    pub(crate) fn ensure_loaded(&mut self, cx: &mut Context<Self>) {
        if !self.supports_database_objects() {
            return;
        }
        match self.active_section {
            DbObjectsSection::Fdw if self.fdw_inventory.is_none() => self.refresh_fdw(cx),
            DbObjectsSection::Replication if self.replication_inventory.is_none() => self.refresh_replication(cx),
            DbObjectsSection::EventTriggers if self.event_trigger_inventory.is_none() => {
                self.refresh_event_triggers(cx)
            }
            _ => {}
        }
    }

    fn ensure_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.ensure_fdw_inputs(window, cx);
        self.ensure_trigger_inputs(window, cx);
    }

    fn ensure_fdw_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        Self::ensure_input_slot(
            &mut self.fdw_name,
            &mut self.input_subscriptions,
            window,
            cx,
            |window, cx| InputState::new(window, cx).placeholder("Server name"),
        );
        Self::ensure_input_slot(
            &mut self.fdw_wrapper,
            &mut self.input_subscriptions,
            window,
            cx,
            |window, cx| {
                InputState::new(window, cx)
                    .placeholder("Foreign data wrapper")
                    .default_value("postgres_fdw")
            },
        );
        Self::ensure_input_slot(
            &mut self.fdw_host,
            &mut self.input_subscriptions,
            window,
            cx,
            |window, cx| InputState::new(window, cx).placeholder("Host"),
        );
        Self::ensure_input_slot(
            &mut self.fdw_dbname,
            &mut self.input_subscriptions,
            window,
            cx,
            |window, cx| InputState::new(window, cx).placeholder("Database"),
        );
        Self::ensure_input_slot(
            &mut self.fdw_port,
            &mut self.input_subscriptions,
            window,
            cx,
            |window, cx| InputState::new(window, cx).placeholder("Port").default_value("5432"),
        );
        Self::ensure_input_slot(
            &mut self.publication_name,
            &mut self.input_subscriptions,
            window,
            cx,
            |window, cx| InputState::new(window, cx).placeholder("Publication name"),
        );
    }

    fn ensure_trigger_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        Self::ensure_input_slot(
            &mut self.trigger_name,
            &mut self.input_subscriptions,
            window,
            cx,
            |window, cx| InputState::new(window, cx).placeholder("Trigger name"),
        );
        Self::ensure_input_slot(
            &mut self.trigger_event,
            &mut self.input_subscriptions,
            window,
            cx,
            |window, cx| {
                InputState::new(window, cx)
                    .placeholder("Event")
                    .default_value("ddl_command_end")
            },
        );
        Self::ensure_input_slot(
            &mut self.trigger_function,
            &mut self.input_subscriptions,
            window,
            cx,
            |window, cx| InputState::new(window, cx).placeholder("schema.function()"),
        );
        Self::ensure_input_slot(
            &mut self.trigger_tags,
            &mut self.input_subscriptions,
            window,
            cx,
            |window, cx| InputState::new(window, cx).placeholder("Tags CSV (optional)"),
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

    pub(super) fn supports_database_objects(&self) -> bool {
        self.connection.driver == "PostgreSQL"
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

    pub(super) fn mutation_busy(&self) -> bool {
        self.action_request.is_some()
    }
}
