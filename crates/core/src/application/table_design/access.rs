//! Row-level security, policies and grants. PostgreSQL only.

use super::cascade;
use super::sql_text::{comment_statement, fragment, keyword, quote, require_name, table};
use crate::domain::table_design::{ChangeOptions, DesignPlan, DesignTarget, ObjectChange};
use crate::domain::table_properties::{GrantSpec, PolicySpec, RowSecurity, PUBLIC_ROLE};

/// Privileges a table has. `MAINTAIN` exists from PostgreSQL 17.
pub const TABLE_PRIVILEGES: [&str; 8] = [
    "SELECT",
    "INSERT",
    "UPDATE",
    "DELETE",
    "TRUNCATE",
    "REFERENCES",
    "TRIGGER",
    "MAINTAIN",
];

pub(super) fn plan_row_security(target: &DesignTarget, from: RowSecurity, to: RowSecurity) -> DesignPlan {
    let table = table(target);
    let mut plan = DesignPlan::default();
    if from.enabled != to.enabled {
        let action = if to.enabled { "ENABLE" } else { "DISABLE" };
        plan.transactional
            .push(format!("ALTER TABLE {table} {action} ROW LEVEL SECURITY"));
        plan.notes.push(if to.enabled {
            "Row-level security hides every row from other roles until a policy allows it.".to_owned()
        } else {
            "Turning row-level security off makes every row visible to roles with access.".to_owned()
        });
    }
    if from.forced != to.forced {
        let action = if to.forced { "FORCE" } else { "NO FORCE" };
        plan.transactional
            .push(format!("ALTER TABLE {table} {action} ROW LEVEL SECURITY"));
    }
    plan
}

pub(super) fn plan_policy(target: &DesignTarget, change: &ObjectChange<PolicySpec>) -> Result<DesignPlan, String> {
    let transactional = match change {
        ObjectChange::Create(policy) => create_policy(target, policy)?,
        ObjectChange::Drop(policy) => vec![drop_policy(target, policy)],
        ObjectChange::Alter { from, to } => alter_policy(target, from, to)?,
    };
    Ok(DesignPlan {
        transactional,
        ..DesignPlan::default()
    })
}

/// The command, once the expressions are known to fit it.
fn policy_command(policy: &PolicySpec) -> Result<&'static str, String> {
    let command = keyword(
        &policy.command,
        &["ALL", "SELECT", "INSERT", "UPDATE", "DELETE"],
        "The command",
    )?;
    if command == "INSERT" && policy.using_expr.is_some() {
        return Err("an INSERT policy takes a check expression only".to_owned());
    }
    if matches!(command, "SELECT" | "DELETE") && policy.check_expr.is_some() {
        return Err(format!("a {command} policy takes a USING expression only"));
    }
    Ok(command)
}

fn create_policy(target: &DesignTarget, policy: &PolicySpec) -> Result<Vec<String>, String> {
    let command = policy_command(policy)?;
    let kind = if policy.permissive { "PERMISSIVE" } else { "RESTRICTIVE" };
    let mut sql = format!(
        "CREATE POLICY {} ON {} AS {kind} FOR {command} TO {}",
        quote(target, require_name(&policy.name, "Policy")?),
        table(target),
        policy_roles(target, policy)
    );
    sql += &policy_expressions(target, policy)?;
    let mut statements = vec![sql];
    statements.extend(policy_comment(target, policy, None));
    Ok(statements)
}

fn policy_expressions(target: &DesignTarget, policy: &PolicySpec) -> Result<String, String> {
    let mut sql = String::new();
    if let Some(using) = &policy.using_expr {
        sql += &format!(" USING ({})", fragment(target, using, "The USING expression")?);
    }
    if let Some(check) = &policy.check_expr {
        sql += &format!(" WITH CHECK ({})", fragment(target, check, "The check expression")?);
    }
    Ok(sql)
}

fn policy_roles(target: &DesignTarget, policy: &PolicySpec) -> String {
    if policy.roles.is_empty() {
        return PUBLIC_ROLE.to_owned();
    }
    let roles: Vec<_> = policy.roles.iter().map(|name| role(target, name)).collect();
    roles.join(", ")
}

/// The server reserves the lower-case spelling, so `"Public"` is a real role.
fn is_public(name: &str) -> bool {
    name == PUBLIC_ROLE || name == "public"
}

/// `PUBLIC` is a keyword; every other role is a name.
fn role(target: &DesignTarget, name: &str) -> String {
    if is_public(name) {
        PUBLIC_ROLE.to_owned()
    } else {
        quote(target, name)
    }
}

fn drop_policy(target: &DesignTarget, policy: &PolicySpec) -> String {
    format!("DROP POLICY {} ON {}", quote(target, &policy.name), table(target))
}

fn alter_policy(target: &DesignTarget, from: &PolicySpec, to: &PolicySpec) -> Result<Vec<String>, String> {
    require_name(&to.name, "Policy")?;
    // ALTER POLICY cannot change the command or kind, nor take an expression away.
    let replace = from.command != to.command
        || from.permissive != to.permissive
        || (from.using_expr.is_some() && to.using_expr.is_none())
        || (from.check_expr.is_some() && to.check_expr.is_none());
    if replace {
        let mut statements = vec![drop_policy(target, from)];
        statements.extend(create_policy(target, to)?);
        return Ok(statements);
    }
    policy_command(to)?;
    let on_table = format!("ON {}", table(target));
    let old_name = quote(target, &from.name);
    let mut statements = Vec::new();
    if from.roles != to.roles || from.using_expr != to.using_expr || from.check_expr != to.check_expr {
        statements.push(format!(
            "ALTER POLICY {old_name} {on_table} TO {}{}",
            policy_roles(target, to),
            policy_expressions(target, to)?
        ));
    }
    if from.name != to.name {
        statements.push(format!(
            "ALTER POLICY {old_name} {on_table} RENAME TO {}",
            quote(target, &to.name)
        ));
    }
    statements.extend(policy_comment(target, to, from.comment.as_deref()));
    Ok(statements)
}

fn policy_comment(target: &DesignTarget, policy: &PolicySpec, before: Option<&str>) -> Option<String> {
    let object = format!("POLICY {} ON {}", quote(target, &policy.name), table(target));
    comment_statement(&object, before, policy.comment.as_deref())
}

pub(super) fn plan_grant(
    target: &DesignTarget,
    change: &ObjectChange<GrantSpec>,
    options: &ChangeOptions,
) -> Result<DesignPlan, String> {
    let transactional = match change {
        ObjectChange::Create(to) => vec![grant(target, to, &to.privileges)?],
        ObjectChange::Drop(from) => vec![revoke(target, from, &from.privileges, "", options)?],
        ObjectChange::Alter { from, to } => alter_grant(target, from, to, options)?,
    };
    Ok(DesignPlan {
        transactional,
        ..DesignPlan::default()
    })
}

fn alter_grant(
    target: &DesignTarget,
    from: &GrantSpec,
    to: &GrantSpec,
    options: &ChangeOptions,
) -> Result<Vec<String>, String> {
    if from.role != to.role {
        return Err("a grant belongs to its role. Add a new grant for the other role".to_owned());
    }
    let missing_from = |list: &[String], other: &[String]| -> Vec<String> {
        list.iter().filter(|name| !other.contains(name)).cloned().collect()
    };
    let removed = missing_from(&from.privileges, &to.privileges);
    let added = missing_from(&to.privileges, &from.privileges);
    let kept = missing_from(&from.privileges, &removed);
    let mut statements = Vec::new();
    if !removed.is_empty() {
        statements.push(revoke(target, from, &removed, "", options)?);
    }
    if from.grantable && !to.grantable && !kept.is_empty() {
        statements.push(revoke(target, from, &kept, "GRANT OPTION FOR ", options)?);
    }
    let granted = if to.grantable && !from.grantable {
        to.privileges.clone()
    } else {
        added
    };
    if !granted.is_empty() {
        statements.push(grant(target, to, &granted)?);
    }
    Ok(statements)
}

fn grant(target: &DesignTarget, spec: &GrantSpec, privileges: &[String]) -> Result<String, String> {
    require_name(&spec.role, "Role")?;
    if spec.grantable && is_public(&spec.role) {
        return Err("the grant option cannot be given to PUBLIC".to_owned());
    }
    let option = if spec.grantable { " WITH GRANT OPTION" } else { "" };
    Ok(format!(
        "GRANT {} ON TABLE {} TO {}{option}",
        privilege_list(privileges)?,
        table(target),
        role(target, &spec.role)
    ))
}

fn revoke(
    target: &DesignTarget,
    spec: &GrantSpec,
    privileges: &[String],
    prefix: &str,
    options: &ChangeOptions,
) -> Result<String, String> {
    Ok(format!(
        "REVOKE {prefix}{} ON TABLE {} FROM {}{}",
        privilege_list(privileges)?,
        table(target),
        role(target, &spec.role),
        cascade(options)
    ))
}

fn privilege_list(privileges: &[String]) -> Result<String, String> {
    if privileges.is_empty() {
        return Err("at least one privilege is required".to_owned());
    }
    let names: Result<Vec<_>, _> = privileges
        .iter()
        .map(|name| keyword(name, &TABLE_PRIVILEGES, "A privilege"))
        .collect();
    names.map(|names| names.join(", "))
}
