//! Shared building blocks that GPUI Kit does not provide as a single call.
//! Use Kit components directly for everything else.

use gpui_kit::component::{
    empty::{Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyMediaVariant, EmptyTitle},
    label::Label,
    Icon,
};
use gpui_kit::{IntoElement as _, ParentElement as _, SharedString};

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
