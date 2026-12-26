//! Turns staged table changes into SQL, and reads definitions back from catalog text.

mod access;
mod columns;
mod constraints;
pub mod definition_parser;
mod indexes;
mod introspected;
mod sql_text;
mod triggers;

pub use access::TABLE_PRIVILEGES;
pub use constraints::REFERENTIAL_ACTIONS;
pub use introspected::properties_from_introspection;

use crate::application::sql_policy::split_statements_for_driver;
use crate::domain::table_design::{
    ChangeOptions, DesignPlan, DesignTarget, ObjectChange, StagedChange, TableChange, TableSection,
};

/// Plans several changes in an order that respects their dependencies.
///
/// Objects are dropped before the columns they use, columns are changed before anything new refers
/// to them, and keys exist before the foreign keys that need them. The error names the change.
pub fn plan_design(target: &DesignTarget, changes: &[StagedChange]) -> Result<DesignPlan, String> {
    let target = with_staged_columns(target, changes);
    let mut ordered: Vec<&StagedChange> = changes.iter().collect();
    ordered.sort_by_key(|staged| phase(&staged.change));
    let mut plan = DesignPlan::default();
    for staged in ordered {
        let part =
            plan_change(&target, staged).map_err(|reason| format!("{}: {reason}", change_label(&staged.change)))?;
        plan.transactional.extend(part.transactional);
        plan.standalone.extend(part.standalone);
        plan.destructive |= part.destructive;
        for note in part.notes {
            if !plan.notes.contains(&note) {
                plan.notes.push(note);
            }
        }
    }
    Ok(plan)
}

/// Refreshes the planner statistics of the table.
pub fn plan_analyze(target: &DesignTarget) -> Result<DesignPlan, String> {
    if let Some(blocker) = TableSection::Statistics.edit_blocker(target.driver) {
        return Err(blocker.to_owned());
    }
    Ok(DesignPlan {
        transactional: vec![format!("ANALYZE {}", sql_text::table(target))],
        ..DesignPlan::default()
    })
}

/// Plans one change on its own.
fn plan_change(target: &DesignTarget, staged: &StagedChange) -> Result<DesignPlan, String> {
    if let Some(blocker) = section_of(&staged.change).edit_blocker(target.driver) {
        return Err(blocker.to_owned());
    }
    let options = &staged.options;
    let mut plan = match &staged.change {
        TableChange::Column(change) => columns::plan(target, change, options),
        TableChange::Constraint(change) => constraints::plan_constraint(target, change, options),
        TableChange::ForeignKey(change) => constraints::plan_foreign_key(target, change, options),
        TableChange::Index(change) => indexes::plan(target, change, options),
        TableChange::Trigger(change) => triggers::plan(target, change, options),
        TableChange::Policy(change) => access::plan_policy(target, change),
        TableChange::Grant(change) => access::plan_grant(target, change, options),
        TableChange::RowSecurity { from, to } => Ok(access::plan_row_security(target, *from, *to)),
    }?;
    plan.destructive |= is_drop(&staged.change);
    ensure_single_statements(target, &plan)?;
    Ok(plan)
}

/// Every generated statement must stay one statement, whatever text went into it.
fn ensure_single_statements(target: &DesignTarget, plan: &DesignPlan) -> Result<(), String> {
    let intact = plan
        .transactional
        .iter()
        .chain(&plan.standalone)
        .all(|sql| split_statements_for_driver(sql, target.driver).len() == 1);
    intact
        .then_some(())
        .ok_or_else(|| "the text would run as more than one statement".to_owned())
}

/// The columns as they are once the staged column changes have run.
fn with_staged_columns(target: &DesignTarget, changes: &[StagedChange]) -> DesignTarget {
    let mut target = target.clone();
    for staged in changes {
        let TableChange::Column(change) = &staged.change else {
            continue;
        };
        match change {
            ObjectChange::Create(column) => target.columns.push(column.name.clone()),
            ObjectChange::Drop(column) => target.columns.retain(|name| *name != column.name),
            ObjectChange::Alter { from, to } => {
                for name in target.columns.iter_mut().filter(|name| **name == from.name) {
                    name.clone_from(&to.name);
                }
            }
        }
    }
    target
}

fn phase(change: &TableChange) -> u8 {
    match (change, is_drop(change)) {
        (TableChange::Column(_), false) => 2,
        (TableChange::Column(_), true) => 3,
        // Foreign keys go first: they depend on the keys that constraints and indexes provide.
        (TableChange::ForeignKey(_), true) => 0,
        (_, true) => 1,
        (TableChange::Constraint(_) | TableChange::Index(_), false) => 4,
        (TableChange::ForeignKey(_) | TableChange::Trigger(_), false) => 5,
        (TableChange::Policy(_) | TableChange::Grant(_), false) => 6,
        (TableChange::RowSecurity { .. }, _) => 7,
    }
}

fn is_drop(change: &TableChange) -> bool {
    match change {
        TableChange::Column(change) => matches!(change, ObjectChange::Drop(_)),
        TableChange::Constraint(change) => matches!(change, ObjectChange::Drop(_)),
        TableChange::ForeignKey(change) => matches!(change, ObjectChange::Drop(_)),
        TableChange::Index(change) => matches!(change, ObjectChange::Drop(_)),
        TableChange::Trigger(change) => matches!(change, ObjectChange::Drop(_)),
        TableChange::Policy(change) => matches!(change, ObjectChange::Drop(_)),
        TableChange::Grant(change) => matches!(change, ObjectChange::Drop(_)),
        TableChange::RowSecurity { .. } => false,
    }
}

fn section_of(change: &TableChange) -> TableSection {
    match change {
        TableChange::Column(_) => TableSection::Columns,
        TableChange::Constraint(_) => TableSection::Constraints,
        TableChange::ForeignKey(_) => TableSection::ForeignKeys,
        TableChange::Index(_) => TableSection::Indexes,
        TableChange::Trigger(_) => TableSection::Triggers,
        TableChange::Policy(_) | TableChange::Grant(_) | TableChange::RowSecurity { .. } => TableSection::Permissions,
    }
}

/// `Index orders_idx`, for messages about one change of several.
fn change_label(change: &TableChange) -> String {
    fn current<T>(change: &ObjectChange<T>) -> &T {
        match change {
            ObjectChange::Create(object) | ObjectChange::Drop(object) | ObjectChange::Alter { from: object, .. } => {
                object
            }
        }
    }
    match change {
        TableChange::Column(change) => format!("Column {}", current(change).name),
        TableChange::Constraint(change) => format!("Constraint {}", current(change).name),
        TableChange::ForeignKey(change) => format!("Foreign key {}", current(change).name),
        TableChange::Index(change) => format!("Index {}", current(change).name),
        TableChange::Trigger(change) => format!("Trigger {}", current(change).name),
        TableChange::Policy(change) => format!("Policy {}", current(change).name),
        TableChange::Grant(change) => format!("Grant to {}", current(change).role),
        TableChange::RowSecurity { .. } => "Row-level security".to_owned(),
    }
}

/// `CASCADE` for a drop, or nothing.
fn cascade(options: &ChangeOptions) -> &'static str {
    if options.cascade {
        " CASCADE"
    } else {
        ""
    }
}

#[cfg(test)]
#[path = "tests/table_design_tests.rs"]
mod tests;
