use gpui_kit::component::{label::Label, ActiveTheme as _};
use gpui_kit::{div, Context, IntoElement, ParentElement as _, Styled as _};

use super::super::{table_data_preview::TableDataPreview, QueryWorkbench};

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
    if preview
        .table_info
        .as_ref()
        .is_some_and(|info| info.primary_key.as_ref().is_none_or(Vec::is_empty))
    {
        return div()
            .text_color(cx.theme().muted_foreground)
            .child(Label::new("Table has no primary key; rows are read-only.").text_color(cx.theme().muted_foreground))
            .into_any_element();
    }
    div().into_any_element()
}
