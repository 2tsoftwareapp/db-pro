//! Confirmation dialog for emptying, truncating and dropping explorer objects.

use db_pro_core::domain::connection::ConnectionEnvironment;
use db_pro_protocol::{RequestId, UiCommand, UiEvent};
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    checkbox::Checkbox,
    radio::{Radio, RadioGroup},
    scroll::ScrollableElement as _,
    ActiveTheme as _, Disableable as _, Icon, Sizable as _, StyledExt as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{
    div, AnyElement, Context, FocusHandle, Hsla, InteractiveElement as _, IntoElement as _, KeyDownEvent, MouseButton,
    ParentElement as _, Styled as _, Window,
};

use super::sidebar_destroy_model::{DestroyAction, DestroyPlan};
use super::sidebar_menu_model::SidebarMenuTarget;
use super::QueryWorkbench;
use crate::app::notifications::FeedbackLevel;
use crate::app::theme::surface_lowest;
use crate::app::tokens;

pub(super) struct DestroyDialog {
    plan: DestroyPlan,
    action: DestroyAction,
    cascade: bool,
    /// Set once this dialog's statement is running.
    request: Option<RequestId>,
    error: Option<String>,
    focus: FocusHandle,
}

/// A confirmed statement. It outlives the dialog, so closing the dialog never loses the outcome.
pub(super) struct DestroyRun {
    request_id: RequestId,
    plan: DestroyPlan,
    action: DestroyAction,
}

impl QueryWorkbench {
    /// Asks before anything is changed. `action` falls back to the first one the engine supports.
    pub(super) fn open_destroy_dialog(
        &mut self,
        targets: Vec<SidebarMenuTarget>,
        action: DestroyAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let plan = DestroyPlan {
            driver: self.connection.driver.clone(),
            targets,
        };
        let actions = plan.actions();
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        self.sidebar.destroy_dialog = Some(DestroyDialog {
            action: if actions.contains(&action) { action } else { actions[0] },
            plan,
            cascade: false,
            request: None,
            error: None,
            focus,
        });
        cx.notify();
    }

    fn close_destroy_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sidebar.destroy_dialog = None;
        self.sidebar.tree_focus.focus(window, cx);
        cx.notify();
    }

    /// The statement runs on its own session, so open transactions and running queries on this
    /// connection could block it on their locks, and staged edits would lose their table.
    fn destroy_blocker(&self, plan: &DestroyPlan) -> Option<&'static str> {
        if self.sidebar.destroy_run.is_some() || self.is_table_design_running() {
            return Some("Another schema change is still running on this connection.");
        }
        if self
            .tabs
            .iter()
            .any(|tab| tab.running_request.is_some() || tab.in_transaction || tab.pending_transaction.is_some())
        {
            return Some("Finish running queries and commit or roll back open transactions first.");
        }
        self.all_table_previews()
            .any(|preview| {
                plan.affects(&preview.schema, &preview.table) && super::table_tabs::has_unsaved_edits(preview)
            })
            .then_some("Save or discard the staged edits in this table first.")
    }

    fn confirm_destroy(&mut self, cx: &mut Context<Self>) {
        let Some(dialog) = &self.sidebar.destroy_dialog else {
            return;
        };
        if self.connection.readonly || self.destroy_blocker(&dialog.plan).is_some() {
            return;
        }
        let (plan, action) = (dialog.plan.clone(), dialog.action);
        let sent = plan.sql(action, dialog.cascade).and_then(|sql| {
            let request_id = self.bridge.next_request_id();
            self.bridge
                .send(UiCommand::ExecuteDdl {
                    request_id,
                    connection_id: self.connection.id.clone(),
                    sql,
                })
                .map(|()| request_id)
                .map_err(|_| "Runtime command channel is closed".to_owned())
        });
        let Some(dialog) = &mut self.sidebar.destroy_dialog else {
            return;
        };
        match sent {
            Ok(request_id) => {
                dialog.request = Some(request_id);
                dialog.error = None;
                self.sidebar.destroy_run = Some(DestroyRun {
                    request_id,
                    plan,
                    action,
                });
            }
            Err(error) => dialog.error = Some(error),
        }
        cx.notify();
    }

    fn open_destroy_sql_in_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(dialog) = &self.sidebar.destroy_dialog else {
            return;
        };
        if let Ok(sql) = dialog.plan.sql(dialog.action, dialog.cascade) {
            self.sidebar.destroy_dialog = None;
            self.open_sql(&sql, window, cx);
        }
    }

    pub(super) fn on_destroy_event(&mut self, event: &UiEvent) -> bool {
        let Some(running) = self.sidebar.destroy_run.as_ref().map(|run| run.request_id) else {
            return false;
        };
        match event {
            UiEvent::DdlCompleted { request_id, .. } if *request_id == running => self.finish_destroy(Ok(())),
            UiEvent::QueryFailed { request_id, message } if *request_id == running => {
                self.finish_destroy(Err(message.clone()));
            }
            _ => return false,
        }
        true
    }

    fn finish_destroy(&mut self, outcome: Result<(), String>) {
        let Some(run) = self.sidebar.destroy_run.take() else {
            return;
        };
        let dialog = self
            .sidebar
            .destroy_dialog
            .as_mut()
            .filter(|dialog| dialog.request == Some(run.request_id));
        match outcome {
            Err(message) => match dialog {
                Some(dialog) => {
                    dialog.request = None;
                    dialog.error = Some(message);
                }
                None => self.push_toast(
                    FeedbackLevel::Error,
                    format!("{} failed", run.action.verb()),
                    format!("{}: {message}", run.plan.subject()),
                ),
            },
            Ok(()) => {
                if dialog.is_some() {
                    self.sidebar.destroy_dialog = None;
                }
                self.push_toast(FeedbackLevel::Success, run.action.past_tense(), run.plan.subject());
                self.sync_after_destroy(&run);
                self.reload_all_schemas();
            }
        }
    }

    /// Closes the tabs of removed relations and reloads the ones whose rows changed.
    fn sync_after_destroy(&mut self, run: &DestroyRun) {
        let removed = run.plan.removes_relations(run.action);
        let active = self.active_table_key();
        let affected: Vec<_> = self
            .table_tab_order
            .iter()
            .filter(|(schema, table)| run.plan.affects(schema, table))
            .cloned()
            .collect();
        for key in affected {
            // A dropped column leaves stale filters behind, and a hidden tab cannot be reloaded.
            if removed || run.action == DestroyAction::Drop || active.as_ref() != Some(&key) {
                self.close_table_tab(&key);
            } else {
                self.reload_table_preview();
            }
        }
        if removed {
            let diagram = self.schema_diagram_focus.as_ref();
            if diagram.is_some_and(|(schema, table)| run.plan.affects(schema, table)) {
                self.schema_diagram_focus = None;
            }
        }
        self.sidebar.selection.clear();
    }

    pub(super) fn render_destroy_overlay(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let dialog = self.sidebar.destroy_dialog.as_ref()?;
        Some(
            div()
                .id("destroy-backdrop")
                .track_focus(&dialog.focus)
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .p_4()
                .bg(cx.theme().background.opacity(0.62))
                .occlude()
                .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                    if event.keystroke.key == "escape" {
                        this.close_destroy_dialog(window, cx);
                    }
                    cx.stop_propagation();
                }))
                .child(self.render_destroy_card(dialog, cx))
                .into_any_element(),
        )
    }

    fn render_destroy_card(&self, dialog: &DestroyDialog, cx: &mut Context<Self>) -> AnyElement {
        let plan = &dialog.plan;
        let blocker = if dialog.request.is_some() {
            None
        } else {
            self.destroy_blocker(plan)
        };
        let summary = self.active_tab().query_schema.summary.as_deref();
        let owner_note = summary.and_then(|summary| plan.owner_note(summary));
        let colors = cx.theme().colors;
        div()
            .id("destroy-dialog")
            .w(tokens::explorer_dialog_width())
            .max_w_full()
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
            .child(self.render_destroy_heading(dialog, cx))
            .children(self.render_destroy_choices(dialog, cx))
            .child(
                div()
                    .text_color(colors.muted_foreground)
                    .child(plan.consequence(dialog.action, dialog.cascade)),
            )
            .children(owner_note.map(|note| div().text_color(colors.warning).child(note)))
            .child(render_destroy_sql(dialog, cx))
            .children(render_cascade_option(dialog, cx))
            .children(blocker.map(|reason| notice(reason.to_owned(), colors.warning)))
            .children(dialog.error.clone().map(|error| notice(error, colors.danger)))
            .child(self.render_destroy_buttons(dialog, blocker.is_some(), cx))
            .into_any_element()
    }

    fn render_destroy_heading(&self, dialog: &DestroyDialog, cx: &Context<Self>) -> AnyElement {
        let colors = cx.theme().colors;
        let production = self.connection.environment == ConnectionEnvironment::Production;
        let place = format!("on {}", self.connection.name);
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .font_semibold()
                    .child(format!("{} {}?", dialog.action.verb(), dialog.plan.subject())),
            )
            .child(
                div()
                    .flex()
                    .gap_1p5()
                    .text_size(tokens::text_caption())
                    .text_color(colors.muted_foreground)
                    .child(place)
                    .when(production, |row| {
                        row.child(
                            div()
                                .font_semibold()
                                .text_color(colors.danger)
                                .child("Production connection"),
                        )
                    }),
            )
            .into_any_element()
    }

    fn render_destroy_choices(&self, dialog: &DestroyDialog, cx: &mut Context<Self>) -> Option<AnyElement> {
        let actions = dialog.plan.actions();
        if actions.len() < 2 {
            return None;
        }
        let selected = actions.iter().position(|action| *action == dialog.action);
        let radios = actions
            .iter()
            .map(|action| Radio::new(action.verb()).label(action.verb()))
            .collect::<Vec<_>>();
        Some(
            RadioGroup::horizontal("destroy-action")
                .children(radios)
                .selected_index(selected)
                .disabled(dialog.request.is_some())
                .on_change(cx.listener(move |this, index: &usize, _, cx| {
                    if let (Some(dialog), Some(action)) = (&mut this.sidebar.destroy_dialog, actions.get(*index)) {
                        dialog.action = *action;
                        dialog.cascade = false;
                        dialog.error = None;
                    }
                    cx.notify();
                }))
                .into_any_element(),
        )
    }

    fn render_destroy_buttons(&self, dialog: &DestroyDialog, blocked: bool, cx: &mut Context<Self>) -> AnyElement {
        let running = dialog.request.is_some();
        div()
            .flex()
            .items_center()
            .gap_2()
            .child(
                Button::new("destroy-open-editor")
                    .ghost()
                    .small()
                    .label("Open in Editor")
                    .disabled(running)
                    .on_click(cx.listener(|this, _, window, cx| this.open_destroy_sql_in_editor(window, cx))),
            )
            .child(div().flex_1())
            .child(
                Button::new("destroy-cancel")
                    .secondary()
                    .small()
                    .label(if running { "Close" } else { "Cancel" })
                    .on_click(cx.listener(|this, _, window, cx| this.close_destroy_dialog(window, cx))),
            )
            .child(
                Button::new("destroy-confirm")
                    .danger()
                    .small()
                    .label(dialog.action.verb())
                    .loading(running)
                    .disabled(running || blocked)
                    .on_click(cx.listener(|this, _, _, cx| this.confirm_destroy(cx))),
            )
            .into_any_element()
    }

    /// Reads the schema again for every query tab: each one keeps its own copy.
    pub(super) fn reload_all_schemas(&mut self) {
        let active = self.active_tab_index;
        for (index, tab) in self.tabs.iter_mut().enumerate() {
            if index == active {
                tab.query_schema.reload(&self.bridge, &self.connection);
            } else if tab.query_schema.summary.is_some() && tab.query_schema.request_id.is_none() {
                // The change already cleared the runtime's cache, so a normal load is fresh.
                tab.query_schema.load(&self.bridge, &self.connection);
            }
        }
    }
}

fn render_cascade_option(dialog: &DestroyDialog, cx: &mut Context<QueryWorkbench>) -> Option<AnyElement> {
    dialog.plan.supports_cascade(dialog.action).then(|| {
        Checkbox::new("destroy-cascade")
            .label("CASCADE: include dependent objects")
            .checked(dialog.cascade)
            .disabled(dialog.request.is_some())
            .on_change(cx.listener(|this, checked, _, cx| {
                if let Some(dialog) = &mut this.sidebar.destroy_dialog {
                    dialog.cascade = *checked;
                    dialog.error = None;
                }
                cx.notify();
            }))
            .into_any_element()
    })
}

fn render_destroy_sql(dialog: &DestroyDialog, cx: &Context<QueryWorkbench>) -> AnyElement {
    let sql = dialog
        .plan
        .sql(dialog.action, dialog.cascade)
        .unwrap_or_else(|reason| reason);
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
        .child(sql)
        .into_any_element()
}

pub(super) fn notice(message: String, color: Hsla) -> AnyElement {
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
