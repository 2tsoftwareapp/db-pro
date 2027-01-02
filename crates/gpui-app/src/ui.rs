//! Shared building blocks that GPUI Kit does not provide as a single call.
//! Use Kit components directly for everything else.

use std::{panic::Location, sync::Arc};

use crate::app::tokens;
use gpui_kit::component::{
    empty::{Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyMediaVariant, EmptyTitle},
    label::Label,
    tag::Tag,
    ActiveTheme as _, Icon, Sizable as _, StyledExt as _,
};
use gpui_kit::{
    div, px, AnyElement, App, Div, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    Stateful, Styled as _,
};

/// The outer frame of a full-page panel: one inset and one gap between its blocks. Leave out a
/// block with nothing to show, an empty `div` still takes a gap.
pub(crate) fn panel_frame() -> Div {
    div()
        .flex()
        .flex_col()
        .flex_1()
        .w_full()
        .h_full()
        .min_w(px(0.))
        .min_h(px(0.))
        .p_3()
        .gap_3()
}

/// Title, engine badge and one line of context on the left, page actions on the right.
pub(crate) fn panel_header(
    title: impl Into<SharedString>,
    engine: impl Into<SharedString>,
    subtitle: impl Into<SharedString>,
    actions: Option<AnyElement>,
    cx: &App,
) -> AnyElement {
    let heading = div()
        .flex()
        .items_center()
        .gap_2()
        .child(
            div()
                .text_size(tokens::text_panel_title())
                .font_semibold()
                .child(Label::new(title.into())),
        )
        .child(Tag::secondary().outline().xsmall().child(engine.into()));
    let header = div()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap_2()
        .pb_2()
        .border_b_1()
        .border_color(cx.theme().border)
        .child(
            div().flex().flex_col().gap_0p5().min_w(px(0.)).child(heading).child(
                div()
                    .text_size(tokens::text_caption())
                    .child(Label::new(subtitle.into()).text_color(cx.theme().muted_foreground)),
            ),
        );
    match actions {
        Some(actions) => header.child(actions),
        None => header,
    }
    .into_any_element()
}

/// The whole page needs another engine: say it once, in the middle of the page.
pub(crate) fn unsupported_state(
    icon: Icon,
    title: impl Into<SharedString>,
    reason: impl Into<SharedString>,
) -> AnyElement {
    // The wrapper keeps the state under the header: `Empty` alone grows to fill a flex column.
    div()
        .child(empty_state(Some(icon), title, reason).min_h(px(180.)))
        .into_any_element()
}

/// What happened and what to do next, with an optional icon. Callers size and place it.
pub(crate) fn empty_state(
    icon: Option<Icon>,
    title: impl Into<SharedString>,
    description: impl Into<SharedString>,
) -> Empty {
    let mut header = EmptyHeader::new();
    if let Some(icon) = icon {
        header = header.media(
            EmptyMedia::new()
                .with_variant(EmptyMediaVariant::Icon)
                .child(icon.into_any_element()),
        );
    }
    Empty::new().header(
        header
            .title(EmptyTitle::new().child(Label::new(title.into())))
            .description(EmptyDescription::new().child(Label::new(description.into()))),
    )
}

/// A label identified by its calling line and its text. `Label::new` takes its id from the line
/// alone, so sibling labels built by one line share an accessibility node id, which panics debug
/// builds under assistive technology. Text that can repeat within one loop also needs [`scoped`],
/// keyed by the item's own identity (not its index) when it has one.
///
/// A helper that forwards to this function must itself be `#[track_caller]`, or every label it
/// builds reports the helper's line as its call site.
#[track_caller]
pub(crate) fn keyed_label(text: impl Into<SharedString>) -> Label {
    let text = text.into();
    Label::new(text.clone()).id(label_id(text))
}

#[track_caller]
fn label_id(text: SharedString) -> ElementId {
    let site = ElementId::CodeLocation(*Location::caller());
    ElementId::NamedChild(Arc::new(site), text)
}

/// Namespaces the ids inside one item of a list, so that rows built by the same code stay distinct.
pub(crate) fn scoped(id: impl Into<ElementId>, child: impl IntoElement) -> Stateful<Div> {
    div().id(id).child(child)
}

#[cfg(test)]
#[path = "tests/ui_tests.rs"]
mod tests;
