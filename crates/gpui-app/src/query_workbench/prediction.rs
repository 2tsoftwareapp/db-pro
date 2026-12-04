//! AI SQL suggestion: requested only by an explicit click, previewed before it is inserted.

use db_pro_protocol::{AiSqlContext, RequestId, UiCommand, UiEvent, UiSchemaSummary};
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    label::Label,
    ActiveTheme as _, Disableable as _,
};
use gpui_kit::{div, px, AnyElement, Context, IntoElement as _, ParentElement as _, Styled as _, Window};

use super::QueryWorkbench;

const EGRESS_NOTE: &str = "Sends the SQL around your cursor and its schema context to your configured AI provider.";
const MAX_BEFORE_BYTES: usize = 4_000;
const MAX_AFTER_BYTES: usize = 1_000;
const MAX_COLUMNS: usize = 80;

#[derive(Default)]
pub(super) struct SqlPrediction {
    pending: Option<Pending>,
    suggestion: Option<Suggestion>,
    error: Option<String>,
}

struct Pending {
    request_id: RequestId,
    tab_id: String,
    document: String,
    cursor: usize,
}

struct Suggestion {
    tab_id: String,
    document: String,
    cursor: usize,
    text: String,
}

fn tail(text: &str, max: usize) -> &str {
    let mut start = text.len().saturating_sub(max);
    while !text.is_char_boundary(start) {
        start += 1;
    }
    &text[start..]
}

fn head(text: &str, max: usize) -> &str {
    let mut end = max.min(text.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

/// Context limited to the current statement and the tables it names.
fn build_context(
    document: &str,
    cursor: usize,
    active_schema: &str,
    dialect: &str,
    summary: Option<&UiSchemaSummary>,
) -> AiSqlContext {
    let (before, after) = document.split_at(cursor);
    let start = before.rfind(';').map_or(0, |at| at + 1);
    let end = after.find(';').map_or(document.len(), |at| cursor + at + 1);
    let statement = document[start..end].trim();
    let words = statement
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .map(str::to_lowercase)
        .collect::<std::collections::HashSet<_>>();
    let mut referenced_tables = Vec::new();
    let mut relevant_columns = Vec::new();
    for table in summary.iter().flat_map(|summary| &summary.table_details) {
        if !words.contains(&table.name.to_lowercase()) {
            continue;
        }
        referenced_tables.push(format!("{}.{}", table.schema, table.name));
        relevant_columns.extend(
            table
                .columns
                .iter()
                .map(|column| format!("{}.{} {}", table.name, column.name, column.data_type)),
        );
    }
    relevant_columns.truncate(MAX_COLUMNS);
    AiSqlContext {
        sql_before_cursor: tail(before, MAX_BEFORE_BYTES).to_owned(),
        sql_after_cursor: head(after, MAX_AFTER_BYTES).to_owned(),
        current_statement: statement.to_owned(),
        active_schema: active_schema.to_owned(),
        dialect: dialect.to_owned(),
        referenced_tables,
        table_aliases: Default::default(),
        relevant_columns,
        fk_neighbors: Vec::new(),
        cte_names: Vec::new(),
    }
}

/// Drops the part of the suggestion that repeats what is already typed before the cursor.
fn without_typed_prefix<'a>(before: &str, suggestion: &'a str) -> &'a str {
    let overlap = suggestion
        .char_indices()
        .map(|(at, c)| at + c.len_utf8())
        .rev()
        .find(|&end| {
            before.ends_with(&suggestion[..end])
                && !before[..before.len() - end]
                    .chars()
                    .next_back()
                    .is_some_and(|c| c.is_alphanumeric() || c == '_')
        })
        .unwrap_or(0);
    &suggestion[overlap..]
}

impl QueryWorkbench {
    fn request_prediction(&mut self, cx: &mut Context<Self>) {
        if self.prediction.pending.is_some() {
            return;
        }
        let tab = self.active_tab();
        let document = tab.editor.read(cx).value().to_string();
        let cursor = tab.editor.read(cx).cursor().min(document.len());
        let schema = tab.query_schema.selected(cx).unwrap_or_default();
        let context = build_context(
            &document,
            cursor,
            &schema,
            &self.connection.driver,
            tab.query_schema.summary.as_deref(),
        );
        let tab_id = tab.id.clone();
        let request_id = self.bridge.next_request_id();
        let sent = self.bridge.send(UiCommand::RequestSqlPrediction {
            request_id,
            document_id: tab_id.clone(),
            document_version: request_id.0,
            anchor: cursor,
            replacement_range: (cursor, cursor),
            context,
        });
        self.prediction = SqlPrediction::default();
        match sent {
            Ok(()) => {
                self.prediction.pending = Some(Pending {
                    request_id,
                    tab_id,
                    document,
                    cursor,
                })
            }
            Err(_) => self.prediction.error = Some("Runtime command channel is closed".to_owned()),
        }
        cx.notify();
    }

    pub(super) fn on_prediction_event(&mut self, event: &UiEvent) -> bool {
        let (request_id, outcome) = match event {
            UiEvent::SqlPredictionReady {
                request_id, prediction, ..
            } => (*request_id, Ok(prediction)),
            UiEvent::SqlPredictionFailed {
                request_id, message, ..
            } => (*request_id, Err(message)),
            _ => return false,
        };
        if self.prediction.pending.as_ref().map(|pending| pending.request_id) != Some(request_id) {
            return false;
        }
        let Some(pending) = self.prediction.pending.take() else {
            return false;
        };
        match outcome {
            Ok(text) => {
                let text = without_typed_prefix(&pending.document[..pending.cursor], text);
                if text.trim().is_empty() {
                    self.prediction.error = Some("The provider returned no suggestion.".to_owned());
                } else {
                    self.prediction.suggestion = Some(Suggestion {
                        tab_id: pending.tab_id,
                        text: text.to_owned(),
                        document: pending.document,
                        cursor: pending.cursor,
                    });
                }
            }
            Err(message) => self.prediction.error = Some(message.clone()),
        }
        true
    }

    fn dismiss_prediction(&mut self, cx: &mut Context<Self>) {
        if let Some(pending) = self.prediction.pending.take() {
            let sent = self.bridge.send(UiCommand::CancelSqlPrediction {
                request_id: pending.request_id,
            });
            if sent.is_err() {
                self.prediction.error = Some("Runtime command channel is closed".to_owned());
                cx.notify();
                return;
            }
        }
        self.prediction = SqlPrediction::default();
        cx.notify();
    }

    fn insert_prediction(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(suggestion) = self.prediction.suggestion.take() else {
            return;
        };
        let (before, after) = suggestion.document.split_at(suggestion.cursor);
        let sql = format!("{before}{}{after}", suggestion.text);
        if !self.replace_document(&suggestion.tab_id, &suggestion.document, &sql, window, cx) {
            self.prediction.error = Some("The query changed; ask for a new suggestion.".to_owned());
        }
        cx.notify();
    }

    pub(super) fn render_prediction_action(&self, cx: &mut Context<Self>) -> AnyElement {
        let busy = self.prediction.pending.is_some();
        Button::new("suggest-sql")
            .secondary()
            .label(if busy { "Suggesting…" } else { "Suggest (AI)" })
            .tooltip(EGRESS_NOTE)
            .disabled(busy)
            .on_click(cx.listener(|this, _, _, cx| this.request_prediction(cx)))
            .into_any_element()
    }

    /// Nothing is shown until a suggestion was asked for.
    pub(super) fn render_prediction(&self, cx: &mut Context<Self>) -> AnyElement {
        let state = &self.prediction;
        let mut panel = div().flex().flex_col().gap_1();
        if state.pending.is_none() && state.suggestion.is_none() && state.error.is_none() {
            return panel.into_any_element();
        }
        let muted = cx.theme().muted_foreground;
        panel = panel.child(
            div()
                .text_size(px(12.))
                .text_color(muted)
                .child(Label::new(EGRESS_NOTE).text_color(muted)),
        );
        if let Some(error) = &state.error {
            panel = panel.child(Label::new(error.clone()).text_color(cx.theme().danger));
        }
        let mut actions = div().flex().gap_2();
        if let Some(suggestion) = &state.suggestion {
            panel = panel.child(Label::new(suggestion.text.clone()));
            actions = actions.child(
                Button::new("insert-suggestion")
                    .primary()
                    .label("Insert")
                    .on_click(cx.listener(|this, _, window, cx| this.insert_prediction(window, cx))),
            );
        }
        let dismiss = if state.pending.is_some() { "Cancel" } else { "Dismiss" };
        panel
            .child(
                actions.child(
                    Button::new("dismiss-suggestion")
                        .secondary()
                        .label(dismiss)
                        .on_click(cx.listener(|this, _, _, cx| this.dismiss_prediction(cx))),
                ),
            )
            .into_any_element()
    }
}

#[cfg(test)]
#[path = "tests/prediction_tests.rs"]
mod tests;
