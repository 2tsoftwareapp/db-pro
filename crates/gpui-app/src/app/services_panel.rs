//! Services / Output bottom floating island and SQL execution log entries.

use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    empty::{Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyMediaVariant, EmptyTitle},
    label::Label,
    scroll::ScrollableElement as _,
    ActiveTheme as _, Disableable as _, Icon, Sizable as _, StyledExt as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{
    div, px, AnyElement, App, Context, InteractiveElement as _, IntoElement as _, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _,
};

use super::theme::{driver_accent_color, islands_palette, IslandsPalette};
use super::tokens;
use super::workspace::ConnectionWorkspace;
use super::MigrationShell;

pub(crate) const MAX_SERVICES_LOG_ENTRIES: usize = 500;
const SERVICES_ISLAND_HEIGHT: f32 = 220.0;
const SERVICES_TREE_WIDTH: f32 = 220.0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ServiceLogEntry {
    pub(crate) connection_id: String,
    pub(crate) connection_name: String,
    pub(crate) timestamp: String,
    pub(crate) sql: String,
    pub(crate) duration_ms: u64,
    pub(crate) row_count: Option<u64>,
    pub(crate) error: Option<String>,
}

pub(crate) fn push_bounded_service_log(log: &mut Vec<ServiceLogEntry>, entry: ServiceLogEntry) {
    if log.len() >= MAX_SERVICES_LOG_ENTRIES {
        let excess = log.len() + 1 - MAX_SERVICES_LOG_ENTRIES;
        log.drain(0..excess);
    }
    log.push(entry);
}

pub(crate) fn short_sql_preview(sql: &str, max_chars: usize) -> String {
    let compact: String = sql.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut chars = compact.chars();
    let head: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{head}…")
    } else if head.is_empty() {
        "(empty)".to_owned()
    } else {
        head
    }
}

pub(crate) fn format_service_outcome(entry: &ServiceLogEntry) -> String {
    if let Some(error) = &entry.error {
        return format!("Error: {error}");
    }
    if entry.sql == "Connected" {
        return "Connected".to_owned();
    }
    match entry.row_count {
        Some(rows) => format!("{rows} rows retrieved in {} ms", entry.duration_ms),
        None => format!("Completed in {} ms", entry.duration_ms),
    }
}

impl MigrationShell {
    pub(super) fn render_services_island(&self, workspace: &ConnectionWorkspace, cx: &mut Context<Self>) -> AnyElement {
        let palette = islands_palette(cx.theme());
        let active_id = &workspace.connection.id;
        let entries: Vec<&ServiceLogEntry> = self
            .services_log
            .iter()
            .filter(|entry| entry.connection_id == *active_id)
            .collect();

        div()
            .id("services-bottom-island")
            .h(px(SERVICES_ISLAND_HEIGHT))
            .flex_shrink_0()
            .w_full()
            .rounded(px(10.))
            .bg(palette.island_bg)
            .border_1()
            .border_color(palette.island_border)
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(self.render_services_header(entries.len(), !self.services_log.is_empty(), palette, cx))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_1()
                    .min_h(px(0.))
                    .child(self.render_services_tree_pane(active_id, palette, cx))
                    .child(render_services_log_pane(&entries, cx)),
            )
            .into_any_element()
    }

    fn render_services_header(
        &self,
        active_count: usize,
        has_any: bool,
        palette: IslandsPalette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .flex()
            .items_center()
            .justify_between()
            .px_3()
            .py_1p5()
            .border_b_1()
            .border_color(palette.island_border)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(Label::new("Services").text_size(tokens::text_ui()).font_semibold())
                    .when(active_count > 0, |this| {
                        this.child(
                            div()
                                .px_1p5()
                                .py_0p5()
                                .rounded(tokens::radius_xs())
                                .bg(palette.active_pill_bg)
                                .text_size(tokens::text_badge())
                                .text_color(cx.theme().muted_foreground)
                                .child(format!("{active_count}")),
                        )
                    }),
            )
            .child(render_services_header_actions(has_any, cx))
            .into_any_element()
    }

    fn render_services_tree_pane(
        &self,
        active_id: &str,
        palette: IslandsPalette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut tree = div().flex().flex_col().gap_1().p_2();
        for ws in &self.workspaces {
            let is_active = ws.connection.id == active_id;
            let conn_id = ws.connection.id.clone();
            let tabs = ws.query.read(cx).quick_open_tabs(cx);
            let recent: Vec<&ServiceLogEntry> = self
                .services_log
                .iter()
                .rev()
                .filter(|entry| entry.connection_id == ws.connection.id && entry.sql != "Connected")
                .take(8)
                .collect();
            tree = tree
                .child(render_services_conn_row(ws, is_active, palette, cx))
                .child(render_services_tabs_list(&conn_id, &tabs, cx))
                .child(render_services_recent_list(&recent, cx));
        }

        div()
            .w(px(SERVICES_TREE_WIDTH))
            .flex_shrink_0()
            .h_full()
            .min_h(px(0.))
            .border_r_1()
            .border_color(palette.island_border)
            .overflow_y_scrollbar()
            .child(tree)
            .into_any_element()
    }
}

fn render_services_header_actions(has_any: bool, cx: &mut Context<MigrationShell>) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap_1()
        .child(
            Button::new("services-clear-log")
                .ghost()
                .xsmall()
                .icon(LucideIcon::Trash)
                .label("Clear Log")
                .disabled(!has_any)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.services_log.clear();
                    cx.notify();
                })),
        )
        .child(
            Button::new("services-close")
                .ghost()
                .xsmall()
                .icon(LucideIcon::Minus)
                .tooltip("Hide Services (⌘8)")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.services_open = false;
                    cx.notify();
                })),
        )
        .into_any_element()
}

fn render_services_conn_row(
    ws: &ConnectionWorkspace,
    is_active: bool,
    palette: IslandsPalette,
    cx: &mut Context<MigrationShell>,
) -> AnyElement {
    let conn_id = ws.connection.id.clone();
    let dot_color = driver_accent_color(&ws.connection.driver, cx.theme());
    div()
        .id(format!("services-conn-{}", ws.connection.id))
        .flex()
        .items_center()
        .gap_1p5()
        .px_2()
        .py_1()
        .rounded(px(6.))
        .when(is_active, |this| this.bg(palette.tree_selected_bg))
        .cursor_pointer()
        .hover(|s| s.bg(palette.button_bg))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.select_workspace(&conn_id);
            cx.notify();
        }))
        .child(div().size(px(7.)).rounded(tokens::radius_full()).bg(dot_color))
        .child(
            div()
                .truncate()
                .text_size(tokens::text_caption())
                .font_medium()
                .text_color(cx.theme().foreground)
                .child(ws.connection.name.clone()),
        )
        .into_any_element()
}

fn render_services_tabs_list(conn_id: &str, tabs: &[(String, String)], cx: &App) -> AnyElement {
    let mut col = div().flex().flex_col().gap_0p5();
    for (idx, (title, _)) in tabs.iter().enumerate() {
        col = col.child(
            div()
                .id(format!("services-tab-{conn_id}-{idx}"))
                .flex()
                .items_center()
                .gap_1p5()
                .pl_5()
                .pr_2()
                .py_0p5()
                .text_size(tokens::text_badge())
                .text_color(cx.theme().muted_foreground)
                .child(Icon::new(LucideIcon::Code).size(px(11.)).text_color(cx.theme().info))
                .child(div().truncate().child(title.clone())),
        );
    }
    col.into_any_element()
}

fn render_services_recent_list(entries: &[&ServiceLogEntry], cx: &App) -> AnyElement {
    let mut col = div().flex().flex_col().gap_0p5();
    for (idx, entry) in entries.iter().enumerate() {
        let (icon, color) = if entry.error.is_some() {
            (LucideIcon::CircleX, cx.theme().danger)
        } else {
            (LucideIcon::CircleCheck, cx.theme().success)
        };
        col = col.child(
            div()
                .id(format!("services-exec-{}-{idx}", entry.connection_id))
                .flex()
                .items_center()
                .justify_between()
                .gap_1p5()
                .pl_5()
                .pr_2()
                .py_0p5()
                .text_size(tokens::text_badge())
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .min_w(px(0.))
                        .child(Icon::new(icon).size(px(11.)).text_color(color))
                        .child(
                            div()
                                .truncate()
                                .text_color(cx.theme().foreground)
                                .child(short_sql_preview(&entry.sql, 28)),
                        ),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .text_color(cx.theme().muted_foreground)
                        .child(format!("{} ms", entry.duration_ms)),
                ),
        );
    }
    col.into_any_element()
}

fn render_services_log_pane(entries: &[&ServiceLogEntry], cx: &App) -> AnyElement {
    if entries.is_empty() {
        return div()
            .flex_1()
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .child(
                Empty::new().header(
                    EmptyHeader::new()
                        .media(
                            EmptyMedia::new().with_variant(EmptyMediaVariant::Icon).child(
                                Icon::new(LucideIcon::Terminal)
                                    .size(px(18.))
                                    .text_color(cx.theme().muted_foreground),
                            ),
                        )
                        .title(EmptyTitle::new().child(Label::new("No SQL output yet")))
                        .description(
                            EmptyDescription::new()
                                .child(Label::new("Execute a query to inspect timestamped SQL output.")),
                        ),
                ),
            )
            .into_any_element();
    }

    let mut lines = div().flex().flex_col().gap_1().p_2p5().font_family("monospace");
    for (idx, entry) in entries.iter().enumerate() {
        lines = lines.child(render_service_log_row(idx, entry, cx));
    }

    div()
        .flex_1()
        .min_w(px(0.))
        .h_full()
        .min_h(px(0.))
        .overflow_y_scrollbar()
        .child(lines)
        .into_any_element()
}

fn render_service_log_row(idx: usize, entry: &ServiceLogEntry, cx: &App) -> AnyElement {
    if entry.sql == "Connected" {
        return div()
            .id(format!("service-log-row-{idx}"))
            .text_size(tokens::text_caption())
            .text_color(cx.theme().muted_foreground)
            .child(format!("[{}] Connected ({})", entry.timestamp, entry.connection_name))
            .into_any_element();
    }
    let outcome = format_service_outcome(entry);
    let outcome_color = if entry.error.is_some() {
        cx.theme().danger
    } else {
        cx.theme().muted_foreground
    };
    div()
        .id(format!("service-log-row-{idx}"))
        .flex()
        .flex_col()
        .gap_0p5()
        .text_size(tokens::text_caption())
        .child(render_service_log_sql_line(entry, cx))
        .child(
            div()
                .pl_6()
                .text_color(outcome_color)
                .child(format!("[{}] {outcome}", entry.timestamp)),
        )
        .into_any_element()
}

fn render_service_log_sql_line(entry: &ServiceLogEntry, cx: &App) -> AnyElement {
    div()
        .flex()
        .items_baseline()
        .gap_1p5()
        .child(
            div()
                .flex_shrink_0()
                .text_color(cx.theme().muted_foreground)
                .child(format!("[{}]", entry.timestamp)),
        )
        .child(
            div()
                .flex_shrink_0()
                .text_color(cx.theme().info)
                .child(format!("{}>", entry.connection_name)),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .text_color(cx.theme().foreground)
                .child(short_sql_preview(&entry.sql, 180)),
        )
        .into_any_element()
}

#[cfg(test)]
#[path = "tests/services_panel_tests.rs"]
mod tests;
