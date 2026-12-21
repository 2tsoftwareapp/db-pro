use crate::app::tokens;
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    label::Label,
    ActiveTheme as _, Disableable as _, Sizable as _, StyledExt as _,
};
use gpui_kit::{div, px, AnyElement, Context, IntoElement, ParentElement as _, Styled as _};

use super::super::table_data_edit::StagedDiffEntry;
use super::super::{table_data_preview::TableDataPreview, QueryWorkbench};

pub(super) fn render(
    preview: &TableDataPreview,
    apply_disabled: bool,
    cx: &mut Context<QueryWorkbench>,
) -> impl IntoElement {
    let staged_delete_count = preview.edit.staged_delete_count();
    let staged_insert_count = preview.edit.staged_insert_count();
    let total = preview.edit.staged_count();
    let review_open = preview.edit.review_open;
    if total == 0 && !review_open {
        return div().into_any_element();
    }
    let apply_label = if cfg!(target_os = "macos") {
        "Apply (⌘S)"
    } else {
        "Apply (Ctrl+S)"
    };

    let bar = div()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap_2()
        .px_2()
        .py_1()
        .min_h(px(36.))
        .border_t_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().secondary)
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .text_size(tokens::text_body())
                        .font_semibold()
                        .child(Label::new(format!("{total}"))),
                )
                .child(div().text_size(tokens::text_badge()).font_semibold().child(
                    Label::new(if total == 1 { "change" } else { "changes" }).text_color(cx.theme().foreground),
                )),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap_1p5()
                .child(
                    Button::new("toggle-staged-diff-review")
                        .ghost()
                        .small()
                        .label(if review_open { "Hide review" } else { "Review" })
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(preview) = &mut this.table_preview {
                                preview.edit.review_open = !preview.edit.review_open;
                            }
                            cx.notify();
                        })),
                )
                .child(
                    Button::new("discard-table-cell-edits")
                        .secondary()
                        .small()
                        .label("Discard")
                        .disabled(
                            total == 0
                                || preview.edit.is_pending()
                                || (preview.edit.outcome_unknown && !preview.edit.refreshed_after_unknown),
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.discard_table_preview_edits();
                            cx.notify();
                        })),
                )
                .child(
                    Button::new("apply-table-cell-edits")
                        .primary()
                        .small()
                        .label(apply_label)
                        .disabled(apply_disabled || total == 0)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.apply_table_preview_edits();
                            cx.notify();
                        })),
                ),
        );

    let mut container = div().flex().flex_col().gap_1p5().child(bar);
    if review_open {
        let diffs = preview.edit.staged_diff_entries();
        container = container.child(render_diff_panel(&diffs, staged_insert_count, staged_delete_count, cx));
    }
    container.into_any_element()
}

fn render_diff_panel(
    diffs: &[StagedDiffEntry],
    inserts: usize,
    deletes: usize,
    cx: &Context<QueryWorkbench>,
) -> AnyElement {
    let mut panel = div()
        .flex()
        .flex_col()
        .gap_1()
        .p_2()
        .rounded(tokens::radius_sm())
        .bg(cx.theme().background)
        .border_1()
        .border_color(cx.theme().border);

    for entry in diffs.iter().take(12) {
        panel = panel.child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_2()
                .text_size(tokens::text_badge())
                .child(
                    div()
                        .text_color(cx.theme().muted_foreground)
                        .child(Label::new(entry.row_label.clone()).text_color(cx.theme().muted_foreground)),
                )
                .child(div().font_semibold().child(Label::new(entry.column.clone())))
                .child(
                    div()
                        .px_1p5()
                        .rounded(tokens::radius_xs())
                        .bg(cx.theme().danger.alpha(0.12))
                        .child(Label::new(entry.before.clone()).text_color(cx.theme().danger)),
                )
                .child(Label::new("→").text_color(cx.theme().muted_foreground))
                .child(
                    div()
                        .px_1p5()
                        .rounded(tokens::radius_xs())
                        .bg(cx.theme().success.alpha(0.14))
                        .child(Label::new(entry.after.clone()).text_color(cx.theme().success)),
                ),
        );
    }
    if diffs.len() > 12 {
        panel = panel.child(
            div()
                .text_size(tokens::text_badge())
                .text_color(cx.theme().muted_foreground)
                .child(
                    Label::new(format!("… and {} more cell edits", diffs.len() - 12))
                        .text_color(cx.theme().muted_foreground),
                ),
        );
    }
    if inserts > 0 {
        panel = panel.child(
            div()
                .text_size(tokens::text_badge())
                .text_color(cx.theme().success)
                .child(Label::new(format!("+ {inserts} new row(s) staged for INSERT")).text_color(cx.theme().success)),
        );
    }
    if deletes > 0 {
        panel = panel.child(
            div()
                .text_size(tokens::text_badge())
                .text_color(cx.theme().danger)
                .child(Label::new(format!("- {deletes} row(s) staged for DELETE")).text_color(cx.theme().danger)),
        );
    }
    panel.into_any_element()
}
