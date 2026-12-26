//! Render for `TablePreviewMode::Refresh` (materialized views only).

use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    alert::Alert,
    button::{Button, ButtonVariants},
    label::Label,
    radio::{Radio, RadioGroup},
    spinner::Spinner,
    ActiveTheme as _, Disableable as _, Sizable as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{div, AnyElement, Context, IntoElement, ParentElement as _, Styled as _};

use super::table_data_preview::TableDataPreview;
use super::table_matview_refresh::has_qualifying_unique_index;
use super::QueryWorkbench;
use crate::app::tokens;

pub(super) fn render_matview_refresh_body(
    preview: &TableDataPreview,
    header: AnyElement,
    read_only: bool,
    cx: &mut Context<QueryWorkbench>,
) -> AnyElement {
    let Some(refresh) = &preview.matview_refresh else {
        return div().child(header).into_any_element();
    };
    let running = refresh.request.is_some();
    let qualifies_for_concurrent = preview
        .table_info
        .as_ref()
        .is_some_and(|info| has_qualifying_unique_index(&info.indexes));

    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h(tokens::flex_min_cross_axis())
        .gap_3()
        .p_3()
        .child(header)
        .child(render_mode_choice(
            refresh.concurrently,
            qualifies_for_concurrent,
            running,
            read_only,
            cx,
        ))
        .child(render_status(preview, refresh, running, cx))
        .child(render_dependencies(preview, cx))
        .into_any_element()
}

fn render_mode_choice(
    concurrently: bool,
    qualifies_for_concurrent: bool,
    running: bool,
    read_only: bool,
    cx: &mut Context<QueryWorkbench>,
) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .p_3()
        .rounded(tokens::radius_md())
        .border_1()
        .border_color(cx.theme().border)
        .child(Label::new("Refresh mode").text_color(cx.theme().muted_foreground))
        .child(
            RadioGroup::vertical("matview-refresh-mode")
                .selected_index(Some(usize::from(concurrently)))
                .disabled(running)
                .child(
                    Radio::new("matview-refresh-normal")
                        .label("Normal — ACCESS EXCLUSIVE lock, blocks reads while it runs"),
                )
                .child(
                    Radio::new("matview-refresh-concurrently")
                        .label(if qualifies_for_concurrent {
                            "Concurrently — readers keep working while it runs"
                        } else {
                            "Concurrently — needs a column-only, non-partial UNIQUE index (none found)"
                        })
                        .disabled(!qualifies_for_concurrent),
                )
                .on_change(cx.listener(|this, index: &usize, _, cx| {
                    this.set_matview_refresh_concurrently(*index == 1);
                    cx.notify();
                })),
        )
        .child(
            Button::new("matview-refresh-run")
                .primary()
                .small()
                .icon(LucideIcon::RefreshCw)
                .label(if running { "Refreshing…" } else { "Refresh" })
                .disabled(running || read_only)
                .when(read_only, |button| button.tooltip("Read-only connection"))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.start_matview_refresh();
                    cx.notify();
                })),
        )
        .into_any_element()
}

fn render_status(
    preview: &TableDataPreview,
    refresh: &super::table_matview_refresh::MatviewRefresh,
    running: bool,
    cx: &mut Context<QueryWorkbench>,
) -> AnyElement {
    if running {
        return div()
            .flex()
            .items_center()
            .gap_2()
            .p_2()
            .rounded(tokens::radius_sm())
            .bg(cx.theme().secondary)
            .child(Spinner::new().color(cx.theme().muted_foreground))
            .child(Label::new(format!(
                "Refreshing {}.{} — PostgreSQL reports no percent-complete for this; it is done when this finishes.",
                preview.schema, preview.table
            )))
            .into_any_element();
    }
    if let Some(error) = &refresh.error {
        return Alert::error("matview-refresh-error", error.clone())
            .title("Refresh failed")
            .into_any_element();
    }
    if let Some(at) = refresh.last_refreshed_at {
        return Label::new(format!("Refreshed {:.0}s ago.", at.elapsed().as_secs_f32()))
            .text_color(cx.theme().success)
            .into_any_element();
    }
    Label::new(
        "PostgreSQL does not record when a materialized view was last refreshed; this only shows a refresh \
         run from this app, this session.",
    )
    .text_color(cx.theme().muted_foreground)
    .into_any_element()
}

fn render_dependencies(preview: &TableDataPreview, cx: &mut Context<QueryWorkbench>) -> AnyElement {
    let Some(info) = &preview.table_info else {
        return div().into_any_element();
    };
    if info.dependencies.is_empty() {
        return div().into_any_element();
    }
    div()
        .flex()
        .flex_col()
        .gap_1p5()
        .p_3()
        .rounded(tokens::radius_md())
        .border_1()
        .border_color(cx.theme().border)
        .child(
            Label::new(format!("Dependencies · {}", info.dependencies.len())).text_color(cx.theme().muted_foreground),
        )
        .children(info.dependencies.iter().map(|dependency| {
            let direction = match dependency.direction {
                db_pro_protocol::UiDependencyDirection::DependsOn => "↑ depends on",
                db_pro_protocol::UiDependencyDirection::DependedBy => "↓ depended on by",
            };
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .px_2()
                .py_1()
                .rounded(tokens::radius_sm())
                .bg(cx.theme().secondary)
                .child(
                    div()
                        .font_family(cx.theme().mono_font_family.clone())
                        .text_size(tokens::text_caption())
                        .child(format!("{}.{}", dependency.schema, dependency.name)),
                )
                .child(
                    div()
                        .text_size(tokens::text_caption())
                        .text_color(cx.theme().muted_foreground)
                        .child(direction),
                )
                .into_any_element()
        }))
        .into_any_element()
}
