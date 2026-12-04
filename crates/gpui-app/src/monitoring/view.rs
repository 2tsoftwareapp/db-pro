use db_pro_core::domain::monitoring::{MonitorSession, MonitoringSnapshot};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _,
    button::{Button, ButtonVariants},
    label::Label,
    scroll::ScrollableElement as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{AnyElement, Context, IntoElement, ParentElement as _, Render, Styled as _, Window, div, px};

use super::{BackendAction, MonitoringPanel};

impl Render for MonitoringPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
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
            feedback = feedback.child(div().text_color(cx.theme().danger).child(Label::new(error.clone())));
        }
        if let Some(notice) = &self.notice {
            feedback = feedback.child(muted(notice.clone(), cx));
        }
        feedback.into_any_element()
    }

    fn render_confirmation(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some((action, session)) = &self.confirmation else {
            return div().into_any_element();
        };
        let (verb, effect) = match action {
            BackendAction::Cancel => ("Cancel query", "stops its running query"),
            BackendAction::Terminate => ("Terminate session", "closes the session and rolls back its transaction"),
        };
        let summary = format!(
            "{verb} on backend {} ({} · {})? This {effect}.",
            session.backend_id,
            or_dash(&session.username),
            or_dash(&session.database),
        );
        div()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .border_1()
            .border_color(cx.theme().warning)
            .child(Label::new(summary))
            .child(muted(query_preview(session), cx))
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(
                        Button::new("monitoring-confirm")
                            .danger()
                            .label(verb)
                            .on_click(cx.listener(|this, _, _, cx| this.confirm_action(cx))),
                    )
                    .child(
                        Button::new("monitoring-dismiss")
                            .secondary()
                            .label("Keep running")
                            .on_click(cx.listener(|this, _, _, cx| this.dismiss_confirmation(cx))),
                    ),
            )
            .into_any_element()
    }

    fn render_body(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(snapshot) = &self.snapshot else {
            let message = if self.snapshot_request.is_some() {
                "Loading monitoring snapshot…"
            } else {
                "No monitoring snapshot. Use Refresh to load one."
            };
            return muted(message.to_owned(), cx);
        };
        let mut body = div().flex().flex_col().gap_4().child(render_server(snapshot, cx));
        if snapshot.local.is_none() {
            body = body
                .child(self.render_sessions(&snapshot.sessions, cx))
                .child(render_locks(snapshot, cx));
        }
        body.child(render_relations(snapshot, cx)).into_any_element()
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

fn render_server(snapshot: &MonitoringSnapshot, cx: &Context<MonitoringPanel>) -> AnyElement {
    let mut section = section("Server".to_owned());
    if !snapshot.message.is_empty() {
        section = section.child(muted(snapshot.message.clone(), cx));
    }
    if let Some(server) = &snapshot.server {
        section = section.child(Label::new(format!(
            "{} · {} · connections {} / {} · size {}",
            or_dash(&server.version),
            or_dash(&server.current_database),
            number(server.current_connections),
            number(server.max_connections),
            server.database_size_bytes.map(bytes).unwrap_or_else(|| "—".to_owned()),
        )));
    }
    if let Some(local) = &snapshot.local {
        section = section
            .child(Label::new(format!(
                "Journal {} · pages {} × {} B · free pages {} · file {}",
                or_dash(&local.journal_mode),
                number(local.page_count),
                number(local.page_size),
                number(local.freelist_count),
                local.file_size_bytes.map(bytes).unwrap_or_else(|| "—".to_owned()),
            )))
            .child(muted(local.note.clone(), cx));
    }
    section.into_any_element()
}

fn render_locks(snapshot: &MonitoringSnapshot, cx: &Context<MonitoringPanel>) -> AnyElement {
    let section = section(format!("Locks · {}", snapshot.locks.len()));
    if let Some(error) = &snapshot.lock_error {
        return section
            .child(div().text_color(cx.theme().danger).child(Label::new(error.clone())))
            .into_any_element();
    }
    if snapshot.locks.is_empty() {
        return section
            .child(muted("No locks reported.".to_owned(), cx))
            .into_any_element();
    }
    section
        .children(snapshot.locks.iter().map(|lock| {
            Label::new(format!(
                "PID {} · {} · {} · {}{}",
                lock.locked_pid,
                or_dash(&lock.relation),
                or_dash(&lock.mode),
                if lock.granted { "granted" } else { "waiting" },
                lock.blocker_pid
                    .map(|pid| format!(" · blocked by {pid}"))
                    .unwrap_or_default(),
            ))
        }))
        .into_any_element()
}

fn render_relations(snapshot: &MonitoringSnapshot, cx: &Context<MonitoringPanel>) -> AnyElement {
    let section = section(format!("Relation sizes · {}", snapshot.relation_sizes.len()));
    if snapshot.relation_sizes.is_empty() {
        return section
            .child(muted("No relation size data.".to_owned(), cx))
            .into_any_element();
    }
    section
        .children(snapshot.relation_sizes.iter().map(|relation| {
            Label::new(format!(
                "{}.{} · {} · total {} · table {} · indexes {}",
                relation.schema,
                relation.name,
                relation.kind,
                bytes(relation.total_bytes),
                bytes(relation.table_bytes),
                bytes(relation.index_bytes),
            ))
        }))
        .into_any_element()
}

fn section(title: String) -> gpui_kit::Div {
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(div().text_size(px(14.)).child(Label::new(title)))
}

fn muted(text: String, cx: &Context<MonitoringPanel>) -> AnyElement {
    div()
        .text_size(px(12.))
        .text_color(cx.theme().muted_foreground)
        .child(Label::new(text))
        .into_any_element()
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

fn or_dash(value: &Option<String>) -> &str {
    value.as_deref().unwrap_or("—")
}

fn number(value: Option<u64>) -> String {
    value.map(|value| value.to_string()).unwrap_or_else(|| "—".to_owned())
}

fn bytes(value: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut size = value as f64;
    let mut unit = 0;
    while size >= 1024. && unit < UNITS.len() - 1 {
        size /= 1024.;
        unit += 1;
    }
    if unit == 0 {
        format!("{value} B")
    } else {
        format!("{size:.1} {}", UNITS[unit])
    }
}
