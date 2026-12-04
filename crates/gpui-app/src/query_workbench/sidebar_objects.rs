//! Views, routines and triggers in the schema explorer. Opening one shows its definition.

use db_pro_protocol::UiSchemaSummary;
use gpui_kit::component::{
    ActiveTheme as _, Sizable as _,
    label::Label,
    tab::{Tab, TabBar},
    v_virtual_list,
};
use gpui_kit::{
    AnyElement, Context, InteractiveElement as _, IntoElement as _, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, div, px, size,
};
use std::rc::Rc;

use super::QueryWorkbench;

const ROW_HEIGHT: f32 = 28.;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum ObjectKind {
    #[default]
    Tables,
    Views,
    Functions,
    Triggers,
}

impl ObjectKind {
    const ALL: [Self; 4] = [Self::Tables, Self::Views, Self::Functions, Self::Triggers];

    fn label(self) -> &'static str {
        match self {
            Self::Tables => "Tables",
            Self::Views => "Views",
            Self::Functions => "Funcs",
            Self::Triggers => "Triggers",
        }
    }

    /// Display name and definition of every object of this kind.
    fn objects(self, summary: &UiSchemaSummary) -> Vec<(String, String)> {
        match self {
            Self::Tables => Vec::new(),
            Self::Views => summary
                .views
                .iter()
                .map(|view| (format!("{}.{}", view.schema, view.name), view.definition.clone()))
                .collect(),
            Self::Functions => summary
                .functions
                .iter()
                .map(|function| {
                    let name = format!("{}.{}({})", function.schema, function.name, function.identity_arguments);
                    (name, function.definition.clone())
                })
                .collect(),
            Self::Triggers => summary
                .triggers
                .iter()
                .map(|trigger| {
                    let name = format!("{}.{} on {}", trigger.schema, trigger.name, trigger.table_name);
                    (name, trigger.definition.clone())
                })
                .collect(),
        }
    }
}

impl QueryWorkbench {
    pub(super) fn render_object_kinds(&self, cx: &mut Context<Self>) -> AnyElement {
        let selected = ObjectKind::ALL
            .iter()
            .position(|kind| *kind == self.sidebar.kind)
            .unwrap_or_default();
        TabBar::new("sidebar-object-kinds")
            .segmented()
            .small()
            .selected_index(selected)
            .children(ObjectKind::ALL.iter().map(|kind| Tab::new().label(kind.label())))
            .on_click(cx.listener(|this, index: &usize, _, cx| {
                if let Some(kind) = ObjectKind::ALL.get(*index) {
                    this.sidebar.kind = *kind;
                    cx.notify();
                }
            }))
            .into_any_element()
    }

    pub(super) fn render_object_list(&self, filter: &str, cx: &mut Context<Self>) -> AnyElement {
        let Some(summary) = &self.active_tab().query_schema.summary else {
            return div().flex_1().into_any_element();
        };
        let mut objects = self.sidebar.kind.objects(summary);
        let total = objects.len();
        objects.retain(|(name, _)| name.to_lowercase().contains(filter));
        if objects.is_empty() {
            let message = if total == 0 { "None found." } else { "No matches." };
            return div()
                .flex_1()
                .text_size(px(12.))
                .child(Label::new(message).text_color(cx.theme().muted_foreground))
                .into_any_element();
        }
        let sizes = Rc::new(vec![size(px(0.), px(ROW_HEIGHT)); objects.len()]);
        let rows = v_virtual_list(cx.entity(), "sidebar-objects", sizes, move |_, range, _, cx| {
            range
                .map(|row| {
                    let (name, definition) = objects[row].clone();
                    let colors = cx.theme().colors;
                    div()
                        .id(format!("sidebar-object-{row}"))
                        .flex()
                        .items_center()
                        .h(px(ROW_HEIGHT))
                        .w_full()
                        .px_2()
                        .rounded(px(6.))
                        .text_size(px(13.))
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
                        .child(div().truncate().child(Label::new(name)))
                })
                .collect::<Vec<_>>()
        });
        div().flex_1().min_h(px(80.)).child(rows).into_any_element()
    }
}
