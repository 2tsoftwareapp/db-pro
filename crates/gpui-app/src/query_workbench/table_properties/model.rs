//! The objects on the screen, whatever their kind, and the changes staged on them.

use db_pro_core::domain::table_design::{ChangeOptions, ObjectChange, StagedChange, TableChange, TableSection};
use db_pro_core::domain::table_properties::{
    ColumnSpec, ConstraintSpec, ForeignKeySpec, GrantOrigin, GrantProperties, GrantSpec, IndexSpec, PolicySpec,
    RowSecurity, TableProperties, TriggerSpec,
};

/// One table on the screen. A section shows one or two of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum ObjectList {
    Columns,
    Constraints,
    ForeignKeys,
    Inbound,
    Indexes,
    Triggers,
    Statistics,
    Grants,
    Policies,
}

impl ObjectList {
    pub(super) fn of_section(section: TableSection) -> &'static [Self] {
        match section {
            TableSection::Columns => &[Self::Columns],
            TableSection::Constraints => &[Self::Constraints],
            TableSection::ForeignKeys => &[Self::ForeignKeys, Self::Inbound],
            TableSection::Indexes => &[Self::Indexes],
            TableSection::Triggers => &[Self::Triggers],
            TableSection::Statistics => &[Self::Statistics],
            TableSection::Permissions => &[Self::Grants, Self::Policies],
        }
    }

    pub(super) fn section(self) -> TableSection {
        match self {
            Self::Columns => TableSection::Columns,
            Self::Constraints => TableSection::Constraints,
            Self::ForeignKeys | Self::Inbound => TableSection::ForeignKeys,
            Self::Indexes => TableSection::Indexes,
            Self::Triggers => TableSection::Triggers,
            Self::Statistics => TableSection::Statistics,
            Self::Grants | Self::Policies => TableSection::Permissions,
        }
    }

    pub(super) fn title(self) -> &'static str {
        match self {
            Self::Columns => "Columns",
            Self::Constraints => "Constraints",
            Self::ForeignKeys => "Outbound Foreign Keys",
            Self::Inbound => "Inbound References",
            Self::Indexes => "Indexes",
            Self::Triggers => "Triggers",
            Self::Statistics => "Column Statistics",
            Self::Grants => "Role Grants",
            Self::Policies => "Row-Level Security Policies",
        }
    }

    /// Singular name for buttons, or `None` for lists that only report.
    pub(super) fn noun(self) -> Option<&'static str> {
        match self {
            Self::Columns => Some("Column"),
            Self::Constraints => Some("Constraint"),
            Self::ForeignKeys => Some("Foreign Key"),
            Self::Indexes => Some("Index"),
            Self::Triggers => Some("Trigger"),
            Self::Grants => Some("Grant"),
            Self::Policies => Some("Policy"),
            Self::Inbound | Self::Statistics => None,
        }
    }
}

pub(super) fn section_label(section: TableSection) -> &'static str {
    match section {
        TableSection::Columns => "Columns",
        TableSection::Constraints => "Constraints",
        TableSection::ForeignKeys => "Foreign Keys",
        TableSection::Indexes => "Indexes",
        TableSection::Triggers => "Triggers",
        TableSection::Statistics => "Statistics",
        TableSection::Permissions => "Permissions",
    }
}

/// Identifies a row. Staged new objects have no server name yet, so they are numbered.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) struct ObjectKey {
    pub(super) list: ObjectList,
    pub(super) id: ObjectId,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) enum ObjectId {
    Existing(String),
    New(usize),
}

impl ObjectKey {
    pub(super) fn existing(list: ObjectList, name: impl Into<String>) -> Self {
        Self {
            list,
            id: ObjectId::Existing(name.into()),
        }
    }

    pub(super) fn is_new(&self) -> bool {
        matches!(self.id, ObjectId::New(_))
    }
}

/// One role can hold several grants: its own, one it may pass on, and inherited ones.
pub(super) fn grant_id(grant: &GrantProperties) -> String {
    match (grant.origin, &grant.via) {
        (GrantOrigin::Inherited, Some(via)) => format!("{} via {via}", grant.spec.role),
        _ if grant.spec.grantable => format!("{} with grant option", grant.spec.role),
        _ => grant.spec.role.clone(),
    }
}

/// The definition of an object of any kind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum ObjectSpec {
    Column(ColumnSpec),
    Constraint(ConstraintSpec),
    ForeignKey(ForeignKeySpec),
    Index(IndexSpec),
    Trigger(TriggerSpec),
    Policy(PolicySpec),
    Grant(GrantSpec),
}

impl ObjectSpec {
    pub(super) fn name(&self) -> &str {
        match self {
            Self::Column(spec) => &spec.name,
            Self::Constraint(spec) => &spec.name,
            Self::ForeignKey(spec) => &spec.name,
            Self::Index(spec) => &spec.name,
            Self::Trigger(spec) => &spec.name,
            Self::Policy(spec) => &spec.name,
            Self::Grant(spec) => &spec.role,
        }
    }
}

/// The definition the server has for `key`.
pub(super) fn server_spec(table: &TableProperties, key: &ObjectKey) -> Option<ObjectSpec> {
    let ObjectId::Existing(id) = &key.id else {
        return None;
    };
    match key.list {
        ObjectList::Columns => table
            .columns
            .iter()
            .find(|column| column.name == *id)
            .map(|column| ObjectSpec::Column(column.clone())),
        ObjectList::Constraints => table
            .constraints
            .iter()
            .find(|constraint| constraint.spec.name == *id)
            .map(|constraint| ObjectSpec::Constraint(constraint.spec.clone())),
        ObjectList::ForeignKeys => table
            .foreign_keys
            .iter()
            .find(|key| key.spec.name == *id)
            .map(|key| ObjectSpec::ForeignKey(key.spec.clone())),
        ObjectList::Indexes => table
            .indexes
            .iter()
            .find(|index| index.spec.name == *id)
            .map(|index| ObjectSpec::Index(index.spec.clone())),
        ObjectList::Triggers => table
            .triggers
            .iter()
            .find(|trigger| trigger.spec.name == *id)
            .map(|trigger| ObjectSpec::Trigger(trigger.spec.clone())),
        ObjectList::Grants | ObjectList::Policies => server_access_spec(table, key.list, id),
        ObjectList::Inbound | ObjectList::Statistics => None,
    }
}

fn server_access_spec(table: &TableProperties, list: ObjectList, id: &str) -> Option<ObjectSpec> {
    let access = table.access.as_ref()?;
    if list == ObjectList::Policies {
        let policy = access.policies.iter().find(|policy| policy.name == id)?;
        return Some(ObjectSpec::Policy(policy.clone()));
    }
    let grant = access.grants.iter().find(|grant| grant_id(grant) == id)?;
    Some(ObjectSpec::Grant(grant.spec.clone()))
}

/// What the user may do with an object, with the reason when they may not.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct ObjectLocks {
    pub(super) edit: Option<String>,
    pub(super) drop: Option<String>,
}

pub(super) fn object_locks(table: &TableProperties, key: &ObjectKey) -> ObjectLocks {
    let ObjectId::Existing(id) = &key.id else {
        return ObjectLocks::default();
    };
    let locked = |locked: &Option<String>, from_parent: bool| ObjectLocks {
        edit: locked.clone(),
        drop: locked.clone().filter(|_| from_parent),
    };
    let both = |reason: String| ObjectLocks {
        edit: Some(reason.clone()),
        drop: Some(reason),
    };
    match key.list {
        ObjectList::ForeignKeys => table
            .foreign_keys
            .iter()
            .find(|key| key.spec.name == *id)
            .map(|key| locked(&key.locked, key.from_parent)),
        ObjectList::Triggers => table
            .triggers
            .iter()
            .find(|trigger| trigger.spec.name == *id)
            .map(|trigger| locked(&trigger.locked, trigger.from_parent)),
        ObjectList::Indexes => table
            .indexes
            .iter()
            .find(|index| index.spec.name == *id)
            .and_then(|index| index.constraint.as_ref())
            .map(|name| {
                both(format!(
                    "This index backs constraint {name}. Change it under Constraints."
                ))
            }),
        ObjectList::Grants => grant_lock(table, id).map(both),
        _ => None,
    }
    .unwrap_or_default()
}

fn grant_lock(table: &TableProperties, id: &str) -> Option<String> {
    let grants = &table.access.as_ref()?.grants;
    let grant = grants.iter().find(|grant| grant_id(grant) == id)?;
    match grant.origin {
        GrantOrigin::Direct => None,
        GrantOrigin::Owner => Some("The table owner always controls its own privileges.".to_owned()),
        GrantOrigin::Inherited => Some(format!(
            "These privileges come from role {}. Change them there.",
            grant.via.as_deref().unwrap_or("another role")
        )),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum StagedKind {
    Create,
    Edit,
    Drop,
}

impl StagedKind {
    pub(super) fn label(self, list: ObjectList) -> &'static str {
        match self {
            Self::Create if list == ObjectList::Grants => "STAGED GRANT",
            Self::Drop if list == ObjectList::Grants => "STAGED REVOKE",
            Self::Create => "STAGED CREATE",
            Self::Edit => "STAGED EDIT",
            Self::Drop => "STAGED DROP",
        }
    }
}

/// `from` is what the server has and `to` what it should have; either can be missing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct StagedEdit {
    pub(super) key: ObjectKey,
    pub(super) from: Option<ObjectSpec>,
    pub(super) to: Option<ObjectSpec>,
    pub(super) options: ChangeOptions,
}

impl StagedEdit {
    pub(super) fn kind(&self) -> StagedKind {
        match (&self.from, &self.to) {
            (None, _) => StagedKind::Create,
            (Some(_), Some(_)) => StagedKind::Edit,
            (Some(_), None) => StagedKind::Drop,
        }
    }

    pub(super) fn change(&self) -> Option<StagedChange> {
        Some(StagedChange {
            change: table_change(self.from.as_ref(), self.to.as_ref())?,
            options: self.options.clone(),
        })
    }
}

/// Pairs two definitions of the same kind into a change.
fn table_change(from: Option<&ObjectSpec>, to: Option<&ObjectSpec>) -> Option<TableChange> {
    macro_rules! pair {
        ($($kind:ident),+) => {
            match (from, to) {
                $(
                    (None, Some(ObjectSpec::$kind(to))) => {
                        Some(TableChange::$kind(ObjectChange::Create(to.clone())))
                    }
                    (Some(ObjectSpec::$kind(from)), None) => {
                        Some(TableChange::$kind(ObjectChange::Drop(from.clone())))
                    }
                    (Some(ObjectSpec::$kind(from)), Some(ObjectSpec::$kind(to))) => {
                        Some(TableChange::$kind(ObjectChange::Alter { from: from.clone(), to: to.clone() }))
                    }
                )+
                _ => None,
            }
        };
    }
    pair!(Column, Constraint, ForeignKey, Index, Trigger, Policy, Grant)
}

/// Every change waiting for review. An object has at most one.
#[derive(Debug, Default)]
pub(super) struct Staging {
    edits: Vec<StagedEdit>,
    security: Option<(RowSecurity, RowSecurity)>,
    next_new: usize,
}

impl Staging {
    pub(super) fn len(&self) -> usize {
        self.edits.len() + usize::from(self.security.is_some())
    }

    pub(super) fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub(super) fn new_key(&mut self, list: ObjectList) -> ObjectKey {
        self.next_new += 1;
        ObjectKey {
            list,
            id: ObjectId::New(self.next_new),
        }
    }

    pub(super) fn get(&self, key: &ObjectKey) -> Option<&StagedEdit> {
        self.edits.iter().find(|edit| edit.key == *key)
    }

    /// Stages an edit, or takes the staged one back when nothing differs from the server.
    pub(super) fn put(&mut self, edit: StagedEdit) {
        if edit.from == edit.to {
            self.remove(&edit.key);
            return;
        }
        match self.edits.iter_mut().find(|staged| staged.key == edit.key) {
            Some(staged) => *staged = edit,
            None => self.edits.push(edit),
        }
    }

    pub(super) fn remove(&mut self, key: &ObjectKey) {
        self.edits.retain(|edit| edit.key != *key);
    }

    pub(super) fn created_in(&self, list: ObjectList) -> impl Iterator<Item = &StagedEdit> {
        self.edits
            .iter()
            .filter(move |edit| edit.key.list == list && edit.key.is_new())
    }

    pub(super) fn count_in(&self, section: TableSection) -> usize {
        let edits = self.edits.iter().filter(|edit| edit.key.list.section() == section);
        edits.count() + usize::from(section == TableSection::Permissions && self.security.is_some())
    }

    pub(super) fn has_drops(&self) -> bool {
        self.edits.iter().any(|edit| edit.kind() == StagedKind::Drop)
    }

    /// Row-level security as it will be: the staged flags, or the ones on the server.
    pub(super) fn security(&self, server: RowSecurity) -> RowSecurity {
        self.security.map_or(server, |(_, to)| to)
    }

    pub(super) fn set_security(&mut self, server: RowSecurity, to: RowSecurity) {
        self.security = (server != to).then_some((server, to));
    }

    pub(super) fn clear(&mut self) {
        self.edits.clear();
        self.security = None;
    }

    pub(super) fn changes(&self, cascade: bool) -> Vec<StagedChange> {
        let mut changes: Vec<_> = self.edits.iter().filter_map(StagedEdit::change).collect();
        for change in &mut changes {
            change.options.cascade = cascade;
        }
        changes.extend(self.security.map(|(from, to)| StagedChange {
            change: TableChange::RowSecurity { from, to },
            options: ChangeOptions::default(),
        }));
        changes
    }

    /// `3 staged changes (1 create, 2 edit)`.
    pub(super) fn summary(&self) -> String {
        let count = |kind| self.edits.iter().filter(|edit| edit.kind() == kind).count();
        let edits = count(StagedKind::Edit) + usize::from(self.security.is_some());
        let parts: Vec<_> = [
            (count(StagedKind::Create), "create"),
            (edits, "edit"),
            (count(StagedKind::Drop), "drop"),
        ]
        .into_iter()
        .filter(|(count, _)| *count > 0)
        .map(|(count, verb)| format!("{count} {verb}"))
        .collect();
        let noun = if self.len() == 1 { "change" } else { "changes" };
        format!("{} staged {noun} ({})", self.len(), parts.join(", "))
    }
}

#[cfg(test)]
#[path = "tests/model_tests.rs"]
mod tests;
