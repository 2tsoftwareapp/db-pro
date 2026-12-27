use crate::ui::scoped;
use gpui_kit::SharedString;
use std::collections::HashSet;

use crate::app::tokens;
use db_pro_core::domain::monitoring::MonitorSession;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    alert::Alert,
    button::{Button, ButtonVariants},
    empty::{Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyMediaVariant, EmptyTitle},
    group_box::{GroupBox, GroupBoxVariants as _},
    label::Label,
    scroll::ScrollableElement as _,
    spinner::Spinner,
    tab::{Tab, TabBar},
    tag::Tag,
    ActiveTheme as _, Disableable as _, Icon, Sizable as _, StyledExt as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{div, px, AnyElement, Context, IntoElement, ParentElement as _, Render, Styled as _, Window};

use super::filters::{self, SESSION_STATE_FILTERS};
use super::sections::{muted, or_dash, render_blocking_chains, render_locks, render_relations, render_server};
use super::{maintenance_target_label, BackendAction, MonitoringConfirmation, MonitoringPanel};

impl Render for MonitoringPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.ensure_inputs(window, cx);
        div()
            .flex()
            .flex_col()
            .flex_1()
            .w_full()
            .h_full()
            .min_w(px(0.))
            .min_h(px(0.))
            .p_3()
            .gap_3()
            .child(self.render_header(cx))
            .child(self.render_feedback(cx))
            .child(self.render_confirmation(cx))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .min_h(px(0.))
                    .overflow_y_scrollbar()
                    .child(self.render_body(cx)),
            )
    }
}

impl MonitoringPanel {
    fn render_header(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_2()
            .pb_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(self.render_header_title(cx))
            .child(self.render_header_actions(cx))
            .into_any_element()
    }

    fn render_header_actions(&self, cx: &mut Context<Self>) -> AnyElement {
        let loading = self.snapshot_request.is_some();
        let can_filter = self.snapshot.as_ref().is_some_and(|s| s.local.is_none());
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .when(loading, |row| {
                row.child(Spinner::new().xsmall().color(cx.theme().primary))
            })
            .when(can_filter, |actions| actions.child(self.render_session_filter_bar(cx)))
            .child(
                Button::new("monitoring-refresh")
                    .secondary()
                    .icon(LucideIcon::RefreshCw)
                    .label(if loading { "Refreshing…" } else { "Refresh" })
                    .disabled(loading)
                    .on_click(cx.listener(|this, _, _, cx| this.refresh(cx))),
            )
            .into_any_element()
    }

    /// Segmented "Backend States" filter (Stitch screen 68): All / Active /
    /// Idle in transaction / Waiting on lock, each labeled with a live count.
    fn render_session_filter_bar(&self, cx: &mut Context<Self>) -> AnyElement {
        let sessions = self.snapshot.as_ref().map(|s| s.sessions.as_slice()).unwrap_or(&[]);
        let waiting = self.waiting_backend_ids();
        let counts = filters::state_counts(sessions, &waiting);
        let selected = SESSION_STATE_FILTERS
            .iter()
            .position(|filter| *filter == self.session_filter)
            .unwrap_or(0);
        TabBar::new("monitoring-session-filter")
            .segmented()
            .selected_index(selected)
            .children(
                SESSION_STATE_FILTERS
                    .iter()
                    .zip(counts)
                    .map(|(filter, count)| Tab::new().label(format!("{} · {count}", filter.as_label()))),
            )
            .on_click(cx.listener(|this, index: &usize, _, cx| {
                if let Some(filter) = SESSION_STATE_FILTERS.get(*index) {
                    this.session_filter = *filter;
                    cx.notify();
                }
            }))
            .into_any_element()
    }

    fn render_header_title(&self, cx: &Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .gap_0p5()
            .min_w(px(0.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .text_size(tokens::text_panel_title())
                            .font_semibold()
                            .child(Label::new("Monitoring")),
                    )
                    .child(
                        Tag::secondary()
                            .outline()
                            .xsmall()
                            .child(self.connection.driver.clone()),
                    ),
            )
            .child(muted(
                format!("{} · sessions, locks, maintenance & workload", self.connection.name),
                cx,
            ))
            .into_any_element()
    }

    fn render_feedback(&self, cx: &Context<Self>) -> AnyElement {
        let mut feedback = div().flex().flex_col().gap_1p5();
        if let Some(error) = &self.error {
            feedback = feedback.child(Alert::error("monitoring-error", error.clone()).small());
        }
        if self.action_request.is_some() {
            feedback = feedback.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(Spinner::new().xsmall().color(cx.theme().primary))
                    .child(muted("Applying monitoring action…".to_owned(), cx)),
            );
        }
        if let Some(notice) = &self.notice {
            feedback = feedback.child(muted(notice.clone(), cx));
        }
        feedback.into_any_element()
    }

    fn render_confirmation(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(pending) = self.confirmation.clone() else {
            return div().into_any_element();
        };
        match pending {
            MonitoringConfirmation::Backend { action, session } => self.render_backend_preflight(action, &session, cx),
            MonitoringConfirmation::Maintenance { action, schema, table } => {
                let target = maintenance_target_label(&schema, &table);
                let detail = "Long-running VACUUM can take locks. SQL is built with quoted identifiers.";
                self.confirmation_frame(
                    format!("Run {} on {target}?", action.as_label()),
                    vec![muted(detail.to_owned(), cx)],
                    action.as_label().to_owned(),
                    cx,
                )
            }
            MonitoringConfirmation::ResetStatements => self.confirmation_frame(
                format!("Reset all pg_stat_statements statistics on `{}`?", self.connection.name),
                vec![muted(
                    "This clears all accumulated statement statistics and cannot be undone.".to_owned(),
                    cx,
                )],
                "Reset statistics".to_owned(),
                cx,
            ),
        }
    }

    /// Full preflight for a Cancel/Terminate signal (Stitch screen 69): what the
    /// signal does, the statement it runs, and the lock impact of sending it.
    fn render_backend_preflight(
        &self,
        action: BackendAction,
        session: &MonitorSession,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (verb, signal, function_name, effect) = match action {
            BackendAction::Cancel => (
                "Cancel query",
                "SIGINT",
                "pg_cancel_backend",
                "Stops the waiting/running query. Keeps the session open.",
            ),
            BackendAction::Terminate => (
                "Terminate session",
                "SIGTERM",
                "pg_terminate_backend",
                "Closes the client connection immediately and rolls back any uncommitted transaction.",
            ),
        };
        let statement = format!("SELECT {function_name}({});", session.backend_id);
        let blocked_by = self
            .snapshot
            .as_ref()
            .and_then(|s| filters::blocker_of(s, session.backend_id));
        let blocking = self
            .snapshot
            .as_ref()
            .map(|s| filters::blocked_by_backend(s, session.backend_id))
            .unwrap_or_default();

        let mut extra = vec![
            muted(format!("Signal {signal} · {function_name}(backend id) · {effect}"), cx),
            div()
                .font_family("monospace")
                .child(muted(format!("Statement preview: {statement}"), cx))
                .into_any_element(),
            muted(
                format!(
                    "Application {} · Client {}",
                    or_dash(&session.application_name),
                    or_dash(&session.client_addr),
                ),
                cx,
            ),
            div()
                .truncate()
                .font_family("monospace")
                .child(muted(query_preview(session), cx))
                .into_any_element(),
        ];
        if let Some(blocker_pid) = blocked_by {
            let blocker = self.session_label(blocker_pid);
            extra.push(
                Alert::info(
                    "monitoring-preflight-blocked-by",
                    format!("Backend {} is itself waiting on {blocker}.", session.backend_id),
                )
                .small()
                .into_any_element(),
            );
        }
        if !blocking.is_empty() {
            let pids = blocking
                .iter()
                .map(|pid| pid.to_string())
                .collect::<Vec<_>>()
                .join(", ");
            // pg_cancel_backend only interrupts the active query; it does not roll
            // back an open transaction, so a blocker that is "idle in transaction"
            // can keep holding its locks until the session itself terminates or
            // rolls back — unlike Terminate, which always releases them.
            let wording = match action {
                BackendAction::Cancel => {
                    format!(
                        "{verb} will release locks waited on by {} other session(s) if the backend is not inside \
                         an open transaction: PID {pids}. Canceling a query does not roll back an open \
                         transaction, so locks held by it may remain until the session terminates or rolls back.",
                        blocking.len()
                    )
                }
                BackendAction::Terminate => {
                    format!(
                        "{verb} will release locks waited on by {} other session(s): PID {pids}.",
                        blocking.len()
                    )
                }
            };
            extra.push(
                Alert::warning("monitoring-preflight-blocking", wording)
                    .small()
                    .into_any_element(),
            );
        }

        let summary = format!(
            "{verb} on backend {} ({} · {})?",
            session.backend_id,
            or_dash(&session.username),
            or_dash(&session.database),
        );
        self.confirmation_frame(summary, extra, verb.to_owned(), cx)
    }

    /// Looks up a backend by pid in the current snapshot for a short display label.
    fn session_label(&self, backend_id: i64) -> String {
        let session = self
            .snapshot
            .as_ref()
            .and_then(|s| s.sessions.iter().find(|s| s.backend_id == backend_id));
        match session {
            Some(session) => format!(
                "PID {backend_id} ({} · {})",
                or_dash(&session.username),
                session.state.as_deref().unwrap_or("—"),
            ),
            None => format!("PID {backend_id}"),
        }
    }

    fn confirmation_frame(
        &self,
        summary: String,
        details: Vec<AnyElement>,
        confirm_label: String,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut frame = div()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .rounded(cx.theme().radius_lg)
            .border_1()
            .border_color(cx.theme().warning)
            .bg(cx.theme().colors.table)
            .child(Label::new(summary).text_color(cx.theme().warning));
        for detail in details {
            frame = frame.child(detail);
        }
        frame
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        Button::new("monitoring-confirm")
                            .danger()
                            .label(confirm_label)
                            .disabled(self.action_request.is_some())
                            .on_click(cx.listener(|this, _, _, cx| this.confirm_action(cx))),
                    )
                    .child(
                        Button::new("monitoring-dismiss")
                            .secondary()
                            .label("Cancel")
                            .on_click(cx.listener(|this, _, _, cx| this.dismiss_confirmation(cx))),
                    ),
            )
            .into_any_element()
    }

    fn render_body(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut body = div().flex().flex_col().gap_3().pr_2();
        if let Some(snapshot) = &self.snapshot {
            body = body.child(GroupBox::new().outline().child(render_server(snapshot, cx)));
            if snapshot.local.is_none() {
                body = body
                    .child(self.render_sessions(&snapshot.sessions, cx))
                    .child(GroupBox::new().outline().child(render_locks(snapshot, cx)))
                    .child(GroupBox::new().outline().child(render_blocking_chains(snapshot, cx)));
            }
            body = body.child(GroupBox::new().outline().child(render_relations(snapshot, cx)));
        } else if self.snapshot_request.is_some() {
            body = body.child(
                GroupBox::new().outline().title("Snapshot").child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(Spinner::new().xsmall().color(cx.theme().primary))
                        .child(muted("Loading monitoring snapshot…".to_owned(), cx)),
                ),
            );
        } else {
            body = body.child(self.render_empty_snapshot(cx));
        }
        body.child(self.render_maintenance(cx))
            .child(self.render_workload(cx))
            .into_any_element()
    }

    fn render_empty_snapshot(&self, cx: &mut Context<Self>) -> AnyElement {
        Empty::new()
            .min_h(px(140.))
            .header(
                EmptyHeader::new()
                    .media(
                        EmptyMedia::new().with_variant(EmptyMediaVariant::Icon).child(
                            Icon::new(LucideIcon::Activity)
                                .size(px(20.))
                                .text_color(cx.theme().muted_foreground),
                        ),
                    )
                    .title(EmptyTitle::new().child(Label::new("No monitoring snapshot")))
                    .description(EmptyDescription::new().child(Label::new(
                        "Refresh monitoring to inspect active sessions, locks, and sizes.",
                    ))),
            )
            .child(
                Button::new("monitoring-empty-refresh")
                    .primary()
                    .icon(LucideIcon::RefreshCw)
                    .label("Refresh")
                    .on_click(cx.listener(|this, _, _, cx| this.refresh(cx))),
            )
            .into_any_element()
    }

    fn render_sessions(&self, sessions: &[MonitorSession], cx: &mut Context<Self>) -> AnyElement {
        let waiting = self.waiting_backend_ids();
        let visible = sessions
            .iter()
            .filter(|session| self.session_filter.matches(session, &waiting))
            .collect::<Vec<_>>();
        let mut group = GroupBox::new().outline().title(format!(
            "Sessions · {} of {} · {}",
            visible.len(),
            sessions.len(),
            self.session_filter.as_label(),
        ));
        if visible.is_empty() {
            return group
                .child(muted("No sessions match this filter.".to_owned(), cx))
                .into_any_element();
        }
        for session in visible {
            let row = self.render_session(session, &waiting, cx);
            group = group.child(scoped(
                SharedString::from(format!("monitoring-session-{}", session.backend_id)),
                row,
            ));
        }
        group.into_any_element()
    }

    fn render_session(&self, session: &MonitorSession, waiting: &HashSet<i64>, cx: &mut Context<Self>) -> AnyElement {
        let mut row = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .w_full()
            .py_2()
            .border_b_1()
            .border_color(cx.theme().table_row_border)
            .child(self.render_session_info(session, waiting, cx));
        if self.supports_backend_actions() && !session.is_current && session.backend_start.is_some() {
            row = row.child(self.render_session_actions(session, cx));
        }
        row.into_any_element()
    }

    fn render_session_info(&self, session: &MonitorSession, waiting: &HashSet<i64>, cx: &Context<Self>) -> AnyElement {
        let duration = session
            .query_duration_ms
            .map(|ms| format!("{:.1} s", ms as f64 / 1000.))
            .unwrap_or_else(|| "—".to_owned());
        let is_waiting = waiting.contains(&session.backend_id);
        let state = session.state.as_deref().unwrap_or("—");
        let state_tag = if is_waiting {
            Tag::danger().outline().xsmall().child("blocked")
        } else {
            match state {
                "active" => Tag::success().outline().xsmall().child(state.to_owned()),
                _ if session.idle_in_transaction => Tag::warning().outline().xsmall().child(state.to_owned()),
                _ => Tag::secondary().outline().xsmall().child(state.to_owned()),
            }
        };
        let blocked_by = is_waiting
            .then(|| {
                self.snapshot
                    .as_ref()
                    .and_then(|s| filters::blocker_of(s, session.backend_id))
            })
            .flatten();
        let meta = format!(
            "PID {} · {} · {} · {duration}",
            session.backend_id,
            or_dash(&session.username),
            or_dash(&session.database),
        );
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w(px(0.))
            .gap_1()
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(state_tag)
                    .when(session.is_current, |row| {
                        row.child(Tag::info().outline().xsmall().child("This monitor"))
                    })
                    .child(Label::new(meta))
                    .when_some(blocked_by, |row, blocker_pid| {
                        row.child(muted(format!("waiting on PID {blocker_pid}"), cx))
                    }),
            )
            .child(
                div()
                    .truncate()
                    .font_family("monospace")
                    .child(muted(query_preview(session), cx)),
            )
            .into_any_element()
    }

    fn render_session_actions(&self, session: &MonitorSession, cx: &mut Context<Self>) -> AnyElement {
        let busy = self.action_request.is_some();
        let mut actions = div().flex().items_center().gap_1p5().flex_shrink_0();
        for (action, key, label) in [
            (BackendAction::Cancel, "cancel", "Cancel query"),
            (BackendAction::Terminate, "terminate", "Terminate"),
        ] {
            let target = session.clone();
            actions = actions.child(
                Button::new(format!("monitoring-{key}-{}", session.backend_id))
                    .secondary()
                    .small()
                    .label(label)
                    .disabled(busy)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.request_confirmation(action, target.clone(), cx);
                    })),
            );
        }
        actions.into_any_element()
    }
}

fn query_preview(session: &MonitorSession) -> String {
    session
        .query_text
        .as_deref()
        .map(|query| query.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|query| !query.is_empty())
        .map(|query| query.chars().take(240).collect())
        .unwrap_or_else(|| "No query text".to_owned())
}
