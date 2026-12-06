use db_pro_core::application::describe_sample_window;
use db_pro_core::domain::cross_connection::{DataDiff, DataRowState};
use db_pro_protocol::{RequestId, TaskBridgeSender, UiCommand, UiConnectionSummary, UiEvent};
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    input::{Input, InputState},
    label::Label,
    searchable_list::SearchableVec,
    select::{Select, SelectState},
    ActiveTheme as _, Disableable as _, IndexPath,
};
use gpui_kit::{div, px, App, AppContext as _, Context, Div, Entity, ParentElement as _, Styled as _, Window};

use super::view::{action_row, section, sql_preview};
use super::{connection_label, provider, qualified, Confirmation, SchemaComparePanel, CHANNEL_CLOSED};

const SAMPLE_LIMIT: u64 = 1_000;

struct DataInputs {
    schema: Entity<InputState>,
    table: Entity<InputState>,
    keys: Entity<InputState>,
}

struct DataRequest {
    id: RequestId,
    target: UiConnectionSummary,
}

struct DataResult {
    target: UiConnectionSummary,
    diff: DataDiff,
}

impl DataResult {
    fn target(&self) -> String {
        format!(
            "{} on {}",
            qualified(&self.diff.schema, &self.diff.table),
            connection_label(&self.target)
        )
    }
}

#[derive(Default)]
pub(super) struct DataCompare {
    connections_request: Option<RequestId>,
    connections: Vec<UiConnectionSummary>,
    connection_error: Option<String>,
    selector: Option<Entity<SelectState<SearchableVec<String>>>>,
    inputs: Option<DataInputs>,
    request: Option<DataRequest>,
    result: Option<DataResult>,
    error: Option<String>,
    filter: Option<DataRowState>,
}

impl DataCompare {
    pub(super) fn load_connections(&mut self, bridge: &TaskBridgeSender) {
        if self.connections_request.is_some() || self.request.is_some() {
            return;
        }
        let request_id = bridge.next_request_id();
        self.connection_error = None;
        match bridge.send(UiCommand::ListConnections { request_id }) {
            Ok(()) => self.connections_request = Some(request_id),
            Err(_) => self.connection_error = Some(CHANNEL_CLOSED.to_owned()),
        }
    }

    pub(super) fn on_event(&mut self, event: &UiEvent, source_id: &str) -> bool {
        match event {
            UiEvent::ConnectionsLoaded {
                request_id,
                connections,
            } if self.connections_request == Some(*request_id) => {
                self.connections_request = None;
                self.connections = connections
                    .iter()
                    .filter(|target| target.id != source_id && provider(target).is_some())
                    .cloned()
                    .collect();
                self.selector = None;
            }
            UiEvent::QueryFailed { request_id, message } if self.connections_request == Some(*request_id) => {
                self.connections_request = None;
                self.connection_error = Some(message.clone());
            }
            UiEvent::DataDiffLoaded {
                request_id,
                source_id: source,
                target_id,
                diff,
            } => {
                let Some(request) = self.request.as_ref() else {
                    return false;
                };
                if request.id != *request_id || source != source_id || request.target.id != *target_id {
                    return false;
                }
                self.result = Some(DataResult {
                    target: request.target.clone(),
                    diff: diff.clone(),
                });
                self.request = None;
            }
            UiEvent::QueryFailed { request_id, message }
                if self.request.as_ref().is_some_and(|request| request.id == *request_id) =>
            {
                self.request = None;
                self.error = Some(message.clone());
            }
            _ => return false,
        }
        true
    }

    pub(super) fn sync_sql(&self) -> Option<String> {
        let diff = &self.result.as_ref()?.diff;
        if diff.schema.is_empty() {
            return None;
        }
        let preview = &diff.sync_sql_preview;
        (!preview.is_empty()).then(|| preview.join("\n"))
    }

    fn selected_target(&self, cx: &App) -> Option<&UiConnectionSummary> {
        let selected = self.selector.as_ref()?.read(cx).selected_value()?;
        self.connections
            .iter()
            .find(|target| connection_label(target) == *selected)
    }
}

impl SchemaComparePanel {
    pub(super) fn ensure_data_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.data.inputs.is_none() {
            let schema = if provider(&self.connection) == Some("SQLite") {
                "main"
            } else {
                "public"
            };
            self.data.inputs = Some(DataInputs {
                schema: cx.new(|cx| InputState::new(window, cx).placeholder("Schema").default_value(schema)),
                table: cx.new(|cx| InputState::new(window, cx).placeholder("Table name")),
                keys: cx.new(|cx| {
                    InputState::new(window, cx)
                        .placeholder("Key columns")
                        .default_value("id")
                }),
            });
        }
        if self.data.selector.is_none() && !self.data.connections.is_empty() {
            let choices = self.data.connections.iter().map(connection_label).collect::<Vec<_>>();
            self.data.selector = Some(cx.new(|cx| {
                SelectState::new(SearchableVec::new(choices), None::<IndexPath>, window, cx).searchable(true)
            }));
        }
    }

    fn compare_rows(&mut self, cx: &mut Context<Self>) {
        if self.confirmation.is_some() || self.data.request.is_some() || self.data.connections_request.is_some() {
            return;
        }
        let Some(inputs) = &self.data.inputs else { return };
        let table = inputs.table.read(cx).value().trim().to_owned();
        let schema = inputs.schema.read(cx).value().trim().to_owned();
        let key_columns = inputs
            .keys
            .read(cx)
            .value()
            .split(',')
            .map(str::trim)
            .filter(|key| !key.is_empty())
            .map(str::to_owned)
            .collect::<Vec<_>>();
        self.data.error = match (self.data.selected_target(cx), table.is_empty(), key_columns.is_empty()) {
            (None, _, _) => Some("Select a target connection.".to_owned()),
            (_, true, _) => Some("Enter a table name.".to_owned()),
            (_, _, true) => Some("Enter at least one key column.".to_owned()),
            _ => None,
        };
        let Some(target) = self
            .data
            .selected_target(cx)
            .cloned()
            .filter(|_| self.data.error.is_none())
        else {
            cx.notify();
            return;
        };
        self.pending_sql = None;
        self.data.result = None;
        self.data.filter = None;
        let id = self.bridge.next_request_id();
        match self.bridge.send(UiCommand::DiffTableDataKeyed {
            request_id: id,
            source_id: self.connection.id.clone(),
            target_id: target.id.clone(),
            schema,
            table,
            key_columns,
            sample_limit: Some(SAMPLE_LIMIT),
        }) {
            Ok(()) => self.data.request = Some(DataRequest { id, target }),
            Err(_) => self.data.error = Some(CHANNEL_CLOSED.to_owned()),
        }
        cx.notify();
    }

    pub(super) fn render_data(&self, cx: &mut Context<Self>) -> Div {
        let locked = self.confirmation.is_some() || self.data.request.is_some();
        let mut body = section("Compare table rows")
            .child(
                Label::new("Both connections must be active. Only PostgreSQL and SQLite are available.")
                    .text_color(cx.theme().muted_foreground),
            )
            .child(
                Button::new("schema-compare-reload-connections")
                    .secondary()
                    .label("Reload connections")
                    .disabled(locked || self.data.connections_request.is_some())
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.data.load_connections(&this.bridge);
                        cx.notify();
                    })),
            );
        if self.data.connections_request.is_some() {
            return body.child(Label::new("Loading connections…").text_color(cx.theme().muted_foreground));
        }
        if let Some(error) = &self.data.connection_error {
            body = body.child(Label::new(error.clone()).text_color(cx.theme().danger));
        }
        if let (Some(selector), Some(inputs)) = (&self.data.selector, &self.data.inputs) {
            body = body
                .child(
                    Select::new(selector)
                        .placeholder("Target connection")
                        .accessibility_label("Target connection")
                        .disabled(locked),
                )
                .child(
                    action_row()
                        .child(labeled_input("Schema (optional)", &inputs.schema, locked))
                        .child(labeled_input("Table", &inputs.table, locked))
                        .child(labeled_input("Key columns (comma-separated)", &inputs.keys, locked)),
                )
                .child(
                    Button::new("schema-compare-rows")
                        .primary()
                        .label(if self.data.request.is_some() {
                            "Comparing rows…"
                        } else {
                            "Compare rows"
                        })
                        .disabled(locked)
                        .on_click(cx.listener(|this, _, _, cx| this.compare_rows(cx))),
                );
        } else if self.data.connection_error.is_none() {
            body = body.child(
                Label::new("No other PostgreSQL or SQLite connections found.").text_color(cx.theme().muted_foreground),
            );
        }
        if let Some(error) = &self.data.error {
            body = body.child(Label::new(error.clone()).text_color(cx.theme().danger));
        }
        if let Some(result) = &self.data.result {
            body = body.child(self.render_data_result(result, cx));
        }
        body
    }

    fn render_data_result(&self, result: &DataResult, cx: &mut Context<Self>) -> Div {
        let diff = &result.diff;
        let mut body = section("Row comparison")
            .child(Label::new(format!("Source · {}", connection_label(&self.connection))))
            .child(Label::new(format!("Target · {}", result.target())))
            .child(Label::new(format!("Keys · {}", diff.key_columns.join(", "))))
            .child(Label::new(format!(
                "{} source rows · {} target rows · {} added · {} removed · {} changed · {} equal in sample",
                diff.source_row_count, diff.target_row_count, diff.added, diff.removed, diff.changed, diff.equal
            )));
        if let Some(window) = describe_sample_window(diff.sample_limit, diff.truncated) {
            body = body.child(Label::new(window).text_color(cx.theme().warning));
        }
        if !diff.row_diffs.is_empty() {
            body = body.child(self.render_data_filter_bar(cx));
        }
        body = self.append_data_rows(body, result, cx);
        if !diff.sync_sql_preview.is_empty() {
            body = body.child(self.render_data_sync_sql(result, cx));
        }
        body
    }

    fn render_data_filter_bar(&self, cx: &mut Context<Self>) -> Div {
        let mut filters = action_row();
        for (index, (label, state)) in [
            ("All changes", None),
            ("Added", Some(DataRowState::Added)),
            ("Removed", Some(DataRowState::Removed)),
            ("Changed", Some(DataRowState::Changed)),
        ]
        .into_iter()
        .enumerate()
        {
            let button = Button::new(("schema-data-filter", index)).label(label);
            let button = if state == self.data.filter {
                button.secondary()
            } else {
                button.ghost()
            };
            filters = filters.child(button.on_click(cx.listener(move |this, _, _, cx| {
                this.data.filter = state;
                cx.notify();
            })));
        }
        filters
    }

    fn append_data_rows(&self, mut body: Div, result: &DataResult, cx: &Context<Self>) -> Div {
        let diff = &result.diff;
        let mut rows = diff
            .row_diffs
            .iter()
            .filter(|row| self.data.filter.is_none_or(|state| row.state == state))
            .peekable();
        if rows.peek().is_none() {
            body = body.child(Label::new("No sampled row changes to show.").text_color(cx.theme().muted_foreground));
        }
        body = body.children(rows.enumerate().map(|(index, row)| {
            let (state, color) = match row.state {
                DataRowState::Added => ("Added", cx.theme().success),
                DataRowState::Removed => ("Removed", cx.theme().danger),
                DataRowState::Changed => ("Changed", cx.theme().warning),
                DataRowState::Equal => ("Equal", cx.theme().muted_foreground),
            };
            Label::new(format!("{state} · {}", row.key.replace('\u{1f}', " | ")))
                .id(("schema-data-row", index))
                .text_color(color)
        }));
        let changed_count = diff.added + diff.removed + diff.changed;
        if changed_count > diff.row_diffs.len() as u64 {
            body = body.child(
                Label::new(format!(
                    "Showing up to {} of {changed_count} sampled changes.",
                    diff.row_diffs.len()
                ))
                .text_color(cx.theme().muted_foreground),
            );
        }
        body
    }

    fn render_data_sync_sql(&self, result: &DataResult, cx: &mut Context<Self>) -> Div {
        let diff = &result.diff;
        let can_send = !diff.schema.is_empty();
        let mut preview = section("Data sync SQL")
            .child(
                Label::new(format!(
                    "{} preview statements for the sampled comparison. Review them before use.",
                    diff.sync_sql_preview.len()
                ))
                .text_color(cx.theme().warning),
            )
            .child(sql_preview(
                "schema-data-sql-preview",
                diff.sync_sql_preview.join("\n"),
                cx,
            ));
        if !can_send {
            preview = preview.child(
                Label::new("Compare again with an explicit schema to send SQL to the editor.")
                    .text_color(cx.theme().muted_foreground),
            );
        }
        preview.child(
            Button::new("schema-compare-use-data-sql")
                .secondary()
                .label("Send sync SQL to editor")
                .disabled(!can_send || self.confirmation.is_some())
                .on_click(cx.listener(|this, _, _, cx| {
                    this.confirmation = Some(Confirmation::DataSql);
                    cx.notify();
                })),
        )
    }

    pub(super) fn data_sql_target(&self) -> Option<String> {
        self.data.result.as_ref().map(DataResult::target)
    }
}

fn labeled_input(label: &'static str, state: &Entity<InputState>, disabled: bool) -> Div {
    div()
        // Without a fixed width the middle field collapses to a few characters.
        .w(px(240.))
        .flex()
        .flex_col()
        .gap_1()
        .child(Label::new(label).id(label))
        .child(Input::new(state).disabled(disabled))
}
