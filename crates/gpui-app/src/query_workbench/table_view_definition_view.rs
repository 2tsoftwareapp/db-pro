//! Render for `TablePreviewMode::Definition`.

use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    alert::Alert,
    button::{Button, ButtonVariants},
    checkbox::Checkbox,
    input::Editor,
    label::Label,
    ActiveTheme as _, Disableable as _, Sizable as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{div, AnyElement, Context, IntoElement, ParentElement as _, Styled as _};

use super::table_data_preview::TableDataPreview;
use super::QueryWorkbench;
use crate::app::tokens;

pub(super) fn render_view_definition_body(
    preview: &TableDataPreview,
    header: AnyElement,
    read_only: bool,
    cx: &mut Context<QueryWorkbench>,
) -> AnyElement {
    let Some(editor) = &preview.view_definition else {
        return div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h(tokens::flex_min_cross_axis())
            .gap_2()
            .child(header)
            .child(Label::new("Loading the view's definition…"))
            .into_any_element();
    };
    let dirty = editor.is_dirty(cx);
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h(tokens::flex_min_cross_axis())
        .gap_3()
        .p_3()
        .child(header)
        .child(render_actions_row(preview, dirty, cx))
        .child(
            div()
                .flex_1()
                .min_h(tokens::view_definition_editor_min_height())
                .rounded(tokens::radius_md())
                .border_1()
                .border_color(cx.theme().border)
                .overflow_hidden()
                .child(
                    Editor::new(&editor.editor)
                        .h_full()
                        .w_full()
                        .aria_label("View definition SQL"),
                ),
        )
        .child(render_generated_ddl_section(preview, read_only, cx))
        .into_any_element()
}

fn render_actions_row(preview: &TableDataPreview, dirty: bool, cx: &mut Context<QueryWorkbench>) -> AnyElement {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .child(render_actions_row_label(preview, dirty, cx))
        .child(render_actions_row_buttons(cx))
        .into_any_element()
}

fn render_actions_row_label(preview: &TableDataPreview, dirty: bool, cx: &mut Context<QueryWorkbench>) -> AnyElement {
    let kind_label = if preview.view_definition.as_ref().is_some_and(|e| e.materialized) {
        "Materialized view"
    } else {
        "View"
    };
    div()
        .flex()
        .items_center()
        .gap_2()
        .text_size(tokens::text_caption())
        .text_color(cx.theme().muted_foreground)
        .child(format!("{kind_label} · {}.{}", preview.schema, preview.table))
        .when(dirty, |row| {
            row.child(
                div()
                    .px_1p5()
                    .rounded(tokens::radius_sm())
                    .bg(cx.theme().warning.opacity(0.15))
                    .text_color(cx.theme().warning)
                    .child("Edited, not yet applied"),
            )
        })
        .into_any_element()
}

fn render_actions_row_buttons(cx: &mut Context<QueryWorkbench>) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap_1p5()
        .child(
            Button::new("view-definition-validate")
                .secondary()
                .small()
                .icon(LucideIcon::BadgeCheck)
                .label("Validate")
                .tooltip("Open this SQL in a new query tab and explain it, without running it")
                .on_click(cx.listener(|this, _, window, cx| {
                    this.validate_view_definition(window, cx);
                    cx.notify();
                })),
        )
        .child(
            Button::new("view-definition-preview")
                .secondary()
                .small()
                .icon(LucideIcon::Play)
                .label("Preview (50)")
                .tooltip("Run this SQL in a new query tab, limited to 50 rows")
                .on_click(cx.listener(|this, _, window, cx| {
                    this.preview_view_definition(window, cx);
                    cx.notify();
                })),
        )
        .child(
            Button::new("view-definition-plan")
                .primary()
                .small()
                .icon(LucideIcon::FileCode)
                .label("Preview Changes")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.plan_view_definition_change(cx);
                    cx.notify();
                })),
        )
        .into_any_element()
}

fn render_generated_ddl_section(
    preview: &TableDataPreview,
    read_only: bool,
    cx: &mut Context<QueryWorkbench>,
) -> AnyElement {
    let Some(editor) = &preview.view_definition else {
        return div().into_any_element();
    };
    let Some(plan) = &editor.plan else {
        return div().into_any_element();
    };
    match plan {
        Err(reason) => Alert::error("view-definition-plan-error", reason.clone())
            .title("Cannot redefine this object")
            .into_any_element(),
        Ok(sql) => render_generated_ddl_ready(editor, sql, read_only, cx),
    }
}

fn render_generated_ddl_ready(
    editor: &super::table_view_definition::ViewDefinitionEditor,
    sql: &str,
    read_only: bool,
    cx: &mut Context<QueryWorkbench>,
) -> AnyElement {
    let apply_sql = sql.to_owned();
    let stale = editor.is_plan_stale(cx);
    div()
        .flex()
        .flex_col()
        .gap_2()
        .p_3()
        .rounded(tokens::radius_md())
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().secondary)
        .child(
            div()
                .text_size(tokens::text_caption())
                .text_color(cx.theme().muted_foreground)
                .child("Generated DDL — not yet executed"),
        )
        .child(
            div()
                .p_2()
                .rounded(tokens::radius_sm())
                .bg(cx.theme().background)
                .font_family(cx.theme().mono_font_family.clone())
                .text_size(tokens::text_caption())
                .text_color(cx.theme().foreground)
                .child(sql.to_owned()),
        )
        .when(stale, |section| {
            section.child(
                div()
                    .text_size(tokens::text_caption())
                    .text_color(cx.theme().warning)
                    .child("SQL modified — click Preview Changes to refresh."),
            )
        })
        .when(editor.apply_request.is_none(), |section| {
            section.child(
                Checkbox::new("view-definition-confirm")
                    .label("I reviewed this exact statement.")
                    .checked(editor.confirmed)
                    .on_change(cx.listener(|this, checked: &bool, _, cx| {
                        this.set_view_definition_confirmed(*checked);
                        cx.notify();
                    })),
            )
        })
        .children(editor.apply_error.as_ref().map(|error| {
            Alert::error("view-definition-apply-error", error.clone())
                .title("Could not apply the definition")
                .into_any_element()
        }))
        .child(
            Button::new("view-definition-apply")
                .primary()
                .small()
                .label(if editor.apply_request.is_some() {
                    "Applying…"
                } else {
                    "Review & Apply"
                })
                .disabled(read_only || stale || !editor.confirmed || editor.apply_request.is_some())
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.apply_view_definition_change(cx);
                    cx.notify();
                }))
                .tooltip(if read_only {
                    "Read-only connection".to_owned()
                } else {
                    apply_sql
                }),
        )
        .into_any_element()
}
