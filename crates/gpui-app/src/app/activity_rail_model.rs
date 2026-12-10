//! Pure activity rail structure and section metadata.

use gpui_kit::assets::IconName;

use super::keybindings::find_command;
use super::workspace_section::WorkspaceSection;

const PRIMARY_SECTIONS: [(WorkspaceSection, IconName, Option<&str>); 7] = [
    (WorkspaceSection::Query, IconName::Terminal, Some("section.query")),
    (WorkspaceSection::Builder, IconName::Blocks, Some("section.builder")),
    (WorkspaceSection::Compare, IconName::GitCompare, Some("section.compare")),
    (WorkspaceSection::Data, IconName::ArrowLeftRight, Some("section.data")),
    (WorkspaceSection::Files, IconName::FolderOpen, Some("section.files")),
    (WorkspaceSection::Agent, IconName::Sparkles, Some("section.agent")),
    (WorkspaceSection::Tasks, IconName::ListTodo, Some("section.tasks")),
];

const INFRA_SECTIONS: [(WorkspaceSection, IconName); 6] = [
    (WorkspaceSection::Monitoring, IconName::Activity),
    (WorkspaceSection::Security, IconName::Shield),
    (WorkspaceSection::Server, IconName::Server),
    (WorkspaceSection::Objects, IconName::Layers),
    (WorkspaceSection::Backup, IconName::Archive),
    (WorkspaceSection::Settings, IconName::Settings),
];

/// Rail half an item belongs to; the view tints icons per group.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RailGroup {
    Work,
    Infrastructure,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct RailItem {
    pub(super) section: WorkspaceSection,
    pub(super) group: RailGroup,
    pub(super) icon: IconName,
    pub(super) label: &'static str,
    pub(super) shortcut: Option<&'static str>,
    pub(super) active: bool,
}

#[derive(Debug, Clone, Copy)]
pub(super) enum RailEntry {
    Item(RailItem),
    GroupBreak,
}

pub(super) fn rail_items(active: WorkspaceSection) -> Vec<RailEntry> {
    let mut entries = Vec::with_capacity(14);
    for (section, icon, command_id) in PRIMARY_SECTIONS {
        entries.push(RailEntry::Item(RailItem {
            section,
            group: RailGroup::Work,
            icon,
            label: section.label(),
            shortcut: command_id.and_then(|id| find_command(id).map(|command| command.default_shortcut)),
            active: section == active,
        }));
    }
    entries.push(RailEntry::GroupBreak);
    for (section, icon) in INFRA_SECTIONS {
        entries.push(RailEntry::Item(RailItem {
            section,
            group: RailGroup::Infrastructure,
            icon,
            label: section.label(),
            shortcut: None,
            active: section == active,
        }));
    }
    entries
}

#[cfg(test)]
#[path = "tests/activity_rail_model_tests.rs"]
mod tests;
