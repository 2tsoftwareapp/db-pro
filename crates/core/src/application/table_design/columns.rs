use super::cascade;
use super::sql_text::{comment_statement, quote, require_name, single_item, table};
use crate::domain::connection::DriverType;
use crate::domain::table_design::{ChangeOptions, DesignPlan, DesignTarget, ObjectChange};
use crate::domain::table_properties::ColumnSpec;

pub(super) fn plan(
    target: &DesignTarget,
    change: &ObjectChange<ColumnSpec>,
    options: &ChangeOptions,
) -> Result<DesignPlan, String> {
    match change {
        ObjectChange::Create(column) => create(target, column),
        ObjectChange::Drop(column) => Ok(drop(target, column, options)),
        ObjectChange::Alter { from, to } if target.driver == DriverType::SQLite => alter_sqlite(target, from, to),
        ObjectChange::Alter { from, to } => alter(target, from, to, options),
    }
}

fn create(target: &DesignTarget, column: &ColumnSpec) -> Result<DesignPlan, String> {
    let name = require_name(&column.name, "Column")?;
    let mut definition = format!(
        "{} {}",
        quote(target, name),
        single_item(target, &column.data_type, "The type")?
    );
    if let Some(collation) = &column.collation {
        definition += &format!(" COLLATE {}", single_item(target, collation, "The collation")?);
    }
    definition += &value_clause(target, column)?;
    if !column.nullable {
        definition += " NOT NULL";
    }
    let sqlite = target.driver == DriverType::SQLite;
    let fills_rows = column.default.is_some() || column.identity.is_some();
    let mut plan = DesignPlan {
        transactional: vec![format!("ALTER TABLE {} ADD COLUMN {definition}", table(target))],
        ..DesignPlan::default()
    };
    if !column.nullable && !fills_rows {
        if sqlite {
            return Err("SQLite needs a default value for a new NOT NULL column".to_owned());
        }
        plan.notes.push(format!(
            "Adding {name} as NOT NULL without a default fails if the table has rows."
        ));
    }
    if !sqlite {
        plan.transactional.extend(comment(target, column, None));
    }
    Ok(plan)
}

/// Where the value of a new column comes from: identity, generation expression or default.
fn value_clause(target: &DesignTarget, column: &ColumnSpec) -> Result<String, String> {
    let sqlite = target.driver == DriverType::SQLite;
    if let Some(identity) = &column.identity {
        if sqlite {
            return Err("SQLite has no identity columns".to_owned());
        }
        return Ok(format!(" GENERATED {} AS IDENTITY", identity_mode(identity)?));
    }
    match &column.default {
        None if column.generated => Err("a generated column needs an expression".to_owned()),
        None => Ok(String::new()),
        Some(expression) => {
            let expression = single_item(target, expression, "The default")?;
            Ok(match (column.generated, sqlite) {
                // SQLite can only add virtual generated columns to an existing table.
                (true, true) => format!(" GENERATED ALWAYS AS ({expression}) VIRTUAL"),
                (true, false) => format!(" GENERATED ALWAYS AS ({expression}) STORED"),
                (false, _) => format!(" DEFAULT {expression}"),
            })
        }
    }
}

fn identity_mode(identity: &str) -> Result<&'static str, String> {
    super::sql_text::keyword(identity, &["ALWAYS", "BY DEFAULT"], "Identity")
}

fn drop(target: &DesignTarget, column: &ColumnSpec, options: &ChangeOptions) -> DesignPlan {
    let suffix = if target.driver == DriverType::SQLite {
        ""
    } else {
        cascade(options)
    };
    DesignPlan {
        transactional: vec![format!(
            "ALTER TABLE {} DROP COLUMN {}{suffix}",
            table(target),
            quote(target, &column.name)
        )],
        notes: vec![format!("Dropping {} deletes its data in every row.", column.name)],
        ..DesignPlan::default()
    }
}

fn rename(target: &DesignTarget, from: &ColumnSpec, to: &ColumnSpec) -> Result<Option<String>, String> {
    let name = require_name(&to.name, "Column")?;
    Ok((from.name != to.name).then(|| {
        format!(
            "ALTER TABLE {} RENAME COLUMN {} TO {}",
            table(target),
            quote(target, &from.name),
            quote(target, name)
        )
    }))
}

fn alter_sqlite(target: &DesignTarget, from: &ColumnSpec, to: &ColumnSpec) -> Result<DesignPlan, String> {
    let renamed = ColumnSpec {
        name: to.name.clone(),
        ..from.clone()
    };
    if renamed != *to {
        return Err("SQLite can only rename a column. Other changes need a table rebuild".to_owned());
    }
    Ok(DesignPlan {
        transactional: rename(target, from, to)?.into_iter().collect(),
        ..DesignPlan::default()
    })
}

fn alter(
    target: &DesignTarget,
    from: &ColumnSpec,
    to: &ColumnSpec,
    options: &ChangeOptions,
) -> Result<DesignPlan, String> {
    if from.generated != to.generated || (from.generated && from.default != to.default) {
        return Err("a generation expression cannot be changed. Drop the column and add it again".to_owned());
    }
    let retyped = from.data_type != to.data_type || from.collation != to.collation;
    let mut plan = DesignPlan::default();
    plan.transactional.extend(rename(target, from, to)?);
    let mut actions = Vec::new();
    // A default that cannot be cast blocks a type change, so it is taken off first and set again.
    let default_moves = !from.generated && (retyped || from.default != to.default);
    if default_moves && from.default.is_some() && (retyped || to.default.is_none()) {
        actions.push("DROP DEFAULT".to_owned());
    }
    if from.identity.is_some() && to.identity.is_none() {
        actions.push("DROP IDENTITY".to_owned());
    }
    if retyped {
        actions.push(type_action(target, to, options)?);
        plan.notes.push(format!(
            "Changing the type of {} can rewrite the table and blocks it meanwhile.",
            to.name
        ));
    }
    if from.nullable != to.nullable {
        actions.push(if to.nullable { "DROP NOT NULL" } else { "SET NOT NULL" }.to_owned());
    }
    actions.extend(identity_action(from, to)?);
    if let Some(default) = to.default.as_ref().filter(|_| default_moves) {
        actions.push(format!("SET DEFAULT {}", single_item(target, default, "The default")?));
    }
    let column = quote(target, &to.name);
    let prefix = format!("ALTER TABLE {} ALTER COLUMN {column}", table(target));
    plan.transactional
        .extend(actions.iter().map(|action| format!("{prefix} {action}")));
    plan.transactional.extend(comment(target, to, from.comment.as_deref()));
    Ok(plan)
}

fn type_action(target: &DesignTarget, to: &ColumnSpec, options: &ChangeOptions) -> Result<String, String> {
    let mut action = format!("TYPE {}", single_item(target, &to.data_type, "The type")?);
    if let Some(collation) = &to.collation {
        action += &format!(" COLLATE {}", single_item(target, collation, "The collation")?);
    }
    if let Some(using) = &options.using {
        action += &format!(" USING {}", single_item(target, using, "The conversion")?);
    }
    Ok(action)
}

fn identity_action(from: &ColumnSpec, to: &ColumnSpec) -> Result<Option<String>, String> {
    let Some(identity) = to.identity.as_ref().filter(|_| from.identity != to.identity) else {
        return Ok(None);
    };
    let mode = identity_mode(identity)?;
    Ok(Some(if from.identity.is_some() {
        format!("SET GENERATED {mode}")
    } else {
        format!("ADD GENERATED {mode} AS IDENTITY")
    }))
}

fn comment(target: &DesignTarget, column: &ColumnSpec, before: Option<&str>) -> Option<String> {
    let object = format!("COLUMN {}.{}", table(target), quote(target, &column.name));
    comment_statement(&object, before, column.comment.as_deref())
}
