//! Policies and grants. Both exist on PostgreSQL only.

use db_pro_core::application::table_design::definition_parser::parse_name_list;
use db_pro_core::domain::table_properties::{GrantSpec, PolicySpec, PUBLIC_ROLE};

use super::structure::comment_field;
use super::{display_names, Field, FormContext, FormValues};

const PERMISSIVE: &str = "PERMISSIVE";
const RESTRICTIVE: &str = "RESTRICTIVE";

pub(super) fn policy_fields(spec: &PolicySpec) -> Vec<Field> {
    let kind = if spec.permissive { PERMISSIVE } else { RESTRICTIVE };
    vec![
        Field::text("name", "Policy Name", &spec.name).placeholder("orders_tenant_isolation"),
        Field::choice(
            "command",
            "Command",
            &spec.command,
            &["ALL", "SELECT", "INSERT", "UPDATE", "DELETE"],
        ),
        Field::choice("policy_kind", "Kind", kind, &[PERMISSIVE, RESTRICTIVE]),
        Field::text("policy_roles", "Target Roles", display_names(&spec.roles)).placeholder("PUBLIC (every role)"),
        Field::code(
            "policy_using",
            "USING Expression (Read / Row Filter)",
            spec.using_expr.as_deref().unwrap_or_default(),
        )
        .placeholder("tenant_id = 1"),
        Field::code(
            "policy_check",
            "WITH CHECK Expression (Write Guard)",
            spec.check_expr.as_deref().unwrap_or_default(),
        )
        .placeholder("Same as USING"),
        comment_field(spec.comment.as_deref()),
    ]
}

pub(super) fn read_policy(values: &FormValues) -> PolicySpec {
    let shown = |id: &str| values.optional(id).filter(|_| super::is_visible(id, values));
    let mut roles = parse_name_list(&values.text("policy_roles"));
    // No role can be called `public`, so either spelling means everyone.
    roles.retain(|role| role != PUBLIC_ROLE && role != "public");
    PolicySpec {
        name: values.text("name"),
        permissive: values.text("policy_kind") != RESTRICTIVE,
        command: values.text("command"),
        roles,
        using_expr: shown("policy_using"),
        check_expr: shown("policy_check"),
        comment: values.optional("comment"),
    }
}

pub(super) fn grant_fields(spec: &GrantSpec, is_new: bool, context: &FormContext) -> Vec<Field> {
    let roles: Vec<_> = std::iter::once(PUBLIC_ROLE)
        .chain(context.roles.iter().map(String::as_str))
        .collect();
    let mut fields = vec![Field::choice("role", "Role", &spec.role, &roles).enabled(is_new)];
    fields.extend(context.privileges.iter().map(|&privilege| {
        let held = spec.privileges.iter().any(|held| held == privilege);
        Field::check(privilege, privilege, held)
    }));
    fields.push(Field::check(
        "grantable",
        "WITH GRANT OPTION: the role may pass these on",
        spec.grantable,
    ));
    fields
}

pub(super) fn read_grant(base: &GrantSpec, values: &FormValues, context: &FormContext) -> GrantSpec {
    // Checked in the server's order, so an untouched form equals its base.
    let kept = base.privileges.iter().filter(|name| values.checked(name)).cloned();
    let added = context
        .privileges
        .iter()
        .filter(|name| values.checked(name) && !base.privileges.iter().any(|held| held == *name))
        .map(|&name| name.to_owned());
    GrantSpec {
        role: values.text("role"),
        privileges: kept.chain(added).collect(),
        grantable: values.checked("grantable"),
    }
}
