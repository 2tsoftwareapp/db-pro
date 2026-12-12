//! Top-level database object groups (Tables, Views, Functions, Triggers) and item rows
//! rendered directly inside the unified explorer tree.

use db_pro_core::domain::history::SidebarDensity;
use db_pro_protocol::UiSchemaSummary;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, StyledExt as _};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{
    div, px, AnyElement, Context, InteractiveElement as _, IntoElement as _, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _,
};

use super::sidebar_menu::{with_sidebar_menu, SidebarMenuItem};
use super::sidebar_model::{is_open_preview_click, object_icon, SidebarCursor, SidebarMenuTarget};
use super::sidebar_rows::OBJECT_ICON_SIZE;
use super::sidebar_rows::{row_height_for, selection_bar, spaced_uppercase, sub_row_height_for};
use super::QueryWorkbench;
use crate::app::theme::{object_kind_color, ObjectKindToken};
use crate::app::tokens;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(super) enum ObjectKind {
    #[default]
    Tables,
    Views,
    Functions,
    Triggers,
}

impl ObjectKind {
    #[cfg(test)]
    pub(super) const ALL: [Self; 4] = [Self::Tables, Self::Views, Self::Functions, Self::Triggers];

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Tables => "Tables",
            Self::Views => "Views",
            Self::Functions => "Functions",
            Self::Triggers => "Triggers",
        }
    }

    pub(super) fn token(self) -> ObjectKindToken {
        match self {
            Self::Tables => ObjectKindToken::Table,
            Self::Views => ObjectKindToken::View,
            Self::Functions => ObjectKindToken::Function,
            Self::Triggers => ObjectKindToken::Trigger,
        }
    }

    /// Display name, SQL definition, and right-aligned metadata for item `index` of this kind.
    pub(super) fn item_meta(self, summary: &UiSchemaSummary, index: usize) -> Option<(String, String, String)> {
        match self {
            Self::Tables => None,
            Self::Views => summary
                .views
                .get(index)
                .map(|v| (v.name.clone(), v.definition.clone(), "VIEW".into())),
            Self::Functions => summary.functions.get(index).map(|f| {
                let name = if f.identity_arguments.is_empty() {
                    format!("{}()", f.name)
                } else {
                    format!("{}({})", f.name, f.identity_arguments)
                };
                (name, f.definition.clone(), f.data_type.clone())
            }),
            Self::Triggers => summary
                .triggers
                .get(index)
                .map(|t| (t.name.clone(), t.definition.clone(), t.event.clone())),
        }
    }
}

pub(super) fn render_sidebar_object_group_row(
    kind: ObjectKind,
    count: usize,
    (is_open, is_cursor, density): (bool, bool, SidebarDensity),
    cx: &mut Context<QueryWorkbench>,
) -> AnyElement {
    let colors = cx.theme().colors;
    let kind_color = object_kind_color(kind.token(), cx.theme());
    let chevron = if is_open {
        LucideIcon::ChevronDown
    } else {
        LucideIcon::ChevronRight
    };
    div()
        .id(format!("sidebar-group-{}", kind.label().to_ascii_lowercase()))
        .flex()
        .items_center()
        .gap_1()
        .h(px(row_height_for(density)))
        .w_full()
        .px_1p5()
        .rounded(tokens::radius_sm())
        .text_size(tokens::text_caption())
        .font_semibold()
        .text_color(colors.foreground)
        .cursor_pointer()
        .when(is_cursor, |row| row.bg(colors.primary.opacity(0.12)))
        .hover(|row| {
            row.bg(if is_cursor {
                colors.primary.opacity(0.12)
            } else {
                colors.secondary_hover
            })
        })
        .when(is_cursor, |row| row.child(selection_bar(cx)))
        .on_click(cx.listener(move |this, _, window, cx| {
            this.place_sidebar_cursor(SidebarCursor::ObjectGroup(kind), window, cx);
            this.toggle_sidebar_object_group(kind, cx);
        }))
        .child(Icon::new(chevron).xsmall().text_color(colors.muted_foreground))
        .child(
            Icon::new(object_icon(kind))
                .size(OBJECT_ICON_SIZE)
                .text_color(kind_color),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap_1p5()
                .flex_1()
                .min_w(px(0.))
                .child(div().truncate().child(spaced_uppercase(kind.label())))
                .child(
                    div()
                        .flex_shrink_0()
                        .text_size(tokens::text_badge())
                        .font_normal()
                        .text_color(colors.muted_foreground)
                        .child(count.to_string()),
                ),
        )
        .into_any_element()
}

pub(super) fn render_sidebar_object_item_row(
    kind: ObjectKind,
    index: usize,
    summary: &UiSchemaSummary,
    (is_cursor, density): (bool, SidebarDensity),
    cx: &mut Context<QueryWorkbench>,
) -> AnyElement {
    let Some((name, definition, meta)) = kind.item_meta(summary, index) else {
        return div().into_any_element();
    };
    let cursor = SidebarCursor::ObjectItem { kind, index };
    let menu_item = SidebarMenuItem {
        schema: String::new(),
        name: name.clone(),
        column: None,
        definition: Some(definition.clone()),
    };
    // Only views are data-bearing here; functions and triggers have no rows to browse.
    let preview_target = match kind {
        ObjectKind::Views => summary.views.get(index).map(|v| (v.schema.clone(), v.name.clone())),
        _ => None,
    };
    let colors = cx.theme().colors;
    let row = div()
        .id(format!("sidebar-obj-{}-{index}", kind.label().to_ascii_lowercase()))
        .flex()
        .items_center()
        .h(px(sub_row_height_for(density)))
        .w_full()
        .px_1p5()
        .gap_1p5()
        .rounded(tokens::radius_sm())
        .text_size(tokens::text_caption())
        .cursor_pointer()
        .when(is_cursor, |row| row.bg(colors.primary.opacity(0.12)))
        .hover(|row| {
            row.bg(if is_cursor {
                colors.primary.opacity(0.12)
            } else {
                colors.secondary_hover
            })
        })
        .when(is_cursor, |row| row.child(selection_bar(cx)))
        .on_click(cx.listener(move |this, event: &gpui_kit::ClickEvent, window, cx| {
            this.place_sidebar_cursor(cursor.clone(), window, cx);
            if let Some((schema, name)) = &preview_target {
                if is_open_preview_click(event.click_count(), event.modifiers()) {
                    this.open_table_preview(schema.clone(), name.clone(), window, cx);
                    cx.notify();
                    return;
                }
            }
            if definition.trim().is_empty() {
                this.active_tab_mut().error = Some("The database returned no definition.".to_owned());
                cx.notify();
            } else {
                this.open_sql(&definition, window, cx);
            }
        }))
        .child(
            Icon::new(object_icon(kind))
                .size(OBJECT_ICON_SIZE)
                .text_color(object_kind_color(kind.token(), cx.theme())),
        )
        .child(div().flex_1().min_w(px(0.)).truncate().child(name))
        .child(
            div()
                .max_w(px(84.))
                .truncate()
                .text_size(tokens::text_badge())
                .text_color(cx.theme().muted_foreground)
                .child(meta),
        );
    with_sidebar_menu(row, SidebarMenuTarget::Object, menu_item, cx.weak_entity())
}
