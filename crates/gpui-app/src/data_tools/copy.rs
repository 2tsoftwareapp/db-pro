//! Copy table rows from this connection into another open connection.

use db_pro_core::application::{copy_tables, CopyFormat, TableCopyOutput, TableCopyRequest};
use db_pro_core::domain::connection::ConnectionEnvironment;
use db_pro_core::domain::transfer::TransferConflictPolicy;
use db_pro_protocol::{RequestId, UiCommand, UiConnectionSummary, UiEvent};
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    input::{Input, InputState},
    label::Label,
    ActiveTheme as _, Disableable as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{div, px, AnyElement, Context, Entity, IntoElement, ParentElement as _, Styled as _};

use super::view::{muted, section};
use super::DataToolsPanel;
use crate::table_copy_port::CopyPort;

const POLICIES: [(TransferConflictPolicy, &str); 3] = [
    (TransferConflictPolicy::Abort, "Abort on conflict"),
    (TransferConflictPolicy::Skip, "Skip existing"),
    (TransferConflictPolicy::Replace, "Replace existing"),
];

/// The core replaces by DELETE then INSERT of the source columns only.
const REPLACE_WARNING: &str = "Replace deletes each matching target row and inserts the source row: \
columns that exist only in the target are reset, and rows linked by ON DELETE CASCADE are removed.";

#[derive(Default)]
pub(super) struct CopyState {
    pub(super) tables: Option<Entity<InputState>>,
    pub(super) key_columns: Option<Entity<InputState>>,
    connections_request: Option<RequestId>,
    connections: Vec<UiConnectionSummary>,
    target_id: Option<String>,
    policy: usize,
    /// The exact request shown in the confirmation card.
    pending: Option<(TableCopyRequest, String)>,
    /// Target connection id of the copy in flight.
    pub(super) running_target: Option<String>,
    outcome: Option<Result<String, String>>,
}

fn split_list(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .map(str::to_owned)
        .collect()
}

impl DataToolsPanel {
    pub(super) fn on_copy_connections(&mut self, event: &UiEvent) -> bool {
        let UiEvent::ConnectionsLoaded {
            request_id,
            connections,
        } = event
        else {
            return false;
        };
        if self.copy.connections_request != Some(*request_id) {
            return false;
        }
        self.copy.connections_request = None;
        self.copy.connections = connections
            .iter()
            .filter(|connection| connection.id != self.connection.id)
            .cloned()
            .collect();
        true
    }

    fn load_copy_targets(&mut self, cx: &mut Context<Self>) {
        let request_id = self.bridge.next_request_id();
        if self.dispatch(UiCommand::ListConnections { request_id }) {
            self.copy.connections_request = Some(request_id);
        }
        cx.notify();
    }

    fn stage_copy(&mut self, cx: &mut Context<Self>) {
        let target = self
            .copy
            .target_id
            .as_ref()
            .and_then(|id| self.copy.connections.iter().find(|connection| &connection.id == id));
        let tables = split_list(&Self::input_value(&self.copy.tables, cx));
        let key_columns = split_list(&Self::input_value(&self.copy.key_columns, cx));
        let problem = match target {
            None => Some("Choose a target connection."),
            Some(target) if target.readonly => Some("The target connection is read-only."),
            Some(_) if tables.is_empty() => Some("Name at least one table."),
            Some(_) if key_columns.is_empty() => Some("Name the conflict key columns."),
            Some(_) => None,
        };
        if let (None, Some(target)) = (problem, target) {
            let production = if target.environment == ConnectionEnvironment::Production {
                " · PRODUCTION"
            } else {
                ""
            };
            let (conflict, policy_label) = POLICIES[self.copy.policy];
            let summary = format!(
                "Copy {} from {} into {}{production}. {policy_label}, keyed by {}.",
                tables.join(", "),
                self.connection.name,
                target.name,
                key_columns.join(", "),
            );
            let summary = if conflict == TransferConflictPolicy::Replace {
                format!("{summary} {REPLACE_WARNING}")
            } else {
                summary
            };
            let request = TableCopyRequest {
                source_connection_id: self.connection.id.clone(),
                target_connection_id: target.id.clone(),
                tables,
                format: CopyFormat::Csv,
                conflict,
                columns: Vec::new(),
                key_columns,
            };
            self.copy.pending = Some((request, summary));
            self.copy.outcome = None;
        } else {
            self.copy.outcome = problem.map(|message| Err(message.to_owned()));
        }
        cx.notify();
    }

    fn run_copy(&mut self, cx: &mut Context<Self>) {
        if self.copy.running_target.is_some() {
            return;
        }
        let Some((request, _)) = self.copy.pending.take() else {
            return;
        };
        let connector = cx.global::<CopyPort>().0.clone();
        self.copy.running_target = Some(request.target_connection_id.clone());
        // The port blocks on database I/O, so it runs off the UI thread.
        let task = cx
            .background_executor()
            .spawn(async move { copy_tables(connector.as_ref(), &request) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.copy.running_target = None;
                this.copy.outcome = Some(result.map(|output: TableCopyOutput| {
                    format!(
                        "Copy finished · {} rows written · {} skipped",
                        output.rows_written, output.rows_skipped
                    )
                }));
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn render_copy(&self, cx: &mut Context<Self>) -> AnyElement {
        let inputs = div().flex().flex_wrap().gap_2().children(
            [&self.copy.tables, &self.copy.key_columns]
                .into_iter()
                .flatten()
                .map(|input| div().w(px(300.)).child(Input::new(input))),
        );
        let mut body = section("Copy table rows")
            .child(muted(
                "Copies into tables that already exist on another open connection, in one transaction.".to_owned(),
                cx,
            ))
            .child(self.render_copy_targets(cx))
            .child(inputs)
            .child(self.render_copy_policies(cx))
            .child(
                div().flex().child(
                    Button::new("data-copy-review")
                        .secondary()
                        .label(if self.copy.running_target.is_some() {
                            "Copying…"
                        } else {
                            "Review copy…"
                        })
                        .disabled(self.copy.running_target.is_some())
                        .on_click(cx.listener(|this, _, _, cx| this.stage_copy(cx))),
                ),
            );
        if let Some((_, summary)) = &self.copy.pending {
            body = body.child(self.render_copy_confirmation(summary, cx));
        }
        match &self.copy.outcome {
            Some(Ok(message)) => body = body.child(muted(message.clone(), cx)),
            Some(Err(error)) => body = body.child(Label::new(error.clone()).text_color(cx.theme().danger)),
            None => {}
        }
        body.into_any_element()
    }

    fn render_copy_targets(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut targets = div().flex().flex_wrap().items_center().gap_2().child(
            Button::new("data-copy-targets")
                .secondary()
                .label("Load target connections")
                .on_click(cx.listener(|this, _, _, cx| this.load_copy_targets(cx))),
        );
        for connection in &self.copy.connections {
            let id = connection.id.clone();
            let selected = self.copy.target_id.as_deref() == Some(id.as_str());
            targets = targets.child(
                Button::new(format!("data-copy-target-{id}"))
                    .when(selected, |button| button.primary())
                    .when(!selected, |button| button.secondary())
                    .label(connection.name.clone())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.copy.target_id = Some(id.clone());
                        this.copy.pending = None;
                        cx.notify();
                    })),
            );
        }
        targets.into_any_element()
    }

    fn render_copy_policies(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut policies = div().flex().flex_wrap().gap_2();
        for (index, (_, label)) in POLICIES.iter().enumerate() {
            let selected = self.copy.policy == index;
            policies = policies.child(
                Button::new(format!("data-copy-policy-{index}"))
                    .when(selected, |button| button.primary())
                    .when(!selected, |button| button.secondary())
                    .label(*label)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.copy.policy = index;
                        this.copy.pending = None;
                        cx.notify();
                    })),
            );
        }
        policies.into_any_element()
    }

    fn render_copy_confirmation(&self, summary: &str, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .border_1()
            .border_color(cx.theme().warning)
            .child(Label::new(summary.to_owned()))
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(
                        Button::new("data-copy-run")
                            .danger()
                            .label("Run copy")
                            .on_click(cx.listener(|this, _, _, cx| this.run_copy(cx))),
                    )
                    .child(
                        Button::new("data-copy-cancel")
                            .secondary()
                            .label("Cancel")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.copy.pending = None;
                                cx.notify();
                            })),
                    ),
            )
            .into_any_element()
    }
}
