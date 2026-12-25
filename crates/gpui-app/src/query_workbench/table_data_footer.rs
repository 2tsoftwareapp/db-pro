//! Row count, quick search, pager and page size below the grid.

use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    input::Input,
    menu::{DropdownMenu as _, PopupMenu, PopupMenuItem},
    ActiveTheme as _, Disableable as _, Icon, Sizable as _,
};
use gpui_kit::{div, AnyElement, Context, IntoElement as _, ParentElement as _, Styled as _};

use super::table_data_preview::TableDataPreview;
use super::table_pages::{grouped, rows_summary, PageMove, PAGE_SIZES};
use super::QueryWorkbench;
use crate::app::tokens;

impl QueryWorkbench {
    fn move_table_page(&mut self, page_move: PageMove, cx: &mut Context<Self>) {
        let Some(preview) = &mut self.table_preview else {
            return;
        };
        if preview.edit.is_pending() || preview.edit.has_open_draft() {
            return;
        }
        if let Some(offset) = preview.pages().target(page_move) {
            preview.offset = offset;
            self.load_table_preview_page();
        }
        cx.notify();
    }

    fn set_table_page_size(&mut self, page_size: u64, cx: &mut Context<Self>) {
        let Some(preview) = &mut self.table_preview else {
            return;
        };
        if preview.edit.is_pending() || preview.edit.has_open_draft() || preview.page_size == page_size {
            return;
        }
        preview.offset = preview.pages().resized(page_size);
        preview.page_size = page_size;
        self.load_table_preview_page();
        cx.notify();
    }

    pub(super) fn render_table_footer(&self, preview: &TableDataPreview, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_wrap()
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
                    .gap_3()
                    .child(
                        div()
                            .font_family(cx.theme().mono_font_family.clone())
                            .text_color(cx.theme().muted_foreground)
                            .child(rows_label(preview, cx)),
                    )
                    .child(
                        div().w(tokens::grid_search_width()).child(
                            Input::new(&preview.quick_filter)
                                .small()
                                .cleanable(true)
                                .prefix(Icon::new(LucideIcon::Search).xsmall()),
                        ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(render_pager(preview, cx))
                    .child(render_page_size(preview, cx)),
            )
            .into_any_element()
    }
}

fn rows_label(preview: &TableDataPreview, cx: &Context<QueryWorkbench>) -> String {
    if preview.request_id.is_some() {
        return "Loading rows…".to_owned();
    }
    if preview.error.is_some() {
        return "Load failed".to_owned();
    }
    let (matching, loaded) = preview.table_state.as_ref().map_or((0, 0), |table| {
        let rows = table.read(cx).delegate();
        (rows.visible_rows_count(), rows.total_rows_count())
    });
    rows_summary(preview.pages(), loaded, matching)
}

fn is_busy(preview: &TableDataPreview) -> bool {
    preview.request_id.is_some() || preview.edit.is_pending() || preview.edit.has_open_draft()
}

fn render_pager(preview: &TableDataPreview, cx: &mut Context<QueryWorkbench>) -> gpui_kit::Div {
    let pages = preview.pages();
    let busy = is_busy(preview);
    let nav = |id: &'static str, icon: LucideIcon, tooltip: &'static str, page_move: PageMove| {
        Button::new(id)
            .ghost()
            .small()
            .icon(icon)
            .tooltip(tooltip)
            .disabled(busy || pages.target(page_move).is_none())
            .on_click(cx.listener(move |this, _, _, cx| this.move_table_page(page_move, cx)))
    };
    let first = nav(
        "first-table-page",
        LucideIcon::ChevronFirst,
        "First page",
        PageMove::First,
    );
    let previous = nav(
        "previous-table-page",
        LucideIcon::ChevronLeft,
        "Previous page",
        PageMove::Previous,
    );
    let next = nav("next-table-page", LucideIcon::ChevronRight, "Next page", PageMove::Next);
    let last = nav("last-table-page", LucideIcon::ChevronLast, "Last page", PageMove::Last);
    div()
        .flex()
        .items_center()
        .flex_shrink_0()
        .rounded(tokens::radius_sm())
        .border_1()
        .border_color(cx.theme().border)
        .child(first)
        .child(previous)
        .child(
            div()
                .px_2()
                .font_family(cx.theme().mono_font_family.clone())
                .child(format!(
                    "Page {} of {}",
                    grouped(pages.page() + 1),
                    grouped(pages.count())
                )),
        )
        .child(next)
        .child(last)
}

fn render_page_size(preview: &TableDataPreview, cx: &mut Context<QueryWorkbench>) -> AnyElement {
    let current = preview.page_size;
    let workbench = cx.weak_entity();
    Button::new("table-page-size")
        .outline()
        .small()
        .label(format!("Limit: {current}"))
        .dropdown_caret(true)
        .tooltip("Rows on one page")
        .disabled(is_busy(preview))
        .dropdown_menu(move |menu: PopupMenu, _, _| {
            PAGE_SIZES.iter().fold(menu, |menu, &size| {
                let workbench = workbench.clone();
                menu.item(
                    PopupMenuItem::new(size.to_string())
                        .checked(size == current)
                        .on_click(move |_, _, cx| {
                            let _ = workbench.update(cx, |this, cx| this.set_table_page_size(size, cx));
                        }),
                )
            })
        })
        .into_any_element()
}
