use db_pro_core::domain::audit::{AuditPage, AuditSourceKind};
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    checkbox::Checkbox,
    input::Input,
    label::Label,
    ActiveTheme as _, Disableable as _,
};
use gpui_kit::{div, px, AnyElement, Context, IntoElement, ParentElement as _, Styled as _};

use super::ServerAdminPanel;

const AUDIT_PAGE_SIZE: usize = 20;

pub(super) fn render_audit(panel: &ServerAdminPanel, cx: &mut Context<ServerAdminPanel>) -> AnyElement {
    let mut section = section("Audit log (PostgreSQL)".to_owned());
    if !panel.supports_postgres() {
        return section
            .child(muted(
                format!(
                    "The server CSV audit log is unavailable for the {} provider.",
                    panel.connection.driver
                ),
                cx,
            ))
            .into_any_element();
    }
    section = section
        .child(muted(
            "Reads the configured PostgreSQL CSV audit log. Logging is not enabled by this panel.".to_owned(),
            cx,
        ))
        .child(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .child(
                            div()
                                .flex_1()
                                .child(Input::new(panel.audit_text_filter.as_ref().unwrap())),
                        )
                        .child(
                            div()
                                .w(px(150.))
                                .child(Input::new(panel.audit_database_filter.as_ref().unwrap())),
                        )
                        .child(
                            div()
                                .w(px(150.))
                                .child(Input::new(panel.audit_username_filter.as_ref().unwrap())),
                        )
                        .child(
                            div()
                                .w(px(130.))
                                .child(Input::new(panel.audit_severity_filter.as_ref().unwrap())),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            Button::new("server-admin-audit-load")
                                .secondary()
                                .label(if panel.audit_request.is_some() {
                                    "Loading audit log…"
                                } else {
                                    "Load audit log"
                                })
                                .disabled(panel.audit_request.is_some())
                                .on_click(cx.listener(|this, _, _, cx| this.refresh_audit(cx))),
                        )
                        .child(export_button(panel, cx))
                        .child(filter_status(panel, cx)),
                ),
        );
    if let Some(error) = &panel.audit_error {
        section = section.child(error_label(error, cx));
    }
    if panel.audit_request.is_some() {
        section = section.child(muted("Loading audit events…".to_owned(), cx));
    }
    let Some(page) = &panel.audit_page else {
        if panel.audit_request.is_none() {
            section = section.child(muted(
                "No audit page loaded. Use Load audit log to try again.".to_owned(),
                cx,
            ));
        }
        return section.into_any_element();
    };
    section.child(render_page(panel, page, cx)).into_any_element()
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
    let mut section = section(format!(
        "{} · scanned {} bytes{}",
        page.source.guidance,
        page.scanned_bytes,
        if page.truncated { " · source truncated" } else { "" },
    ));
    if let Some(path) = &page.source.path {
        section = section.child(muted(format!("Source: {path}"), cx));
    }
    if page.source.kind == AuditSourceKind::Unavailable {
        section = section.child(
            div()
                .text_color(cx.theme().warning)
                .child(Label::new(page.source.guidance.clone()).text_color(cx.theme().warning)),
        );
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
    section = section.child(
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .child(muted(
                format!(
                    "Showing {}–{} of {} loaded events · page {} of {}",
                    start + 1,
                    end,
                    page.events.len(),
                    page_index + 1,
                    page_count
                ),
                cx,
            ))
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(
                        Button::new("server-admin-audit-prev")
                            .secondary()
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
                            .label("Next")
                            .disabled(end >= page.events.len())
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.audit_page_index += 1;
                                cx.notify();
                            })),
                    ),
            ),
    );
    for event in &page.events[start..end] {
        let metadata = format!(
            "{} · {} · {} · {}",
            event.timestamp.as_deref().unwrap_or("—"),
            event.severity.as_deref().unwrap_or("—"),
            event.username.as_deref().unwrap_or("—"),
            event.database.as_deref().unwrap_or("—"),
        );
        let event_id = event.id.clone();
        let bookmark_event_id = event.id.clone();
        let selected = panel.audit_selected.contains(&event.id);
        let bookmarked = panel.audit_bookmarks.contains(&event.id);
        let mut row = div()
            .flex()
            .flex_col()
            .gap_1()
            .w_full()
            .p_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                Checkbox::new(format!("server-admin-audit-select-{}", event.id))
                    .label("Include in export")
                    .checked(selected)
                    .on_change(
                        cx.listener(move |this, _, _, cx| this.toggle_audit_event_selection(event_id.clone(), cx)),
                    ),
            )
            .child(Label::new(metadata).text_color(cx.theme().foreground))
            .child(Label::new(event.message.clone()).text_color(cx.theme().foreground))
            .child(
                Button::new(format!("server-admin-audit-bookmark-{}", event.id))
                    .ghost()
                    .label(if bookmarked { "Unbookmark" } else { "Bookmark" })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.toggle_audit_event_bookmark(bookmark_event_id.clone(), cx)
                    })),
            );
        if event.redacted {
            row = row.child(
                div()
                    .text_color(cx.theme().warning)
                    .child(Label::new("Sensitive content redacted").text_color(cx.theme().warning)),
            );
        }
        if let Some(query) = &event.query {
            row = row.child(div().truncate().child(muted(preview(query, 240), cx)));
        }
        if let Some(detail) = &event.detail {
            row = row.child(muted(preview(detail, 240), cx));
        }
        section = section.child(row);
    }
    section.into_any_element()
}

fn section(title: String) -> gpui_kit::Div {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .w_full()
        .child(div().text_size(px(14.)).child(Label::new(title)))
}

fn muted(text: String, cx: &Context<ServerAdminPanel>) -> AnyElement {
    div()
        .text_size(px(12.))
        .text_color(cx.theme().muted_foreground)
        .child(Label::new(text).text_color(cx.theme().muted_foreground))
        .into_any_element()
}

fn error_label(text: &str, cx: &Context<ServerAdminPanel>) -> AnyElement {
    div()
        .text_color(cx.theme().danger)
        .child(Label::new(text.to_owned()).text_color(cx.theme().danger))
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
