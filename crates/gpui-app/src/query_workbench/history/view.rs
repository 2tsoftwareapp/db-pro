//! The history table with its search bar and its loading, error and empty states.

use std::rc::Rc;

use db_pro_protocol::UiQueryHistoryStatus;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    alert::Alert,
    button::Button,
    input::Input,
    resizable::{h_resizable, resizable_panel},
    skeleton::Skeleton,
    v_virtual_list, ActiveTheme as _, Disableable as _, Icon, Selectable as _, Sizable as _, StyledExt as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{
    div, px, size, AnyElement, ClickEvent, Context, Hsla, InteractiveElement as _, IntoElement as _,
    ParentElement as _, StatefulInteractiveElement as _, Styled as _, Window,
};

use super::model::{count_label, outcome_label, time_label, HistoryRow};
use super::QUERY_HISTORY_LIMIT;
use crate::app::{theme::error_accent, tokens};
use crate::query_workbench::{sidebar_view::render_scrolling_list, QueryWorkbench};

const SKELETON_ROWS: usize = 6;

impl QueryWorkbench {
    pub(in crate::query_workbench) fn render_history(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if std::mem::take(&mut self.history.focus_pending) {
            self.history.focus.focus(window, cx);
        }
        let list = div()
            .flex()
            .flex_col()
            .size_full()
            .min_w_0()
            .child(self.render_history_toolbar(cx))
            .child(self.render_history_scope(cx))
            .children(self.render_history_refresh_error())
            .child(self.render_history_body(cx));
        let content = if self.history.details_hidden {
            list.into_any_element()
        } else {
            h_resizable("query-history")
                .with_state(&self.history.split)
                .child(resizable_panel().child(list))
                .child(
                    resizable_panel()
                        .size(tokens::history_details_width())
                        .size_range(tokens::history_details_min_width()..tokens::history_details_max_width())
                        .child(self.render_history_details(cx)),
                )
                .into_any_element()
        };
        div().flex_1().min_h_0().w_full().child(content).into_any_element()
    }

    fn render_history_toolbar(&self, cx: &mut Context<Self>) -> AnyElement {
        let history = &self.history;
        let loaded = history.rows.as_ref().map(Vec::len);
        let details_label = if history.details_hidden {
            "Show query details"
        } else {
            "Hide query details"
        };
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .px_4()
            .py_1p5()
            .border_b_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().sidebar)
            .child(
                div().w(tokens::history_search_width()).child(
                    Input::new(&history.search)
                        .small()
                        .cleanable(true)
                        .prefix(Icon::new(LucideIcon::Search).xsmall()),
                ),
            )
            .child(div().flex_1())
            .children(loaded.map(|loaded| {
                div()
                    .font_family(cx.theme().mono_font_family.clone())
                    .text_size(tokens::text_caption())
                    .text_color(cx.theme().muted_foreground)
                    .whitespace_nowrap()
                    .child(count_label(history.matches.len(), loaded, QUERY_HISTORY_LIMIT as usize))
            }))
            .child(
                Button::new("reload-query-history")
                    .outline()
                    .small()
                    .icon(LucideIcon::RefreshCw)
                    .accessibility_label("Reload history")
                    .tooltip("Reload history")
                    .disabled(history.request.is_some())
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.reload_query_history();
                        cx.notify();
                    })),
            )
            .child(
                Button::new("toggle-history-details")
                    .outline()
                    .small()
                    .icon(LucideIcon::PanelRight)
                    .accessibility_label(details_label)
                    .tooltip(details_label)
                    .selected(!history.details_hidden)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.history.details_hidden = !this.history.details_hidden;
                        cx.notify();
                    })),
            )
            .into_any_element()
    }

    fn render_history_scope(&self, cx: &Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_none()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_x_4()
            .gap_y_1()
            .px_4()
            .py_1p5()
            .border_b_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().sidebar)
            .text_size(tokens::text_caption())
            .child(div().min_w_0().text_color(cx.theme().muted_foreground).child(format!(
                "Queries you ran on {} from DB Pro. This is not a server log, and entries may not be kept forever.",
                self.connection.name
            )))
            .child(
                div()
                    .font_family(cx.theme().mono_font_family.clone())
                    .text_color(cx.theme().info)
                    .child("Selecting never reruns a query"),
            )
            .into_any_element()
    }

    /// A failed reload keeps the entries that are already on screen.
    fn render_history_refresh_error(&self) -> Option<AnyElement> {
        let error = self.history.error.as_ref().filter(|_| self.history.rows.is_some())?;
        Some(
            div()
                .flex_none()
                .px_4()
                .py_2()
                .child(Alert::error("query-history-stale", error.clone()).title("Could not reload the history"))
                .into_any_element(),
        )
    }

    fn render_history_body(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(rows) = &self.history.rows else {
            return match &self.history.error {
                Some(error) => render_history_error(error, cx),
                None => render_history_skeleton(cx),
            };
        };
        if rows.is_empty() {
            return centered(crate::ui::empty_state(
                Some(Icon::new(LucideIcon::Clock)),
                "No queries yet",
                format!("Queries you run on {} appear here.", self.connection.name),
            ));
        }
        if self.history.matches.is_empty() {
            return centered(
                crate::ui::empty_state(
                    Some(Icon::new(LucideIcon::SearchX)),
                    "No matching queries in history",
                    format!(
                        "None of the loaded queries for {} match your search.",
                        self.connection.name
                    ),
                )
                .child(
                    Button::new("clear-history-search")
                        .outline()
                        .small()
                        .icon(LucideIcon::X)
                        .label("Clear search")
                        .on_click(cx.listener(|this, _, window, cx| this.clear_history_search(window, cx))),
                ),
            );
        }
        self.render_history_table(cx)
    }

    fn render_history_table(&self, cx: &mut Context<Self>) -> AnyElement {
        let height = tokens::history_row_height();
        let sizes = Rc::new(vec![size(px(0.), height); self.history.matches.len()]);
        let today = chrono::Local::now().date_naive();
        let list = v_virtual_list(cx.entity(), "query-history-rows", sizes, move |this, range, _, cx| {
            range
                .filter_map(|position| this.render_history_row(position, today, cx))
                .collect::<Vec<_>>()
        })
        .track_scroll(&self.history.scroll);
        div()
            .id("query-history-table")
            .track_focus(&self.history.focus)
            .on_key_down(cx.listener(Self::handle_history_key))
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(render_table_header(cx))
            .child(render_scrolling_list(list.into_any_element(), &self.history.scroll))
            .into_any_element()
    }

    fn render_history_row(
        &self,
        position: usize,
        today: chrono::NaiveDate,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let row = self.history.rows.as_ref()?.get(*self.history.matches.get(position)?)?;
        let selected = self.history.selected.as_ref() == Some(&row.entry.id);
        let theme = cx.theme();
        let (accent, hover) = (theme.info, theme.list_hover);
        let time_color = if selected { accent } else { theme.muted_foreground };
        let time = row
            .started_at
            .map_or_else(|| "–".to_owned(), |at| time_label(at, today));
        Some(
            div()
                .id(("query-history-row", position))
                .relative()
                .flex()
                .items_center()
                .w_full()
                .h(tokens::history_row_height())
                .border_b_1()
                .border_color(theme.border)
                .font_family(theme.mono_font_family.clone())
                .text_size(tokens::text_caption())
                .cursor_pointer()
                .when(selected, |line| line.bg(accent.opacity(0.1)))
                .when(!selected, |line| line.hover(|line| line.bg(hover)))
                .child(time_cell(cx).text_color(time_color).child(time))
                .child(
                    outcome_cell(cx)
                        .text_color(outcome_color(row, cx))
                        .child(outcome_label(&row.entry)),
                )
                .child(sql_cell().text_color(theme.foreground).child(row.concise.clone()))
                .when(selected, |line| {
                    line.child(div().absolute().left_0().top_0().h_full().w_0p5().bg(accent))
                })
                .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                    this.history.select_position(position);
                    this.history.focus.focus(window, cx);
                    if event.click_count() == 2 {
                        this.history.details_hidden = false;
                    }
                    cx.notify();
                }))
                .into_any_element(),
        )
    }
}

pub(super) fn outcome_color(row: &HistoryRow, cx: &Context<QueryWorkbench>) -> Hsla {
    match row.entry.status {
        UiQueryHistoryStatus::Success => cx.theme().success,
        UiQueryHistoryStatus::Failed => error_accent(cx.theme()),
        UiQueryHistoryStatus::Cancelled => cx.theme().warning,
    }
}

fn time_cell(cx: &Context<QueryWorkbench>) -> gpui_kit::Div {
    fixed_cell(cx).w(tokens::history_time_width())
}

fn outcome_cell(cx: &Context<QueryWorkbench>) -> gpui_kit::Div {
    fixed_cell(cx).w(tokens::history_outcome_width())
}

fn fixed_cell(cx: &Context<QueryWorkbench>) -> gpui_kit::Div {
    div()
        .flex_none()
        .flex()
        .items_center()
        .h_full()
        .px_2p5()
        .whitespace_nowrap()
        .overflow_hidden()
        .border_r_1()
        .border_color(cx.theme().border)
}

fn sql_cell() -> gpui_kit::Div {
    div().flex_1().min_w_0().px_2p5().truncate()
}

fn render_table_header(cx: &Context<QueryWorkbench>) -> AnyElement {
    div()
        .flex()
        .flex_none()
        .items_center()
        .h(tokens::history_row_height())
        .border_b_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().sidebar)
        .text_size(tokens::text_caption())
        .font_semibold()
        .child(time_cell(cx).child("Time"))
        .child(outcome_cell(cx).child("Outcome"))
        .child(sql_cell().child("Concise SQL"))
        .into_any_element()
}

fn render_history_skeleton(cx: &Context<QueryWorkbench>) -> AnyElement {
    let bar = || Skeleton::new().h_3().w_full().rounded(tokens::radius_xs());
    div()
        .flex_1()
        .min_h_0()
        .child(render_table_header(cx))
        .children((0..SKELETON_ROWS).map(|_| {
            div()
                .flex()
                .items_center()
                .h(tokens::history_row_height())
                .border_b_1()
                .border_color(cx.theme().border)
                .child(time_cell(cx).child(bar()))
                .child(outcome_cell(cx).child(bar()))
                .child(sql_cell().child(bar()))
        }))
        .into_any_element()
}

fn render_history_error(error: &str, cx: &mut Context<QueryWorkbench>) -> AnyElement {
    centered(
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap_2()
            .p_4()
            .child(Alert::error("query-history-error", error.to_owned()).title("Could not load the history"))
            .child(
                Button::new("retry-query-history")
                    .outline()
                    .small()
                    .icon(LucideIcon::RefreshCw)
                    .label("Retry")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.reload_query_history();
                        cx.notify();
                    })),
            ),
    )
}

fn centered(content: impl gpui_kit::IntoElement) -> AnyElement {
    div()
        .flex()
        .flex_1()
        .min_h_0()
        .items_center()
        .justify_center()
        .child(content)
        .into_any_element()
}
