//! Explain plan and table DDL requests.

use db_pro_protocol::{RequestId, UiCommand, UiEvent};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _,
    button::{Button, ButtonVariants},
    label::Label,
    scroll::ScrollableElement as _,
};
use gpui_kit::{AnyElement, App, Context, IntoElement as _, ParentElement as _, Styled as _, Window, div, px};

use super::{QueryWorkbench, driver_type};

const CHANNEL_CLOSED: &str = "Runtime command channel is closed";

struct Explain {
    tab_id: String,
    request: Option<RequestId>,
    outcome: Option<Result<String, String>>,
}

#[derive(Default)]
pub(super) struct Extras {
    explain: Option<Explain>,
    ddl_request: Option<RequestId>,
    ddl_ready: Option<String>,
}

impl Extras {
    pub(super) fn clear_plan(&mut self, tab_id: &str) {
        if self.explain.as_ref().is_some_and(|explain| explain.tab_id == tab_id) {
            self.explain = None;
        }
    }
}

impl QueryWorkbench {
    fn explain(&mut self, cx: &App) {
        let tab = self.active_tab();
        let sql = tab.editor.read(cx).value().trim().to_owned();
        let tab_id = tab.id.clone();
        let prepared = match driver_type(&self.connection.driver) {
            _ if sql.is_empty() => Err("Enter SQL before explaining it.".to_owned()),
            Some(driver) => tab.query_parameters.prepare(&sql, &self.connection.driver, driver),
            None => Err(format!("Unsupported database engine: {}", self.connection.driver)),
        };
        let schema = tab.query_schema.selected(cx);
        let mut explain = Explain {
            tab_id: tab_id.clone(),
            request: None,
            outcome: None,
        };
        match prepared {
            Ok(query) => {
                let request_id = self.bridge.next_request_id();
                // `analyze` stays off: EXPLAIN ANALYZE would execute the statement.
                let command = UiCommand::ExplainQuery {
                    request_id,
                    connection_id: self.connection.id.clone(),
                    sql: query.sql,
                    params: query.params,
                    analyze: false,
                    schema,
                    session_id: Some(tab_id),
                };
                if self.bridge.send(command).is_ok() {
                    explain.request = Some(request_id);
                } else {
                    explain.outcome = Some(Err(CHANNEL_CLOSED.to_owned()));
                }
            }
            Err(error) => explain.outcome = Some(Err(error)),
        }
        self.extras.explain = Some(explain);
    }

    pub(super) fn load_table_ddl(&mut self, schema: String, table: String) {
        if self.extras.ddl_request.is_some() {
            return;
        }
        let request_id = self.bridge.next_request_id();
        let command = UiCommand::LoadTableDdl {
            request_id,
            connection_id: self.connection.id.clone(),
            schema,
            table,
        };
        if self.bridge.send(command).is_ok() {
            self.extras.ddl_request = Some(request_id);
        } else {
            self.active_tab_mut().error = Some(CHANNEL_CLOSED.to_owned());
        }
    }

    pub(super) fn on_extras_event(&mut self, event: &UiEvent) -> bool {
        let explain_request = self.extras.explain.as_ref().and_then(|explain| explain.request);
        match event {
            UiEvent::ExplainCompleted { request_id, plan } if explain_request == Some(*request_id) => {
                self.finish_explain(Ok(plan.clone()));
            }
            UiEvent::QueryFailed { request_id, message } if explain_request == Some(*request_id) => {
                self.finish_explain(Err(message.clone()));
            }
            UiEvent::TableDdlLoaded { request_id, sql } if self.extras.ddl_request == Some(*request_id) => {
                self.extras.ddl_request = None;
                self.extras.ddl_ready = Some(sql.clone());
            }
            UiEvent::QueryFailed { request_id, message } if self.extras.ddl_request == Some(*request_id) => {
                self.extras.ddl_request = None;
                self.active_tab_mut().error = Some(format!("Could not load DDL: {message}"));
            }
            _ => return false,
        }
        true
    }

    fn finish_explain(&mut self, outcome: Result<String, String>) {
        if let Some(explain) = &mut self.extras.explain {
            explain.request = None;
            explain.outcome = Some(outcome);
        }
    }

    /// Opening a tab needs a window, so loaded DDL waits for the next render.
    pub(super) fn open_loaded_ddl(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(sql) = self.extras.ddl_ready.take() {
            self.open_sql(&sql, window, cx);
        }
    }

    pub(crate) fn open_sql(&mut self, sql: &str, window: &mut Window, cx: &mut Context<Self>) {
        // Staged table edits keep the preview open; a new tab would hide behind it.
        self.close_table_preview();
        if self.table_preview.is_some() {
            cx.notify();
            return;
        }
        let tab_count = self.tabs.len();
        self.add_query_tab(window, cx);
        if self.tabs.len() > tab_count {
            self.active_tab_mut().replace_sql(sql, window, cx);
            self.show_schema_overview = false;
            self.schema_diagram_focus = None;
        }
        cx.notify();
    }

    pub(super) fn render_explain_action(&self, cx: &mut Context<Self>) -> AnyElement {
        let busy = self
            .extras
            .explain
            .as_ref()
            .is_some_and(|explain| explain.request.is_some());
        Button::new("explain-query")
            .secondary()
            .label(if busy { "Explaining…" } else { "Explain" })
            .disabled(busy || self.active_tab().running_request.is_some())
            .on_click(cx.listener(|this, _, _, cx| {
                this.explain(cx);
                cx.notify();
            }))
            .into_any_element()
    }

    /// The plan panel replaces results for the tab that asked for it.
    pub(super) fn render_plan(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let explain = self.extras.explain.as_ref()?;
        if explain.tab_id != self.active_tab().id {
            return None;
        }
        let (text, color) = match &explain.outcome {
            None => ("Explaining…".to_owned(), cx.theme().muted_foreground),
            Some(Ok(plan)) if plan.trim().is_empty() => (
                "The database returned an empty plan.".to_owned(),
                cx.theme().muted_foreground,
            ),
            Some(Ok(plan)) => (plan.clone(), cx.theme().foreground),
            Some(Err(error)) => (error.clone(), cx.theme().danger),
        };
        let tab_id = explain.tab_id.clone();
        let lines = text
            .lines()
            .map(|line| div().child(Label::new(line.to_owned()).text_color(color)))
            .collect::<Vec<_>>();
        Some(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h(px(0.))
                .gap_2()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(Label::new("Query plan"))
                        .child(
                            Button::new("close-plan")
                                .ghost()
                                .label("Close plan")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.extras.clear_plan(&tab_id);
                                    cx.notify();
                                })),
                        ),
                )
                .child(
                    div()
                        .flex_1()
                        .min_h(px(0.))
                        .overflow_y_scrollbar()
                        .text_size(px(12.))
                        .font_family(cx.theme().mono_font_family.clone())
                        .children(lines),
                )
                .into_any_element(),
        )
    }
}
