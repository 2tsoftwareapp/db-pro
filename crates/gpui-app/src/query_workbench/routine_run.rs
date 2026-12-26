//! "Run Function" / "Call Procedure" dialog: a structured argument form, a preflight view of the
//! call it will run, and the result or error of running it.

use std::collections::HashMap;

use db_pro_core::domain::history::QuerySource;
use db_pro_core::domain::query::QueryParam;
use db_pro_protocol::{RequestId, UiCell, UiCommand, UiEvent, UiFunctionSummary};
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    input::{Input, InputState},
    label::Label,
    scroll::ScrollableElement as _,
    ActiveTheme as _, Disableable as _, Icon, Sizable as _, StyledExt as _,
};
use gpui_kit::{
    div, AnyElement, App, AppContext as _, Context, Entity, FocusHandle, Hsla, InteractiveElement as _,
    IntoElement as _, KeyDownEvent, MouseButton, ParentElement as _, Styled as _, Window,
};

use super::routine_run_model::{
    call_args, generated_call_sql, is_routine_procedure, prepare_call, routine_signature, RoutineCallArg,
};
use super::QueryWorkbench;
use crate::app::theme::surface_lowest;
use crate::app::tokens;

enum RoutineRunOutcome {
    Success {
        columns: Vec<String>,
        rows: Vec<Vec<String>>,
        row_count: u64,
        duration_ms: u64,
        truncated: bool,
    },
    Failed {
        message: String,
        sqlstate: Option<String>,
        hint: Option<String>,
    },
}

pub(super) struct RoutineRunDialog {
    function: UiFunctionSummary,
    driver: String,
    args: Vec<RoutineCallArg>,
    inputs: HashMap<String, Entity<InputState>>,
    request: Option<RequestId>,
    outcome: Option<RoutineRunOutcome>,
    error: Option<String>,
    focus: FocusHandle,
}

impl QueryWorkbench {
    pub(super) fn open_routine_run_dialog(
        &mut self,
        function: UiFunctionSummary,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Cancel any prior in-flight request before overwriting the dialog, matching
        // `close_routine_run_dialog`: otherwise a still-running call from a previous open
        // keeps running with no dialog left to show its result.
        if let Some(request_id) = self
            .sidebar
            .routine_run_dialog
            .as_ref()
            .and_then(|dialog| dialog.request)
        {
            let _ = self.bridge.send(UiCommand::CancelQuery { request_id });
        }
        let driver = self.connection.driver.clone();
        let args = call_args(&function);
        let inputs = args
            .iter()
            .filter(|argument| argument.takes_input())
            .map(|argument| {
                let state = cx.new(|cx| InputState::new(window, cx).placeholder(argument.data_type.clone()));
                (argument.bind_key(), state)
            })
            .collect();
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        self.sidebar.routine_run_dialog = Some(RoutineRunDialog {
            function,
            driver,
            args,
            inputs,
            request: None,
            outcome: None,
            error: None,
            focus,
        });
        cx.notify();
    }

    fn close_routine_run_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(request_id) = self
            .sidebar
            .routine_run_dialog
            .as_ref()
            .and_then(|dialog| dialog.request)
        {
            let _ = self.bridge.send(UiCommand::CancelQuery { request_id });
        }
        self.sidebar.routine_run_dialog = None;
        self.sidebar.tree_focus.focus(window, cx);
        cx.notify();
    }

    fn routine_run_input_values(&self, cx: &App) -> HashMap<String, String> {
        let Some(dialog) = &self.sidebar.routine_run_dialog else {
            return HashMap::new();
        };
        dialog
            .inputs
            .iter()
            .map(|(name, state)| (name.clone(), state.read(cx).value().to_string()))
            .collect()
    }

    fn run_routine(&mut self, cx: &mut Context<Self>) {
        if self.connection.readonly {
            return;
        }
        let values = self.routine_run_input_values(cx);
        let Some(dialog) = &self.sidebar.routine_run_dialog else {
            return;
        };
        if dialog.request.is_some() {
            return;
        }
        let prepared = match prepare_call(&dialog.driver, &dialog.function, &values) {
            Ok(prepared) => prepared,
            Err(error) => {
                if let Some(dialog) = &mut self.sidebar.routine_run_dialog {
                    dialog.error = Some(error);
                }
                cx.notify();
                return;
            }
        };
        let fetchable = super::driver_type(&dialog.driver)
            .is_some_and(|driver| super::fetch::is_fetchable(&prepared.sql, driver, false));
        let request_id = self.bridge.next_request_id();
        let sent = self.bridge.send(UiCommand::RunQuery {
            request_id,
            connection_id: self.connection.id.clone(),
            sql: prepared.sql,
            params: prepared.values.into_iter().map(QueryParam::Text).collect(),
            max_rows: fetchable.then_some(200),
            schema: None,
            session_id: None,
            source: QuerySource::DataTools,
        });
        let Some(dialog) = &mut self.sidebar.routine_run_dialog else {
            return;
        };
        match sent {
            Ok(()) => {
                dialog.request = Some(request_id);
                dialog.outcome = None;
                dialog.error = None;
            }
            Err(_) => dialog.error = Some("Runtime command channel is closed".to_owned()),
        }
        cx.notify();
    }

    fn open_routine_run_sql_in_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(dialog) = &self.sidebar.routine_run_dialog else {
            return;
        };
        let sql = generated_call_sql(&dialog.driver, &dialog.function);
        self.sidebar.routine_run_dialog = None;
        self.open_sql(&sql, window, cx);
    }

    pub(super) fn on_routine_run_event(&mut self, event: &UiEvent) -> bool {
        let Some(running) = self
            .sidebar
            .routine_run_dialog
            .as_ref()
            .and_then(|dialog| dialog.request)
        else {
            return false;
        };
        let Some(dialog) = &mut self.sidebar.routine_run_dialog else {
            return false;
        };
        match event {
            UiEvent::QueryCompleted {
                request_id,
                result,
                truncated,
                ..
            } if *request_id == running => {
                dialog.request = None;
                dialog.outcome = Some(RoutineRunOutcome::Success {
                    columns: result.columns.iter().map(|column| column.name.clone()).collect(),
                    rows: result
                        .rows
                        .iter()
                        .map(|row| row.iter().map(cell_text).collect())
                        .collect(),
                    row_count: result.row_count,
                    duration_ms: result.duration_ms,
                    truncated: *truncated,
                });
            }
            UiEvent::QueryFailedDetailed {
                request_id,
                message,
                sqlstate,
                hint,
                ..
            } if *request_id == running => {
                dialog.request = None;
                dialog.outcome = Some(RoutineRunOutcome::Failed {
                    message: message.clone(),
                    sqlstate: sqlstate.clone(),
                    hint: hint.clone(),
                });
            }
            UiEvent::QueryFailed { request_id, message } if *request_id == running => {
                dialog.request = None;
                dialog.outcome = Some(RoutineRunOutcome::Failed {
                    message: message.clone(),
                    sqlstate: None,
                    hint: None,
                });
            }
            _ => return false,
        }
        true
    }

    pub(super) fn render_routine_run_overlay(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let dialog = self.sidebar.routine_run_dialog.as_ref()?;
        let focus = dialog.focus.clone();
        let card = self.render_routine_run_card(dialog, cx);
        Some(render_modal_backdrop(
            "routine-run-backdrop",
            &focus,
            card,
            Self::close_routine_run_dialog,
            cx,
        ))
    }

    fn render_routine_run_card(&self, dialog: &RoutineRunDialog, cx: &mut Context<Self>) -> AnyElement {
        let colors = cx.theme().colors;
        let procedure = is_routine_procedure(&dialog.function);
        let verb = if procedure { "Call procedure" } else { "Run function" };
        div()
            .id("routine-run-dialog")
            .w(tokens::explorer_dialog_width())
            .max_w_full()
            .max_h(tokens::routine_run_dialog_max_height())
            .flex()
            .flex_col()
            .gap_3()
            .p_4()
            .rounded(tokens::radius_md())
            .border_1()
            .border_color(colors.border)
            .bg(colors.popover)
            .text_color(colors.popover_foreground)
            .text_size(tokens::text_ui())
            .shadow_lg()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .font_semibold()
                            .child(format!("{verb} {}", routine_signature(&dialog.function))),
                    )
                    .child(
                        div()
                            .text_size(tokens::text_caption())
                            .text_color(colors.muted_foreground)
                            .child(format!("{}.{}", dialog.function.schema, dialog.function.name)),
                    ),
            )
            .children(render_routine_args(dialog, cx))
            .child(render_routine_call_sql(dialog, cx))
            .children(dialog.error.clone().map(|error| notice(error, colors.danger)))
            .children(render_routine_outcome(dialog, cx))
            .child(self.render_routine_run_buttons(dialog, cx))
            .into_any_element()
    }

    fn render_routine_run_buttons(&self, dialog: &RoutineRunDialog, cx: &mut Context<Self>) -> AnyElement {
        let running = dialog.request.is_some();
        let colors = cx.theme().colors;
        div()
            .flex()
            .items_center()
            .gap_2()
            .children(self.connection.readonly.then(|| {
                div()
                    .text_size(tokens::text_caption())
                    .text_color(colors.muted_foreground)
                    .child("Read-only connection — Run/Call is disabled.")
            }))
            .child(
                Button::new("routine-run-open-editor")
                    .ghost()
                    .small()
                    .label("Open in Editor")
                    .disabled(running)
                    .on_click(cx.listener(|this, _, window, cx| this.open_routine_run_sql_in_editor(window, cx))),
            )
            .child(div().flex_1())
            .child(
                Button::new("routine-run-close")
                    .secondary()
                    .small()
                    .label(if running { "Close" } else { "Cancel" })
                    .on_click(cx.listener(|this, _, window, cx| this.close_routine_run_dialog(window, cx))),
            )
            .child(
                Button::new("routine-run-confirm")
                    .success()
                    .small()
                    .label(if is_routine_procedure(&dialog.function) {
                        "Call"
                    } else {
                        "Run"
                    })
                    .loading(running)
                    .disabled(running || self.connection.readonly)
                    .on_click(cx.listener(|this, _, _, cx| this.run_routine(cx))),
            )
            .into_any_element()
    }
}

/// A dialog's full-surface backdrop: focus trap, dimmed background, Escape to close, and `card`
/// centered on top.
pub(super) fn render_modal_backdrop(
    id: &'static str,
    focus: &FocusHandle,
    card: AnyElement,
    close: impl Fn(&mut QueryWorkbench, &mut Window, &mut Context<QueryWorkbench>) + 'static,
    cx: &mut Context<QueryWorkbench>,
) -> AnyElement {
    div()
        .id(id)
        .track_focus(focus)
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .p_4()
        .bg(cx.theme().background.opacity(0.62))
        .occlude()
        .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
            if event.keystroke.key == "escape" {
                close(this, window, cx);
                cx.stop_propagation();
            }
        }))
        .child(card)
        .into_any_element()
}

fn render_routine_args(dialog: &RoutineRunDialog, cx: &mut Context<QueryWorkbench>) -> Option<AnyElement> {
    if dialog.args.is_empty() {
        return None;
    }
    let colors = cx.theme().colors;
    let mut rows = div()
        .flex()
        .flex_col()
        .gap_2()
        .max_h(tokens::routine_args_list_max_height())
        .overflow_y_scrollbar();
    for argument in &dialog.args {
        rows = rows.child(render_routine_arg_row(dialog, argument, colors.muted_foreground));
    }
    Some(
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(Label::new("Arguments"))
            .child(rows)
            .into_any_element(),
    )
}

fn render_routine_arg_row(dialog: &RoutineRunDialog, argument: &RoutineCallArg, muted: Hsla) -> AnyElement {
    let label = div()
        .w(tokens::routine_arg_label_width())
        .flex_shrink_0()
        .flex()
        .flex_col()
        .child(div().child(argument.name.clone()))
        .child(
            div()
                .text_size(tokens::text_caption())
                .text_color(muted)
                .child(format!("{} · {}", argument.mode, argument.data_type)),
        );
    let field = if let Some(state) = dialog.inputs.get(&argument.bind_key()) {
        div()
            .w(tokens::routine_arg_input_width())
            .child(Input::new(state))
            .into_any_element()
    } else if argument.has_default {
        div()
            .text_size(tokens::text_caption())
            .text_color(muted)
            .child(format!("Default: {}", argument.default_expr))
            .into_any_element()
    } else {
        div()
            .text_size(tokens::text_caption())
            .text_color(muted)
            .child("Output — not entered")
            .into_any_element()
    };
    div()
        .flex()
        .items_center()
        .gap_3()
        .child(label)
        .child(field)
        .into_any_element()
}

fn render_routine_call_sql(dialog: &RoutineRunDialog, cx: &Context<QueryWorkbench>) -> AnyElement {
    div()
        .max_h(tokens::explorer_dialog_sql_height())
        .overflow_y_scrollbar()
        .p_2()
        .rounded(tokens::radius_sm())
        .border_1()
        .border_color(cx.theme().border)
        .bg(surface_lowest(cx.theme()))
        .font_family(cx.theme().mono_font_family.clone())
        .text_size(tokens::text_caption())
        .child(generated_call_sql(&dialog.driver, &dialog.function))
        .into_any_element()
}

fn render_routine_outcome(dialog: &RoutineRunDialog, cx: &Context<QueryWorkbench>) -> Option<AnyElement> {
    let colors = cx.theme().colors;
    match dialog.outcome.as_ref()? {
        RoutineRunOutcome::Failed {
            message,
            sqlstate,
            hint,
        } => Some(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .p_2()
                .rounded(tokens::radius_sm())
                .border_1()
                .border_color(colors.danger)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1p5()
                        .text_color(colors.danger)
                        .child(Icon::new(gpui_kit::assets::IconName::TriangleAlert).xsmall())
                        .child(div().font_semibold().child("Call failed"))
                        .children(sqlstate.clone().map(|code| {
                            div()
                                .text_size(tokens::text_caption())
                                .text_color(colors.muted_foreground)
                                .child(format!("SQLSTATE {code}"))
                        })),
                )
                .child(div().text_color(colors.danger).child(message.clone()))
                .children(hint.clone().map(|hint| {
                    div()
                        .text_size(tokens::text_caption())
                        .text_color(colors.muted_foreground)
                        .child(hint)
                }))
                .into_any_element(),
        ),
        RoutineRunOutcome::Success {
            columns,
            rows,
            row_count,
            duration_ms,
            truncated,
        } => Some(render_routine_result_table(
            columns,
            rows,
            *row_count,
            *duration_ms,
            *truncated,
            cx,
        )),
    }
}

fn render_routine_result_table(
    columns: &[String],
    rows: &[Vec<String>],
    row_count: u64,
    duration_ms: u64,
    truncated: bool,
    cx: &Context<QueryWorkbench>,
) -> AnyElement {
    let colors = cx.theme().colors;
    let summary = if columns.is_empty() {
        format!("Ran in {duration_ms} ms. No rows returned.")
    } else {
        let truncated_note = if truncated { " (truncated)" } else { "" };
        format!("Ran in {duration_ms} ms. {row_count} row(s){truncated_note}.")
    };
    let mut table = div()
        .flex()
        .flex_col()
        .max_h(tokens::routine_result_max_height())
        .overflow_scrollbar();
    if !columns.is_empty() {
        table = table.child(
            div()
                .flex()
                .gap_3()
                .pb_1()
                .border_b_1()
                .border_color(colors.border)
                .font_semibold()
                .children(
                    columns
                        .iter()
                        .cloned()
                        .map(|name| div().min_w(tokens::routine_result_column_min_width()).child(name)),
                ),
        );
        let mono_font = cx.theme().mono_font_family.clone();
        for row in rows {
            table = table.child(
                div().flex().gap_3().py_0p5().font_family(mono_font.clone()).children(
                    row.iter()
                        .cloned()
                        .map(|value| div().min_w(tokens::routine_result_column_min_width()).child(value)),
                ),
            );
        }
    }
    div()
        .flex()
        .flex_col()
        .gap_1p5()
        .child(
            div()
                .flex()
                .items_center()
                .gap_1p5()
                .text_color(colors.success)
                .child(Icon::new(gpui_kit::assets::IconName::CircleCheck).xsmall())
                .child(summary),
        )
        .child(table)
        .into_any_element()
}

fn notice(message: String, color: Hsla) -> AnyElement {
    div()
        .flex()
        .items_start()
        .gap_1p5()
        .text_size(tokens::text_caption())
        .text_color(color)
        .child(Icon::new(gpui_kit::assets::IconName::TriangleAlert).xsmall())
        .child(div().flex_1().min_w_0().child(message))
        .into_any_element()
}

fn cell_text(cell: &UiCell) -> String {
    match cell {
        UiCell::Null => "NULL".to_owned(),
        UiCell::Boolean(value) => value.to_string(),
        UiCell::Number(value) | UiCell::Text(value) | UiCell::Json(value) | UiCell::Bytes(value) => value.clone(),
    }
}
