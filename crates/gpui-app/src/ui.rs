//! Shared building blocks that GPUI Kit does not provide as a single call.
//! Use Kit components directly for everything else.

use std::{panic::Location, sync::Arc};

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
