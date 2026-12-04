use std::collections::HashMap;

use db_pro_core::domain::monitoring::{StatStatement, StatStatementSort, StatStatementsSnapshot};
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    input::Input,
    label::Label,
    ActiveTheme as _, Disableable as _,
};
use gpui_kit::{div, px, AnyElement, Context, IntoElement, ParentElement as _, Styled as _};

use super::sections::{muted, or_dash, section};
use super::MonitoringPanel;

const STATEMENT_CAP: usize = 40;

impl MonitoringPanel {
    pub(super) fn render_workload(&self, cx: &mut Context<Self>) -> AnyElement {
        let section = section("Top queries · pg_stat_statements".to_owned());
        if !self.supports_workload() {
            return section
                .child(muted(
                    format!(
                        "pg_stat_statements is PostgreSQL-only. {} connections are not supported.",
                        self.connection.driver,
                    ),
                    cx,
                ))
                .into_any_element();
        }
        let Some(workload) = &self.workload else {
            let message = if self.workload_request.is_some() || self.snapshot_request.is_some() {
                "Loading pg_stat_statements workload…"
            } else {
                "No workload loaded. Refresh monitoring to load pg_stat_statements."
            };
            return section.child(muted(message.to_owned(), cx)).into_any_element();
        };
        if !workload.extension_present {
            return section
                .child(
                    div()
                        .text_color(cx.theme().warning)
                        .child(Label::new(workload.message.clone()).text_color(cx.theme().warning)),
                )
                .into_any_element();
        }

        let mut content = section.child(self.render_workload_toolbar(cx));
        if let Some(version) = &workload.extension_version {
            content = content.child(muted(format!("extension v{version} · {}", workload.message), cx));
        }
        if self.workload_request.is_some() {
            content = content.child(muted("Loading sorted statements…".to_owned(), cx));
        }
        if let Some(input) = &self.workload_filter {
            content = content.child(div().w(px(320.)).child(Input::new(input)));
        }
        let filter = Self::input_value(&self.workload_filter, cx).to_ascii_lowercase();
        let matching = workload
            .statements
            .iter()
            .filter(|statement| statement_matches(statement, &filter))
            .collect::<Vec<_>>();
        if matching.len() > STATEMENT_CAP {
            content = content.child(muted(
                format!("Showing {STATEMENT_CAP} of {} matching statements.", matching.len()),
                cx,
            ));
        }
        if matching.is_empty() {
            let message = if workload.statements.is_empty() {
                "No statements recorded."
            } else {
                "No statements match the current filter."
            };
            content = content.child(muted(message.to_owned(), cx));
        } else {
            let previous_by_id = previous_totals(self.workload_previous.as_ref());
            for statement in matching.into_iter().take(STATEMENT_CAP) {
                let delta = previous_by_id
                    .get(&statement.queryid)
                    .map(|previous| statement.total_time_ms - previous)
                    .filter(|delta| delta.abs() > 0.01);
                content = content.child(render_statement(statement, delta, cx));
            }
        }
        content.into_any_element()
    }

    fn render_workload_toolbar(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut row = div().flex().flex_wrap().items_center().gap_2();
        for sort in [
            StatStatementSort::TotalTime,
            StatStatementSort::MeanTime,
            StatStatementSort::Calls,
            StatStatementSort::Rows,
        ] {
            let button = Button::new(format!("monitoring-sort-{}", sort.as_label().replace(' ', "-")));
            let button = if self.stat_sort == sort {
                button.secondary()
            } else {
                button.ghost()
            };
            row = row.child(
                button
                    .label(sort.as_label())
                    .disabled(self.workload_request.is_some())
                    .on_click(cx.listener(move |this, _, _, cx| this.change_workload_sort(sort, cx))),
            );
        }
        row.child(
            Button::new("monitoring-reset-statements")
                .danger()
                .label("Reset stats…")
                .disabled(self.action_request.is_some() || self.workload_request.is_some())
                .on_click(cx.listener(|this, _, _, cx| this.request_reset_statistics(cx))),
        )
        .into_any_element()
    }
}

fn render_statement(statement: &StatStatement, delta: Option<f64>, cx: &Context<MonitoringPanel>) -> AnyElement {
    let delta = delta
        .map(|delta| format!(" · Δ total {delta:+.1} ms"))
        .unwrap_or_default();
    let metrics = format!(
        "calls {} · total {:.1} ms · mean {:.1} ms · rows {}{delta}",
        statement.calls, statement.total_time_ms, statement.mean_time_ms, statement.rows,
    );
    let io = format!(
        "{} · {} · shared hit/read {}/{} · temp r/w {}/{}",
        or_dash(&statement.username),
        or_dash(&statement.database),
        statement.shared_blks_hit,
        statement.shared_blks_read,
        statement.temp_blks_read,
        statement.temp_blks_written,
    );
    div()
        .flex()
        .flex_col()
        .gap_1()
        .w_full()
        .p_2()
        .border_b_1()
        .border_color(cx.theme().border)
        .child(Label::new(metrics))
        .child(muted(io, cx))
        .child(div().truncate().child(Label::new(compact_query(&statement.query))))
        .into_any_element()
}

fn previous_totals(previous: Option<&StatStatementsSnapshot>) -> HashMap<Option<i64>, f64> {
    previous
        .map(|snapshot| {
            snapshot
                .statements
                .iter()
                .map(|statement| (statement.queryid, statement.total_time_ms))
                .collect()
        })
        .unwrap_or_default()
}

fn statement_matches(statement: &StatStatement, filter: &str) -> bool {
    filter.is_empty()
        || statement.query.to_ascii_lowercase().contains(filter)
        || statement
            .database
            .as_deref()
            .unwrap_or("")
            .to_ascii_lowercase()
            .contains(filter)
        || statement
            .username
            .as_deref()
            .unwrap_or("")
            .to_ascii_lowercase()
            .contains(filter)
}

fn compact_query(query: &str) -> String {
    let compact = query.split_whitespace().collect::<Vec<_>>().join(" ");
    if compact.chars().count() > 240 {
        format!("{}…", compact.chars().take(239).collect::<String>())
    } else {
        compact
    }
}
