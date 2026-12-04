use db_pro_core::domain::monitoring::MonitorSession;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _,
    button::{Button, ButtonVariants},
    label::Label,
    scroll::ScrollableElement as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{AnyElement, Context, IntoElement, ParentElement as _, Render, Styled as _, Window, div, px};

use super::sections::{muted, or_dash, render_locks, render_relations, render_server, section};
use super::{BackendAction, MonitoringConfirmation, MonitoringPanel, maintenance_target_label};

impl Render for MonitoringPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.ensure_inputs(window, cx);
        div()
            .flex()
            .flex_col()
            .flex_1()
            .w_full()
            .h_full()
            .min_h(px(0.))
            .gap_3()
            .child(self.render_header(cx))
            .child(self.render_feedback(cx))
            .child(self.render_confirmation(cx))
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.))
                    .overflow_y_scrollbar()
                    .child(self.render_body(cx)),
            )
    }
}

impl MonitoringPanel {
    fn render_header(&self, cx: &mut Context<Self>) -> AnyElement {
        let loading = self.snapshot_request.is_some();
        let filter_label = if self.active_only {
            "Show all sessions"
        } else {
            "Show active only"
        };
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .child(div().text_size(px(16.)).child(Label::new("Monitoring")))
            .child(
                div()
                    .flex()
                    .gap_2()
                    .when(
                        self.snapshot.as_ref().is_some_and(|snapshot| snapshot.local.is_none()),
                        |actions| {
                            actions.child(
                                Button::new("monitoring-filter")
                                    .secondary()
                                    .label(filter_label)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.active_only = !this.active_only;
                                        cx.notify();
                                    })),
                            )
                        },
                    )
                    .child(
                        Button::new("monitoring-refresh")
                            .secondary()
                            .label(if loading { "Refreshing…" } else { "Refresh" })
                            .disabled(loading)
                            .on_click(cx.listener(|this, _, _, cx| this.refresh(cx))),
                    ),
            )
            .into_any_element()
    }

    fn render_feedback(&self, cx: &Context<Self>) -> AnyElement {
        let mut feedback = div().flex().flex_col().gap_1();
        if let Some(error) = &self.error {
            feedback = feedback.child(
                div()
                    .text_color(cx.theme().danger)
                    .child(Label::new(error.clone()).text_color(cx.theme().danger)),
            );
        }
        if self.action_request.is_some() {
            feedback = feedback.child(muted("Applying monitoring action…".to_owned(), cx));
        }
        if let Some(notice) = &self.notice {
            feedback = feedback.child(muted(notice.clone(), cx));
        }
        feedback.into_any_element()
    }

    fn render_confirmation(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(pending) = &self.confirmation else {
            return div().into_any_element();
        };
        match pending {
            MonitoringConfirmation::Backend { action, session } => {
                let (verb, effect) = match action {
                    BackendAction::Cancel => ("Cancel query", "stops its running query"),
                    BackendAction::Terminate => {
                        ("Terminate session", "closes the session and rolls back its transaction")
                    }
                };
                self.confirmation_frame(
                    format!(
                        "{verb} on backend {} ({} · {})? This {effect}.",
                        session.backend_id,
                        or_dash(&session.username),
                        or_dash(&session.database),
                    ),
                    Some(query_preview(session)),
                    verb.to_owned(),
                    cx,
                )
            }
            MonitoringConfirmation::Maintenance { action, schema, table } => {
                let target = maintenance_target_label(schema, table);
                self.confirmation_frame(
                    format!("Run {} on {target}?", action.as_label()),
                    Some(
                        "Long-running VACUUM can take locks. SQL is built by the backend service with quoted identifiers."
                            .to_owned(),
                    ),
                    action.as_label().to_owned(),
                    cx,
                )
            }
            MonitoringConfirmation::ResetStatements => self.confirmation_frame(
                format!(
                    "Reset all pg_stat_statements statistics on the server reached through connection `{}`?",
                    self.connection.name,
                ),
                Some("This clears all accumulated statement statistics on the server and cannot be undone.".to_owned()),
                "Reset statistics".to_owned(),
                cx,
            ),
        }
    }

    fn confirmation_frame(
        &self,
        summary: String,
        detail: Option<String>,
        confirm_label: String,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut frame = div()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .border_1()
            .border_color(cx.theme().warning)
            .child(Label::new(summary));
        if let Some(detail) = detail {
            frame = frame.child(muted(detail, cx));
        }
        frame
            .child(
                div()
                    .flex()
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
        let mut body = div().flex().flex_col().gap_4();
        if let Some(snapshot) = &self.snapshot {
            body = body.child(render_server(snapshot, cx));
            if snapshot.local.is_none() {
                body = body
                    .child(self.render_sessions(&snapshot.sessions, cx))
                    .child(render_locks(snapshot, cx));
            }
            body = body.child(render_relations(snapshot, cx));
        } else {
            let message = if self.snapshot_request.is_some() {
                "Loading monitoring snapshot…"
            } else {
                "No monitoring snapshot. Use Refresh to load one."
            };
            body = body.child(section("Snapshot".to_owned()).child(muted(message.to_owned(), cx)));
        }
        body.child(self.render_maintenance(cx))
            .child(self.render_workload(cx))
            .into_any_element()
    }

    fn render_sessions(&self, sessions: &[MonitorSession], cx: &mut Context<Self>) -> AnyElement {
        let visible = sessions
            .iter()
            .filter(|session| {
                !self.active_only || session.state.as_deref() == Some("active") || session.idle_in_transaction
            })
            .collect::<Vec<_>>();
        let mut section = section(format!("Sessions · {} of {}", visible.len(), sessions.len()));
        if visible.is_empty() {
            return section
                .child(muted("No matching sessions.".to_owned(), cx))
                .into_any_element();
        }
        for session in visible {
            section = section.child(self.render_session(session, cx));
        }
        section.into_any_element()
    }

    fn render_session(&self, session: &MonitorSession, cx: &mut Context<Self>) -> AnyElement {
        let duration = session
            .query_duration_ms
            .map(|ms| format!("{:.1} s", ms as f64 / 1000.))
            .unwrap_or_else(|| "—".to_owned());
        let details = format!(
            "{} · {} · {} · {} · {duration}{}",
            session.backend_id,
            or_dash(&session.username),
            or_dash(&session.database),
            or_dash(&session.state),
            if session.is_current { " · this monitor" } else { "" },
        );
        let mut row = div()
            .flex()
            .items_center()
            .gap_2()
            .w_full()
            .p_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w(px(0.))
                    .child(Label::new(details))
                    .child(div().truncate().child(muted(query_preview(session), cx))),
            );
        if self.supports_backend_actions() && !session.is_current && session.backend_start.is_some() {
            let busy = self.action_request.is_some();
            for (action, key, label) in [
                (BackendAction::Cancel, "cancel", "Cancel query"),
                (BackendAction::Terminate, "terminate", "Terminate"),
            ] {
                let target = session.clone();
                row = row.child(
                    Button::new(format!("monitoring-{key}-{}", session.backend_id))
                        .secondary()
                        .label(label)
                        .disabled(busy)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.request_confirmation(action, target.clone(), cx);
                        })),
                );
            }
        }
        row.into_any_element()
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
