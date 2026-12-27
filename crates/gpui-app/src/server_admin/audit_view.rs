use crate::app::tokens;
use crate::ui::scoped;
use db_pro_core::domain::audit::{AuditEvent, AuditPage, AuditSourceKind};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    alert::Alert,
    button::{Button, ButtonVariants},
    checkbox::Checkbox,
    group_box::{GroupBox, GroupBoxVariants as _},
    input::Input,
    label::Label,
    spinner::Spinner,
    tag::Tag,
    ActiveTheme as _, Disableable as _, Sizable as _,
};
use gpui_kit::{div, px, AnyElement, Context, IntoElement, ParentElement as _, Styled as _};

use super::ServerAdminPanel;

const AUDIT_PAGE_SIZE: usize = 20;

pub(super) fn render_audit(panel: &ServerAdminPanel, cx: &mut Context<ServerAdminPanel>) -> AnyElement {
    let mut group = GroupBox::new()
        .outline()
        .title("Audit log (PostgreSQL)")
        .child(muted(
            "Reads the configured PostgreSQL CSV audit log. Logging is not enabled by this panel.".to_owned(),
            cx,
        ))
        .child(render_audit_filters(panel, cx));
    if let Some(error) = &panel.audit_error {
        group = group.child(Alert::error("server-admin-audit-error", error.clone()).small());
    }
    if panel.audit_request.is_some() {
        group = group.child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(Spinner::new().xsmall().color(cx.theme().primary))
                .child(muted("Loading audit events…".to_owned(), cx)),
        );
    }
    let Some(page) = &panel.audit_page else {
        if panel.audit_request.is_none() {
            group = group.child(muted(
                "No audit page loaded. Use Load audit log to fetch entries.".to_owned(),
                cx,
            ));
        }
        return group.into_any_element();
    };
    group.child(render_page(panel, page, cx)).into_any_element()
}

fn render_audit_filters(panel: &ServerAdminPanel, cx: &mut Context<ServerAdminPanel>) -> AnyElement {
    let mut inputs = div().flex().flex_wrap().gap_2();
    if let Some(input) = panel.audit_text_filter.as_ref() {
        inputs = inputs.child(div().flex_1().min_w(px(180.)).child(Input::new(input)));
    }
    if let Some(input) = panel.audit_database_filter.as_ref() {
        inputs = inputs.child(div().w(px(150.)).child(Input::new(input)));
    }
    if let Some(input) = panel.audit_username_filter.as_ref() {
        inputs = inputs.child(div().w(px(150.)).child(Input::new(input)));
    }
    if let Some(input) = panel.audit_severity_filter.as_ref() {
        inputs = inputs.child(div().w(px(130.)).child(Input::new(input)));
    }
    let actions = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap_2()
        .child(
            Button::new("server-admin-audit-load")
                .secondary()
                .icon(LucideIcon::RefreshCw)
                .label(if panel.audit_request.is_some() {
                    "Loading audit log…"
                } else {
                    "Load audit log"
                })
                .disabled(panel.audit_request.is_some())
                .on_click(cx.listener(|this, _, _, cx| this.refresh_audit(cx))),
        )
        .child(export_button(panel, cx))
        .child(filter_status(panel, cx));
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(inputs)
        .child(actions)
        .into_any_element()
}

fn export_button(panel: &ServerAdminPanel, cx: &mut Context<ServerAdminPanel>) -> AnyElement {
    let exportable_count = panel.audit_exportable_count();
    Button::new("server-admin-audit-export")
        .primary()
        .label(if panel.audit_export_pending {
            "Choosing export file…".to_owned()
        } else {
            format!("Export selected/bookmarked ({exportable_count})")
        })
        .disabled(exportable_count == 0 || panel.audit_export_pending)
        .on_click(cx.listener(|this, _, _, cx| this.export_selected_audit_events(cx)))
        .into_any_element()
}

fn filter_status(panel: &ServerAdminPanel, cx: &Context<ServerAdminPanel>) -> AnyElement {
    let current = panel.audit_filter(cx);
    let changed = panel
        .audit_applied_filter
        .as_ref()
        .is_some_and(|applied| applied != &current);
    if changed {
        muted("Filters changed. Load the audit log to apply them.".to_owned(), cx)
    } else {
        div().into_any_element()
    }
}

fn render_page(panel: &ServerAdminPanel, page: &AuditPage, cx: &mut Context<ServerAdminPanel>) -> AnyElement {
    let mut section = div()
        .flex()
        .flex_col()
        .gap_2()
        .pt_2()
        .border_t_1()
        .border_color(cx.theme().table_row_border)
        .child(muted(
            format!(
                "{} · scanned {} bytes{}",
                page.source.guidance,
                page.scanned_bytes,
                if page.truncated { " · source truncated" } else { "" },
            ),
            cx,
        ));
    if let Some(path) = &page.source.path {
        section = section.child(muted(format!("Source: {path}"), cx));
    }
    if page.source.kind == AuditSourceKind::Unavailable {
        section = section.child(Alert::warning("server-admin-audit-unavailable", page.source.guidance.clone()).small());
    }
    if page.events.is_empty() {
        return section
            .child(muted("No audit events match the loaded filters.".to_owned(), cx))
            .into_any_element();
    }
    let page_count = page.events.len().div_ceil(AUDIT_PAGE_SIZE);
    let page_index = panel.audit_page_index.min(page_count.saturating_sub(1));
    let start = page_index * AUDIT_PAGE_SIZE;
    let end = (start + AUDIT_PAGE_SIZE).min(page.events.len());
    section = section.child(render_pagination_bar(
        page.events.len(),
        page_index,
        page_count,
        start,
        end,
        cx,
    ));
    for (index, event) in page.events[start..end].iter().enumerate() {
        section = section.child(scoped(("audit-row", index), render_audit_row(panel, event, cx)));
    }
    section.into_any_element()
}

fn render_pagination_bar(
    total: usize,
    page_index: usize,
    page_count: usize,
    start: usize,
    end: usize,
    cx: &mut Context<ServerAdminPanel>,
) -> AnyElement {
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap_2()
        .child(muted(
            format!(
                "Showing {}–{} of {total} loaded events · page {} of {page_count}",
                start + 1,
                end,
                page_index + 1,
            ),
            cx,
        ))
        .child(
            div()
                .flex()
                .gap_1p5()
                .child(
                    Button::new("server-admin-audit-prev")
                        .secondary()
                        .small()
                        .label("Previous")
                        .disabled(page_index == 0)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.audit_page_index = this.audit_page_index.saturating_sub(1);
                            cx.notify();
                        })),
                )
                .child(
                    Button::new("server-admin-audit-next")
                        .secondary()
                        .small()
                        .label("Next")
                        .disabled(end >= total)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.audit_page_index += 1;
                            cx.notify();
                        })),
                ),
        )
        .into_any_element()
}

fn render_audit_row(panel: &ServerAdminPanel, event: &AuditEvent, cx: &mut Context<ServerAdminPanel>) -> AnyElement {
    let mut row = div()
        .flex()
        .flex_col()
        .gap_1()
        .w_full()
        .py_2()
        .border_b_1()
        .border_color(cx.theme().table_row_border)
        .child(render_audit_row_header(panel, event, cx))
        .child(Label::new(event.message.clone()).text_color(cx.theme().foreground));
    if event.redacted {
        row = row.child(Tag::warning().outline().xsmall().child("Sensitive content redacted"));
    }
    if let Some(query) = &event.query {
        row = row.child(
            div()
                .truncate()
                .font_family("monospace")
                .child(muted(preview(query, 240), cx)),
        );
    }
    if let Some(detail) = &event.detail {
        row = row.child(muted(preview(detail, 240), cx));
    }
    row.into_any_element()
}

fn render_audit_row_header(
    panel: &ServerAdminPanel,
    event: &AuditEvent,
    cx: &mut Context<ServerAdminPanel>,
) -> AnyElement {
    let event_id = event.id.clone();
    let bookmark_id = event.id.clone();
    let selected = panel.audit_selected.contains(&event.id);
    let bookmarked = panel.audit_bookmarks.contains(&event.id);
    let severity = event.severity.as_deref().unwrap_or("—");
    let meta = format!(
        "{} · {} · {}",
        event.timestamp.as_deref().unwrap_or("—"),
        event.username.as_deref().unwrap_or("—"),
        event.database.as_deref().unwrap_or("—"),
    );
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap_2()
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(
                    Checkbox::new(format!("server-admin-audit-select-{}", event.id))
                        .label("Export")
                        .checked(selected)
                        .on_change(
                            cx.listener(move |this, _, _, cx| this.toggle_audit_event_selection(event_id.clone(), cx)),
                        ),
                )
                .child(Tag::secondary().outline().xsmall().child(severity.to_owned()))
                .child(muted(meta, cx)),
        )
        .child(
            Button::new(format!("server-admin-audit-bookmark-{}", event.id))
                .ghost()
                .small()
                .label(if bookmarked { "Bookmarked" } else { "Bookmark" })
                .on_click(cx.listener(move |this, _, _, cx| this.toggle_audit_event_bookmark(bookmark_id.clone(), cx))),
        )
        .into_any_element()
}

#[track_caller]
fn muted(text: String, cx: &Context<ServerAdminPanel>) -> AnyElement {
    div()
        .text_size(tokens::text_caption())
        .text_color(cx.theme().muted_foreground)
        .child(Label::new(text).text_color(cx.theme().muted_foreground))
        .into_any_element()
}

fn preview(text: &str, limit: usize) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut chars = text.chars();
    let prefix = chars.by_ref().take(limit).collect::<String>();
    if chars.next().is_some() {
        format!("{prefix}…")
    } else {
        prefix
    }
}
