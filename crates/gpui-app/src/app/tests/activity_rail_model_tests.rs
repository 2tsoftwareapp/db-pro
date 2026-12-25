use std::collections::HashSet;

use super::*;
use crate::app::i18n::tr;
use crate::app::keybindings::find_command;

fn state(section: WorkspaceSection, surface: WorkbenchSurface) -> RailState {
    RailState {
        section,
        surface,
        is_mongodb: false,
    }
}

fn items(state: RailState) -> Vec<RailItem> {
    let layout = rail_layout(state);
    layout.groups.into_iter().flatten().chain(layout.pinned).collect()
}

fn active(state: RailState) -> Vec<RailTarget> {
    items(state)
        .into_iter()
        .filter(|item| item.active)
        .map(|item| item.target)
        .collect()
}

#[test]
fn every_section_but_the_agent_is_reachable_and_selected_alone() {
    for section in WorkspaceSection::ALL {
        let expected = if section == WorkspaceSection::Agent {
            // The agent is opened by "Ask AI" in the title bar.
            vec![]
        } else {
            vec![RailTarget::Section(section)]
        };
        assert_eq!(active(state(section, WorkbenchSurface::Editor)), expected);
    }
}

#[test]
fn query_surfaces_move_the_selection_only_inside_the_query_section() {
    let history = WorkbenchSurface::Library(LibraryPanel::History);
    assert_eq!(
        active(state(WorkspaceSection::Query, history)),
        vec![RailTarget::Library(LibraryPanel::History)]
    );
    assert_eq!(
        active(state(WorkspaceSection::Query, WorkbenchSurface::Diagram)),
        vec![RailTarget::SchemaDiagram]
    );
    assert_eq!(
        active(state(WorkspaceSection::Backup, WorkbenchSurface::Diagram)),
        vec![RailTarget::Section(WorkspaceSection::Backup)]
    );
}

#[test]
fn icons_labels_and_shortcuts_are_valid_and_unique() {
    let items = items(state(WorkspaceSection::Query, WorkbenchSurface::Editor));
    let mut icons = HashSet::new();
    let mut labels = HashSet::new();
    for item in items {
        assert!(icons.insert(item.icon), "duplicate icon for {:?}", item.target);
        assert!(labels.insert(item.label_key), "duplicate label for {:?}", item.target);
        assert_ne!(tr(item.label_key), item.label_key, "missing translation");
        if let Some(id) = item.command_id {
            assert!(find_command(id).is_some(), "unknown command {id}");
        }
    }
}

#[test]
fn mongodb_disables_every_sql_only_entry() {
    let enabled: Vec<_> = items(RailState {
        is_mongodb: true,
        ..state(WorkspaceSection::Query, WorkbenchSurface::Editor)
    })
    .into_iter()
    .filter(|item| item.enabled)
    .map(|item| item.target)
    .collect();
    assert_eq!(
        enabled,
        vec![
            RailTarget::Section(WorkspaceSection::Query),
            RailTarget::Section(WorkspaceSection::Settings)
        ]
    );
}
