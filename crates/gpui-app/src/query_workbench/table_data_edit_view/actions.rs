use gpui_kit::component::{
    button::{Button, ButtonVariants},
    input::Input,
    label::Label,
    ActiveTheme as _, Disableable as _, Sizable as _,
};
use gpui_kit::{div, Context, IntoElement, ParentElement as _, Styled as _};

use super::super::table_data_edit::deletion::delete_phrase;
use super::super::table_row_panel_view::counted_rows;
use super::super::{table_data_preview::TableDataPreview, QueryWorkbench};
use crate::app::tokens;

/// Naming more tables than this would push the buttons away.
const MAX_NAMED: usize = 5;

/// What the foreign keys of other tables mean for the deleted rows.
fn reference_warning(referencing: &[String]) -> Option<String> {
    if referencing.is_empty() {
        return None;
    }
    let mut names = referencing
        .iter()
        .take(MAX_NAMED)
        .cloned()
        .collect::<Vec<_>>()
        .join(", ");
    if referencing.len() > MAX_NAMED {
        names.push_str(&format!(" and {} more", referencing.len() - MAX_NAMED));
    }
    Some(format!(
        "Rows in {names} may point at them. Depending on the foreign key, the database refuses this or changes \
         those rows too."
    ))
}

pub(super) fn render_delete_confirmation(
    preview: &TableDataPreview,
    referencing: &[String],
    cx: &mut Context<QueryWorkbench>,
) -> impl IntoElement {
    let row_count = preview.edit.staged_delete_count();
    let phrase = delete_phrase(row_count).zip(preview.edit.delete_phrase_input());
    let typed = phrase.map(|(phrase, input)| {
        div()
            .flex()
            .items_center()
            .gap_2()
            .child(Label::new(format!("Type {phrase} to confirm:")))
            .child(div().w(tokens::grid_phrase_width()).child(Input::new(input).small()))
    });
    div()
        .flex()
        .flex_col()
        .gap_2()
        .px_4()
        .py_2()
        .border_1()
        .border_color(cx.theme().danger)
        .text_size(tokens::text_ui())
        .child(Label::new(format!(
            "Apply staged changes to {}.{}?",
            preview.schema, preview.table
        )))
        .child(
            Label::new(format!("{} will be permanently deleted.", counted_rows(row_count)))
                .text_color(cx.theme().danger),
        )
        .children(reference_warning(referencing).map(|warning| div().child(warning)))
        .children(typed)
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(
                    Button::new("confirm-table-preview-delete")
                        .danger()
                        .small()
                        .label("Apply and delete")
                        .disabled(!preview.edit.delete_is_confirmed(cx))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.confirm_table_preview_edits(cx);
                            cx.notify();
                        })),
                )
                .child(
                    Button::new("cancel-table-preview-delete")
                        .outline()
                        .small()
                        .label("Cancel")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.cancel_table_preview_delete_confirmation();
                            cx.notify();
                        })),
                ),
        )
}

#[cfg(test)]
#[path = "../tests/table_delete_confirmation_tests.rs"]
mod tests;
