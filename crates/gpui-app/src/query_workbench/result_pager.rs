//! Pages over the loaded rows, and the footer that moves between them.
//!
//! A page is as long as the row limit. Going past the last loaded row fetches
//! more from the server when the engine said there are more.

use std::ops::Range;

use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{
    assets::IconName as LucideIcon,
    component::{
        button::{Button, ButtonVariants},
        ActiveTheme as _, Disableable as _, Sizable as _,
    },
    div, AnyElement, App, Context, IntoElement as _, ParentElement as _, Styled as _,
};

use super::table_pages::grouped;
use super::QueryWorkbench;
use crate::app::tokens;

/// Page length when the tab runs without a row limit.
pub(super) const UNLIMITED_PAGE_SIZE: usize = 1_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct ResultPages {
    pub(super) page: usize,
    pub(super) page_size: usize,
}

impl ResultPages {
    pub(super) fn new(limit: Option<u64>) -> Self {
        let page_size = limit
            .and_then(|limit| usize::try_from(limit).ok())
            .filter(|limit| *limit > 0)
            .unwrap_or(UNLIMITED_PAGE_SIZE);
        Self { page: 0, page_size }
    }

    pub(super) fn count(self, rows: usize) -> usize {
        rows.div_ceil(self.page_size).max(1)
    }

    /// Positions of the current page inside `rows` rows.
    pub(super) fn range(self, rows: usize) -> Range<usize> {
        let page = self.page.min(self.count(rows) - 1);
        let start = page * self.page_size;
        start..(start + self.page_size).min(rows)
    }

    pub(super) fn go_to(&mut self, page: usize, rows: usize) {
        self.page = page.min(self.count(rows) - 1);
    }
}

/// `Showing 201–400 of 400+ rows`: the plus says the server has more.
pub(super) fn page_summary(pages: ResultPages, visible: usize, loaded: usize, has_more: bool) -> String {
    let more = if has_more { "+" } else { "" };
    if visible == 0 {
        return if loaded == 0 {
            "No rows".to_owned()
        } else {
            format!("No match in {loaded}{more} loaded rows")
        };
    }
    let range = pages.range(visible);
    let shown = format!("Showing {}–{} of", range.start + 1, range.end);
    if visible == loaded {
        format!("{shown} {loaded}{more} rows")
    } else {
        format!("{shown} {visible} matches in {loaded}{more} loaded rows")
    }
}

struct PagerState {
    pages: ResultPages,
    visible: usize,
    loaded: usize,
}

impl QueryWorkbench {
    fn pager_state(&self, cx: &App) -> Option<PagerState> {
        let table = self.active_tab().result_table.as_ref()?.read(cx);
        let delegate = table.delegate();
        Some(PagerState {
            pages: delegate.pages(),
            visible: delegate.filtered_rows_count()?,
            loaded: delegate.total_rows_count()?,
        })
    }

    fn show_result_page(&mut self, page: usize, cx: &mut Context<Self>) {
        let Some(table) = self.active_tab().result_table.clone() else {
            return;
        };
        table.update(cx, |table, cx| {
            table.delegate_mut().go_to_page(page);
            table.clear_selection(cx);
            table.scroll_to_row(0, cx);
            table.refresh(cx);
        });
        self.active_tab_mut().selected_cell = None;
        self.record_inspector_row = None;
        cx.notify();
    }

    fn show_next_page(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.pager_state(cx) else {
            return;
        };
        let next = state.pages.page + 1;
        if next < state.pages.count(state.visible) {
            self.show_result_page(next, cx);
        } else if self.can_fetch_more_rows() {
            self.fetch_next_page();
            cx.notify();
        }
    }

    fn show_last_page(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.pager_state(cx) else {
            return;
        };
        if self.can_fetch_more_rows() {
            self.request_fetch_all();
            cx.notify();
        } else {
            self.show_result_page(state.pages.count(state.visible) - 1, cx);
        }
    }

    pub(super) fn render_result_footer(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let state = self.pager_state(cx)?;
        let has_more = self.active_tab().selected_pinned_result.is_none()
            && self.active_tab().query_result_truncated
            && !self.active_tab().result_capped;
        let selected = self
            .active_tab()
            .result_table
            .as_ref()
            .map_or(0, |table| table.read(cx).delegate().selected_rows_count());
        Some(
            div()
                .flex()
                .items_center()
                .justify_between()
                .flex_shrink_0()
                .gap_2()
                .px_4()
                .py_1p5()
                .border_t_1()
                .border_color(cx.theme().border)
                .text_size(tokens::text_caption())
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .font_family(cx.theme().mono_font_family.clone())
                        .text_color(cx.theme().muted_foreground)
                        .child(page_summary(state.pages, state.visible, state.loaded, has_more))
                        .when(selected > 0, |summary| {
                            summary
                                .child(
                                    div()
                                        .text_color(cx.theme().blue)
                                        .child(format!("{} selected", grouped(selected as u64))),
                                )
                                .child(
                                    Button::new("result-clear-selection")
                                        .ghost()
                                        .xsmall()
                                        .icon(LucideIcon::X)
                                        .tooltip("Clear the row selection")
                                        .on_click(cx.listener(|this, _, _, cx| this.clear_result_row_selection(cx))),
                                )
                        }),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(self.render_selection_actions(cx))
                        .child(self.render_pager(&state, has_more, cx)),
                )
                .into_any_element(),
        )
    }

    fn render_pager(&self, state: &PagerState, has_more: bool, cx: &mut Context<Self>) -> gpui_kit::Div {
        let can_fetch = self.can_fetch_more_rows();
        let count = state.pages.count(state.visible);
        let page = state.pages.page.min(count - 1);
        let at_start = page == 0;
        let at_end = page + 1 >= count && !can_fetch;
        let nav = |id: &'static str, icon: LucideIcon, tooltip: &'static str, disabled: bool| {
            Button::new(id)
                .ghost()
                .small()
                .icon(icon)
                .tooltip(tooltip)
                .disabled(disabled)
        };
        div()
            .flex()
            .items_center()
            .flex_shrink_0()
            .rounded(tokens::radius_sm())
            .border_1()
            .border_color(cx.theme().border)
            .child(
                nav("result-page-first", LucideIcon::ChevronFirst, "First page", at_start)
                    .on_click(cx.listener(|this, _, _, cx| this.show_result_page(0, cx))),
            )
            .child(
                nav(
                    "result-page-previous",
                    LucideIcon::ChevronLeft,
                    "Previous page",
                    at_start,
                )
                .on_click(cx.listener(move |this, _, _, cx| this.show_result_page(page.saturating_sub(1), cx))),
            )
            .child(
                div()
                    .px_2()
                    .font_family(cx.theme().mono_font_family.clone())
                    .child(format!(
                        "Page {} of {count}{}",
                        page + 1,
                        if has_more { "+" } else { "" }
                    )),
            )
            .child(
                nav(
                    "result-page-next",
                    LucideIcon::ChevronRight,
                    if page + 1 >= count {
                        "Fetch the next page"
                    } else {
                        "Next page"
                    },
                    at_end,
                )
                .on_click(cx.listener(|this, _, _, cx| this.show_next_page(cx))),
            )
            .child(
                nav(
                    "result-page-last",
                    LucideIcon::ChevronLast,
                    if can_fetch { "Fetch all rows" } else { "Last page" },
                    at_end,
                )
                .on_click(cx.listener(|this, _, _, cx| this.show_last_page(cx))),
            )
    }
}

#[cfg(test)]
#[path = "tests/result_pager_tests.rs"]
mod tests;
