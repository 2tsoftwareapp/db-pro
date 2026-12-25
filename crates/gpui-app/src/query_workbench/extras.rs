//! Explain plan and schema DDL requests.

use std::rc::Rc;

use db_pro_protocol::{RequestId, UiCommand, UiEvent};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants, DropdownButton},
    menu::{PopupMenu, PopupMenuItem},
    Disableable as _, Sizable as _,
};
use gpui_kit::{AnyElement, App, Context, IntoElement as _, Window};

use super::explain_view::{render_explain_panel, ExplainPanelActions};
use super::{driver_type, QueryWorkbench};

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
    fn explain(&mut self, analyze: bool, cx: &App) {
        let origin = self.origin_at_cursor(cx);
        let tab = self.active_tab();
        let tab_id = tab.id.clone();
        let prepared = match (origin, driver_type(&self.connection.driver)) {
            (Err(message), _) => Err(message.to_owned()),
            (Ok(origin), _) if origin.sql.is_empty() => Err("Enter SQL before explaining it.".to_owned()),
            (Ok(origin), Some(driver)) => tab.query_parameters.prepare(origin, &self.connection.driver, driver),
            (Ok(_), None) => Err(format!("Unsupported database engine: {}", self.connection.driver)),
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
                let command = UiCommand::ExplainQuery {
                    request_id,
                    connection_id: self.connection.id.clone(),
                    sql: query.sql,
                    params: query.params,
                    analyze,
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
        let disabled = busy || self.active_tab().running_request.is_some();
        let wb = cx.weak_entity();
        DropdownButton::new("explain-query-dropdown")
            .ghost()
            .small()
            .button(
                Button::new("explain-query")
                    .ghost()
                    .small()
                    .icon(LucideIcon::ListTree)
                    .label(if busy { "Explaining…" } else { "Explain" })
                    .tooltip("Explain execution plan (safe, does not execute statement)")
                    .disabled(disabled)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.explain(false, cx);
                        cx.notify();
                    })),
            )
            .dropdown_menu(move |menu: PopupMenu, _, _| build_explain_menu(menu, wb.clone(), disabled))
            .into_any_element()
    }

    pub(super) fn render_plan(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let explain = self.extras.explain.as_ref()?;
        if explain.tab_id != self.active_tab().id {
            return None;
        }
        let tab_id = explain.tab_id.clone();
        let weak_mode = cx.weak_entity();
        let weak_close = cx.weak_entity();
        let actions = ExplainPanelActions {
            on_set_mode: Some(Rc::new(move |mode, _, cx| {
                let _ = weak_mode.update(cx, |this, cx| {
                    this.explain_mode = mode;
                    cx.notify();
                });
            })),
            on_close: Some(Rc::new(move |_, cx| {
                let _ = weak_close.update(cx, |this, cx| {
                    this.extras.clear_plan(&tab_id);
                    cx.notify();
                });
            })),
        };
        Some(render_explain_panel(
            explain.outcome.as_ref(),
            self.explain_mode,
            actions,
            cx,
        ))
    }
}

fn build_explain_menu(menu: PopupMenu, wb: gpui_kit::WeakEntity<QueryWorkbench>, disabled: bool) -> PopupMenu {
    let wb_plan = wb.clone();
    menu.item(
        PopupMenuItem::new("Explain Plan (safe)")
            .icon(LucideIcon::ListTree)
            .disabled(disabled)
            .on_click(move |_, _, cx| {
                let _ = wb_plan.update(cx, |this, cx| {
                    this.explain(false, cx);
                    cx.notify();
                });
            }),
    )
    .item(
        PopupMenuItem::new("Explain Analyze (executes query)")
            .icon(LucideIcon::Activity)
            .disabled(disabled)
            .on_click(move |_, _, cx| {
                let _ = wb.update(cx, |this, cx| {
                    this.explain(true, cx);
                    cx.notify();
                });
            }),
    )
}
