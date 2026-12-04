use gpui_kit::component::{ActiveTheme as _, label::Label};
use gpui_kit::{Context, IntoElement, ParentElement as _, Styled as _, div};

use super::super::{QueryWorkbench, table_data_preview::TableDataPreview};

pub(super) fn render(preview: &TableDataPreview, cx: &mut Context<QueryWorkbench>) -> impl IntoElement {
    if let Some(error) = &preview.edit.error {
        return div()
            .text_color(cx.theme().danger)
            .child(Label::new(error.clone()).text_color(cx.theme().danger))
            .into_any_element();
    }
    if preview.edit.is_pending() {
        return div()
            .text_color(cx.theme().muted_foreground)
            .child(Label::new("Applying staged changes…").text_color(cx.theme().muted_foreground))
            .into_any_element();
    }
    if preview.edit.outcome_unknown {
        let message = if preview.edit.refreshed_after_unknown {
            "Live rows were reloaded. Discard staged values after reviewing them."
        } else {
            "The database outcome is unknown. Reload the live rows before discarding."
        };
        return div()
            .text_color(cx.theme().danger)
            .child(Label::new(message).text_color(cx.theme().danger))
            .into_any_element();
    }
    div().into_any_element()
}
