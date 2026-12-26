//! The Object Summary panel beside the DDL.

use db_pro_core::domain::schema::DdlSource;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    scroll::ScrollableElement as _,
    ActiveTheme as _, Icon, Sizable as _, StyledExt as _,
};
use gpui_kit::{div, AnyElement, Context, Hsla, IntoElement as _, ParentElement as _, Styled as _};

use super::table_data_ddl_view::provenance_text;
use super::table_data_preview::TableDataPreview;
use super::table_ddl_summary::{object_summary, ObjectSummary, Relation};
use super::QueryWorkbench;
use crate::app::{theme::surface_lowest, tokens};

impl QueryWorkbench {
    pub(super) fn render_ddl_summary(&self, preview: &TableDataPreview, cx: &mut Context<Self>) -> AnyElement {
        div()
            .w(tokens::ddl_summary_width())
            .flex_none()
            .flex()
            .flex_col()
            .min_h_0()
            .border_l_1()
            .border_color(cx.theme().border)
            .child(render_summary_title(cx))
            .child(
                div().flex_1().min_h_0().child(
                    div().size_full().overflow_y_scrollbar().p_3().child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_3()
                            .children(
                                preview
                                    .ddl
                                    .loaded
                                    .as_ref()
                                    .map(|ddl| self.render_provenance_card(ddl.source, cx)),
                            )
                            .child(self.render_ddl_relationships(preview, cx)),
                    ),
                ),
            )
            .into_any_element()
    }

    fn render_provenance_card(&self, source: DdlSource, cx: &Context<Self>) -> AnyElement {
        let blue = cx.theme().blue;
        div()
            .flex()
            .flex_col()
            .gap_1()
            .p_2p5()
            .rounded(tokens::radius_md())
            .border_1()
            .border_color(blue.opacity(0.5))
            .bg(blue.opacity(0.1))
            .child(card_heading("PROVENANCE", "Read-only", (blue, blue), cx))
            .child(mono_line(self.connection.driver.clone(), cx.theme().foreground, cx))
            .child(
                div()
                    .text_size(tokens::text_caption())
                    .text_color(cx.theme().muted_foreground)
                    .child(provenance_text(source, &self.connection.driver)),
            )
            .into_any_element()
    }

    fn render_ddl_relationships(&self, preview: &TableDataPreview, cx: &mut Context<Self>) -> AnyElement {
        let schema = &self.active_tab().query_schema;
        let Some(loaded) = &schema.summary else {
            let message = if schema.request_id.is_some() {
                "Loading keys and relationships…"
            } else {
                "The schema is not loaded, so keys and relationships are unknown."
            };
            return hint(message, cx);
        };
        let object = (preview.schema.as_str(), preview.table.as_str());
        match object_summary(loaded, &self.connection.driver, object) {
            None => hint("This object is not in the loaded schema. Reload to read it again.", cx),
            Some(summary) if !summary.is_table => hint("Views have no keys of their own.", cx),
            Some(summary) => render_table_relationships(&summary, cx),
        }
    }
}

fn render_summary_title(cx: &mut Context<QueryWorkbench>) -> AnyElement {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap_1p5()
        .px_3()
        .py_1p5()
        .border_b_1()
        .border_color(cx.theme().border)
        .child(Icon::new(LucideIcon::FileText).xsmall().text_color(cx.theme().blue))
        .child(
            div()
                .flex_1()
                .text_size(tokens::text_ui())
                .font_semibold()
                .child("Object Summary"),
        )
        .child(
            Button::new("table-ddl-summary-collapse")
                .outline()
                .xsmall()
                .icon(LucideIcon::ChevronRight)
                .accessibility_label("Collapse object summary")
                .tooltip("Collapse object summary")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.ddl_summary_hidden = true;
                    cx.notify();
                })),
        )
        .into_any_element()
}

fn render_table_relationships(summary: &ObjectSummary, cx: &mut Context<QueryWorkbench>) -> AnyElement {
    let theme = cx.theme();
    let (muted, blue, amber, text) = (theme.muted_foreground, theme.blue, theme.warning, theme.foreground);
    let key = summary.primary_key.as_ref().map(|key| {
        card(cx)
            .child(card_heading("Primary Key", "PK", (muted, amber), cx))
            .child(mono_line(key.clone(), text, cx))
    });
    let foreign_keys: Vec<_> = summary
        .foreign_keys
        .iter()
        .enumerate()
        .map(|(index, relation)| {
            let tag = format!("FK · {}", relation.cardinality);
            render_relation(("ddl-foreign-key", index), ("Foreign Key", &tag, blue), relation, cx)
        })
        .collect();
    let references: Vec<_> = summary
        .referenced_by
        .iter()
        .enumerate()
        .map(|(index, relation)| {
            let label = ("Referenced By", relation.cardinality, muted);
            render_relation(("ddl-referenced-by", index), label, relation, cx)
        })
        .collect();
    let is_bare = key.is_none() && foreign_keys.is_empty() && references.is_empty();
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(
            div()
                .text_size(tokens::text_caption())
                .text_color(muted)
                .child("KEYS & RELATIONSHIPS"),
        )
        .children(is_bare.then(|| hint("No primary key, and no foreign keys in either direction.", cx)))
        .children(key)
        .children(foreign_keys)
        .children(references)
        .child(div().pt_1().border_b_1().border_color(cx.theme().border))
        .child(
            Button::new("table-ddl-open-er")
                .outline()
                .small()
                .w_full()
                .icon(LucideIcon::Workflow)
                .label("Open in Schema ER")
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some((schema, table)) = this.active_table_key() {
                        this.open_schema_diagram(schema, table);
                    }
                    cx.notify();
                })),
        )
        .into_any_element()
}

fn render_relation(
    id: (&'static str, usize),
    (title, tag, tag_color): (&'static str, &str, Hsla),
    relation: &Relation,
    cx: &mut Context<QueryWorkbench>,
) -> AnyElement {
    let muted = cx.theme().muted_foreground;
    let (schema, table) = relation.table.clone();
    let open_label = format!("Open DDL of {schema}.{table}");
    card(cx)
        .child(card_heading(title, tag, (muted, tag_color), cx))
        .child(
            div()
                .flex()
                .items_start()
                .gap_1()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(mono_line(relation.mapping.clone(), cx.theme().foreground, cx)),
                )
                .child(
                    Button::new(id)
                        .ghost()
                        .xsmall()
                        .icon(LucideIcon::ArrowUpRight)
                        .accessibility_label(open_label.clone())
                        .tooltip(open_label)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.open_table_ddl_preview(&schema, &table, window, cx);
                        })),
                ),
        )
        .children(relation.name.clone().map(|name| mono_line(name, muted, cx)))
        .into_any_element()
}

fn card(cx: &Context<QueryWorkbench>) -> gpui_kit::Div {
    div()
        .flex()
        .flex_col()
        .gap_1()
        .p_2p5()
        .rounded(tokens::radius_md())
        .border_1()
        .border_color(cx.theme().border)
        .bg(surface_lowest(cx.theme()))
}

fn card_heading(
    title: &'static str,
    tag: &str,
    (title_color, tag_color): (Hsla, Hsla),
    cx: &Context<QueryWorkbench>,
) -> AnyElement {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .child(
            div()
                .text_size(tokens::text_caption())
                .text_color(title_color)
                .child(title),
        )
        .child(mono_line(tag.to_owned(), tag_color, cx))
        .into_any_element()
}

fn mono_line(text: String, color: Hsla, cx: &Context<QueryWorkbench>) -> AnyElement {
    div()
        .min_w_0()
        .font_family(cx.theme().mono_font_family.clone())
        .text_size(tokens::text_caption())
        .text_color(color)
        .child(text)
        .into_any_element()
}

fn hint(message: &'static str, cx: &Context<QueryWorkbench>) -> AnyElement {
    div()
        .text_size(tokens::text_caption())
        .text_color(cx.theme().muted_foreground)
        .child(message)
        .into_any_element()
}
