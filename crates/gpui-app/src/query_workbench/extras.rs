//! Explain plan and schema DDL requests.

use std::rc::Rc;

use db_pro_core::domain::explain_plan::QueryPlan;
use db_pro_protocol::{RequestId, UiCommand, UiEvent};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants, DropdownButton},
    menu::{PopupMenu, PopupMenuItem},
    ActiveTheme as _, Disableable as _, Icon, Selectable as _, Sizable as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{AnyElement, App, Context, IntoElement as _, Styled as _, Window};

use super::{
    driver_type,
    execution_events::now_ms,
    explain_view::{parse_explain_plan, plan_message},
    result_state::{MessageTag, QueryMessage},
    OutputTab, QueryWorkbench,
};

const CHANNEL_CLOSED: &str = "Runtime command channel is closed";

/// The latest plan of a tab. It stays next to the results until it is closed or
/// another statement is explained.
pub(super) struct TabPlan {
    /// `§n` of the explained statement, when it is a whole statement.
    pub(super) section: Option<usize>,
    pub(super) analyze: bool,
    pub(super) sql: String,
    pub(super) request: Option<RequestId>,
    pub(super) outcome: Option<Result<String, String>>,
    pub(super) parsed: Option<Rc<QueryPlan>>,
}

#[derive(Default)]
pub(super) struct Extras {
    ddl_request: Option<RequestId>,
    ddl_ready: Option<String>,
}

impl QueryWorkbench {
    pub(super) fn explain(&mut self, analyze: bool, cx: &App) {
        let origin = self.origin_at_cursor(cx);
        let tab = self.active_tab();
        let mut plan = TabPlan {
            section: None,
            analyze,
            sql: String::new(),
            request: None,
            outcome: None,
            parsed: None,
        };
        if let Ok(origin) = &origin {
            plan.section = origin.targets.first().map(|section| section.number);
            plan.sql.clone_from(&origin.sql);
        }
        let prepared = match (origin, driver_type(&self.connection.driver)) {
            (Err(message), _) => Err(message.to_owned()),
            (Ok(origin), _) if origin.sql.is_empty() => Err("Enter SQL before explaining it.".to_owned()),
            (Ok(origin), Some(driver)) => tab.query_parameters.prepare(origin, &self.connection.driver, driver),
            (Ok(_), None) => Err(format!("Unsupported database engine: {}", self.connection.driver)),
        };
        match prepared {
            Ok(query) => {
                let request_id = self.bridge.next_request_id();
                let command = UiCommand::ExplainQuery {
                    request_id,
                    connection_id: self.connection.id.clone(),
                    sql: query.sql,
                    params: query.params,
                    analyze,
                    schema: tab.query_schema.selected(cx),
                    session_id: Some(tab.id.clone()),
                };
                if self.bridge.send(command).is_ok() {
                    plan.request = Some(request_id);
                } else {
                    plan.outcome = Some(Err(CHANNEL_CLOSED.to_owned()));
                }
            }
            Err(error) => plan.outcome = Some(Err(error)),
        }
        let tab = self.active_tab_mut();
        tab.plan = Some(plan);
        tab.output_tab = OutputTab::Plan;
    }

    /// Loads a script that recreates `schema`; it opens in a new tab.
    pub(super) fn load_schema_ddl(&mut self, schema: String) {
        if self.extras.ddl_request.is_some() {
            return;
        }
        let request_id = self.bridge.next_request_id();
        let command = UiCommand::LoadSchemaDdl {
            request_id,
            connection_id: self.connection.id.clone(),
            schema,
        };
        if self.bridge.send(command).is_ok() {
            self.extras.ddl_request = Some(request_id);
        } else {
            self.active_tab_mut().error = Some(CHANNEL_CLOSED.to_owned());
        }
    }

    pub(super) fn on_extras_event(&mut self, event: &UiEvent) -> bool {
        match event {
            UiEvent::ExplainCompleted { request_id, plan } => {
                return self.finish_explain(*request_id, Ok(plan.clone()))
            }
            UiEvent::QueryFailed { request_id, message } if self.finish_explain(*request_id, Err(message.clone())) => {}
            UiEvent::QueryCancelled { request_id }
                if self.finish_explain(*request_id, Err("Explain was cancelled.".to_owned())) => {}
            UiEvent::SchemaDdlLoaded { request_id, sql } if self.extras.ddl_request == Some(*request_id) => {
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

    /// Stores the outcome on the tab that asked for it. `false` when no tab did.
    fn finish_explain(&mut self, request_id: RequestId, outcome: Result<String, String>) -> bool {
        let Some(index) = self
            .tabs
            .iter()
            .position(|tab| tab.plan.as_ref().is_some_and(|plan| plan.request == Some(request_id)))
        else {
            return false;
        };
        let Some(plan) = self.tabs[index].plan.as_mut() else {
            return false;
        };
        plan.request = None;
        plan.parsed = outcome
            .as_ref()
            .ok()
            .and_then(|raw| parse_explain_plan(raw))
            .map(Rc::new);
        let message = plan.parsed.as_ref().map(|parsed| {
            QueryMessage::note(
                MessageTag::Plan,
                plan.section,
                plan_message(parsed, plan.section),
                now_ms(),
            )
        });
        plan.outcome = Some(outcome);
        self.push_messages(index, message);
        true
    }

    pub(super) fn close_plan(&mut self) {
        let tab = self.active_tab_mut();
        tab.plan = None;
        if tab.output_tab == OutputTab::Plan {
            tab.output_tab = OutputTab::Results;
        }
    }

    /// Opening a tab needs a window, so loaded DDL waits for the next render.
    pub(super) fn open_loaded_ddl(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(sql) = self.extras.ddl_ready.take() {
            self.open_sql(&sql, window, cx);
        }
    }

    pub(crate) fn quick_open_tabs_with_ids(&self, cx: &App) -> Vec<(String, String, String)> {
        self.tabs
            .iter()
            .map(|tab| {
                (
                    tab.id.clone(),
                    tab.title.clone(),
                    tab.editor.read(cx).value().to_string(),
                )
            })
            .collect()
    }

    pub(crate) fn activate_query_tab_by_id(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(index) = self.tab_index(id) else {
            return;
        };
        self.activate_query_tab(index);
        if self.table_preview.is_none() {
            self.show_schema_overview = false;
            self.schema_diagram_focus = None;
            self.focus_editor(window, cx);
        }
    }

    pub(crate) fn open_sql_snippet(&mut self, template: &str, window: &mut Window, cx: &mut Context<Self>) {
        let tab_count = self.tabs.len();
        self.open_sql("", window, cx);
        if self.tabs.len() > tab_count {
            self.insert_snippet_template(template, window, cx);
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

    pub(super) fn render_explain_action(&self, compact: bool, cx: &mut Context<Self>) -> AnyElement {
        let busy = self
            .active_tab()
            .plan
            .as_ref()
            .is_some_and(|plan| plan.request.is_some());
        let disabled = busy || self.active_tab().running_request.is_some();
        let wb = cx.weak_entity();
        DropdownButton::new("explain-query-dropdown")
            .ghost()
            .small()
            .button(
                Button::new("explain-query")
                    .ghost()
                    .small()
                    .icon(Icon::new(LucideIcon::Network).text_color(cx.theme().magenta))
                    .when(!compact || busy, |button| {
                        button.label(if busy { "Explaining…" } else { "Explain" })
                    })
                    .selected(self.active_tab().output_tab == OutputTab::Plan)
                    .tooltip("Explain execution plan (safe, does not execute statement)")
                    .disabled(disabled)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.focus_editor(window, cx);
                        this.explain(false, cx);
                        cx.notify();
                    })),
            )
            .dropdown_menu(move |menu: PopupMenu, _, _| build_explain_menu(menu, wb.clone(), disabled))
            .into_any_element()
    }
}

fn build_explain_menu(menu: PopupMenu, wb: gpui_kit::WeakEntity<QueryWorkbench>, disabled: bool) -> PopupMenu {
    let wb_plan = wb.clone();
    menu.item(
        PopupMenuItem::new("Explain Plan (safe)")
            .icon(LucideIcon::ListTree)
            .disabled(disabled)
            .on_click(move |_, window, cx| {
                let _ = wb_plan.update(cx, |this, cx| {
                    this.focus_editor(window, cx);
                    this.explain(false, cx);
                    cx.notify();
                });
            }),
    )
    .item(
        PopupMenuItem::new("Explain Analyze (executes query)")
            .icon(LucideIcon::Activity)
            .disabled(disabled)
            .on_click(move |_, window, cx| {
                let _ = wb.update(cx, |this, cx| {
                    this.focus_editor(window, cx);
                    this.explain(true, cx);
                    cx.notify();
                });
            }),
    )
}
