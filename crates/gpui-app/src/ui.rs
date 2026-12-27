//! Shared building blocks that GPUI Kit does not provide as a single call.
//! Use Kit components directly for everything else.

use gpui_kit::component::{
    empty::{Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyMediaVariant, EmptyTitle},
    label::Label,
    Icon,
};
use gpui_kit::{div, Div, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, SharedString, Stateful};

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

/// A label whose id is its text, for loops over distinct values. `Label::new` takes its id from
/// the calling line, so sibling labels built by one line share an accessibility node id, which
/// panics debug builds under assistive technology.
pub(crate) fn keyed_label(text: impl Into<SharedString>) -> Label {
    let text = text.into();
    Label::new(text.clone()).id(text)
}

/// Namespaces the ids inside one item of a list, so that rows built by the same code stay distinct.
pub(crate) fn scoped(id: impl Into<ElementId>, child: impl IntoElement) -> Stateful<Div> {
    div().id(id).child(child)
}
