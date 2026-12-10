//! Explain plan tree presentation helpers and GPUI renderer over `db_pro_core::domain::explain_plan`.

use crate::app::tokens;
use std::rc::Rc;

use db_pro_core::domain::explain_plan::{
    parse_postgres_explain_str, parse_sqlite_explain_str, PlanFinding, PlanFindingSeverity, QueryPlan, QueryPlanNode,
    MAX_EXPLAIN_PLAN_DEPTH, MAX_EXPLAIN_PLAN_NODES, PLAN_TRUNCATION_MESSAGE,
};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    label::Label,
    scroll::ScrollableElement as _,
    tag::Tag,
    ActiveTheme as _, Icon, Selectable as _, Sizable as _, Theme,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{div, px, AnyElement, App, Hsla, IntoElement as _, ParentElement as _, Styled as _, Window};

const EXPLAIN_ROW_INDENT: f32 = 18.0;
const EXPLAIN_FINDING_INDENT_OFFSET: f32 = 20.0;
const EXPLAIN_BAR_WIDTH: f32 = 44.0;
const EXPLAIN_BAR_HEIGHT: f32 = 5.0;
const EXPLAIN_MIN_BAR_RATIO: f32 = 0.01;
const EXPLAIN_HOTSPOT_RATIO: f32 = 0.45;
const EXPLAIN_WARNING_RATIO: f32 = 0.20;
const EXPLAIN_ROW_SKEW_MIN_RATIO: f64 = 0.1;
const EXPLAIN_ROW_SKEW_MAX_RATIO: f64 = 10.0;

/// Active view mode for the query plan panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum ExplainViewMode {
    #[default]
    Tree,
    Raw,
}

/// Semantic severity tier for a node's cost/time flame bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ExplainBarSeverity {
    Normal,
    Warning,
    Hotspot,
}

/// Normalized flame bar fill percentage and severity tier for an explain node.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct FlameBarMetrics {
    pub(crate) percentage: f32,
    pub(crate) severity: ExplainBarSeverity,
}

impl FlameBarMetrics {
    /// Resolves the flame bar color from the active GPUI Kit [`Theme`].
    pub(crate) fn color(self, theme: &Theme) -> Hsla {
        match self.severity {
            ExplainBarSeverity::Hotspot => theme.danger,
            ExplainBarSeverity::Warning => theme.warning,
            ExplainBarSeverity::Normal => theme.success,
        }
    }
}

/// Aggregated display metrics derived from a [`QueryPlanNode`].
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ExplainNodeMetrics {
    pub(crate) actual_time_ms: f32,
    pub(crate) cost_estimate: f32,
    pub(crate) rows_actual: usize,
    pub(crate) rows_planned: Option<usize>,
    pub(crate) actual_loops: Option<usize>,
    pub(crate) is_bottleneck: bool,
    pub(crate) flame: FlameBarMetrics,
    pub(crate) skew_badge: Option<String>,
    pub(crate) stat_text: String,
}

pub(crate) type ExplainModeCallback = Rc<dyn Fn(ExplainViewMode, &mut Window, &mut App)>;
pub(crate) type ExplainCloseCallback = Rc<dyn Fn(&mut Window, &mut App)>;

/// Callbacks wired by the workbench when rendering the explain panel.
#[derive(Clone, Default)]
pub(crate) struct ExplainPanelActions {
    pub(crate) on_set_mode: Option<ExplainModeCallback>,
    pub(crate) on_close: Option<ExplainCloseCallback>,
}

/// Parses raw provider EXPLAIN output into a canonical [`QueryPlan`] when structured.
pub(crate) fn parse_explain_plan(raw: &str) -> Option<QueryPlan> {
    parse_postgres_explain_str(raw).or_else(|| parse_sqlite_explain_str(raw))
}

/// Computes normalized flame bar fill (`0.0..=1.0`) and severity tier.
pub(crate) fn flame_bar_metrics(node_val: f32, total_val: f32, is_bottleneck: bool) -> FlameBarMetrics {
    let percentage = if node_val.is_finite() && total_val.is_finite() && total_val > 0.0 {
        (node_val / total_val).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let severity = if percentage > EXPLAIN_HOTSPOT_RATIO || is_bottleneck {
        ExplainBarSeverity::Hotspot
    } else if percentage > EXPLAIN_WARNING_RATIO {
        ExplainBarSeverity::Warning
    } else {
        ExplainBarSeverity::Normal
    };
    FlameBarMetrics { percentage, severity }
}

/// Returns `true` when the node's share is wide enough to paint a visible flame bar fill.
pub(crate) fn should_render_flame_bar(percentage: f32) -> bool {
    percentage > EXPLAIN_MIN_BAR_RATIO
}

/// Formats a row estimate skew badge when actual rows diverge by >=10x from planner estimates.
pub(crate) fn calculate_row_skew(planned: Option<usize>, actual: usize) -> Option<String> {
    let planned_rows = planned?;
    if planned_rows == 0 || actual == 0 {
        return None;
    }
    let ratio = (actual as f64) / (planned_rows as f64);
    if (EXPLAIN_ROW_SKEW_MIN_RATIO..=EXPLAIN_ROW_SKEW_MAX_RATIO).contains(&ratio) {
        return None;
    }
    Some(if ratio < EXPLAIN_ROW_SKEW_MIN_RATIO {
        format!("<{:.1}x rows skew", EXPLAIN_ROW_SKEW_MIN_RATIO)
    } else if ratio > 1.0 {
        format!("{:.0}x rows skew", ratio)
    } else {
        format!("{:.1}x rows skew", ratio)
    })
}

/// Formats display-ready cost/time and row statistics for an explain node.
pub(crate) fn node_stat_text(has_runtime_stats: bool, value: f32, pct: f32, rows: usize) -> String {
    if has_runtime_stats {
        format!("{value:.2}ms ({:.0}%) · {rows} rows", pct * 100.0)
    } else {
        format!("cost {value:.1} ({:.0}%) · {rows} rows", pct * 100.0)
    }
}

/// Formats runtime stats including observed loop count when `loops` is present.
pub(crate) fn node_runtime_stat_text(actual_time_ms: f32, pct: f32, rows: usize, loops: Option<usize>) -> String {
    let base = node_stat_text(true, actual_time_ms, pct, rows);
    let Some(loops) = loops else {
        return base;
    };
    let label = if loops == 1 { "loop" } else { "loops" };
    format!("{base} · {loops} {label}")
}

/// Derives loop-aggregated display metrics and badges for a [`QueryPlanNode`].
pub(crate) fn summarize_node_metrics(
    node: &QueryPlanNode,
    total_val: f32,
    has_runtime_stats: bool,
) -> ExplainNodeMetrics {
    let actual_loops = normalized_actual_loops(node.actual_loops);
    let loop_count = actual_loops.map_or(1.0, |loops| loops as f64);

    let cost_estimate = node.total_cost.map_or(0.0, bounded_display_f32);
    let actual_time_ms = node
        .actual_total_ms
        .filter(|time| time.is_finite())
        .map_or(cost_estimate, |time| aggregate_display_time(time, loop_count));

    let per_loop_rows = node
        .actual_rows
        .filter(|rows| rows.is_finite())
        .or_else(|| node.plan_rows.filter(|rows| rows.is_finite()))
        .unwrap_or(0.0)
        .max(0.0);
    let rows_actual = aggregate_display_rows(per_loop_rows, loop_count);
    let rows_planned = node
        .plan_rows
        .filter(|rows| rows.is_finite())
        .map(|rows| bounded_row_count(rows.max(0.0) * loop_count));

    let is_bottleneck = node
        .findings
        .iter()
        .any(|finding| matches!(finding.severity, PlanFindingSeverity::Hotspot));

    let node_val = if has_runtime_stats {
        actual_time_ms
    } else {
        cost_estimate
    };
    let flame = flame_bar_metrics(node_val, total_val, is_bottleneck);
    let skew_badge = calculate_row_skew(rows_planned, rows_actual);
    let stat_text = if has_runtime_stats {
        node_runtime_stat_text(actual_time_ms, flame.percentage, rows_actual, actual_loops)
    } else {
        node_stat_text(false, cost_estimate, flame.percentage, rows_actual)
    };

    ExplainNodeMetrics {
        actual_time_ms,
        cost_estimate,
        rows_actual,
        rows_planned,
        actual_loops,
        is_bottleneck,
        flame,
        skew_badge,
        stat_text,
    }
}

/// Renders the complete Explain Plan panel with `Tree` / `Raw` toggle, flame bars, and findings.
pub(crate) fn render_explain_panel(
    outcome: Option<&Result<String, String>>,
    mode: ExplainViewMode,
    actions: ExplainPanelActions,
    cx: &App,
) -> AnyElement {
    let parsed = outcome
        .and_then(|res| res.as_ref().ok())
        .and_then(|raw| parse_explain_plan(raw));
    let header = render_panel_header(parsed.as_ref(), mode, &actions, cx);
    let body = render_panel_body(outcome, parsed.as_ref(), mode, cx);

    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h(px(0.))
        .gap_2()
        .p_3()
        .rounded(cx.theme().radius)
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().group_box)
        .child(header)
        .child(body)
        .into_any_element()
}

fn render_panel_header(
    plan: Option<&QueryPlan>,
    mode: ExplainViewMode,
    actions: &ExplainPanelActions,
    cx: &App,
) -> AnyElement {
    let mut left = div()
        .flex()
        .items_center()
        .gap_2()
        .child(Label::new("Execution Plan Analysis"));

    if plan.is_some_and(|p| p.has_runtime_stats) {
        left = left.child(Tag::warning().outline().xsmall().child("EXPLAIN ANALYZE"));
    }

    let mut right = div().flex().items_center().gap_2();
    if let Some(plan) = plan {
        right = right.child(render_plan_totals(plan, cx));
    }
    if plan.is_some() {
        right = right.child(render_mode_toggle(mode, actions));
    }
    if let Some(on_close) = actions.on_close.clone() {
        right = right.child(
            Button::new("close-explain-plan")
                .ghost()
                .xsmall()
                .label("Close plan")
                .on_click(move |_, window, cx| on_close(window, cx)),
        );
    }

    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .w_full()
        .pb_2()
        .border_b_1()
        .border_color(cx.theme().border)
        .child(left)
        .child(right)
        .into_any_element()
}

fn render_plan_totals(plan: &QueryPlan, cx: &App) -> AnyElement {
    let total = plan.display_total_ms();
    let total_label = if plan.has_runtime_stats {
        format!("Total Exec: {total:.2}ms")
    } else {
        format!("Total Cost: {total:.2}")
    };
    let mut row = div().flex().items_center().gap_2();
    if let Some(planning) = plan.planning_time_ms {
        row = row.child(
            Label::new(format!("Planning: {planning:.2}ms"))
                .text_size(tokens::text_caption())
                .font_family(cx.theme().mono_font_family.clone())
                .text_color(cx.theme().muted_foreground),
        );
    }
    row.child(
        Label::new(total_label)
            .text_size(tokens::text_caption())
            .font_family(cx.theme().mono_font_family.clone())
            .text_color(cx.theme().foreground),
    )
    .into_any_element()
}

fn render_mode_toggle(mode: ExplainViewMode, actions: &ExplainPanelActions) -> AnyElement {
    let on_tree = actions.on_set_mode.clone();
    let on_raw = actions.on_set_mode.clone();

    div()
        .flex()
        .items_center()
        .gap_1()
        .child(
            Button::new("explain-mode-tree")
                .ghost()
                .xsmall()
                .selected(mode == ExplainViewMode::Tree)
                .icon(LucideIcon::ListTree)
                .label("Tree")
                .on_click(move |_, window, cx| {
                    if let Some(cb) = &on_tree {
                        cb(ExplainViewMode::Tree, window, cx);
                    }
                }),
        )
        .child(
            Button::new("explain-mode-raw")
                .ghost()
                .xsmall()
                .selected(mode == ExplainViewMode::Raw)
                .icon(LucideIcon::Code)
                .label("Raw")
                .on_click(move |_, window, cx| {
                    if let Some(cb) = &on_raw {
                        cb(ExplainViewMode::Raw, window, cx);
                    }
                }),
        )
        .into_any_element()
}

fn render_panel_body(
    outcome: Option<&Result<String, String>>,
    parsed: Option<&QueryPlan>,
    mode: ExplainViewMode,
    cx: &App,
) -> AnyElement {
    match outcome {
        None => render_status_message("Explaining…", cx.theme().muted_foreground),
        Some(Err(err)) => render_status_message(err, cx.theme().danger),
        Some(Ok(raw)) if raw.trim().is_empty() => {
            render_status_message("The database returned an empty plan.", cx.theme().muted_foreground)
        }
        Some(Ok(raw)) => match (mode, parsed) {
            (ExplainViewMode::Tree, Some(plan)) => render_plan_tree(plan, cx),
            _ => render_raw_plan(raw, cx),
        },
    }
}

fn render_status_message(text: &str, color: Hsla) -> AnyElement {
    div()
        .flex_1()
        .min_h(px(0.))
        .child(Label::new(text.to_owned()).text_color(color))
        .into_any_element()
}

fn render_raw_plan(raw: &str, cx: &App) -> AnyElement {
    let lines = raw
        .lines()
        .enumerate()
        .map(|(idx, line)| {
            div().child(
                Label::new(line.to_owned())
                    .id(("explain-raw-line", idx))
                    .text_color(cx.theme().foreground),
            )
        })
        .collect::<Vec<_>>();
    div()
        .flex_1()
        .min_h(px(0.))
        .overflow_y_scrollbar()
        .text_size(tokens::text_caption())
        .font_family(cx.theme().mono_font_family.clone())
        .children(lines)
        .into_any_element()
}

fn render_plan_tree(plan: &QueryPlan, cx: &App) -> AnyElement {
    let total_val = plan.display_total_ms() as f32;
    let mut rows = Vec::new();
    let mut budget = RenderBudget {
        nodes_rendered: 0,
        truncation_shown: plan
            .root
            .findings
            .iter()
            .any(|finding| finding.code == "plan.truncated"),
    };
    collect_plan_rows(
        &plan.root,
        0,
        total_val,
        plan.has_runtime_stats,
        &mut budget,
        &mut rows,
        cx,
    );

    div()
        .flex_1()
        .min_h(px(0.))
        .overflow_y_scrollbar()
        .child(div().flex().flex_col().gap_1().w_full().children(rows))
        .into_any_element()
}

struct RenderBudget {
    nodes_rendered: usize,
    truncation_shown: bool,
}

fn collect_plan_rows(
    node: &QueryPlanNode,
    depth: usize,
    total_val: f32,
    has_runtime_stats: bool,
    budget: &mut RenderBudget,
    out: &mut Vec<AnyElement>,
    cx: &App,
) {
    if budget.nodes_rendered >= MAX_EXPLAIN_PLAN_NODES {
        return;
    }
    let row_index = budget.nodes_rendered;
    budget.nodes_rendered += 1;

    let metrics = summarize_node_metrics(node, total_val, has_runtime_stats);
    out.push(render_node_row(node, (depth, row_index), &metrics, cx));
    for (finding_idx, finding) in node.findings.iter().enumerate() {
        out.push(render_finding_row(finding, depth, row_index * 16 + finding_idx, cx));
    }

    for child in &node.children {
        if depth + 1 >= MAX_EXPLAIN_PLAN_DEPTH || budget.nodes_rendered >= MAX_EXPLAIN_PLAN_NODES {
            if !budget.truncation_shown {
                out.push(render_truncation_row(depth, cx));
                budget.truncation_shown = true;
            }
            return;
        }
        collect_plan_rows(child, depth + 1, total_val, has_runtime_stats, budget, out, cx);
    }
}

fn render_node_row(
    node: &QueryPlanNode,
    (depth, row_index): (usize, usize),
    metrics: &ExplainNodeMetrics,
    cx: &App,
) -> AnyElement {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_3()
        .w_full()
        .py_0p5()
        .child(render_node_label(node, (depth, row_index), metrics.is_bottleneck, cx))
        .child(render_node_stats(metrics, row_index, cx))
        .into_any_element()
}

fn render_node_label(
    node: &QueryPlanNode,
    (depth, row_index): (usize, usize),
    is_bottleneck: bool,
    cx: &App,
) -> AnyElement {
    let indent = depth as f32 * EXPLAIN_ROW_INDENT;
    let (icon, icon_color) = node_icon_and_color(node, is_bottleneck, cx.theme());

    let mut left = div()
        .flex()
        .items_center()
        .gap_1p5()
        .min_w(px(0.))
        .pl(px(indent))
        .child(Icon::new(icon).xsmall().text_color(icon_color))
        .child(
            Label::new(node.node_type.clone())
                .id(("explain-node-type", row_index))
                .text_size(tokens::text_caption())
                .text_color(cx.theme().foreground),
        );

    if let Some(rel) = &node.relation {
        left = left.child(
            Label::new(format!("on {rel}"))
                .id(("explain-node-rel", row_index))
                .text_size(tokens::text_caption())
                .text_color(cx.theme().muted_foreground),
        );
    }
    if let Some(idx) = &node.index_name {
        left = left.child(
            Label::new(format!("using {idx}"))
                .id(("explain-node-idx", row_index))
                .text_size(tokens::text_caption())
                .font_family(cx.theme().mono_font_family.clone())
                .text_color(cx.theme().primary),
        );
    }
    left.into_any_element()
}

fn render_node_stats(metrics: &ExplainNodeMetrics, row_index: usize, cx: &App) -> AnyElement {
    let mut right = div()
        .flex()
        .items_center()
        .flex_shrink_0()
        .gap_2()
        .child(render_flame_bar(metrics.flame, cx));

    if metrics.is_bottleneck {
        right = right.child(Tag::danger().outline().xsmall().child("Hotspot"));
    }
    if let Some(skew) = &metrics.skew_badge {
        right = right.child(Tag::warning().outline().xsmall().child(skew.clone()));
    }

    right
        .child(
            Label::new(metrics.stat_text.clone())
                .id(("explain-node-stat", row_index))
                .text_size(tokens::text_caption())
                .font_family(cx.theme().mono_font_family.clone())
                .text_color(cx.theme().muted_foreground),
        )
        .into_any_element()
}

fn render_flame_bar(flame: FlameBarMetrics, cx: &App) -> AnyElement {
    let fill_width = EXPLAIN_BAR_WIDTH * flame.percentage;
    div()
        .w(px(EXPLAIN_BAR_WIDTH))
        .h(px(EXPLAIN_BAR_HEIGHT))
        .rounded(tokens::radius_xs())
        .bg(cx.theme().secondary)
        .overflow_hidden()
        .when(should_render_flame_bar(flame.percentage), |bar| {
            bar.child(
                div()
                    .w(px(fill_width))
                    .h(px(EXPLAIN_BAR_HEIGHT))
                    .rounded(tokens::radius_xs())
                    .bg(flame.color(cx.theme())),
            )
        })
        .into_any_element()
}

fn render_finding_row(finding: &PlanFinding, depth: usize, finding_index: usize, cx: &App) -> AnyElement {
    let indent = depth as f32 * EXPLAIN_ROW_INDENT + EXPLAIN_FINDING_INDENT_OFFSET;
    let (icon, color) = match finding.severity {
        PlanFindingSeverity::Hotspot => (LucideIcon::Flame, cx.theme().danger),
        PlanFindingSeverity::Warning => (LucideIcon::TriangleAlert, cx.theme().warning),
        PlanFindingSeverity::Info => (LucideIcon::Info, cx.theme().info),
    };
    div()
        .flex()
        .items_center()
        .gap_1p5()
        .pl(px(indent))
        .child(Icon::new(icon).xsmall().text_color(color))
        .child(
            Label::new(finding.message.clone())
                .id(("explain-finding", finding_index))
                .text_size(tokens::text_caption())
                .text_color(color),
        )
        .into_any_element()
}

fn render_truncation_row(depth: usize, cx: &App) -> AnyElement {
    let indent = depth as f32 * EXPLAIN_ROW_INDENT + EXPLAIN_FINDING_INDENT_OFFSET;
    div()
        .pl(px(indent))
        .child(
            Label::new(PLAN_TRUNCATION_MESSAGE)
                .text_size(tokens::text_caption())
                .text_color(cx.theme().muted_foreground),
        )
        .into_any_element()
}

fn node_icon_and_color(node: &QueryPlanNode, is_bottleneck: bool, theme: &Theme) -> (LucideIcon, Hsla) {
    if is_bottleneck {
        (LucideIcon::Flame, theme.danger)
    } else if node.index_name.is_some() {
        (LucideIcon::KeyRound, theme.primary)
    } else if node.relation.is_some() {
        (LucideIcon::Table, theme.muted_foreground)
    } else {
        (LucideIcon::GitCommitVertical, theme.muted_foreground)
    }
}

fn normalized_actual_loops(loops: Option<f64>) -> Option<usize> {
    let loops = loops
        .filter(|count| count.is_finite() && *count > 0.0 && count.fract() == 0.0 && *count < usize::MAX as f64)?;
    Some(loops as usize)
}

fn aggregate_display_time(per_loop_ms: f64, loops: f64) -> f32 {
    let total_ms = per_loop_ms.max(0.0) * loops;
    if total_ms.is_infinite() {
        f32::MAX
    } else {
        bounded_display_f32(total_ms)
    }
}

fn bounded_display_f32(value: f64) -> f32 {
    if !value.is_finite() || value <= 0.0 {
        return 0.0;
    }
    value.min(f32::MAX as f64) as f32
}

fn aggregate_display_rows(per_loop_rows: f64, loops: f64) -> usize {
    let total_rows = per_loop_rows.max(0.0) * loops;
    if total_rows.is_infinite() {
        usize::MAX
    } else {
        bounded_row_count(total_rows)
    }
}

fn bounded_row_count(rows: f64) -> usize {
    if !rows.is_finite() || rows <= 0.0 {
        return 0;
    }
    if rows >= usize::MAX as f64 {
        return usize::MAX;
    }
    rows as usize
}

#[cfg(test)]
#[path = "tests/explain_view_tests.rs"]
mod tests;
