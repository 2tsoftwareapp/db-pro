//! Constraints and foreign keys. PostgreSQL only; [`super::plan_change`] turns the others away.

use super::cascade;
use super::sql_text::{
    clause, comment_statement, fragment, keyword, quote, quote_list, require_name, table, table_columns,
};
use crate::domain::table_design::{ChangeOptions, DesignPlan, DesignTarget, ObjectChange};
use crate::domain::table_properties::{ConstraintKind, ConstraintSpec, ForeignKeySpec};

/// `ON UPDATE` and `ON DELETE` actions.
pub const REFERENTIAL_ACTIONS: [&str; 5] = ["NO ACTION", "RESTRICT", "CASCADE", "SET NULL", "SET DEFAULT"];

/// What both kinds have in common once their definition is written out.
struct Constraint<'a> {
    name: &'a str,
    definition: String,
    validated: bool,
    comment: Option<&'a str>,
}

pub(super) fn plan_constraint(
    target: &DesignTarget,
    change: &ObjectChange<ConstraintSpec>,
    options: &ChangeOptions,
) -> Result<DesignPlan, String> {
    match change {
        ObjectChange::Create(spec) => create(target, &constraint(target, spec)?),
        ObjectChange::Drop(spec) => Ok(drop(target, &spec.name, options)),
        ObjectChange::Alter { from, to } => {
            let same = ConstraintSpec {
                name: from.name.clone(),
                validated: from.validated,
                comment: from.comment.clone(),
                ..to.clone()
            } == *from;
            let from = Constraint::unchanged(&from.name, from.validated, from.comment.as_deref());
            alter(target, &from, &constraint(target, to)?, same)
        }
    }
}

pub(super) fn plan_foreign_key(
    target: &DesignTarget,
    change: &ObjectChange<ForeignKeySpec>,
    options: &ChangeOptions,
) -> Result<DesignPlan, String> {
    match change {
        ObjectChange::Create(spec) => create(target, &foreign_key(target, spec)?),
        ObjectChange::Drop(spec) => Ok(drop(target, &spec.name, options)),
        ObjectChange::Alter { from, to } => {
            let same = ForeignKeySpec {
                name: from.name.clone(),
                validated: from.validated,
                comment: from.comment.clone(),
                ..to.clone()
            } == *from;
            let from = Constraint::unchanged(&from.name, from.validated, from.comment.as_deref());
            alter(target, &from, &foreign_key(target, to)?, same)
        }
    }
}

impl<'a> Constraint<'a> {
    fn unchanged(name: &'a str, validated: bool, comment: Option<&'a str>) -> Self {
        Self {
            name,
            definition: String::new(),
            validated,
            comment,
        }
    }
}

fn constraint<'a>(target: &DesignTarget, spec: &'a ConstraintSpec) -> Result<Constraint<'a>, String> {
    let mut definition = match spec.kind {
        ConstraintKind::PrimaryKey | ConstraintKind::Unique => {
            let columns = table_columns(target, &spec.columns)?;
            format!("{}{} ({columns})", spec.kind.sql(), clause(target, &spec.modifier)?)
        }
        ConstraintKind::Check => format!(
            "CHECK ({})",
            fragment(target, &spec.expression, "The check expression")?
        ),
        ConstraintKind::Exclude => format!(
            "EXCLUDE {}",
            fragment(target, &spec.expression, "The exclusion definition")?
        ),
    };
    definition += &clause(target, &spec.options)?;
    if spec.kind == ConstraintKind::Check && spec.deferrable {
        return Err("a check constraint cannot be deferrable".to_owned());
    }
    if spec.kind != ConstraintKind::Check && !spec.validated {
        return Err("only check constraints and foreign keys can skip validation".to_owned());
    }
    definition += deferral(spec.deferrable, spec.initially_deferred);
    Ok(Constraint {
        name: require_name(&spec.name, "Constraint")?,
        definition,
        validated: spec.validated,
        comment: spec.comment.as_deref(),
    })
}

fn foreign_key<'a>(target: &DesignTarget, spec: &'a ForeignKeySpec) -> Result<Constraint<'a>, String> {
    let columns = table_columns(target, &spec.columns)?;
    require_name(&spec.ref_schema, "Referenced schema")?;
    require_name(&spec.ref_table, "Referenced table")?;
    let mut definition = format!(
        "FOREIGN KEY ({columns}) REFERENCES {}.{}",
        quote(target, &spec.ref_schema),
        quote(target, &spec.ref_table)
    );
    if !spec.ref_columns.is_empty() {
        if spec.ref_columns.len() != spec.columns.len() {
            return Err("both sides need the same number of columns".to_owned());
        }
        definition += &format!(" ({})", quote_list(target, &spec.ref_columns));
    }
    definition += &clause(target, &spec.match_clause)?;
    for (event, action) in [("ON UPDATE", &spec.on_update), ("ON DELETE", &spec.on_delete)] {
        let action = if action.trim().is_empty() { "NO ACTION" } else { action };
        let action = keyword(action, &REFERENTIAL_ACTIONS, event)?;
        if action != "NO ACTION" {
            definition += &format!(" {event} {action}");
        }
    }
    definition += deferral(spec.deferrable, spec.initially_deferred);
    Ok(Constraint {
        name: require_name(&spec.name, "Foreign key")?,
        definition,
        validated: spec.validated,
        comment: spec.comment.as_deref(),
    })
}

fn deferral(deferrable: bool, initially_deferred: bool) -> &'static str {
    match (deferrable, initially_deferred) {
        (true, true) => " DEFERRABLE INITIALLY DEFERRED",
        (true, false) => " DEFERRABLE",
        (false, _) => "",
    }
}

fn create(target: &DesignTarget, to: &Constraint<'_>) -> Result<DesignPlan, String> {
    let mut plan = DesignPlan::default();
    let not_valid = if to.validated { "" } else { " NOT VALID" };
    plan.transactional.push(format!(
        "ALTER TABLE {} ADD CONSTRAINT {} {}{not_valid}",
        table(target),
        quote(target, to.name),
        to.definition
    ));
    plan.transactional.extend(comment(target, to, None));
    if !to.validated {
        plan.notes
            .push(format!("{} checks new rows only until it is validated.", to.name));
    }
    Ok(plan)
}

fn drop(target: &DesignTarget, name: &str, options: &ChangeOptions) -> DesignPlan {
    DesignPlan {
        transactional: vec![format!(
            "ALTER TABLE {} DROP CONSTRAINT {}{}",
            table(target),
            quote(target, name),
            cascade(options)
        )],
        ..DesignPlan::default()
    }
}

/// Renames, validates and comments in place; any other edit replaces the constraint.
fn alter(
    target: &DesignTarget,
    from: &Constraint<'_>,
    to: &Constraint<'_>,
    same_definition: bool,
) -> Result<DesignPlan, String> {
    if !same_definition || (from.validated && !to.validated) {
        let mut plan = drop(target, from.name, &ChangeOptions::default());
        let created = create(target, to)?;
        plan.transactional.extend(created.transactional);
        plan.notes.extend(created.notes);
        plan.notes.push(format!(
            "{} is dropped and created again in the same transaction.",
            from.name
        ));
        return Ok(plan);
    }
    let table = table(target);
    let mut plan = DesignPlan::default();
    if from.name != to.name {
        plan.transactional.push(format!(
            "ALTER TABLE {table} RENAME CONSTRAINT {} TO {}",
            quote(target, from.name),
            quote(target, to.name)
        ));
    }
    if !from.validated && to.validated {
        plan.transactional.push(format!(
            "ALTER TABLE {table} VALIDATE CONSTRAINT {}",
            quote(target, to.name)
        ));
    }
    plan.transactional.extend(comment(target, to, from.comment));
    Ok(plan)
}

fn comment(target: &DesignTarget, to: &Constraint<'_>, before: Option<&str>) -> Option<String> {
    let object = format!("CONSTRAINT {} ON {}", quote(target, to.name), table(target));
    comment_statement(&object, before, to.comment)
}
