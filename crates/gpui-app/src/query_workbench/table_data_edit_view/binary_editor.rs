use crate::app::tokens;
use gpui_kit::component::{
    input::{Textarea, TextareaState},
    label::Label,
    ActiveTheme as _,
};
use gpui_kit::{div, px, Context, Entity, IntoElement, ParentElement as _, Styled as _};

use super::super::QueryWorkbench;
use super::actions::render_edit_actions;

pub(super) fn render(
    editor: &Entity<TextareaState>,
    label: String,
    nullable: bool,
    stage_disabled: bool,
    cx: &mut Context<QueryWorkbench>,
) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(Label::new(label))
        .child(div().w_full().child(Textarea::new(editor).h(px(132.)).w_full()))
        .child(render_edit_actions(nullable, stage_disabled, cx))
        .child(
            div()
                .text_size(tokens::text_caption())
                .text_color(cx.theme().muted_foreground)
                .child(
                    Label::new("Hex bytes up to 32 KiB; spaces and \\x are optional. Blank means empty, not NULL.")
                        .text_color(cx.theme().muted_foreground),
                ),
        )
}
