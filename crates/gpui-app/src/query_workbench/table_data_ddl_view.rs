//! Read-only syntax-highlighted DDL view for `TablePreviewMode::Ddl`.

use db_pro_core::domain::sql_syntax::{tokenize_sql, SqlSyntaxDialect, SqlTokenKind};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    alert::Alert,
    button::{Button, ButtonVariants},
    label::Label,
    scroll::ScrollableElement as _,
    spinner::Spinner,
    ActiveTheme as _, Sizable as _,
};
use gpui_kit::{
    div, px, AnyElement, ClipboardItem, Context, HighlightStyle, IntoElement, ParentElement as _, Styled as _,
    StyledText,
};

use super::table_data_preview::TableDataPreview;
use super::QueryWorkbench;
use crate::app::{notifications::FeedbackLevel, tokens};

pub(super) fn render_table_ddl_body(
    preview: &TableDataPreview,
    driver: &str,
    header: AnyElement,
    cx: &mut Context<QueryWorkbench>,
) -> AnyElement {
    let ddl_body = if let Some(error) = &preview.ddl_error {
        render_ddl_error(error, cx)
    } else if preview.ddl_request.is_some() {
        centered_loading_ddl(cx)
    } else if let Some(sql) = &preview.ddl_sql {
        render_ddl_sql_content(sql, driver, cx)
    } else {
        centered_ddl_message("DDL is not loaded yet.", cx)
    };
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h(px(0.))
        .gap_2()
        .child(header)
        .child(ddl_body)
        .into_any_element()
}

fn render_ddl_sql_content(sql: &str, driver: &str, cx: &mut Context<QueryWorkbench>) -> AnyElement {
    let runs = sql_highlights(sql, driver, cx);
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h(px(0.))
        .gap_2()
        .child(render_ddl_actions(sql, cx))
        .child(
            div()
                .flex_1()
                .min_h(px(0.))
                .overflow_y_scrollbar()
                .mx_2()
                .mb_2()
                .p_3()
                .rounded(tokens::radius_md())
                .border_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().secondary)
                .font_family(cx.theme().mono_font_family.clone())
                .text_size(tokens::text_caption())
                .text_color(cx.theme().foreground)
                .child(StyledText::new(sql.to_owned()).with_highlights(runs)),
        )
        .into_any_element()
}

fn render_ddl_actions(sql: &str, cx: &mut Context<QueryWorkbench>) -> AnyElement {
    let copy_sql = sql.to_owned();
    let console_sql = sql.to_owned();
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .px_2()
        .child(
            div()
                .text_size(tokens::text_caption())
                .text_color(cx.theme().muted_foreground)
                .child("Read-only table DDL"),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap_1p5()
                .child(
                    Button::new("table-ddl-copy")
                        .secondary()
                        .small()
                        .icon(LucideIcon::Copy)
                        .label("Copy DDL")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(copy_sql.clone()));
                            this.push_toast(FeedbackLevel::Info, "Copied", "Copied table DDL to clipboard.");
                            cx.notify();
                        })),
                )
                .child(
                    Button::new("table-ddl-open-console")
                        .primary()
                        .small()
                        .icon(LucideIcon::Code)
                        .label("Open in Query Console")
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.open_sql(&console_sql, window, cx);
                        })),
                ),
        )
        .into_any_element()
}

fn centered_loading_ddl(cx: &Context<QueryWorkbench>) -> AnyElement {
    div()
        .flex()
        .flex_1()
        .min_h(px(0.))
        .items_center()
        .justify_center()
        .gap_2()
        .child(Spinner::new().color(cx.theme().muted_foreground))
        .child(Label::new("Loading table DDL…"))
        .into_any_element()
}

fn centered_ddl_message(message: &str, cx: &Context<QueryWorkbench>) -> AnyElement {
    div()
        .flex()
        .flex_1()
        .min_h(px(0.))
        .items_center()
        .justify_center()
        .text_color(cx.theme().muted_foreground)
        .child(Label::new(message.to_owned()).text_color(cx.theme().muted_foreground))
        .into_any_element()
}

fn render_ddl_error(error: &str, cx: &mut Context<QueryWorkbench>) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h(px(0.))
        .items_center()
        .justify_center()
        .gap_2()
        .child(
            Alert::error("table-ddl-error", error.to_owned())
                .title("Could not load table DDL")
                .max_w(px(560.)),
        )
        .child(
            Button::new("table-ddl-retry")
                .secondary()
                .small()
                .icon(LucideIcon::RefreshCw)
                .label("Retry")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.load_active_table_preview_ddl();
                    cx.notify();
                })),
        )
        .into_any_element()
}

pub(super) fn sql_highlights(
    sql: &str,
    driver: &str,
    cx: &gpui_kit::App,
) -> Vec<(std::ops::Range<usize>, HighlightStyle)> {
    let dialect = SqlSyntaxDialect::from_driver_name(driver);
    let theme = cx.theme();
    tokenize_sql(sql, dialect)
        .into_iter()
        .filter_map(|token| {
            let color = match token.kind {
                SqlTokenKind::Keyword => Some(theme.blue),
                SqlTokenKind::Function => Some(theme.cyan),
                SqlTokenKind::Type => Some(theme.magenta),
                SqlTokenKind::String | SqlTokenKind::DollarQuote => Some(theme.green),
                SqlTokenKind::Number => Some(theme.yellow),
                SqlTokenKind::Comment => Some(theme.muted_foreground),
                _ => None,
            }?;
            Some((
                token.range.0..token.range.1,
                HighlightStyle {
                    color: Some(color),
                    ..Default::default()
                },
            ))
        })
        .collect()
}
