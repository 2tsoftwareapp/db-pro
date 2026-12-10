//! Views, routines and triggers in the schema explorer. Opening one shows its definition.

use crate::app::tokens;
use db_pro_protocol::UiSchemaSummary;
use gpui_kit::component::{
    button::{Button, ButtonCustomVariant, ButtonVariants as _},
    empty::{Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyMediaVariant, EmptyTitle},
    v_virtual_list, ActiveTheme as _, Icon, Selectable as _, Sizable as _,
};
use gpui_kit::{
    div, px, size, AnyElement, Context, InteractiveElement as _, IntoElement as _, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _,
};
use std::rc::Rc;

use super::sidebar_menu::{with_sidebar_menu, SidebarMenuItem};
use super::sidebar_model::{object_icon, SidebarMenuTarget};
use super::sidebar_view::{render_scrolling_list, SCROLLBAR_GUTTER};
use super::QueryWorkbench;
use crate::app::theme::{object_kind_color, ObjectKindToken};

const ROW_HEIGHT: f32 = 26.;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum ObjectKind {
    #[default]
    Tables,
    Views,
    Functions,
    Triggers,
}

impl ObjectKind {
    pub(super) const ALL: [Self; 4] = [Self::Tables, Self::Views, Self::Functions, Self::Triggers];

    fn label(self) -> &'static str {
        match self {
            Self::Tables => "Tables",
            Self::Views => "Views",
            Self::Functions => "Funcs",
            Self::Triggers => "Triggers",
        }
    }

    fn token(self) -> ObjectKindToken {
        match self {
            Self::Tables => ObjectKindToken::Table,
            Self::Views => ObjectKindToken::View,
            Self::Functions => ObjectKindToken::Function,
            Self::Triggers => ObjectKindToken::Trigger,
        }
    }

    fn count(self, summary: &UiSchemaSummary) -> usize {
        match self {
            Self::Tables => summary.table_details.len(),
            Self::Views => summary.views.len(),
            Self::Functions => summary.functions.len(),
            Self::Triggers => summary.triggers.len(),
        }
    }

    /// Display name, definition and secondary metadata of every object of this kind.
    fn objects(self, summary: &UiSchemaSummary) -> Vec<(String, String, String)> {
        match self {
            Self::Tables => Vec::new(),
            Self::Views => summary
                .views
                .iter()
                .map(|view| {
                    (
                        format!("{}.{}", view.schema, view.name),
                        view.definition.clone(),
                        "VIEW".into(),
                    )
                })
                .collect(),
            Self::Functions => summary
                .functions
                .iter()
                .map(|function| {
                    let name = format!("{}.{}({})", function.schema, function.name, function.identity_arguments);
                    (name, function.definition.clone(), function.data_type.clone())
                })
                .collect(),
            Self::Triggers => summary
                .triggers
                .iter()
                .map(|trigger| {
                    let name = format!("{}.{} on {}", trigger.schema, trigger.name, trigger.table_name);
                    (name, trigger.definition.clone(), trigger.event.clone())
                })
                .collect(),
        }
    }
}

impl QueryWorkbench {
    /// One compact segment per kind. The selected segment is tinted with its kind color and
    /// carries the label; the others show icon and count only (label in the tooltip), so all
    /// four fit a ~240px sidebar. Empty kinds are dimmed but stay clickable.
    pub(super) fn render_object_kinds(&self, cx: &mut Context<Self>) -> AnyElement {
        let summary = self.active_tab().query_schema.summary.as_deref();
        let mut row = div()
            .flex()
            .items_center()
            .gap_0p5()
            .p_0p5()
            .rounded(cx.theme().radius)
            .bg(cx.theme().muted);
        for kind in ObjectKind::ALL {
            let count = summary.map_or(0, |summary| kind.count(summary));
            let selected = kind == self.sidebar.kind;
            let kind_color = object_kind_color(kind.token(), cx.theme());
            let icon_color = if selected || count > 0 {
                kind_color
            } else {
                cx.theme().muted_foreground.opacity(0.6)
            };
            let text = match (selected, count) {
                (true, 0) => kind.label().to_owned(),
                (true, count) => format!("{} {count}", kind.label()),
                (false, 0) => String::new(),
                (false, count) => count.to_string(),
            };
            let variant = if selected {
                ButtonCustomVariant::new(cx)
                    .color(kind_color)
                    .foreground(cx.theme().foreground)
                    .hover_foreground(cx.theme().foreground)
                    .hover(kind_color.opacity(0.25))
                    .active(kind_color.opacity(0.3))
            } else {
                ButtonCustomVariant::new(cx)
                    .foreground(if count > 0 {
                        cx.theme().muted_foreground
                    } else {
                        cx.theme().muted_foreground.opacity(0.6)
                    })
                    .hover_foreground(cx.theme().foreground)
                    .hover(cx.theme().secondary_hover)
                    .active(cx.theme().secondary_active)
            };
            let mut button = Button::new(format!("sidebar-object-kind-{}", kind.label().to_ascii_lowercase()))
                .custom(variant)
                .xsmall()
                .selected(selected)
                .icon(Icon::new(object_icon(kind)).text_color(icon_color))
                .tooltip(kind.label())
                .accessibility_label(kind.label())
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.sidebar.kind = kind;
                    cx.notify();
                }));
            if !text.is_empty() {
                button = button.label(text);
            }
            row = row.child(if selected {
                div().flex_1().min_w(px(0.)).child(button.w_full())
            } else {
                div().flex_shrink_0().child(button)
            });
        }
        row.into_any_element()
    }

    pub(super) fn render_object_list(&self, filter: &str, cx: &mut Context<Self>) -> AnyElement {
        if self.active_tab().query_schema.error.is_some() || self.active_tab().query_schema.request_id.is_some() {
            return self.render_sidebar_status(cx);
        }
        let Some(summary) = &self.active_tab().query_schema.summary else {
            return self.render_sidebar_status(cx);
        };
        let mut objects = self.sidebar.kind.objects(summary);
        let total = objects.len();
        objects.retain(|(name, _, _)| name.to_lowercase().contains(filter));
        if objects.is_empty() {
            let message = if total == 0 {
                "No objects found"
            } else {
                "No matching objects"
            };
            return Empty::new()
                .header(
                    EmptyHeader::new()
                        .media(
                            EmptyMedia::new()
                                .with_variant(EmptyMediaVariant::Icon)
                                .child(Icon::new(object_icon(self.sidebar.kind))),
                        )
                        .title(EmptyTitle::new().child(message))
                        .description(EmptyDescription::new().child("Try another filter or reload the schema.")),
                )
                .into_any_element();
        }
        let sizes = Rc::new(vec![size(px(0.), px(ROW_HEIGHT)); objects.len()]);
        let kind = self.sidebar.kind;
        let rows = v_virtual_list(cx.entity(), "sidebar-objects", sizes, move |_, range, _, cx| {
            range
                .map(|row| {
                    let (name, definition, meta) = objects[row].clone();
                    let menu_item = SidebarMenuItem {
                        schema: String::new(),
                        name: name.clone(),
                        column: None,
                        definition: Some(definition.clone()),
                    };
                    let colors = cx.theme().colors;
                    let token = kind.token();
                    let row = div()
                        .id(format!("sidebar-object-{name}"))
                        .flex()
                        .items_center()
                        .h(px(ROW_HEIGHT))
                        .w_full()
                        .px_2()
                        .rounded(tokens::radius_sm())
                        .text_size(tokens::text_caption())
                        .cursor_pointer()
                        .hover(|row| row.bg(colors.secondary_hover))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            if definition.trim().is_empty() {
                                this.active_tab_mut().error = Some("The database returned no definition.".to_owned());
                                cx.notify();
                            } else {
                                this.open_sql(&definition, window, cx);
                            }
                        }))
                        .gap_1p5()
                        .child(
                            Icon::new(object_icon(kind))
                                .xsmall()
                                .text_color(object_kind_color(token, cx.theme())),
                        )
                        .child(div().flex_1().min_w(px(0.)).truncate().child(name))
                        .child(
                            div()
                                .max_w(px(90.))
                                .truncate()
                                .text_size(tokens::text_badge())
                                .text_color(cx.theme().muted_foreground)
                                .child(meta),
                        );
                    with_sidebar_menu(row, SidebarMenuTarget::Object, menu_item, cx.weak_entity())
                })
                .collect::<Vec<_>>()
        })
        .pr(px(SCROLLBAR_GUTTER))
        .track_scroll(&self.sidebar.object_scroll);
        render_scrolling_list(rows.into_any_element(), &self.sidebar.object_scroll)
    }
}
