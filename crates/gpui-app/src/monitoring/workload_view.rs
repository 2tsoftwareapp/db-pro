use crate::app::tokens;
use crate::ui::scoped;
use std::collections::HashMap;

use db_pro_core::domain::monitoring::{StatStatement, StatStatementSort, StatStatementsSnapshot};
use gpui_kit::component::{
    alert::Alert,
    button::{Button, ButtonVariants},
    group_box::{GroupBox, GroupBoxVariants as _},
    input::Input,
    label::Label,
    spinner::Spinner,
    tab::{Tab, TabBar},
    tag::Tag,
    ActiveTheme as _, Disableable as _, Sizable as _,
};
use gpui_kit::{div, px, AnyElement, Context, IntoElement, ParentElement as _, Styled as _};

use super::sections::{muted, or_dash};
use super::MonitoringPanel;

const STATEMENT_CAP: usize = 40;
const SORT_OPTIONS: [StatStatementSort; 4] = [
    StatStatementSort::TotalTime,
    StatStatementSort::MeanTime,
    StatStatementSort::Calls,
    StatStatementSort::Rows,
];

impl MonitoringPanel {
    pub(super) fn render_workload(&self, cx: &mut Context<Self>) -> AnyElement {
        let group = GroupBox::new().outline().title("Top queries · pg_stat_statements");
        if !self.supports_workload() {
            let msg = format!(
                "pg_stat_statements is PostgreSQL-only. {} connections are not supported.",
                self.connection.driver,
            );
            return group
                .child(Alert::info("monitoring-workload-unsupported", msg).small())
                .into_any_element();
        }
        let Some(workload) = &self.workload else {
            return self.render_workload_unloaded(group, cx);
        };
        if !workload.extension_present {
            return group
                .child(Alert::warning("monitoring-workload-missing-ext", workload.message.clone()).small())
                .into_any_element();
        }

        let mut content = group.child(self.render_workload_toolbar(cx));
        content = self.append_workload_meta(content, workload, cx);
        if let Some(input) = &self.workload_filter {
            content = content.child(div().w(px(320.)).max_w_full().child(Input::new(input)));
        }
        self.append_workload_rows(content, workload, cx).into_any_element()
    }

    fn render_workload_unloaded(&self, group: GroupBox, cx: &Context<Self>) -> AnyElement {
        if self.workload_request.is_some() || self.snapshot_request.is_some() {
            return group
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(Spinner::new().xsmall().color(cx.theme().primary))
                        .child(muted("Loading pg_stat_statements workload…".to_owned(), cx)),
                )
                .into_any_element();
        }
        group
            .child(muted(
                "No workload loaded. Refresh monitoring to load pg_stat_statements.".to_owned(),
                cx,
            ))
            .into_any_element()
    }

    fn append_workload_meta(
        &self,
        mut content: GroupBox,
        workload: &StatStatementsSnapshot,
        cx: &Context<Self>,
    ) -> GroupBox {
        if let Some(version) = &workload.extension_version {
            content = content.child(muted(format!("extension v{version} · {}", workload.message), cx));
        }
        if self.workload_request.is_some() {
            content = content.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(Spinner::new().xsmall().color(cx.theme().primary))
                    .child(muted("Loading sorted statements…".to_owned(), cx)),
            );
        }
        content
    }

    fn append_workload_rows(
        &self,
        mut content: GroupBox,
        workload: &StatStatementsSnapshot,
        cx: &Context<Self>,
    ) -> GroupBox {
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
            return content.child(muted(message.to_owned(), cx));
        }
        let previous_by_id = previous_totals(self.workload_previous.as_ref());
        for (index, statement) in matching.into_iter().take(STATEMENT_CAP).enumerate() {
            let delta = previous_by_id
                .get(&statement.queryid)
                .map(|previous| statement.total_time_ms - previous)
                .filter(|delta| delta.abs() > 0.01);
            content = content.child(scoped(("statement", index), render_statement(statement, delta, cx)));
        }
        content
    }

    fn render_workload_toolbar(&self, cx: &mut Context<Self>) -> AnyElement {
        let selected = SORT_OPTIONS.iter().position(|s| *s == self.stat_sort).unwrap_or(0);
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_2()
            .child(
                TabBar::new("monitoring-workload-sort")
                    .segmented()
                    .selected_index(selected)
                    .children(SORT_OPTIONS.iter().map(|s| Tab::new().label(s.as_label())))
                    .on_click(cx.listener(|this, index: &usize, _, cx| {
                        if let Some(sort) = SORT_OPTIONS.get(*index) {
                            this.change_workload_sort(*sort, cx);
                        }
                    })),
            )
            .child(
                Button::new("monitoring-reset-statements")
                    .danger()
                    .small()
                    .label("Reset stats…")
                    .disabled(self.action_request.is_some() || self.workload_request.is_some())
                    .on_click(cx.listener(|this, _, _, cx| this.request_reset_statistics(cx))),
            )
            .into_any_element()
    }
}

fn render_statement(statement: &StatStatement, delta: Option<f64>, cx: &Context<MonitoringPanel>) -> AnyElement {
    let delta_tag = delta.map(|d| Tag::info().outline().xsmall().child(format!("Δ {d:+.1} ms")));
    let metrics = format!(
        "calls {} · total {:.1} ms · mean {:.1} ms · rows {}",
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
    let mut header = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap_2()
        .child(Label::new(metrics));
    if let Some(tag) = delta_tag {
        header = header.child(tag);
    }
    div()
        .flex()
        .flex_col()
        .gap_1()
        .w_full()
        .py_2()
        .border_b_1()
        .border_color(cx.theme().table_row_border)
        .child(header)
        .child(muted(io, cx))
        .child(
            div()
                .truncate()
                .font_family("monospace")
                .text_size(tokens::text_caption())
                .child(Label::new(compact_query(&statement.query))),
        )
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
