use std::collections::HashSet;

use super::*;

#[test]
fn every_active_section_is_the_only_selected_item() {
    for active in WorkspaceSection::ALL {
        let selected: Vec<_> = rail_items(active)
            .into_iter()
            .filter_map(|entry| match entry {
                RailEntry::Item(RailItem {
                    section, active: true, ..
                }) => Some(section),
                _ => None,
            })
            .collect();
        assert_eq!(selected, vec![active]);
    }
}

#[test]
fn sections_appear_once_in_primary_then_infrastructure_order() {
    let entries = rail_items(WorkspaceSection::Query);
    assert!(matches!(entries[7], RailEntry::GroupBreak));
    assert_eq!(entries.len(), 14);

    let sections: Vec<_> = entries
        .iter()
        .filter_map(|entry| match entry {
            RailEntry::Item(RailItem { section, .. }) => Some(*section),
            RailEntry::GroupBreak => None,
        })
        .collect();
    assert_eq!(sections.len(), WorkspaceSection::ALL.len());
    for section in WorkspaceSection::ALL {
        assert_eq!(sections.iter().filter(|item| **item == section).count(), 1);
    }
    assert_eq!(sections[..7], PRIMARY_SECTIONS.map(|(section, _, _)| section));
    assert_eq!(sections[7..], INFRA_SECTIONS.map(|(section, _)| section));
}

#[test]
fn labels_shortcuts_and_icons_are_valid() {
    let mut icons = HashSet::new();
    for entry in rail_items(WorkspaceSection::Query) {
        let RailEntry::Item(RailItem {
            section,
            icon,
            label,
            shortcut,
            ..
        }) = entry
        else {
            continue;
        };
        assert!(!label.trim().is_empty());
        assert!(icons.insert(icon), "duplicate icon for {section:?}");
        let command_id = match section {
            WorkspaceSection::Query => Some("section.query"),
            WorkspaceSection::Builder => Some("section.builder"),
            WorkspaceSection::Compare => Some("section.compare"),
            WorkspaceSection::Data => Some("section.data"),
            WorkspaceSection::Files => Some("section.files"),
            WorkspaceSection::Agent => Some("section.agent"),
            WorkspaceSection::Tasks => Some("section.tasks"),
            _ => None,
        };
        let expected = command_id.map(|id| find_command(id).expect("section keybinding exists").default_shortcut);
        assert_eq!(shortcut, expected, "shortcut for {section:?}");
    }
    assert_eq!(icons.len(), WorkspaceSection::ALL.len());
}

#[test]
fn primary_sections_are_work_and_the_rest_infrastructure() {
    let groups: Vec<_> = rail_items(WorkspaceSection::Query)
        .into_iter()
        .filter_map(|entry| match entry {
            RailEntry::Item(RailItem { section, group, .. }) => Some((section, group)),
            RailEntry::GroupBreak => None,
        })
        .collect();
    for (section, _, _) in PRIMARY_SECTIONS {
        assert!(groups.contains(&(section, RailGroup::Work)), "{section:?}");
    }
    for (section, _) in INFRA_SECTIONS {
        assert!(groups.contains(&(section, RailGroup::Infrastructure)), "{section:?}");
    }
}
