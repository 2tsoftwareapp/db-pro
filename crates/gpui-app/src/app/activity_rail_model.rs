//! Pure activity rail structure: which entries exist, in what order, and which one is active.

use gpui_kit::assets::IconName;

use super::workspace_section::WorkspaceSection;
use crate::query_workbench::{LibraryPanel, WorkbenchSurface};

/// What a rail entry opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RailTarget {
    /// Shows or hides the schema explorer next to the editor.
    Explorer,
    Section(WorkspaceSection),
    /// A drawer of the query editor.
    Library(LibraryPanel),
    SchemaDiagram,
}

/// `(target, icon, locale key, command id of its shortcut)`
type RailSpec = (RailTarget, IconName, &'static str, Option<&'static str>);

const QUERY_ITEMS: [RailSpec; 4] = [
    (
        RailTarget::Explorer,
        IconName::FolderOpen,
        "gpui.rail_explorer",
        Some("view.toggle_sidebar"),
    ),
    (
        RailTarget::Section(WorkspaceSection::Query),
        IconName::Terminal,
        "gpui.section_query",
        Some("section.query"),
    ),
    (
        RailTarget::Library(LibraryPanel::History),
        IconName::Clock,
        "gpui.rail_history",
        None,
    ),
    (
        RailTarget::Library(LibraryPanel::SavedQueries),
        IconName::Bookmark,
        "gpui.rail_saved_queries",
        None,
    ),
];

const TOOL_ITEMS: [RailSpec; 6] = [
    (
        RailTarget::Section(WorkspaceSection::Builder),
        IconName::Blocks,
        "gpui.section_builder",
        Some("section.builder"),
    ),
    (
        RailTarget::Section(WorkspaceSection::Compare),
        IconName::GitCompare,
        "gpui.section_compare",
        Some("section.compare"),
    ),
    (
        RailTarget::Section(WorkspaceSection::Snapshots),
        IconName::Camera,
        "gpui.section_snapshots",
        Some("section.snapshots"),
    ),
    (
        RailTarget::Section(WorkspaceSection::Data),
        IconName::ArrowLeftRight,
        "gpui.section_data",
        Some("section.data"),
    ),
    (
        RailTarget::Section(WorkspaceSection::Files),
        IconName::FileCode,
        "gpui.section_files",
        Some("section.files"),
    ),
    (
        RailTarget::Section(WorkspaceSection::Tasks),
        IconName::ListTodo,
        "gpui.section_tasks",
        Some("section.tasks"),
    ),
];

const ADMIN_ITEMS: [RailSpec; 6] = [
    (
        RailTarget::Section(WorkspaceSection::Monitoring),
        IconName::Activity,
        "gpui.section_monitoring",
        None,
    ),
    (
        RailTarget::Section(WorkspaceSection::Security),
        IconName::Shield,
        "gpui.section_security",
        None,
    ),
    (
        RailTarget::Section(WorkspaceSection::Server),
        IconName::Server,
        "gpui.section_server",
        None,
    ),
    (
        RailTarget::Section(WorkspaceSection::Objects),
        IconName::Layers,
        "gpui.section_objects",
        None,
    ),
    (
        RailTarget::Section(WorkspaceSection::Backup),
        IconName::Archive,
        "gpui.section_backup",
        None,
    ),
    (
        RailTarget::Section(WorkspaceSection::TestCheck),
        IconName::FlaskConical,
        "gpui.section_test_check",
        None,
    ),
];

const PINNED_ITEMS: [RailSpec; 2] = [
    (
        RailTarget::SchemaDiagram,
        IconName::Workflow,
        "gpui.rail_schema_er",
        None,
    ),
    (
        RailTarget::Section(WorkspaceSection::Settings),
        IconName::SlidersHorizontal,
        "gpui.section_settings",
        Some("settings.open"),
    ),
];

/// The part of the workspace state the rail depends on.
#[derive(Debug, Clone, Copy)]
pub(super) struct RailState {
    pub(super) section: WorkspaceSection,
    /// What the query workbench shows; only relevant in the Query section.
    pub(super) surface: WorkbenchSurface,
    pub(super) is_mongodb: bool,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct RailItem {
    pub(super) target: RailTarget,
    pub(super) icon: IconName,
    pub(super) label_key: &'static str,
    pub(super) command_id: Option<&'static str>,
    pub(super) active: bool,
    /// `false` when the connected database has no such surface.
    pub(super) enabled: bool,
}

/// Scrolling groups, separated by a rule, and the entries pinned to the bottom.
pub(super) struct RailLayout {
    pub(super) groups: [Vec<RailItem>; 3],
    pub(super) pinned: Vec<RailItem>,
}

pub(super) fn rail_layout(state: RailState) -> RailLayout {
    let active = active_target(state);
    let build = |specs: &[RailSpec]| -> Vec<RailItem> {
        specs
            .iter()
            .map(|&(target, icon, label_key, command_id)| RailItem {
                target,
                icon,
                label_key,
                command_id,
                active: target == active,
                enabled: !state.is_mongodb || supports_mongodb(target),
            })
            .collect()
    };
    RailLayout {
        groups: [build(&QUERY_ITEMS), build(&TOOL_ITEMS), build(&ADMIN_ITEMS)],
        pinned: build(&PINNED_ITEMS),
    }
}

fn active_target(state: RailState) -> RailTarget {
    if state.section != WorkspaceSection::Query || state.is_mongodb {
        return RailTarget::Section(state.section);
    }
    match state.surface {
        WorkbenchSurface::Diagram => RailTarget::SchemaDiagram,
        WorkbenchSurface::Library(panel) => RailTarget::Library(panel),
        WorkbenchSurface::Editor => RailTarget::Section(WorkspaceSection::Query),
    }
}

/// MongoDB connections only have the document workbench and settings.
fn supports_mongodb(target: RailTarget) -> bool {
    matches!(
        target,
        RailTarget::Section(WorkspaceSection::Query | WorkspaceSection::Settings)
    )
}

#[cfg(test)]
#[path = "tests/activity_rail_model_tests.rs"]
mod tests;
