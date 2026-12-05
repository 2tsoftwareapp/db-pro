//! Vertical 48px IDE Activity Rail for switching workspace perspectives.

use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    ActiveTheme as _, Placement, Selectable as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{div, px, AnyElement, Context, IntoElement as _, ParentElement as _, Styled as _};

use super::workspace_section::WorkspaceSection;
use super::MigrationShell;

const PRIMARY_SECTIONS: [(WorkspaceSection, LucideIcon); 7] = [
    (WorkspaceSection::Query, LucideIcon::Terminal),
    (WorkspaceSection::Builder, LucideIcon::Blocks),
    (WorkspaceSection::Compare, LucideIcon::GitCompare),
    (WorkspaceSection::Data, LucideIcon::ArrowLeftRight),
    (WorkspaceSection::Files, LucideIcon::FolderOpen),
    (WorkspaceSection::Agent, LucideIcon::Sparkles),
    (WorkspaceSection::Tasks, LucideIcon::ListTodo),
];

const INFRA_SECTIONS: [(WorkspaceSection, LucideIcon); 6] = [
    (WorkspaceSection::Monitoring, LucideIcon::Activity),
    (WorkspaceSection::Security, LucideIcon::Shield),
    (WorkspaceSection::Server, LucideIcon::Server),
    (WorkspaceSection::Objects, LucideIcon::Layers),
    (WorkspaceSection::Backup, LucideIcon::Archive),
    (WorkspaceSection::Settings, LucideIcon::Settings),
];

impl MigrationShell {
    pub(super) fn render_activity_rail(&self, active: WorkspaceSection, cx: &mut Context<Self>) -> AnyElement {
        let mut top = div().flex().flex_col().items_center().gap_1().w_full();
        for (section, icon) in PRIMARY_SECTIONS {
            top = top.child(self.render_rail_item(section, icon, active == section, cx));
        }

        let mut bottom = div().flex().flex_col().items_center().gap_1().w_full();
        for (section, icon) in INFRA_SECTIONS {
            bottom = bottom.child(self.render_rail_item(section, icon, active == section, cx));
        }

        div()
            .flex()
            .flex_col()
            .items_center()
            .justify_between()
            .flex_shrink_0()
            .w(px(48.))
            .h_full()
            .py_2()
            .bg(cx.theme().sidebar)
            .border_r_1()
            .border_color(cx.theme().sidebar_border)
            .child(top)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .child(div().w(px(24.)).h(px(1.)).bg(cx.theme().sidebar_border))
                    .child(bottom),
            )
            .into_any_element()
    }

    fn render_rail_item(
        &self,
        section: WorkspaceSection,
        icon: LucideIcon,
        active: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = format!("activity-rail-{}", section.label().to_ascii_lowercase());
        let indicator_color = if active {
            cx.theme().primary
        } else {
            cx.theme().transparent
        };
        let button = Button::new(id)
            .ghost()
            .selected(active)
            .w(px(34.))
            .h(px(34.))
            .icon(icon)
            .tooltip(section.label())
            .tooltip_placement(Placement::Right)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.show_section(section, cx);
            }));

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
                    .w(px(2.))
                    .h(px(20.))
                    .rounded(px(1.))
                    .bg(indicator_color),
            )
            .child(
                div()
                    .rounded(cx.theme().radius)
                    .when(active, |this| this.bg(cx.theme().sidebar_accent))
                    .child(button),
            )
            .into_any_element()
    }
}
