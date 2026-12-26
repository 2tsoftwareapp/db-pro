//! Rows of the Permissions section.

use db_pro_core::domain::table_properties::{GrantOrigin, GrantSpec, PolicySpec, TableProperties, PUBLIC_ROLE};

use super::super::forms::display_names;
use super::super::model::{grant_id, ObjectKey, ObjectList};
use super::{Cell, ListRow, Tone};

pub(super) fn grant_rows(table: &TableProperties) -> Vec<ListRow> {
    let Some(access) = &table.access else {
        return Vec::new();
    };
    access
        .grants
        .iter()
        .map(|grant| {
            let mut cells = grant_cells(&grant.spec);
            cells[1] = match grant.origin {
                GrantOrigin::Owner => Cell::tag("OWNER", Tone::Warning),
                GrantOrigin::Direct => Cell::tag("DIRECT", Tone::Primary),
                GrantOrigin::Inherited => Cell::tag("INHERITED", Tone::Muted),
            };
            if let Some(via) = &grant.via {
                cells[2].text += &format!(" (via {via})");
            }
            cells[3] = match (access.security.enabled, grant.bypasses_rls) {
                (false, _) => Cell::text("RLS off", Tone::Muted),
                (true, true) => Cell::text("Bypasses RLS", Tone::Warning),
                (true, false) => Cell::text("RLS enforced", Tone::Success),
            };
            ListRow {
                key: ObjectKey::existing(ObjectList::Grants, grant_id(grant)),
                cells,
                staged: None,
                groups: Vec::new(),
            }
        })
        .collect()
}

pub(super) fn grant_cells(spec: &GrantSpec) -> Vec<Cell> {
    let option = if spec.grantable { " + grant option" } else { "" };
    let tone = if spec.role == PUBLIC_ROLE {
        Tone::Warning
    } else {
        Tone::Normal
    };
    vec![
        Cell::text(&spec.role, tone),
        Cell::tag("DIRECT", Tone::Primary),
        Cell::text(format!("{}{option}", spec.privileges.join(", ")), Tone::Normal),
        Cell::text("—", Tone::Muted),
    ]
}

pub(super) fn policy_rows(table: &TableProperties) -> Vec<ListRow> {
    let policies = table.access.iter().flat_map(|access| &access.policies);
    policies
        .map(|policy| ListRow {
            key: ObjectKey::existing(ObjectList::Policies, &policy.name),
            cells: policy_cells(policy),
            staged: None,
            groups: Vec::new(),
        })
        .collect()
}

pub(super) fn policy_cells(spec: &PolicySpec) -> Vec<Cell> {
    let roles = if spec.roles.is_empty() {
        PUBLIC_ROLE.to_owned()
    } else {
        display_names(&spec.roles)
    };
    let expressions: Vec<_> = [("USING", &spec.using_expr), ("CHECK", &spec.check_expr)]
        .into_iter()
        .filter_map(|(clause, expression)| expression.as_ref().map(|expression| format!("{clause} {expression}")))
        .collect();
    vec![
        Cell::text(&spec.name, Tone::Normal),
        Cell::tag(&spec.command, Tone::Special),
        Cell::text(roles, Tone::Primary),
        Cell::or_dash(Some(&expressions.join(" · ")), Tone::Info),
        if spec.permissive {
            Cell::tag("PERMISSIVE", Tone::Success)
        } else {
            Cell::tag("RESTRICTIVE", Tone::Warning)
        },
    ]
}
