//! Table Virtual Groups (CRUD, persistence, sidebar folder view, and Move-to-Group dialog)
//! plus table prefix display helper.

use std::collections::HashSet;

use db_pro_core::domain::history::{SidebarVirtualGroup, SidebarVirtualGroupConfig};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    input::{Input, InputState},
    ActiveTheme as _, Icon, Sizable as _, StyledExt as _,
};
use gpui_kit::{
    div, px, AnyElement, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement as _, KeyDownEvent,
    MouseButton, ParentElement as _, StatefulInteractiveElement as _, Styled as _, Window,
};

use super::sidebar_selection::split_table_id;
use super::{QueryWorkbench, WorkbenchEvent};
use crate::app::notifications::FeedbackLevel;
use crate::app::theme::{object_kind_color, ObjectKindToken};
use crate::app::tokens;

const VGROUP_ROW_HEIGHT: f32 = 24.;

/// Strips the first matching configured prefix for cleaner sidebar display (never empty).
pub(super) fn display_table_name<'a>(name: &'a str, hidden_prefixes: &[String]) -> &'a str {
    for prefix in hidden_prefixes {
        let trimmed = prefix.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(stripped) = name.strip_prefix(trimmed) {
            if !stripped.is_empty() {
                return stripped;
            }
        }
    }
    name
}

pub(super) fn create_virtual_group(config: &mut SidebarVirtualGroupConfig, name: &str) -> Option<String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return None;
    }
    let id = format!("vg-{}", uuid::Uuid::new_v4());
    config.enabled = true;
    config.groups.push(SidebarVirtualGroup {
        id: id.clone(),
        name: trimmed.to_owned(),
        parent_id: None,
        tables: Vec::new(),
    });
    Some(id)
}

pub(super) fn delete_virtual_group(config: &mut SidebarVirtualGroupConfig, group_id: &str) -> bool {
    let before = config.groups.len();
    config.groups.retain(|g| g.id != group_id);
    for group in &mut config.groups {
        if group.parent_id.as_deref() == Some(group_id) {
            group.parent_id = None;
        }
    }
    config.groups.len() != before
}

pub(super) fn assign_tables_to_group(config: &mut SidebarVirtualGroupConfig, group_id: &str, table_ids: &[String]) {
    remove_tables_from_groups(config, table_ids);
    if let Some(group) = config.groups.iter_mut().find(|g| g.id == group_id) {
        for id in table_ids {
            if !group.tables.iter().any(|existing| existing == id) {
                group.tables.push(id.clone());
            }
        }
        config.enabled = true;
    }
}

pub(super) fn remove_tables_from_groups(config: &mut SidebarVirtualGroupConfig, table_ids: &[String]) {
    let set: HashSet<&str> = table_ids.iter().map(String::as_str).collect();
    for group in &mut config.groups {
        group.tables.retain(|id| !set.contains(id.as_str()));
    }
}

pub(super) struct VirtualGroupDialogState {
    pub(super) target_tables: Vec<String>,
    pub(super) new_group_input: Entity<InputState>,
}

impl QueryWorkbench {
    pub(super) fn open_vgroup_dialog(
        &mut self,
        target_tables: Vec<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let new_group_input = cx.new(|cx| InputState::new(window, cx).placeholder("New group name…"));
        self.sidebar.vgroup_dialog = Some(VirtualGroupDialogState {
            target_tables,
            new_group_input,
        });
        cx.notify();
    }

    pub(super) fn close_vgroup_dialog(&mut self, cx: &mut Context<Self>) {
        self.sidebar.vgroup_dialog = None;
        cx.notify();
    }

    fn persist_vgroups(&mut self, cx: &mut Context<Self>) {
        cx.emit(WorkbenchEvent::SaveVirtualGroups {
            connection_id: self.connection.id.clone(),
            config: self.sidebar.vgroups.clone(),
        });
        cx.notify();
    }

    pub(super) fn render_virtual_groups(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.sidebar.vgroups.enabled || self.sidebar.vgroups.groups.is_empty() {
            return None;
        }
        let summary = self.active_tab().query_schema.summary.as_deref()?;
        let valid_ids: HashSet<String> = summary
            .table_details
            .iter()
            .map(|t| format!("{}.{}", t.schema, t.name))
            .collect();

        let mut section = div()
            .flex()
            .flex_col()
            .gap_0p5()
            .pb_1()
            .border_b_1()
            .border_color(cx.theme().border);
        for group in &self.sidebar.vgroups.groups {
            let member_ids: Vec<&String> = group.tables.iter().filter(|id| valid_ids.contains(*id)).collect();
            let expanded = self.sidebar.expanded_vgroups.contains(&group.id);
            section = section.child(self.render_vgroup_folder_row(group, member_ids.len(), expanded, cx));
            if expanded {
                for table_id in member_ids {
                    section = section.child(self.render_vgroup_table_row(table_id, cx));
                }
            }
        }
        Some(section.into_any_element())
    }

    fn render_vgroup_folder_row(
        &self,
        group: &SidebarVirtualGroup,
        count: usize,
        expanded: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let group_id = group.id.clone();
        div()
            .id(format!("sidebar-vgroup-{}", group.id))
            .flex()
            .items_center()
            .justify_between()
            .px_1p5()
            .py_0p5()
            .rounded(tokens::radius_xs())
            .text_size(tokens::text_badge())
            .font_semibold()
            .text_color(cx.theme().muted_foreground)
            .cursor_pointer()
            .hover(|row| row.bg(cx.theme().secondary_hover))
            .on_click(cx.listener(move |this, _, _, cx| {
                if !this.sidebar.expanded_vgroups.remove(&group_id) {
                    this.sidebar.expanded_vgroups.insert(group_id.clone());
                }
                cx.notify();
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .min_w(px(0.))
                    .child(
                        Icon::new(if expanded {
                            LucideIcon::ChevronDown
                        } else {
                            LucideIcon::ChevronRight
                        })
                        .xsmall(),
                    )
                    .child(
                        Icon::new(if expanded {
                            LucideIcon::FolderOpen
                        } else {
                            LucideIcon::Folder
                        })
                        .xsmall(),
                    )
                    .child(div().truncate().child(group.name.clone())),
            )
            .child(count.to_string())
            .into_any_element()
    }

    fn render_vgroup_table_row(&self, table_id: &str, cx: &mut Context<Self>) -> AnyElement {
        let (schema, name) = split_table_id(table_id);
        let display = display_table_name(&name, &self.sidebar.preferences.hidden_table_prefixes).to_owned();
        div()
            .id(format!("sidebar-vg-table-{table_id}"))
            .flex()
            .items_center()
            .h(px(VGROUP_ROW_HEIGHT))
            .pl_5()
            .pr_1p5()
            .gap_1()
            .rounded(tokens::radius_sm())
            .text_size(tokens::text_caption())
            .cursor_pointer()
            .hover(|row| row.bg(cx.theme().secondary_hover))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.open_table_preview(schema.clone(), name.clone(), window, cx);
            }))
            .child(
                Icon::new(LucideIcon::Table)
                    .xsmall()
                    .text_color(object_kind_color(ObjectKindToken::Table, cx.theme())),
            )
            .child(div().flex_1().min_w(px(0.)).truncate().child(display))
            .into_any_element()
    }

    pub(super) fn render_vgroup_dialog_overlay(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let dialog = self.sidebar.vgroup_dialog.as_ref()?;
        let card = self.render_vgroup_dialog_card(dialog, cx);
        Some(
            div()
                .id("sidebar-vgroup-backdrop")
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(cx.theme().background.opacity(0.62))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| this.close_vgroup_dialog(cx)),
                )
                .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                    if event.keystroke.key == "escape" {
                        this.close_vgroup_dialog(cx);
                        cx.stop_propagation();
                    }
                }))
                .child(card)
                .into_any_element(),
        )
    }

    fn render_vgroup_dialog_card(&self, dialog: &VirtualGroupDialogState, cx: &mut Context<Self>) -> AnyElement {
        let targets = dialog.target_tables.clone();
        div()
            .id("sidebar-vgroup-dialog")
            .w(px(420.))
            .flex()
            .flex_col()
            .gap_3()
            .p_4()
            .rounded(tokens::radius_md())
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().popover)
            .text_color(cx.theme().popover_foreground)
            .shadow_lg()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(self.render_vgroup_dialog_header(targets.len(), cx))
            .child(self.render_vgroup_existing_list(&targets, cx))
            .child(self.render_vgroup_create_row(dialog.new_group_input.clone(), targets.clone(), cx))
            .child(self.render_vgroup_footer_actions(targets, cx))
            .into_any_element()
    }

    fn render_vgroup_create_row(
        &self,
        input: Entity<InputState>,
        targets: Vec<String>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let create_input = input.clone();
        div()
            .flex()
            .items_center()
            .gap_1p5()
            .child(div().flex_1().child(Input::new(&input).xsmall()))
            .child(
                Button::new("vgroup-create-and-move")
                    .primary()
                    .xsmall()
                    .label("Create & Move")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let name = create_input.read(cx).value().to_string();
                        if let Some(id) = create_virtual_group(&mut this.sidebar.vgroups, &name) {
                            assign_tables_to_group(&mut this.sidebar.vgroups, &id, &targets);
                            this.sidebar.expanded_vgroups.insert(id);
                            this.sidebar.vgroup_dialog = None;
                            this.persist_vgroups(cx);
                        }
                    })),
            )
            .into_any_element()
    }

    fn render_vgroup_footer_actions(&self, targets: Vec<String>, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .items_center()
            .justify_between()
            .pt_1()
            .child(
                Button::new("vgroup-remove-membership")
                    .ghost()
                    .xsmall()
                    .label("Remove from Group")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        remove_tables_from_groups(&mut this.sidebar.vgroups, &targets);
                        this.sidebar.vgroup_dialog = None;
                        this.persist_vgroups(cx);
                    })),
            )
            .child(
                Button::new("vgroup-toggle-enabled")
                    .secondary()
                    .xsmall()
                    .label(if self.sidebar.vgroups.enabled {
                        "Hide Groups"
                    } else {
                        "Show Groups"
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.sidebar.vgroups.enabled = !this.sidebar.vgroups.enabled;
                        this.persist_vgroups(cx);
                    })),
            )
            .into_any_element()
    }

    fn render_vgroup_dialog_header(&self, target_count: usize, cx: &mut Context<Self>) -> AnyElement {
        let title = if target_count > 1 {
            format!("Move {target_count} Tables to Virtual Group")
        } else {
            "Move Table to Virtual Group".to_owned()
        };
        div()
            .flex()
            .items_center()
            .justify_between()
            .child(div().text_size(tokens::text_ui()).font_semibold().child(title))
            .child(
                Button::new("vgroup-dialog-close")
                    .ghost()
                    .xsmall()
                    .icon(LucideIcon::X)
                    .on_click(cx.listener(|this, _, _, cx| this.close_vgroup_dialog(cx))),
            )
            .into_any_element()
    }

    fn render_vgroup_existing_list(&self, targets: &[String], cx: &mut Context<Self>) -> AnyElement {
        if self.sidebar.vgroups.groups.is_empty() {
            return div()
                .text_size(tokens::text_badge())
                .text_color(cx.theme().muted_foreground)
                .child("No virtual groups yet. Create one below.")
                .into_any_element();
        }
        let mut list = div().flex().flex_col().gap_1();
        for group in &self.sidebar.vgroups.groups {
            list = list.child(self.render_vgroup_existing_row(group, targets, cx));
        }
        list.into_any_element()
    }

    fn render_vgroup_existing_row(
        &self,
        group: &SidebarVirtualGroup,
        targets: &[String],
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let assign_id = group.id.clone();
        let delete_id = group.id.clone();
        let group_name = group.name.clone();
        let assign_targets = targets.to_vec();
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_1p5()
            .px_2()
            .py_1()
            .rounded(tokens::radius_xs())
            .bg(cx.theme().secondary.opacity(0.4))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .text_size(tokens::text_caption())
                    .child(Icon::new(LucideIcon::Folder).xsmall())
                    .child(format!("{} ({})", group.name, group.tables.len())),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(
                        Button::new(format!("vgroup-assign-{}", group.id))
                            .secondary()
                            .xsmall()
                            .label("Move Here")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                assign_tables_to_group(&mut this.sidebar.vgroups, &assign_id, &assign_targets);
                                this.sidebar.expanded_vgroups.insert(assign_id.clone());
                                this.sidebar.vgroup_dialog = None;
                                this.push_toast(
                                    FeedbackLevel::Info,
                                    "Moved to group",
                                    format!("Assigned {} table(s) to {group_name}.", assign_targets.len()),
                                );
                                this.persist_vgroups(cx);
                            })),
                    )
                    .child(
                        Button::new(format!("vgroup-delete-{}", group.id))
                            .ghost()
                            .xsmall()
                            .icon(LucideIcon::Delete)
                            .tooltip("Delete virtual group (tables are kept)")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                delete_virtual_group(&mut this.sidebar.vgroups, &delete_id);
                                this.persist_vgroups(cx);
                            })),
                    ),
            )
            .into_any_element()
    }
}

#[cfg(test)]
#[path = "tests/sidebar_vgroups_tests.rs"]
mod tests;
