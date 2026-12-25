//! Read-only DDL of the open table or view, for `TablePreviewMode::Ddl`.

use db_pro_core::domain::schema::{DdlSource, RelationDdl};
use db_pro_core::domain::sql_syntax::{tokenize_sql, SqlSyntaxDialect, SqlTokenKind};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    alert::Alert,
    button::{Button, ButtonVariants},
    input::Editor,
    label::Label,
    spinner::Spinner,
    tag::Tag,
    ActiveTheme as _, Disableable as _, Icon, Selectable as _, Sizable as _,
};
use gpui_kit::{
    div, px, AnyElement, ClipboardItem, Context, HighlightStyle, IntoElement, ParentElement as _, Styled as _,
};

use super::tab_state::configured_editor_font_size;
use super::table_data_preview::{TableDataPreview, TablePreviewMode};
use super::table_ddl::ddl_document;
use super::QueryWorkbench;
use crate::app::{notifications::FeedbackLevel, theme::surface_lowest, tokens};

impl QueryWorkbench {
    pub(super) fn render_table_ddl(
        &self,
        preview: &TableDataPreview,
        header: AnyElement,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let main = if let Some(error) = &preview.ddl.error {
            render_ddl_error(error, cx)
        } else if let Some(ddl) = &preview.ddl.loaded {
            self.render_ddl_document(preview, ddl, cx)
        } else {
            render_ddl_loading(cx)
        };
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(header)
            .child(self.render_ddl_toolbar(preview, cx))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .child(div().flex().flex_col().flex_1().min_w_0().min_h_0().child(main))
                    .children((!self.ddl_summary_hidden).then(|| self.render_ddl_summary(preview, cx))),
            )
            .into_any_element()
    }

    fn render_ddl_toolbar(&self, preview: &TableDataPreview, cx: &mut Context<Self>) -> AnyElement {
        let loaded = preview.ddl.loaded.as_ref();
        div()
            .flex()
            .flex_none()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_2()
            .px_4()
            .py_1p5()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(
                        Button::new("table-ddl-back")
                            .outline()
                            .small()
                            .icon(LucideIcon::ArrowLeft)
                            .label(format!("Back to {}.{}", preview.schema, preview.table))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.set_table_preview_mode(TablePreviewMode::Data);
                                cx.notify();
                            })),
                    )
                    .children(loaded.map(|ddl| {
                        Tag::info()
                            .outline()
                            .child(format!("Read-only · {}", source_label(ddl.source)))
                    })),
            )
            .child(self.render_ddl_actions(loaded, cx))
            .into_any_element()
    }

    fn render_ddl_actions(&self, ddl: Option<&RelationDdl>, cx: &mut Context<Self>) -> AnyElement {
        let document = ddl.map(|ddl| ddl_document(ddl, &self.connection.driver));
        let (copied, opened) = (document.clone(), document.clone());
        let refreshing = self.is_refreshing_ddl();
        div()
            .flex()
            .items_center()
            .gap_1p5()
            .child(
                Button::new("table-ddl-reload")
                    .ghost()
                    .small()
                    .icon(LucideIcon::RefreshCw)
                    .accessibility_label("Reload from the database")
                    .tooltip("Read the schema from the database again")
                    .loading(refreshing)
                    .disabled(refreshing)
                    .on_click(cx.listener(|this, _, _, cx| this.reload_sidebar_schema(cx))),
            )
            .child(
                Button::new("table-ddl-open-console")
                    .outline()
                    .small()
                    .icon(LucideIcon::Code)
                    .label("Open in Query")
                    .tooltip("Put this SQL in a new query tab without running it")
                    .disabled(opened.is_none())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if let Some(sql) = &opened {
                            this.open_sql(sql, window, cx);
                        }
                    })),
            )
            .child(
                Button::new("table-ddl-copy")
                    .primary()
                    .small()
                    .icon(LucideIcon::Copy)
                    .label("Copy SQL")
                    .disabled(copied.is_none())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(sql) = &copied {
                            cx.write_to_clipboard(ClipboardItem::new_string(sql.clone()));
                            this.push_toast(FeedbackLevel::Info, "Copied", "Copied the DDL to the clipboard.");
                            cx.notify();
                        }
                    })),
            )
            .child(
                Button::new("table-ddl-summary-toggle")
                    .outline()
                    .small()
                    .icon(LucideIcon::PanelRight)
                    .selected(!self.ddl_summary_hidden)
                    .accessibility_label("Toggle object summary")
                    .tooltip("Toggle object summary")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.ddl_summary_hidden = !this.ddl_summary_hidden;
                        cx.notify();
                    })),
            )
            .into_any_element()
    }

    fn render_ddl_document(&self, preview: &TableDataPreview, ddl: &RelationDdl, cx: &mut Context<Self>) -> AnyElement {
        let refresh_error = self.active_tab().query_schema.error.clone().map(|error| {
            div().flex_none().px_4().pt_3().child(
                Alert::error("table-ddl-refresh-error", error)
                    .title("Could not reload the schema. This is the DDL from before."),
            )
        });
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(render_provenance_notice(ddl.source, &self.connection.driver, cx))
            .children(refresh_error)
            .child(render_ddl_card(preview, cx))
            .into_any_element()
    }
}

fn source_label(source: DdlSource) -> &'static str {
    match source {
        DdlSource::Stored => "Stored DDL",
        DdlSource::Reconstructed => "Reconstructed DDL",
    }
}

pub(super) fn provenance_text(source: DdlSource, driver: &str) -> String {
    match source {
        DdlSource::Stored => format!("The statements {driver} stores for this object. They do not include its data."),
        DdlSource::Reconstructed => {
            format!("Reconstructed from {driver} metadata. Not the original source or a backup.")
        }
    }
}

fn render_provenance_notice(source: DdlSource, driver: &str, cx: &Context<QueryWorkbench>) -> AnyElement {
    div()
        .flex()
        .flex_none()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap_2()
        .px_4()
        .py_2()
        .border_b_1()
        .border_color(cx.theme().border)
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .min_w_0()
                .child(Icon::new(LucideIcon::Info).small().text_color(cx.theme().blue))
                .child(
                    div()
                        .min_w_0()
                        .text_size(tokens::text_ui())
                        .child(provenance_text(source, driver)),
                ),
        )
        .child(
            div()
                .font_family(cx.theme().mono_font_family.clone())
                .text_size(tokens::text_caption())
                .text_color(cx.theme().muted_foreground)
                .child("Viewing or copying does not execute SQL"),
        )
        .into_any_element()
}

fn render_ddl_card(preview: &TableDataPreview, cx: &Context<QueryWorkbench>) -> AnyElement {
    let caption = |text: String, color| {
        div()
            .min_w_0()
            .truncate()
            .font_family(cx.theme().mono_font_family.clone())
            .text_size(tokens::text_caption())
            .text_color(color)
            .child(text)
    };
    let editor = preview.ddl.viewer().map(|viewer| {
        Editor::new(viewer)
            .readonly(true)
            .appearance(false)
            .h_full()
            .w_full()
            .text_size(px(configured_editor_font_size(cx)))
            .aria_label("Table DDL")
    });
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .m_4()
        .rounded(tokens::radius_md())
        .border_1()
        .border_color(cx.theme().border)
        .bg(surface_lowest(cx.theme()))
        .overflow_hidden()
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_between()
                .gap_2()
                .px_3()
                .py_1p5()
                .border_b_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().secondary)
                .child(caption(
                    format!("{}.{}.sql", preview.schema, preview.table),
                    cx.theme().foreground,
                ))
                .child(caption("Read-only · UTF-8".to_owned(), cx.theme().muted_foreground).flex_none()),
        )
        .child(div().flex_1().min_h_0().p_2().children(editor))
        .into_any_element()
}

fn render_ddl_loading(cx: &Context<QueryWorkbench>) -> AnyElement {
    div()
        .flex()
        .flex_1()
        .items_center()
        .justify_center()
        .gap_2()
        .child(Spinner::new().color(cx.theme().muted_foreground))
        .child(Label::new("Loading DDL…"))
        .into_any_element()
}

fn render_ddl_error(error: &str, cx: &mut Context<QueryWorkbench>) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .flex_1()
        .items_center()
        .justify_center()
        .gap_2()
        .p_4()
        .child(Alert::error("table-ddl-error", error.to_owned()).title("Could not load the DDL"))
        .child(
            Button::new("table-ddl-retry")
                .secondary()
                .small()
                .icon(LucideIcon::RefreshCw)
                .label("Retry")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.load_table_ddl();
                    this.reload_sidebar_schema(cx);
                })),
        )
        .into_any_element()
}

/// Highlights for a read-only SQL preview outside the DDL Viewer's own editor, such as the
/// generated-SQL review before a staged edit is submitted.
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
