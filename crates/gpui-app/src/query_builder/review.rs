//! Review step: shows the parameterized SQL, collects a value for each typed
//! placeholder, and runs the query exactly once. Values here are bound for
//! this single run only — nothing is inlined into the draft's SQL and the
//! builder never auto-runs.

use std::collections::{HashMap, HashSet};

use db_pro_core::domain::history::QuerySource;
use db_pro_core::domain::query::QueryParam;
use db_pro_protocol::{UiCell, UiCommand, UiQueryResult};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::{
    alert::Alert,
    button::{Button, ButtonVariants as _},
    group_box::{GroupBox, GroupBoxVariants as _},
    input::Input,
    label::Label,
    tag::Tag,
    ActiveTheme as _, Disableable as _, Sizable as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{
    div, px, AnyElement, App, AppContext as _, Context, Entity, IntoElement as _, ParentElement as _, Styled as _,
    Subscription, Window,
};

use super::model::{BuilderTable, ParamSlot};
use super::QueryBuilderPanel;
use crate::app::tokens;

#[derive(Default)]
pub(super) struct ReviewInputs {
    fields: HashMap<usize, Entity<InputState>>,
    subscriptions: Vec<Subscription>,
}

impl ReviewInputs {
    /// Keeps one input per current placeholder index, pre-filled with the
    /// builder's example value the first time it appears. Stale indices
    /// (the filter was removed or reordered) are dropped.
    pub(super) fn sync(&mut self, slots: &[ParamSlot], window: &mut Window, cx: &mut Context<QueryBuilderPanel>) {
        let valid: HashSet<usize> = slots.iter().map(|slot| slot.index).collect();
        self.fields.retain(|index, _| valid.contains(index));
        for slot in slots {
            if self.fields.contains_key(&slot.index) {
                continue;
            }
            let state = cx.new(|cx| {
                let mut input = InputState::new(window, cx).placeholder("Value for this run");
                if !slot.example_value.is_empty() {
                    input.set_value(&slot.example_value, window, cx);
                }
                input
            });
            let subscription = cx.subscribe(&state, |_, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            });
            self.fields.insert(slot.index, state);
            self.subscriptions.push(subscription);
        }
    }

    fn entity(&self, index: usize) -> Option<Entity<InputState>> {
        self.fields.get(&index).cloned()
    }

    fn value(&self, index: usize, cx: &App) -> String {
        self.fields
            .get(&index)
            .map(|state| state.read(cx).value().to_string())
            .unwrap_or_default()
    }
}

impl QueryBuilderPanel {
    pub(super) fn ensure_review_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let slots = self.draft.parameter_slots();
        self.review_inputs.sync(&slots, window, cx);
    }

    pub(super) fn open_review(&mut self, cx: &mut Context<Self>) {
        if self.sql_preview.is_empty() {
            return;
        }
        self.review_open = true;
        self.run_result = None;
        self.run_error = None;
        cx.notify();
    }

    pub(super) fn close_review(&mut self, cx: &mut Context<Self>) {
        self.review_open = false;
        cx.notify();
    }

    pub(super) fn run_once(&mut self, cx: &mut Context<Self>) {
        if self.run_request.is_some() || self.sql_preview.is_empty() {
            return;
        }
        let params: Vec<QueryParam> = self
            .draft
            .parameter_slots()
            .iter()
            .map(|slot| QueryParam::Text(self.review_inputs.value(slot.index, cx)))
            .collect();
        let request_id = self.bridge.next_request_id();
        match self.bridge.send(UiCommand::RunQuery {
            request_id,
            connection_id: self.connection.id.clone(),
            sql: self.sql_preview.clone(),
            params,
            max_rows: self.draft.limit.or(Some(200)),
            schema: None,
            session_id: None,
            source: QuerySource::DataTools,
        }) {
            Ok(()) => {
                self.run_request = Some(request_id);
                self.run_result = None;
                self.run_error = None;
            }
            Err(_) => self.run_error = Some(super::CHANNEL_CLOSED.to_owned()),
        }
        cx.notify();
    }

    pub(super) fn render_review(&self, cx: &mut Context<Self>) -> AnyElement {
        if !self.review_open {
            return div().into_any_element();
        }
        let running = self.run_request.is_some();
        let slots = self.draft.parameter_slots();
        let mut group = GroupBox::new().outline().title("Review & run once").child(
            div().text_size(tokens::text_caption()).child(
                Label::new(
                    "This panel never auto-runs. Run once sends the SQL exactly one time with the values below.",
                )
                .text_color(cx.theme().muted_foreground),
            ),
        );
        if slots.is_empty() {
            group = group.child(
                Label::new("No typed placeholders — this query has no WHERE values to bind.")
                    .text_color(cx.theme().muted_foreground),
            );
        } else {
            for slot in &slots {
                group = group.child(self.param_row(slot, cx));
            }
        }
        group = group.child(self.review_run_actions(running, cx));
        if let Some(error) = &self.run_error {
            group = group.child(Alert::error("qb-run-error", error.clone()).small());
        }
        if let Some(result) = &self.run_result {
            group = group.child(render_run_result(result, cx));
        }
        group.into_any_element()
    }

    fn review_run_actions(&self, running: bool, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(
                Button::new("query-builder-run-once")
                    .primary()
                    .label(if running { "Running…" } else { "Run once" })
                    .disabled(running || self.sql_preview.is_empty())
                    .on_click(cx.listener(|this, _, _, cx| this.run_once(cx))),
            )
            .child(
                Button::new("query-builder-close-review")
                    .ghost()
                    .small()
                    .label("Close review")
                    .disabled(running)
                    .on_click(cx.listener(|this, _, _, cx| this.close_review(cx))),
            )
            .into_any_element()
    }

    /// The placeholder's column data type, looked up from the FROM/JOIN
    /// table that owns `slot.alias`; falls back to "text" when introspection
    /// has no column metadata for it.
    fn param_type_hint(&self, slot: &ParamSlot) -> Option<String> {
        let source: Option<&BuilderTable> = self
            .draft
            .table
            .as_ref()
            .filter(|table| table.alias == slot.alias)
            .or_else(|| {
                self.draft
                    .joins
                    .iter()
                    .map(|join| &join.table)
                    .find(|table| table.alias == slot.alias)
            });
        let table = source?;
        let schema = self.schema.as_ref()?;
        Some(
            super::catalog::columns_for(schema, &table.schema, &table.name)
                .iter()
                .find(|column| column.name == slot.column)
                .map(|column| column.data_type.clone())
                .unwrap_or_else(|| "text".to_owned()),
        )
    }

    fn param_row(&self, slot: &ParamSlot, cx: &mut Context<Self>) -> AnyElement {
        let data_type = self.param_type_hint(slot);
        let input = match self.review_inputs.entity(slot.index) {
            Some(state) => div().w(px(220.)).child(Input::new(&state)).into_any_element(),
            None => div().into_any_element(),
        };
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_2()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(Tag::info().outline().xsmall().child(format!("${}", slot.index)))
                    .child(Label::new(format!("{}.{}", slot.alias, slot.column)))
                    .when_some(data_type, |row, data_type| {
                        row.child(Label::new(data_type).text_color(cx.theme().muted_foreground))
                    }),
            )
            .child(input)
            .into_any_element()
    }
}

fn render_run_result(result: &UiQueryResult, cx: &Context<QueryBuilderPanel>) -> AnyElement {
    let shown = result.rows.iter().take(5);
    let mut rows_preview = div().flex().flex_col().gap_1();
    for row in shown {
        let text = row.iter().map(cell_text).collect::<Vec<_>>().join(" | ");
        rows_preview = rows_preview.child(
            div()
                .text_size(tokens::text_caption())
                .font_family("monospace")
                .child(Label::new(text)),
        );
    }
    let truncated = result.rows.len() < result.row_count as usize;
    div()
        .flex()
        .flex_col()
        .gap_1p5()
        .child(
            Label::new(format!(
                "{} row(s) in {} ms{}",
                result.row_count,
                result.duration_ms,
                if truncated { " (preview truncated)" } else { "" }
            ))
            .text_color(cx.theme().success),
        )
        .child(rows_preview)
        .into_any_element()
}

fn cell_text(cell: &UiCell) -> String {
    match cell {
        UiCell::Null => "NULL".to_owned(),
        UiCell::Boolean(value) => value.to_string(),
        UiCell::Number(value) | UiCell::Text(value) | UiCell::Json(value) | UiCell::Bytes(value) => value.clone(),
    }
}
