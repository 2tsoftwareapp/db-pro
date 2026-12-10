//! Vertical 48px IDE Activity Rail for switching workspace perspectives.

use crate::app::tokens;
use gpui_kit::component::{
    button::{Button, ButtonCustomVariant, ButtonVariants as _},
    kbd::Kbd,
    scroll::ScrollableElement as _,
    tooltip::Tooltip,
    ActiveTheme as _, Selectable as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{
    div, px, AnyElement, AppContext as _, Context, InteractiveElement as _, IntoElement as _, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _,
};

use super::activity_rail_model::{rail_items, RailEntry, RailGroup, RailItem};
use super::keybindings::parse_chord;
use super::theme::{rail_group_color, RailGroupToken};
use super::workspace_section::WorkspaceSection;
use super::MigrationShell;

impl MigrationShell {
    pub(super) fn render_activity_rail(&self, active: WorkspaceSection, cx: &mut Context<Self>) -> AnyElement {
        let tasks_active = self.saved_tasks.read(cx).has_running_tasks();
        let mut top = div().flex().flex_col().items_center().gap_1().w_full();
        let mut bottom = div().flex().flex_col().items_center().gap_1().w_full();
        let mut in_infrastructure = false;
        for entry in rail_items(active) {
            match entry {
                RailEntry::GroupBreak => in_infrastructure = true,
                RailEntry::Item(item) => {
                    let badge = item.section == WorkspaceSection::Tasks && tasks_active;
                    let item = self.render_rail_item(item, badge, cx);
                    if in_infrastructure {
                        bottom = bottom.child(item);
                    } else {
                        top = top.child(item);
                    }
                }
            }
        }

        div()
            .flex()
            .flex_col()
            .items_center()
            .justify_between()
            .flex_shrink_0()
            .w(px(48.))
            .h_full()
            .min_h(px(0.))
            .py_2()
            .bg(cx.theme().sidebar)
            .border_r_1()
            .border_color(cx.theme().sidebar_border)
            .child(div().flex_1().min_h(px(0.)).w_full().overflow_y_scrollbar().child(top))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .flex_shrink_0()
                    .gap_1()
                    .w_full()
                    .pt_3()
                    .child(bottom),
            )
            .into_any_element()
    }

    fn render_rail_item(&self, item: RailItem, badge: bool, cx: &mut Context<Self>) -> AnyElement {
        let RailItem {
            section,
            group,
            icon,
            label,
            shortcut,
            active,
        } = item;
        let tint = rail_group_color(
            match group {
                RailGroup::Work => RailGroupToken::Work,
                RailGroup::Infrastructure => RailGroupToken::Infrastructure,
            },
            cx.theme(),
        );
        let id = format!("activity-rail-{}", label.to_ascii_lowercase());
        let indicator_color = if active {
            cx.theme().primary
        } else {
            cx.theme().transparent
        };
        let button = Button::new(id.clone())
            .custom(
                ButtonCustomVariant::new(cx)
                    .foreground(if active { cx.theme().primary } else { tint })
                    .hover_foreground(if active {
                        cx.theme().primary
                    } else {
                        cx.theme().foreground
                    })
                    .hover(cx.theme().sidebar_accent)
                    .active(cx.theme().sidebar_accent),
            )
            .selected(active)
            .w(px(34.))
            .h(px(34.))
            .icon(icon)
            .accessibility_label(section.localized_label())
            .on_click(cx.listener(move |this, _, _, cx| {
                this.show_section(section, cx);
            }));

        let tooltip_label = section.localized_label();
        let tooltip_chord = shortcut.and_then(parse_chord);

        div()
            .relative()
            .flex()
            .items_center()
            .justify_center()
            .w_full()
            .h(px(36.))
            .child(
                div()
                    .absolute()
                    .left_0()
                    .w(px(3.))
                    .h(px(24.))
                    .rounded(tokens::radius_xs())
                    .bg(indicator_color),
            )
            .child(
                div()
                    .id(format!("{id}-tooltip"))
                    .relative()
                    .rounded(cx.theme().radius)
                    .when(active, |this| this.bg(cx.theme().sidebar_accent))
                    .child(button)
                    .when(badge, |this| {
                        this.child(
                            div()
                                .absolute()
                                .top(px(4.))
                                .right(px(4.))
                                .size(px(6.))
                                .rounded_full()
                                .bg(cx.theme().primary),
                        )
                    })
                    .tooltip(move |_, cx| {
                        let is_macos = cfg!(target_os = "macos");
                        let kbd = tooltip_chord
                            .as_ref()
                            .map(|chord| Kbd::new(chord.to_keystroke(is_macos)));
                        cx.new(|_| Tooltip::new(tooltip_label.clone()).key_binding(kbd)).into()
                    }),
            )
            .into_any_element()
    }
}
