//! A refused change next to what the database holds now.

use db_pro_protocol::UiCell;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    scroll::ScrollableElement as _,
    spinner::Spinner,
    ActiveTheme as _, Disableable as _, Icon, Sizable as _, StyledExt as _,
};
use gpui_kit::{div, AnyElement, Context, Hsla, IntoElement as _, ParentElement as _, Styled as _};

use super::super::table_data_edit::conflict::{ConflictCell, LiveRow, StagedConflict};
use super::super::table_data_edit::values::format_cell_preview;
use super::super::{table_data_preview::TableDataPreview, QueryWorkbench};
use crate::app::theme::error_accent;
use crate::app::tokens;

pub(super) fn render(
    preview: &TableDataPreview,
    conflict: &StagedConflict,
    cx: &mut Context<QueryWorkbench>,
) -> AnyElement {
    let cells = preview.edit.conflict_cells();
    let accent = error_accent(cx.theme());
    div()
        .flex()
        .flex_col()
        .gap_2()
        .max_h(tokens::grid_review_height())
        .px_4()
        .py_2()
        .border_t_1()
        .border_color(accent)
        .bg(cx.theme().background)
        .text_size(tokens::text_ui())
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(Icon::new(LucideIcon::TriangleAlert).small().text_color(accent))
                .child(div().font_semibold().child(format!(
                    "Conflict in {}.{} · {}",
                    preview.schema,
                    preview.table,
                    conflict.row_label()
                ))),
        )
        .child(
            div()
                .text_color(cx.theme().muted_foreground)
                .child(explanation(conflict, preview.edit.staged_count())),
        )
        .child(
            div()
                .flex_1()
                .min_h_0()
                .overflow_y_scrollbar()
                .child(render_comparison(conflict, &cells, cx)),
        )
        .child(render_choices(conflict, &cells, cx))
        .into_any_element()
}

fn explanation(conflict: &StagedConflict, staged: usize) -> String {
    let cause = match conflict.live {
        LiveRow::Missing => "Someone else deleted this row after it was loaded.",
        _ => "Someone else changed this row after it was loaded.",
    };
    let changes = if staged == 1 {
        "the staged change was rolled back and is".to_owned()
    } else {
        format!("all {staged} staged changes were rolled back and are")
    };
    format!("{cause} Nothing was saved: {changes} still staged here.")
}

fn render_comparison(
    conflict: &StagedConflict,
    cells: &[ConflictCell],
    cx: &mut Context<QueryWorkbench>,
) -> AnyElement {
    match &conflict.live {
        LiveRow::Loading(_) => div()
            .flex()
            .items_center()
            .gap_2()
            .child(Spinner::new().small())
            .child("Reading the current row…")
            .into_any_element(),
        LiveRow::Failed(error) => div()
            .flex()
            .items_center()
            .gap_2()
            .text_color(cx.theme().danger)
            .child(
                div()
                    .min_w_0()
                    .child(format!("The current row could not be read: {error}")),
            )
            .child(
                Button::new("retry-conflicting-row")
                    .outline()
                    .xsmall()
                    .icon(LucideIcon::RefreshCw)
                    .label("Retry")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.load_conflicting_row();
                        cx.notify();
                    })),
            )
            .into_any_element(),
        LiveRow::Missing | LiveRow::Found(_) => {
            // Other staged cells of the row only matter when none of them explains the refusal.
            let any_changed = cells.iter().any(ConflictCell::changed);
            div()
                .flex()
                .flex_col()
                .gap_2()
                .children(
                    cells
                        .iter()
                        .filter(|cell| !any_changed || cell.changed())
                        .map(|cell| render_cell(cell, cx)),
                )
                .into_any_element()
        }
    }
}

fn render_cell(cell: &ConflictCell, cx: &Context<QueryWorkbench>) -> AnyElement {
    let colors = cx.theme().colors;
    let current = cell
        .current
        .as_ref()
        .map_or_else(|| "(row deleted)".to_owned(), format_cell_preview);
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(
            div()
                .font_family(cx.theme().mono_font_family.clone())
                .text_size(tokens::text_caption())
                .child(cell.column.clone()),
        )
        .child(
            div()
                .flex()
                .gap_2()
                .child(card(
                    "Original (at load)",
                    text(&cell.original),
                    colors.muted_foreground,
                    cx,
                ))
                .child(card("Current database", current, colors.blue, cx))
                .child(card(
                    "Your pending value",
                    text(&cell.pending),
                    error_accent(cx.theme()),
                    cx,
                )),
        )
        .into_any_element()
}

fn text(cell: &UiCell) -> String {
    format_cell_preview(cell)
}

fn card(title: &'static str, value: String, color: Hsla, cx: &Context<QueryWorkbench>) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .gap_0p5()
        .px_2()
        .py_1p5()
        .rounded(tokens::radius_sm())
        .border_1()
        .border_color(color.alpha(0.4))
        .bg(color.alpha(0.08))
        .child(div().text_size(tokens::text_caption()).text_color(color).child(title))
        .child(
            div()
                .truncate()
                .font_family(cx.theme().mono_font_family.clone())
                .child(value),
        )
        .into_any_element()
}

fn render_choices(conflict: &StagedConflict, cells: &[ConflictCell], cx: &mut Context<QueryWorkbench>) -> AnyElement {
    let found = matches!(conflict.live, LiveRow::Found(_));
    let missing = conflict.live == LiveRow::Missing;
    let keep_label = if missing {
        "Drop my changes to this row"
    } else {
        "Keep database value"
    };
    div()
        .flex()
        .items_center()
        .gap_2()
        .child(
            Button::new("keep-database-value")
                .outline()
                .small()
                .icon(LucideIcon::Undo2)
                .label(keep_label)
                .tooltip("Gives up this staged change; the others stay staged")
                .disabled(!found && !missing)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.keep_conflicting_database_values();
                    cx.notify();
                })),
        )
        .children((!conflict.is_delete() && !missing && !cells.is_empty()).then(|| {
            Button::new("restage-value")
                .warning()
                .outline()
                .small()
                .icon(LucideIcon::SquarePen)
                .label("Restage my value")
                .tooltip("Keeps your value, to be submitted over the current one")
                .disabled(!found)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.restage_conflicting_values();
                    cx.notify();
                }))
        }))
        .into_any_element()
}
