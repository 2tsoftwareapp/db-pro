//! Lower pane of the editor: results, plan, messages and errors of the tab.

use chrono::TimeZone as _;
use db_pro_core::domain::sql_error_fix::SqlFixSource;
use db_pro_protocol::{RequestId, UiStatementOutput};
use gpui_kit::{
    assets::IconName as LucideIcon,
    component::{
        button::{Button, ButtonGroup, ButtonVariants},
        input::Input,
        scroll::ScrollableElement as _,
        skeleton::Skeleton,
        spinner::Spinner,
        tag::Tag,
        ActiveTheme as _, Icon, Selectable as _, Sizable as _,
    },
    div,
    gpui::prelude::FluentBuilder as _,
    AnyElement, App, ClipboardItem, Context, FontWeight, Hsla, IntoElement as _, ParentElement as _, Styled as _,
    Window,
};

use super::{
    explain_view::{plan_totals, render_plan_body, ExplainViewMode},
    query_failure::StatementFailure,
    result_state::{MessageTag, QueryMessage},
    results_view::statement_has_output,
    statement_sections::{format_elapsed, result_metric},
    tab_state::QueryTab,
    OutputTab, QueryWorkbench, WorkbenchEvent,
};
use crate::app::{notifications::FeedbackLevel, theme::error_accent, tokens};

const SKELETON_ROWS: usize = 4;
const SKELETON_COLUMNS: usize = 5;
/// The plan pane keeps the log beside it from this window width up.
const PLAN_WITH_MESSAGES_WIDTH: f32 = 1200.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OutputEntry {
    Errors,
    Running,
    Empty,
    Result(usize),
    Pinned(RequestId, usize),
    Plan,
    Messages,
}

/// Tabs in display order. Errors come first, because they need an answer first.
fn output_entries(tab: &QueryTab) -> Vec<OutputEntry> {
    let mut entries = Vec::new();
    if tab.failure.is_some() {
        entries.push(OutputEntry::Errors);
    }
    let results = tab.output.iter().flat_map(|output| {
        output
            .statements
            .iter()
            .enumerate()
            .filter(|(_, statement)| statement.error.is_none() && statement_has_output(statement))
            .map(|(index, _)| OutputEntry::Result(index))
    });
    entries.extend(results);
    if tab.output.is_none() && tab.running_request.is_some() {
        entries.push(OutputEntry::Running);
    }
    entries.extend(
        tab.pinned_results
            .iter()
            .map(|pin| OutputEntry::Pinned(pin.request_id, pin.statement_index)),
    );
    if entries.is_empty() {
        entries.push(OutputEntry::Empty);
    }
    if tab.plan.is_some() {
        entries.push(OutputEntry::Plan);
    }
    entries.push(OutputEntry::Messages);
    entries
}

fn selected_entry(tab: &QueryTab, entries: &[OutputEntry]) -> usize {
    let wanted = match tab.output_tab {
        OutputTab::Errors => OutputEntry::Errors,
        OutputTab::Plan => OutputEntry::Plan,
        OutputTab::Messages => OutputEntry::Messages,
        OutputTab::Results if tab.output.is_none() && tab.running_request.is_some() => OutputEntry::Running,
        OutputTab::Results => match tab.selected_pinned_result {
            Some((request_id, statement_index)) => OutputEntry::Pinned(request_id, statement_index),
            None => OutputEntry::Result(tab.selected_statement),
        },
    };
    entries.iter().position(|entry| *entry == wanted).unwrap_or(0)
}

impl QueryWorkbench {
    pub(super) fn render_results(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let entries = output_entries(self.active_tab());
        let selected = selected_entry(self.active_tab(), &entries);
        let entry = entries[selected];
        let strip = self.render_output_strip(&entries, selected, entry, cx);
        let content = match entry {
            OutputEntry::Errors => self.render_failure_pane(cx),
            OutputEntry::Running => self.render_running_pane(cx),
            OutputEntry::Empty => render_empty_results(),
            OutputEntry::Result(_) | OutputEntry::Pinned(..) => self.render_result_pane(window, cx),
            OutputEntry::Plan => self.render_plan_pane(window, cx),
            OutputEntry::Messages => render_messages(&self.active_tab().messages, cx),
        };
        div()
            .flex()
            .flex_col()
            .flex_1()
            .w_full()
            .min_w_0()
            .min_h_0()
            .child(strip)
            .child(content)
            .into_any_element()
    }

    fn render_output_strip(
        &self,
        entries: &[OutputEntry],
        selected: usize,
        entry: OutputEntry,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let tabs = entries
            .iter()
            .enumerate()
            .map(|(index, entry)| self.output_tab_button(index, *entry, index == selected, cx))
            .collect::<Vec<_>>();
        div()
            .flex()
            .items_center()
            .justify_between()
            .flex_shrink_0()
            .gap_2()
            .px_4()
            .py_1p5()
            .border_b_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().sidebar)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .min_w_0()
                    .overflow_hidden()
                    .children(tabs),
            )
            .child(self.render_output_actions(entry, cx))
            .into_any_element()
    }

    fn select_output_entry(&mut self, entry: OutputEntry) {
        let tab = match entry {
            OutputEntry::Errors => OutputTab::Errors,
            OutputEntry::Plan => OutputTab::Plan,
            OutputEntry::Messages => OutputTab::Messages,
            OutputEntry::Running | OutputEntry::Empty => OutputTab::Results,
            OutputEntry::Result(index) => {
                self.select_statement(index);
                OutputTab::Results
            }
            OutputEntry::Pinned(request_id, index) => {
                self.select_pinned_result(request_id, index);
                OutputTab::Results
            }
        };
        self.active_tab_mut().output_tab = tab;
    }

    fn output_tab_button(&self, position: usize, entry: OutputEntry, selected: bool, cx: &mut Context<Self>) -> Button {
        let label = self.output_tab_label(entry, cx);
        let button = Button::new(("query-output-tab", position)).small();
        let button = if selected { button.outline() } else { button.ghost() };
        let detail = label.detail.map(|detail| {
            div()
                .text_size(tokens::text_caption())
                .font_family(cx.theme().mono_font_family.clone())
                .text_color(if selected {
                    label.color
                } else {
                    cx.theme().muted_foreground
                })
                .child(detail)
        });
        let button = if entry == OutputEntry::Running {
            button.child(Spinner::new().xsmall().color(label.color))
        } else {
            button.child(Icon::new(label.icon).xsmall().text_color(label.color))
        };
        button
            .child(
                div()
                    .when(matches!(entry, OutputEntry::Result(_)), |title| {
                        title.max_w(tokens::query_column_width()).truncate()
                    })
                    .child(label.text),
            )
            .children(detail)
            .when_some(label.tooltip, |button, tooltip| button.tooltip(tooltip))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.select_output_entry(entry);
                cx.notify();
            }))
    }

    fn output_tab_label(&self, entry: OutputEntry, cx: &App) -> OutputTabLabel {
        let tab = self.active_tab();
        let theme = cx.theme();
        let section = |number: Option<usize>| number.map(|number| format!("§{number}"));
        let label = |icon, color, text: &str, detail| OutputTabLabel {
            icon,
            color,
            text: text.to_owned(),
            detail,
            tooltip: None,
        };
        match entry {
            OutputEntry::Errors => label(LucideIcon::CircleAlert, error_accent(theme), "Errors", Some("1".into())),
            OutputEntry::Running => label(LucideIcon::Table2, theme.blue, "Result", Some("Running…".into())),
            OutputEntry::Empty => label(LucideIcon::Table2, theme.muted_foreground, "Results", None),
            OutputEntry::Result(index) => {
                let ordinal = output_entries(tab)
                    .iter()
                    .filter(|entry| matches!(entry, OutputEntry::Result(other) if *other <= index))
                    .count();
                let statement = tab.output.as_ref().and_then(|output| output.statements.get(index));
                let source = statement.map_or(index, |statement| statement.statement_index);
                let name = tab
                    .result_names
                    .get(source)
                    .and_then(Option::as_deref)
                    .map_or_else(|| format!("Result {ordinal}"), str::to_owned);
                let detail = [
                    section(tab.executed_section_number(source)),
                    statement.map(statement_metric),
                ]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" · ");
                OutputTabLabel {
                    tooltip: tab.statement_sql.get(source).cloned(),
                    ..label(LucideIcon::Table2, theme.success, &name, Some(detail))
                }
            }
            OutputEntry::Pinned(request_id, index) => {
                let pin = tab
                    .pinned_results
                    .iter()
                    .find(|pin| (pin.request_id, pin.statement_index) == (request_id, index));
                let text = pin.map_or("", |pin| pin.label.as_str());
                OutputTabLabel {
                    tooltip: pin.map(|pin| pin.sql.clone()),
                    ..label(LucideIcon::Pin, theme.warning, text, None)
                }
            }
            OutputEntry::Plan => label(
                LucideIcon::Network,
                theme.magenta,
                "Explain Plan",
                tab.plan.as_ref().and_then(|plan| section(plan.section)),
            ),
            OutputEntry::Messages => {
                let count = tab.messages.len();
                let count = (count > 0).then(|| count.to_string());
                label(LucideIcon::SquareTerminal, theme.warning, "Messages", count)
            }
        }
    }

    fn render_output_actions(&self, entry: OutputEntry, cx: &mut Context<Self>) -> AnyElement {
        let row = div().flex().items_center().flex_shrink_0().gap_1p5();
        match entry {
            OutputEntry::Errors => row
                .child(self.render_ask_fix_action(cx))
                .child(render_copy_error_action(cx)),
            OutputEntry::Running => row.child(
                Button::new("cancel-execution")
                    .danger()
                    .outline()
                    .small()
                    .icon(LucideIcon::X)
                    .label("Cancel Execution")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.cancel();
                        cx.notify();
                    })),
            ),
            OutputEntry::Result(_) | OutputEntry::Pinned(..) => row.children(self.render_result_actions(cx)),
            OutputEntry::Plan => row.children(self.render_plan_actions(cx)),
            OutputEntry::Empty | OutputEntry::Messages => row,
        }
        .into_any_element()
    }

    fn render_result_actions(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let has_rows = self.selected_result_set().is_some();
        let mut actions = Vec::new();
        if has_rows && !self.chart.visible {
            actions.push(
                div()
                    .w(tokens::query_filter_width())
                    .child(Input::new(&self.active_tab().result_filter).small())
                    .into_any_element(),
            );
        }
        actions.push(self.render_pin_action(cx).into_any_element());
        if has_rows {
            if !self.chart.visible {
                actions.push(self.render_record_toggle(cx).into_any_element());
            }
            actions.push(self.render_chart_toggle(cx).into_any_element());
            actions.push(self.render_result_export_action(cx));
        }
        actions
    }

    fn render_ask_fix_action(&self, cx: &mut Context<Self>) -> Button {
        Button::new("ask-ai-to-fix")
            .outline()
            .small()
            .icon(Icon::new(LucideIcon::Sparkles).text_color(cx.theme().magenta))
            .label("Ask AI to Fix")
            .tooltip("Open the Agent with this statement and its error. Nothing is sent until you confirm.")
            .on_click(cx.listener(|this, _, _, cx| {
                if let Some(failure) = &this.active_tab().failure {
                    let prompt = failure.ai_prompt(&this.connection.driver);
                    cx.emit(WorkbenchEvent::AskAgent(prompt));
                }
            }))
    }

    fn render_failure_pane(&self, cx: &mut Context<Self>) -> AnyElement {
        let tab = self.active_tab();
        let Some(failure) = &tab.failure else {
            return render_empty_results();
        };
        let accent = error_accent(cx.theme());
        let details = failure.details().map(|details| {
            div()
                .text_size(tokens::text_caption())
                .font_family(cx.theme().mono_font_family.clone())
                .text_color(cx.theme().muted_foreground)
                .child(details.to_owned())
        });
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_y_scrollbar()
            .p_4()
            .gap_3()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .p_3()
                    .rounded(tokens::radius_sm())
                    .border_1()
                    .border_color(accent.opacity(0.5))
                    .bg(accent.opacity(0.06))
                    .child(render_failure_header(failure, cx))
                    .children(details)
                    .children(self.render_failure_advice(failure, cx)),
            )
            .child(
                div()
                    .rounded(tokens::radius_sm())
                    .border_1()
                    .border_color(cx.theme().border)
                    .p_2()
                    .children(
                        last_run_messages(&tab.messages)
                            .iter()
                            .map(|message| render_message(message, cx)),
                    ),
            )
            .into_any_element()
    }

    /// The server's HINT, or DB Pro's own suggestion under its own label.
    fn render_failure_advice(&self, failure: &StatementFailure, cx: &mut Context<Self>) -> Option<AnyElement> {
        let is_current = failure.text_version == self.active_tab().text_version;
        let fix = failure.fix.as_ref();
        let (label, text) = match (&failure.error.hint, fix) {
            (Some(hint), _) => ("HINT:", hint.clone()),
            (None, Some(fix)) if fix.source == SqlFixSource::SimilarName => (
                "SUGGESTION:",
                format!("Closest name in the schema: {}", fix.replacement),
            ),
            _ => return None,
        };
        let action = fix.filter(|_| is_current).map(|fix| {
            Button::new("apply-error-fix")
                .success()
                .outline()
                .xsmall()
                .icon(LucideIcon::WandSparkles)
                .label("Apply Fix")
                .tooltip(format!(
                    "Replace the name with {}. The statement is not run.",
                    fix.replacement
                ))
                .on_click(cx.listener(|this, _, window, cx| this.apply_error_fix(window, cx)))
        });
        Some(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_3()
                .px_3()
                .py_2()
                .rounded(tokens::radius_xs())
                .border_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().background)
                .text_size(tokens::text_caption())
                .font_family(cx.theme().mono_font_family.clone())
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .min_w_0()
                        .child(div().flex_shrink_0().text_color(cx.theme().warning).child(label))
                        .child(div().min_w_0().child(text)),
                )
                .children(action)
                .into_any_element(),
        )
    }

    fn render_running_pane(&self, cx: &mut Context<Self>) -> AnyElement {
        let tab = self.active_tab();
        let elapsed = tab
            .running_started_at
            .map_or_else(Default::default, |start| start.elapsed());
        let subject = running_subject(tab);
        let accent = cx.theme().blue;
        let card = div()
            .flex()
            .items_center()
            .gap_3()
            .p_3()
            .rounded(tokens::radius_sm())
            .border_1()
            .border_color(accent.opacity(0.4))
            .bg(accent.opacity(0.06))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size_8()
                    .rounded(tokens::radius_xs())
                    .bg(accent.opacity(0.14))
                    .child(Icon::new(LucideIcon::Hourglass).small().text_color(accent)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .font_weight(FontWeight::MEDIUM)
                            .child(format!("{subject} on {}…", self.connection.name)),
                    )
                    .child(
                        div()
                            .text_size(tokens::text_caption())
                            .font_family(cx.theme().mono_font_family.clone())
                            .text_color(cx.theme().muted_foreground)
                            .child(format!(
                                "Waiting for {} · {} elapsed",
                                self.connection.driver,
                                format_elapsed(elapsed)
                            )),
                    ),
            );
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .p_4()
            .gap_3()
            .child(card)
            .child(render_skeleton_grid(cx))
            .into_any_element()
    }

    fn render_plan_actions(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(plan) = &self.active_tab().plan else {
            return Vec::new();
        };
        let mut actions = Vec::new();
        if let Some(parsed) = &plan.parsed {
            actions.push(
                div()
                    .text_size(tokens::text_caption())
                    .font_family(cx.theme().mono_font_family.clone())
                    .text_color(cx.theme().muted_foreground)
                    .child(plan_totals(parsed))
                    .into_any_element(),
            );
        }
        if let Some(Ok(raw)) = &plan.outcome {
            let raw = raw.clone();
            actions.push(
                Button::new("copy-plan-json")
                    .outline()
                    .small()
                    .icon(LucideIcon::Copy)
                    .label("Copy JSON")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(raw.clone()));
                        this.push_toast(FeedbackLevel::Info, "Copied", "Copied the plan as JSON.");
                        cx.notify();
                    }))
                    .into_any_element(),
            );
        }
        actions.push(
            Button::new("close-explain-plan")
                .ghost()
                .small()
                .icon(LucideIcon::X)
                .tooltip("Close plan")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.close_plan();
                    cx.notify();
                }))
                .into_any_element(),
        );
        actions
    }

    fn render_plan_pane(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let tab = self.active_tab();
        let Some(plan) = &tab.plan else {
            return render_empty_results();
        };
        let command = match (
            plan.analyze,
            self.connection.driver.to_ascii_lowercase().contains("sqlite"),
        ) {
            (_, true) => "EXPLAIN QUERY PLAN",
            (true, false) => "EXPLAIN ANALYZE",
            (false, false) => "EXPLAIN",
        };
        let tree = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .child(pane_header(
                LucideIcon::Network,
                cx.theme().magenta,
                "Execution Plan",
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .font_family(cx.theme().mono_font_family.clone())
                            .text_color(cx.theme().muted_foreground)
                            .child(command),
                    )
                    .when(plan.parsed.is_some(), |row| row.child(self.render_plan_mode(cx)))
                    .into_any_element(),
                cx,
            ))
            .child(render_plan_body(
                plan.outcome.as_ref(),
                plan.parsed.as_deref(),
                self.explain_mode,
                cx,
            ));
        let show_messages = f32::from(window.viewport_size().width) >= PLAN_WITH_MESSAGES_WIDTH;
        div()
            .flex()
            .flex_1()
            .min_h_0()
            .child(tree)
            .when(show_messages, |row| row.child(render_plan_messages(&tab.messages, cx)))
            .into_any_element()
    }

    fn render_plan_mode(&self, cx: &mut Context<Self>) -> ButtonGroup {
        let mode = self.explain_mode;
        ButtonGroup::new("explain-mode")
            .outline()
            .xsmall()
            .child(
                Button::new("explain-mode-tree")
                    .label("Tree")
                    .selected(mode == ExplainViewMode::Tree),
            )
            .child(
                Button::new("explain-mode-raw")
                    .label("Raw")
                    .selected(mode == ExplainViewMode::Raw),
            )
            .on_click(cx.listener(|this, selected: &Vec<usize>, _, cx| {
                this.explain_mode = if selected.contains(&1) {
                    ExplainViewMode::Raw
                } else {
                    ExplainViewMode::Tree
                };
                cx.notify();
            }))
    }
}

struct OutputTabLabel {
    icon: LucideIcon,
    color: Hsla,
    text: String,
    /// Section and size, in the tab's own color while it is selected.
    detail: Option<String>,
    tooltip: Option<String>,
}

fn pane_header(icon: LucideIcon, color: Hsla, title: &'static str, right: AnyElement, cx: &App) -> gpui_kit::Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .flex_shrink_0()
        .gap_2()
        .px_4()
        .py_1p5()
        .border_b_1()
        .border_color(cx.theme().border)
        .text_size(tokens::text_caption())
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .font_weight(FontWeight::MEDIUM)
                .child(Icon::new(icon).xsmall().text_color(color))
                .child(title),
        )
        .child(right)
}

fn render_failure_header(failure: &StatementFailure, cx: &App) -> gpui_kit::Div {
    let accent = error_accent(cx.theme());
    div()
        .flex()
        .items_start()
        .justify_between()
        .gap_3()
        .child(
            div()
                .flex()
                .items_start()
                .gap_2()
                .min_w_0()
                .text_color(accent)
                .child(Icon::new(LucideIcon::CircleAlert).small().mt_0p5())
                .child(
                    div()
                        .min_w_0()
                        .font_weight(FontWeight::MEDIUM)
                        .child(failure.title().to_owned()),
                ),
        )
        .child(
            div()
                .flex_shrink_0()
                .text_color(cx.theme().muted_foreground)
                .text_size(if failure.error.sqlstate.is_some() {
                    tokens::text_caption()
                } else {
                    tokens::text_badge()
                })
                .font_family(cx.theme().mono_font_family.clone())
                .child(failure.reference()),
        )
}

fn running_subject(tab: &QueryTab) -> String {
    match tab.script_progress() {
        Some((index, total)) => {
            let section = tab
                .executed_section_number(index)
                .map_or_else(String::new, |number| format!(" §{number}"));
            if total > 1 {
                format!("Executing statement{section} ({} of {total})", index + 1)
            } else {
                format!("Executing statement{section}")
            }
        }
        None => "Executing".to_owned(),
    }
}

fn render_plan_messages(messages: &[QueryMessage], cx: &App) -> gpui_kit::Div {
    let errors = messages
        .iter()
        .filter(|message| message.tag == MessageTag::Error)
        .count();

    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .w(tokens::query_plan_messages_width())
        .min_h_0()
        .border_l_1()
        .border_color(cx.theme().border)
        .child(pane_header(
            LucideIcon::SquareTerminal,
            cx.theme().warning,
            "Messages",
            div()
                .font_family(cx.theme().mono_font_family.clone())
                .text_color(if errors == 0 {
                    cx.theme().success
                } else {
                    error_accent(cx.theme())
                })
                .child(if errors == 1 {
                    "1 error".to_owned()
                } else {
                    format!("{errors} errors")
                })
                .into_any_element(),
            cx,
        ))
        .child(render_messages(messages, cx))
}

fn render_copy_error_action(cx: &mut Context<QueryWorkbench>) -> Button {
    Button::new("copy-query-error")
        .outline()
        .small()
        .icon(LucideIcon::Copy)
        .label("Copy Error")
        .on_click(cx.listener(|this, _, _, cx| {
            let Some(text) = this.active_tab().failure.as_ref().map(StatementFailure::copy_text) else {
                return;
            };
            cx.write_to_clipboard(ClipboardItem::new_string(text));
            this.push_toast(FeedbackLevel::Info, "Copied", "Copied the error.");
            cx.notify();
        }))
}

fn statement_metric(statement: &UiStatementOutput) -> String {
    let elapsed = std::time::Duration::from_millis(statement.duration_ms);
    match (&statement.result_set, statement.affected_rows) {
        (None, Some(rows)) => format!("{rows} affected · {}", format_elapsed(elapsed)),
        (result, _) => result_metric(result.as_ref().map(|result| result.row_count), elapsed),
    }
}

/// Messages of the latest run: from its last "Executing" line on.
fn last_run_messages(messages: &[QueryMessage]) -> &[QueryMessage] {
    let start = messages
        .iter()
        .rposition(|message| message.tag == MessageTag::Info)
        .unwrap_or(0);
    &messages[start..]
}

fn render_messages(messages: &[QueryMessage], cx: &App) -> AnyElement {
    if messages.is_empty() {
        return crate::ui::empty_state(None, "No query messages yet", "Runs, plans and errors are logged here.")
            .flex_1()
            .into_any_element();
    }
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .overflow_y_scrollbar()
        .p_2()
        .children(messages.iter().rev().map(|message| render_message(message, cx)))
        .into_any_element()
}

fn render_message(message: &QueryMessage, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let (tag, label) = match message.tag {
        MessageTag::Info => (Tag::info(), "INFO"),
        MessageTag::Plan => (Tag::secondary(), "PLAN"),
        MessageTag::Ok => (Tag::success(), "OK"),
        MessageTag::Error => (Tag::danger(), "ERR"),
    };
    div()
        .flex()
        .items_start()
        .gap_2()
        .px_2()
        .py_1()
        .text_size(tokens::text_caption())
        .font_family(theme.mono_font_family.clone())
        .child(
            div()
                .flex_shrink_0()
                .text_color(theme.muted_foreground)
                .child(local_time(message.timestamp_ms)),
        )
        .child(tag.outline().xsmall().child(label))
        .child(
            div().flex().flex_col().min_w_0().child(message.text()).children(
                message
                    .server_messages
                    .iter()
                    .map(|line| div().text_color(theme.muted_foreground).child(line.clone())),
            ),
        )
        .into_any_element()
}

fn local_time(timestamp_ms: u128) -> String {
    i64::try_from(timestamp_ms)
        .ok()
        .and_then(|millis| chrono::Local.timestamp_millis_opt(millis).single())
        .map_or_else(|| "--:--:--".to_owned(), |time| time.format("%H:%M:%S").to_string())
}

fn render_skeleton_grid(cx: &App) -> AnyElement {
    let row = |index: usize| {
        div()
            .flex()
            .items_center()
            .gap_4()
            .px_4()
            .py_2p5()
            .when(index > 0, |row| row.border_t_1().border_color(cx.theme().border))
            .when(index == 0, |row| row.bg(cx.theme().sidebar))
            .children((0..SKELETON_COLUMNS).map(|column| {
                // Uneven widths read as cells of a table that is still loading.
                let width = if (index + column).is_multiple_of(2) { 0.45 } else { 0.65 };
                div().flex_1().child(
                    Skeleton::new()
                        .h_3()
                        .w(gpui_kit::relative(width))
                        .rounded(tokens::radius_xs()),
                )
            }))
    };
    div()
        .flex()
        .flex_col()
        .rounded(tokens::radius_sm())
        .border_1()
        .border_color(cx.theme().border)
        .overflow_hidden()
        .children((0..SKELETON_ROWS).map(row))
        .into_any_element()
}

fn render_empty_results() -> AnyElement {
    crate::ui::empty_state(
        None,
        "Run a query to view results",
        "Rows and execution details appear here.",
    )
    .flex_1()
    .min_h_0()
    .into_any_element()
}

#[cfg(test)]
#[path = "tests/output_panel_tests.rs"]
mod tests;
