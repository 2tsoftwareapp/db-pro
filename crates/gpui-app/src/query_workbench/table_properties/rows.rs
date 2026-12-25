//! Turns the loaded table and its staged changes into the rows of each list.

use db_pro_core::domain::table_design::TableSection;
use db_pro_core::domain::table_properties::TableProperties;

use super::model::{server_spec, ObjectKey, ObjectList, ObjectSpec, StagedKind, Staging};

mod access;
pub(super) mod reports;
mod structure;

/// Meaning of a color, resolved against the theme when drawn.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Tone {
    #[default]
    Normal,
    Muted,
    Primary,
    Info,
    Special,
    Success,
    Warning,
    Danger,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Cell {
    pub(super) text: String,
    pub(super) tone: Tone,
    pub(super) tag: bool,
}

impl Cell {
    pub(super) fn text(text: impl Into<String>, tone: Tone) -> Self {
        Self {
            text: text.into(),
            tone,
            tag: false,
        }
    }

    pub(super) fn tag(text: impl Into<String>, tone: Tone) -> Self {
        Self {
            tag: true,
            ..Self::text(text, tone)
        }
    }

    pub(super) fn or_dash(text: Option<&str>, tone: Tone) -> Self {
        match text.filter(|text| !text.is_empty()) {
            Some(text) => Self::text(text, tone),
            None => Self::text("—", Tone::Muted),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ListRow {
    pub(super) key: ObjectKey,
    pub(super) cells: Vec<Cell>,
    pub(super) staged: Option<StagedKind>,
    /// Filter chips this row belongs to.
    pub(super) groups: Vec<String>,
}

impl ListRow {
    fn matches(&self, query: &str) -> bool {
        query.is_empty() || self.cells.iter().any(|cell| cell.text.to_lowercase().contains(query))
    }
}

/// Column titles and widths in design pixels. The first column is the object's name.
pub(super) fn columns(list: ObjectList) -> &'static [(&'static str, f32)] {
    match list {
        ObjectList::Columns => &[
            ("Column", 120.),
            ("Data Type", 120.),
            ("Nullability", 90.),
            ("Default", 130.),
            ("Keys", 140.),
            ("Comment", 180.),
        ],
        ObjectList::Constraints => &[
            ("Constraint", 160.),
            ("Type", 100.),
            ("Definition", 160.),
            ("Status", 95.),
            ("Deferral", 85.),
        ],
        ObjectList::ForeignKeys => &[
            ("Constraint", 150.),
            ("Columns", 100.),
            ("References", 150.),
            ("On Update / Delete", 110.),
            ("Status", 90.),
        ],
        ObjectList::Inbound => &[
            ("Child Table", 150.),
            ("Columns", 100.),
            ("Target Columns", 110.),
            ("On Delete", 90.),
            ("Constraint", 150.),
        ],
        ObjectList::Indexes => &[
            ("Index", 170.),
            ("Method", 64.),
            ("Columns / Expression", 170.),
            ("Unique", 70.),
            ("Status", 100.),
            ("Size", 76.),
            ("Scans", 70.),
        ],
        ObjectList::Triggers => &[
            ("Trigger", 140.),
            ("Timing", 70.),
            ("Events", 130.),
            ("For Each", 70.),
            ("Action", 110.),
            ("Status", 80.),
        ],
        ObjectList::Statistics => &[
            ("Column", 120.),
            ("Null", 60.),
            ("Distinct (est.)", 110.),
            ("Avg Width", 80.),
            ("Common Values / Histogram", 230.),
        ],
        ObjectList::Grants => &[
            ("Role", 120.),
            ("Origin", 85.),
            ("Effective Privileges", 275.),
            ("Status", 120.),
        ],
        ObjectList::Policies => &[
            ("Policy", 150.),
            ("Command", 75.),
            ("Roles", 100.),
            ("USING / WITH CHECK", 180.),
            ("Status", 95.),
        ],
    }
}

/// All rows of a list: the objects on the server, then the staged new ones.
pub(super) fn rows(table: &TableProperties, staging: &Staging, list: ObjectList) -> Vec<ListRow> {
    let mut rows = match list {
        ObjectList::Columns => structure::column_rows(table),
        ObjectList::Constraints => structure::constraint_rows(table),
        ObjectList::ForeignKeys => structure::foreign_key_rows(table),
        ObjectList::Inbound => reports::inbound_rows(table),
        ObjectList::Indexes => structure::index_rows(table),
        ObjectList::Triggers => structure::trigger_rows(table),
        ObjectList::Statistics => reports::statistics_rows(table),
        ObjectList::Grants => access::grant_rows(table),
        ObjectList::Policies => access::policy_rows(table),
    };
    for row in &mut rows {
        if let Some(edit) = staging.get(&row.key) {
            // An edited row shows what it will become; a dropped one what is lost.
            if let Some(to) = &edit.to {
                row.cells = spec_cells(table, to);
            }
            mark_staged(row, edit.kind());
        }
    }
    for edit in staging.created_in(list) {
        if let Some(to) = &edit.to {
            let mut row = ListRow {
                key: edit.key.clone(),
                cells: spec_cells(table, to),
                staged: None,
                groups: Vec::new(),
            };
            mark_staged(&mut row, StagedKind::Create);
            rows.push(row);
        }
    }
    rows
}

pub(super) const STAGED_GROUP: &str = "Staged";

fn mark_staged(row: &mut ListRow, kind: StagedKind) {
    let status = columns(row.key.list)
        .iter()
        .position(|(title, _)| matches!(*title, "Status" | "Keys"));
    let tone = match kind {
        StagedKind::Drop => Tone::Danger,
        StagedKind::Create | StagedKind::Edit => Tone::Warning,
    };
    if let Some(cell) = status.and_then(|at| row.cells.get_mut(at)) {
        *cell = Cell::tag(kind.label(row.key.list), tone);
    }
    row.staged = Some(kind);
    row.groups.push(STAGED_GROUP.to_owned());
}

fn spec_cells(table: &TableProperties, spec: &ObjectSpec) -> Vec<Cell> {
    match spec {
        ObjectSpec::Column(spec) => structure::column_cells(table, spec),
        ObjectSpec::Constraint(spec) => structure::constraint_cells(spec),
        ObjectSpec::ForeignKey(spec) => structure::foreign_key_cells(spec, true),
        ObjectSpec::Index(spec) => structure::index_cells(spec),
        ObjectSpec::Trigger(spec) => structure::trigger_cells(spec),
        ObjectSpec::Policy(spec) => access::policy_cells(spec),
        ObjectSpec::Grant(spec) => access::grant_cells(spec),
    }
}

/// Chips above a list with the number of rows behind each, in order of appearance.
pub(super) fn groups(rows: &[ListRow]) -> Vec<(String, usize)> {
    let mut groups: Vec<(String, usize)> = Vec::new();
    for name in rows.iter().flat_map(|row| &row.groups) {
        match groups.iter_mut().find(|(known, _)| known == name) {
            Some((_, count)) => *count += 1,
            None => groups.push((name.clone(), 1)),
        }
    }
    // Staged rows come last wherever the first one was found.
    groups.sort_by_key(|(name, _)| name == STAGED_GROUP);
    groups
}

pub(super) fn filtered(rows: Vec<ListRow>, group: Option<&str>, query: &str) -> Vec<ListRow> {
    let query = query.trim().to_lowercase();
    rows.into_iter()
        .filter(|row| group.is_none_or(|group| row.groups.iter().any(|name| name == group)))
        .filter(|row| row.matches(&query))
        .collect()
}

/// Objects in a section, counted the way its navigation entry shows them.
pub(super) fn section_count(table: &TableProperties, section: TableSection) -> Option<usize> {
    Some(match section {
        TableSection::Columns => table.columns.len(),
        TableSection::Constraints => table.constraints.len(),
        TableSection::ForeignKeys => table.foreign_keys.len(),
        TableSection::Indexes => table.indexes.len(),
        TableSection::Triggers => table.triggers.len(),
        TableSection::Statistics => return None,
        TableSection::Permissions => table.access.as_ref()?.policies.len() + table.access.as_ref()?.grants.len(),
    })
}

/// The definition a row stands for, with staged edits applied.
pub(super) fn current_spec(table: &TableProperties, staging: &Staging, key: &ObjectKey) -> Option<ObjectSpec> {
    match staging.get(key) {
        Some(edit) => edit.to.clone().or_else(|| edit.from.clone()),
        None => server_spec(table, key),
    }
}

#[cfg(test)]
#[path = "tests/rows_tests.rs"]
mod tests;
