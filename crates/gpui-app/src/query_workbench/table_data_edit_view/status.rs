use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _};
use gpui_kit::{div, AnyElement, Context, IntoElement as _, ParentElement as _, Styled as _};

use super::super::{table_data_preview::TableDataPreview, QueryWorkbench};
use crate::app::tokens;

/// One line on what stands in the way of editing, if anything does.
pub(super) fn render(preview: &TableDataPreview, cx: &Context<QueryWorkbench>) -> Option<AnyElement> {
    // The row panel shows its problems itself.
    let error = preview.edit.error.as_ref().filter(|_| preview.edit.panel().is_none());
    let (icon, message, color) = if let Some(error) = error {
        (LucideIcon::CircleAlert, error.clone(), cx.theme().danger)
    } else if preview.edit.is_pending() {
        (
            LucideIcon::Hourglass,
            "Submitting staged changes…".to_owned(),
            cx.theme().muted_foreground,
        )
    } else if preview.edit.outcome_unknown {
        let message = if preview.edit.refreshed_after_unknown {
            "The rows were read again. Check them, then revert the staged values."
        } else {
            "The database may or may not have saved the changes. Refresh the rows before reverting."
        };
        (LucideIcon::TriangleAlert, message.to_owned(), cx.theme().danger)
    } else {
        return None;
    };
    Some(
        div()
            .flex()
            .items_center()
            .gap_1p5()
            .px_4()
            .py_1p5()
            .border_t_1()
            .border_color(cx.theme().border)
            .text_size(tokens::text_caption())
            .text_color(color)
            .child(Icon::new(icon).xsmall())
            .child(div().flex_1().min_w_0().child(message))
            .into_any_element(),
    )
}
