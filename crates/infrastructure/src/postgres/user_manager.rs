use std::sync::Arc;

use async_trait::async_trait;
use db_pro_core::domain::connection::ConnectionHandle;
use db_pro_core::domain::error::DbError;
use db_pro_core::domain::query::{CellValue, QueryParam};
use std::collections::HashMap;

use db_pro_core::domain::user::{
    DatabaseUser, EffectivePrivilege, Privilege, PrivilegeObjectKind, PrivilegeSource, RoleAttributes, RoleMembership,
};
use db_pro_core::ports::{DbConnector, UserManager};
use uuid::Uuid;

fn quote_identifier(value: &str, field: &str) -> Result<String, DbError> {
    if value.trim().is_empty() {
        return Err(DbError::Validation(format!("{field} must not be empty")));
    }
    if value.contains('\0') {
        return Err(DbError::Validation(format!("{field} contains an invalid null byte")));
    }
    Ok(format!(r#""{}""#, value.replace('"', "\"\"")))
}

fn quote_table_privilege(value: &str) -> Result<&'static str, DbError> {
    match value.trim().to_ascii_uppercase().as_str() {
        "ALL" => Ok("ALL"),
        "SELECT" => Ok("SELECT"),
        "INSERT" => Ok("INSERT"),
        "UPDATE" => Ok("UPDATE"),
        "DELETE" => Ok("DELETE"),
        "TRUNCATE" => Ok("TRUNCATE"),
        "REFERENCES" => Ok("REFERENCES"),
        "TRIGGER" => Ok("TRIGGER"),
        _ => Err(DbError::Validation(format!("unsupported table privilege: {value}"))),
    }
}

fn quote_schema_privilege(value: &str) -> Result<&'static str, DbError> {
    match value.trim().to_ascii_uppercase().as_str() {
        "ALL" => Ok("ALL"),
        "USAGE" => Ok("USAGE"),
        "CREATE" => Ok("CREATE"),
        _ => Err(DbError::Unsupported(format!("unsupported schema privilege: {value}"))),
    }
}

fn quote_database_privilege(value: &str) -> Result<&'static str, DbError> {
    match value.trim().to_ascii_uppercase().as_str() {
        "ALL" => Ok("ALL"),
        "CONNECT" => Ok("CONNECT"),
        "CREATE" => Ok("CREATE"),
        "TEMPORARY" | "TEMP" => Ok("TEMPORARY"),
        _ => Err(DbError::Unsupported(format!("unsupported database privilege: {value}"))),
    }
}

fn quote_sequence_privilege(value: &str) -> Result<&'static str, DbError> {
    match value.trim().to_ascii_uppercase().as_str() {
        "ALL" => Ok("ALL"),
        "USAGE" => Ok("USAGE"),
        "SELECT" => Ok("SELECT"),
        "UPDATE" => Ok("UPDATE"),
        _ => Err(DbError::Unsupported(format!("unsupported sequence privilege: {value}"))),
    }
}

fn grant_option_clause(with_grant_option: bool) -> &'static str {
    if with_grant_option {
        " WITH GRANT OPTION"
    } else {
        ""
    }
}

fn quote_privilege_for_kind(kind: PrivilegeObjectKind, value: &str) -> Result<&'static str, DbError> {
    match kind {
        PrivilegeObjectKind::Table => quote_table_privilege(value),
        PrivilegeObjectKind::Schema => quote_schema_privilege(value),
        PrivilegeObjectKind::Database => quote_database_privilege(value),
        PrivilegeObjectKind::Sequence => quote_sequence_privilege(value),
    }
}

/// Dollar-quote a password. Callers must never log the password or returned literal.
fn dollar_quote_password(password: &str) -> Result<String, DbError> {
    if password.is_empty() {
        return Err(DbError::Validation("password must not be empty".into()));
    }
    if password.contains('\0') {
        return Err(DbError::Validation("password contains an invalid null byte".into()));
    }
    for _ in 0..8 {
        let tag = format!("pwd{}", &Uuid::new_v4().simple().to_string()[..12]);
        let open = format!("${tag}$");
        if !password.contains(&open) {
            return Ok(format!("{open}{password}{open}"));
        }
    }
    Err(DbError::Validation("unable to safely encode password literal".into()))
}

pub struct PostgresUserManager {
    connector: Arc<dyn DbConnector>,
}

impl PostgresUserManager {
    pub fn new(connector: Arc<dyn DbConnector>) -> Self {
        Self { connector }
    }
    async fn table_privileges(&self, handle: &ConnectionHandle, role_name: &str) -> Result<Vec<Privilege>, DbError> {
        let table = self
            .connector
            .query(
                handle,
                "SELECT table_schema, table_name, privilege_type \
                 FROM information_schema.role_table_grants \
                 WHERE grantee = $1 \
                 ORDER BY table_schema, table_name, privilege_type",
                &[QueryParam::Text(role_name.to_owned())],
            )
            .await?;
        Ok(table
            .rows
            .into_iter()
            .filter_map(|row| {
                let cells = &row.0;
                Some(Privilege {
                    object_kind: PrivilegeObjectKind::Table,
                    schema: cells.first().and_then(cell_text)?,
                    object_name: cells.get(1).and_then(cell_text)?,
                    privilege_type: cells.get(2).and_then(cell_text)?,
                })
            })
            .collect())
    }

    async fn usage_privileges(&self, handle: &ConnectionHandle, role_name: &str) -> Result<Vec<Privilege>, DbError> {
        let usage = self
            .connector
            .query(
                handle,
                "SELECT object_schema, object_name, object_type, privilege_type \
                 FROM information_schema.usage_privileges \
                 WHERE grantee = $1 \
                 ORDER BY object_type, object_schema, object_name, privilege_type",
                &[QueryParam::Text(role_name.to_owned())],
            )
            .await?;
        Ok(usage
            .rows
            .into_iter()
            .filter_map(|row| {
                let cells = &row.0;
                let object_type = cells.get(2).and_then(cell_text).unwrap_or_default();
                let kind = match object_type.as_str() {
                    "SCHEMA" => PrivilegeObjectKind::Schema,
                    "SEQUENCE" => PrivilegeObjectKind::Sequence,
                    _ => return None,
                };
                let schema = cells.first().and_then(cell_text).unwrap_or_default();
                let object_name = if kind == PrivilegeObjectKind::Schema {
                    schema.clone()
                } else {
                    cells.get(1).and_then(cell_text).unwrap_or_default()
                };
                let privilege_type = cells.get(3).and_then(cell_text).unwrap_or_default();
                Some(Privilege {
                    object_kind: kind,
                    schema,
                    object_name,
                    privilege_type,
                })
            })
            .collect())
    }

    async fn database_privileges(&self, handle: &ConnectionHandle, role_name: &str) -> Result<Vec<Privilege>, DbError> {
        let database = self
            .connector
            .query(
                handle,
                "SELECT d.datname, p.priv \
                 FROM pg_database d \
                 CROSS JOIN (VALUES ('CONNECT'), ('CREATE'), ('TEMPORARY')) AS p(priv) \
                 WHERE NOT d.datistemplate \
                   AND has_database_privilege($1, d.datname, p.priv) \
                 ORDER BY d.datname, p.priv",
                &[QueryParam::Text(role_name.to_owned())],
            )
            .await?;
        Ok(database
            .rows
            .into_iter()
            .filter_map(|row| {
                let cells = &row.0;
                Some(Privilege {
                    object_kind: PrivilegeObjectKind::Database,
                    schema: String::new(),
                    object_name: cells.first().and_then(cell_text)?,
                    privilege_type: cells.get(1).and_then(cell_text)?,
                })
            })
            .collect())
    }
}

fn cell_text(cell: &CellValue) -> Option<String> {
    match cell {
        CellValue::Text(s) => Some(s.clone()),
        CellValue::Null => None,
        other => Some(format!("{other:?}")),
    }
}

fn cell_bool(cell: &CellValue) -> bool {
    matches!(cell, CellValue::Bool(true)) || matches!(cell, CellValue::Text(s) if s == "t" || s == "true")
}

fn cell_i64(cell: &CellValue) -> Option<i64> {
    match cell {
        CellValue::Int64(n) => Some(*n),
        CellValue::Text(s) => s.parse().ok(),
        _ => None,
    }
}

/// One row of a `role_table_grants`/`role_usage_grants` scan joined against
/// the role-membership ancestor closure: who holds the grant (`via_role`,
/// `PUBLIC` for the pseudo-grantee) and how far it is from the inspected role
/// (`0` = the role itself, `999` = `PUBLIC`).
struct AncestorGrant {
    privilege: Privilege,
    via_role: String,
    depth: i64,
    grantor: Option<String>,
    grantable: bool,
}

/// Recursive membership closure (every role the target role is directly or
/// transitively a member of, plus the target role itself at depth 0) joined
/// against `PUBLIC`. Shared by the two effective-grant queries below.
///
/// Only climbs past a role whose own `rolinherit` is true: a `NOINHERIT`
/// role does not automatically pick up its parents' privileges (an explicit
/// `SET ROLE` is required), so neither does anything reported through it.
///
/// Known limitation: PostgreSQL 16's per-membership `pg_auth_members.inherit_option`
/// (which can override a role's own `rolinherit` for one specific membership
/// edge) is not checked here, so a membership granted `WITH INHERIT FALSE`
/// from an otherwise-inheriting role is still reported as inheriting.
/// Excludes PostgreSQL's built-in catalog/information schemas, matching the
/// filter `introspect.rs` already applies to the explorer. Without it, a
/// `PUBLIC` role (every role) resolves hundreds of `information_schema`
/// view grants that have nothing to do with the user's own objects.
fn user_schema_filter(schema_column: &str) -> String {
    format!(
        "{schema_column} NOT IN ('pg_catalog', 'information_schema', 'pg_toast') \
         AND {schema_column} !~ '^pg_(toast_)?temp'"
    )
}

const ANCESTOR_GRANTS_CTE: &str = "WITH RECURSIVE ancestor_roles AS ( \
     SELECT oid, rolname, rolinherit, 0 AS depth FROM pg_catalog.pg_roles WHERE rolname = $1 \
     UNION \
     SELECT parent.oid, parent.rolname, parent.rolinherit, a.depth + 1 \
     FROM ancestor_roles a \
     JOIN pg_catalog.pg_auth_members am ON am.member = a.oid \
     JOIN pg_catalog.pg_roles parent ON parent.oid = am.roleid \
     WHERE a.depth < 16 AND a.rolinherit \
 )";

impl PostgresUserManager {
    async fn ancestor_table_grants(
        &self,
        handle: &ConnectionHandle,
        role_name: &str,
    ) -> Result<Vec<AncestorGrant>, DbError> {
        let schema_filter = user_schema_filter("g.table_schema");
        let sql = format!(
            "{ANCESTOR_GRANTS_CTE} \
             SELECT ancestor_roles.rolname, ancestor_roles.depth, \
                    g.table_schema, g.table_name, g.privilege_type, g.grantor, \
                    (g.is_grantable = 'YES') \
             FROM ancestor_roles \
             JOIN information_schema.role_table_grants g ON g.grantee = ancestor_roles.rolname \
             WHERE {schema_filter} \
             UNION ALL \
             SELECT 'PUBLIC', 999, g.table_schema, g.table_name, g.privilege_type, g.grantor, \
                    (g.is_grantable = 'YES') \
             FROM information_schema.role_table_grants g \
             WHERE g.grantee = 'PUBLIC' AND {schema_filter}"
        );
        let result = self
            .connector
            .query(handle, &sql, &[QueryParam::Text(role_name.to_owned())])
            .await?;
        Ok(result
            .rows
            .into_iter()
            .filter_map(|row| {
                let cells = &row.0;
                Some(AncestorGrant {
                    via_role: cells.first().and_then(cell_text)?,
                    depth: cells.get(1).and_then(cell_i64)?,
                    privilege: Privilege {
                        object_kind: PrivilegeObjectKind::Table,
                        schema: cells.get(2).and_then(cell_text)?,
                        object_name: cells.get(3).and_then(cell_text)?,
                        privilege_type: cells.get(4).and_then(cell_text)?,
                    },
                    grantor: cells.get(5).and_then(cell_text),
                    grantable: cells.get(6).map(cell_bool).unwrap_or(false),
                })
            })
            .collect())
    }

    async fn ancestor_usage_grants(
        &self,
        handle: &ConnectionHandle,
        role_name: &str,
    ) -> Result<Vec<AncestorGrant>, DbError> {
        let schema_filter = user_schema_filter("g.object_schema");
        let sql = format!(
            "{ANCESTOR_GRANTS_CTE} \
             SELECT ancestor_roles.rolname, ancestor_roles.depth, \
                    g.object_schema, g.object_name, g.object_type, g.privilege_type, g.grantor, \
                    (g.is_grantable = 'YES') \
             FROM ancestor_roles \
             JOIN information_schema.usage_privileges g ON g.grantee = ancestor_roles.rolname \
             WHERE {schema_filter} \
             UNION ALL \
             SELECT 'PUBLIC', 999, g.object_schema, g.object_name, g.object_type, g.privilege_type, g.grantor, \
                    (g.is_grantable = 'YES') \
             FROM information_schema.usage_privileges g \
             WHERE g.grantee = 'PUBLIC' AND {schema_filter}"
        );
        let result = self
            .connector
            .query(handle, &sql, &[QueryParam::Text(role_name.to_owned())])
            .await?;
        Ok(result
            .rows
            .into_iter()
            .filter_map(|row| {
                let cells = &row.0;
                let via_role = cells.first().and_then(cell_text)?;
                let depth = cells.get(1).and_then(cell_i64)?;
                let object_type = cells.get(4).and_then(cell_text).unwrap_or_default();
                let kind = match object_type.as_str() {
                    "SCHEMA" => PrivilegeObjectKind::Schema,
                    "SEQUENCE" => PrivilegeObjectKind::Sequence,
                    _ => return None,
                };
                let schema = cells.get(2).and_then(cell_text).unwrap_or_default();
                let object_name = if kind == PrivilegeObjectKind::Schema {
                    schema.clone()
                } else {
                    cells.get(3).and_then(cell_text).unwrap_or_default()
                };
                Some(AncestorGrant {
                    via_role,
                    depth,
                    privilege: Privilege {
                        object_kind: kind,
                        schema,
                        object_name,
                        privilege_type: cells.get(5).and_then(cell_text)?,
                    },
                    grantor: cells.get(6).and_then(cell_text),
                    grantable: cells.get(7).map(cell_bool).unwrap_or(false),
                })
            })
            .collect())
    }
}

/// Key identifying a distinct (object, privilege) pair, independent of source.
type PrivilegeKey = (&'static str, String, String, String);

fn privilege_key(privilege: &Privilege) -> PrivilegeKey {
    (
        privilege.object_kind.as_label(),
        privilege.schema.clone(),
        privilege.object_name.clone(),
        privilege.privilege_type.clone(),
    )
}

/// Keeps, for each distinct (object, privilege) pair, only the
/// closest-to-direct grant: direct (depth 0) beats inherited (depth 1..998)
/// beats `PUBLIC` (depth 999).
fn merge_ancestor_grants(grants: Vec<AncestorGrant>) -> Vec<EffectivePrivilege> {
    let mut best: HashMap<PrivilegeKey, AncestorGrant> = HashMap::new();
    for grant in grants {
        let key = privilege_key(&grant.privilege);
        match best.entry(key) {
            std::collections::hash_map::Entry::Occupied(mut entry) => {
                let existing = entry.get_mut();
                if grant.depth < existing.depth {
                    // A closer grant takes over as the effective source, but a
                    // deeper ancestor's WITH GRANT OPTION still lets the role
                    // grant via that inherited membership, so grantable must be
                    // OR-ed across depths rather than overwritten.
                    let grantable = existing.grantable || grant.grantable;
                    *existing = grant;
                    existing.grantable = grantable;
                } else if grant.depth == existing.depth {
                    // Same depth: two grantors (or two equally-distant ancestor
                    // roles) for the same object/privilege. Keep the grant
                    // option if either row carries it, and break the tie on
                    // via_role so the chosen grantor/via_role is deterministic
                    // rather than depending on SQL row order.
                    existing.grantable = existing.grantable || grant.grantable;
                    if grant.via_role < existing.via_role {
                        existing.via_role = grant.via_role;
                        existing.grantor = grant.grantor;
                    }
                } else {
                    // A deeper grant arriving after a closer one was kept must
                    // still contribute its grantable bit.
                    existing.grantable = existing.grantable || grant.grantable;
                }
            }
            std::collections::hash_map::Entry::Vacant(entry) => {
                entry.insert(grant);
            }
        }
    }
    let mut effective: Vec<EffectivePrivilege> = best
        .into_values()
        .map(|grant| {
            let source = match grant.depth {
                0 => PrivilegeSource::Direct,
                999 => PrivilegeSource::Public,
                _ => PrivilegeSource::Inherited,
            };
            EffectivePrivilege {
                via_role: matches!(source, PrivilegeSource::Inherited).then_some(grant.via_role),
                privilege: grant.privilege,
                source,
                grantor: grant.grantor,
                grantable: grant.grantable,
            }
        })
        .collect();
    effective.sort_by_key(|entry| privilege_key(&entry.privilege));
    effective
}

#[async_trait]
impl UserManager for PostgresUserManager {
    async fn list_users(&self, handle: &ConnectionHandle) -> Result<Vec<DatabaseUser>, DbError> {
        let result = self
            .connector
            .query(
                handle,
                "SELECT rolname, rolsuper, rolcreatedb, rolcreaterole, rolcanlogin \
                 FROM pg_catalog.pg_roles ORDER BY rolname",
                &[],
            )
            .await?;
        Ok(result
            .rows
            .into_iter()
            .filter_map(|row| {
                let cells = &row.0;
                let name = cells.first().and_then(cell_text)?;
                Some(DatabaseUser {
                    name: name.clone(),
                    is_super: cells.get(1).map(cell_bool).unwrap_or(false),
                    can_create_db: cells.get(2).map(cell_bool).unwrap_or(false),
                    can_create_role: cells.get(3).map(cell_bool).unwrap_or(false),
                    can_login: cells.get(4).map(cell_bool).unwrap_or(false),
                    is_predefined: db_pro_core::domain::user::is_predefined_role_name(&name),
                })
            })
            .collect())
    }

    async fn create_role(&self, handle: &ConnectionHandle, name: &str, login: bool) -> Result<(), DbError> {
        let role = quote_identifier(name, "role name")?;
        let login_clause = if login { "LOGIN" } else { "NOLOGIN" };
        let sql = format!("CREATE ROLE {role} {login_clause}");
        self.connector.execute(handle, &sql, &[]).await?;
        Ok(())
    }

    async fn drop_role(&self, handle: &ConnectionHandle, name: &str) -> Result<(), DbError> {
        let role = quote_identifier(name, "role name")?;
        let sql = format!("DROP ROLE {role}");
        self.connector.execute(handle, &sql, &[]).await?;
        Ok(())
    }

    async fn alter_role(
        &self,
        handle: &ConnectionHandle,
        name: &str,
        attributes: &RoleAttributes,
    ) -> Result<(), DbError> {
        let role = quote_identifier(name, "role name")?;
        let mut clauses = Vec::new();
        if let Some(login) = attributes.login {
            clauses.push(if login { "LOGIN" } else { "NOLOGIN" });
        }
        if let Some(superuser) = attributes.superuser {
            clauses.push(if superuser { "SUPERUSER" } else { "NOSUPERUSER" });
        }
        if let Some(createdb) = attributes.createdb {
            clauses.push(if createdb { "CREATEDB" } else { "NOCREATEDB" });
        }
        if let Some(createrole) = attributes.createrole {
            clauses.push(if createrole { "CREATEROLE" } else { "NOCREATEROLE" });
        }
        if clauses.is_empty() {
            return Err(DbError::Validation("alter role requires at least one attribute".into()));
        }
        let sql = format!("ALTER ROLE {role} WITH {}", clauses.join(" "));
        self.connector.execute(handle, &sql, &[]).await?;
        Ok(())
    }

    async fn update_password(&self, handle: &ConnectionHandle, name: &str, password: &str) -> Result<(), DbError> {
        let role = quote_identifier(name, "role name")?;
        let literal = dollar_quote_password(password)?;
        // Intentionally do not log `literal` or `password`.
        let sql = format!("ALTER ROLE {role} WITH PASSWORD {literal}");
        self.connector.execute(handle, &sql, &[]).await?;
        Ok(())
    }

    async fn list_memberships(&self, handle: &ConnectionHandle, member: &str) -> Result<Vec<RoleMembership>, DbError> {
        let result = self
            .connector
            .query(
                handle,
                "SELECT r.rolname, m.rolname, am.admin_option \
                 FROM pg_auth_members am \
                 JOIN pg_roles r ON r.oid = am.roleid \
                 JOIN pg_roles m ON m.oid = am.member \
                 WHERE m.rolname = $1 \
                 ORDER BY r.rolname",
                &[QueryParam::Text(member.to_owned())],
            )
            .await?;
        Ok(result
            .rows
            .into_iter()
            .filter_map(|row| {
                let cells = &row.0;
                Some(RoleMembership {
                    role: cells.first().and_then(cell_text)?,
                    member: cells.get(1).and_then(cell_text).unwrap_or_else(|| member.to_owned()),
                    admin_option: cells.get(2).map(cell_bool).unwrap_or(false),
                })
            })
            .collect())
    }

    async fn grant_membership(&self, handle: &ConnectionHandle, role: &str, member: &str) -> Result<(), DbError> {
        let role_q = quote_identifier(role, "role")?;
        let member_q = quote_identifier(member, "member")?;
        let sql = format!("GRANT {role_q} TO {member_q}");
        self.connector.execute(handle, &sql, &[]).await?;
        Ok(())
    }

    async fn revoke_membership(&self, handle: &ConnectionHandle, role: &str, member: &str) -> Result<(), DbError> {
        let role_q = quote_identifier(role, "role")?;
        let member_q = quote_identifier(member, "member")?;
        let sql = format!("REVOKE {role_q} FROM {member_q}");
        self.connector.execute(handle, &sql, &[]).await?;
        Ok(())
    }

    async fn list_privileges(&self, handle: &ConnectionHandle, role_name: &str) -> Result<Vec<Privilege>, DbError> {
        let mut privileges = self.table_privileges(handle, role_name).await?;
        privileges.extend(self.usage_privileges(handle, role_name).await?);
        privileges.extend(self.database_privileges(handle, role_name).await?);
        Ok(privileges)
    }

    async fn list_effective_privileges(
        &self,
        handle: &ConnectionHandle,
        role_name: &str,
    ) -> Result<Vec<EffectivePrivilege>, DbError> {
        let mut grants = self.ancestor_table_grants(handle, role_name).await?;
        grants.extend(self.ancestor_usage_grants(handle, role_name).await?);
        Ok(merge_ancestor_grants(grants))
    }

    async fn grant_privilege(
        &self,
        handle: &ConnectionHandle,
        role_name: &str,
        object_kind: PrivilegeObjectKind,
        schema: &str,
        object_name: &str,
        privilege: &str,
        with_grant_option: bool,
    ) -> Result<(), DbError> {
        let privilege = quote_privilege_for_kind(object_kind, privilege)?;
        let role = quote_identifier(role_name, "role name")?;
        let grant_option_clause = grant_option_clause(with_grant_option);
        let sql = match object_kind {
            PrivilegeObjectKind::Table => {
                let schema = quote_identifier(schema, "schema")?;
                let table = quote_identifier(object_name, "table")?;
                format!("GRANT {privilege} ON TABLE {schema}.{table} TO {role}{grant_option_clause}")
            }
            PrivilegeObjectKind::Schema => {
                let schema = quote_identifier(
                    if object_name.trim().is_empty() {
                        schema
                    } else {
                        object_name
                    },
                    "schema",
                )?;
                format!("GRANT {privilege} ON SCHEMA {schema} TO {role}{grant_option_clause}")
            }
            PrivilegeObjectKind::Database => {
                let database = quote_identifier(object_name, "database")?;
                format!("GRANT {privilege} ON DATABASE {database} TO {role}{grant_option_clause}")
            }
            PrivilegeObjectKind::Sequence => {
                let schema = quote_identifier(schema, "schema")?;
                let sequence = quote_identifier(object_name, "sequence")?;
                format!("GRANT {privilege} ON SEQUENCE {schema}.{sequence} TO {role}{grant_option_clause}")
            }
        };
        self.connector.execute(handle, &sql, &[]).await?;
        Ok(())
    }

    async fn revoke_privilege(
        &self,
        handle: &ConnectionHandle,
        role_name: &str,
        object_kind: PrivilegeObjectKind,
        schema: &str,
        object_name: &str,
        privilege: &str,
    ) -> Result<(), DbError> {
        let privilege = quote_privilege_for_kind(object_kind, privilege)?;
        let role = quote_identifier(role_name, "role name")?;
        let sql = match object_kind {
            PrivilegeObjectKind::Table => {
                let schema = quote_identifier(schema, "schema")?;
                let table = quote_identifier(object_name, "table")?;
                format!("REVOKE {privilege} ON TABLE {schema}.{table} FROM {role}")
            }
            PrivilegeObjectKind::Schema => {
                let schema = quote_identifier(
                    if object_name.trim().is_empty() {
                        schema
                    } else {
                        object_name
                    },
                    "schema",
                )?;
                format!("REVOKE {privilege} ON SCHEMA {schema} FROM {role}")
            }
            PrivilegeObjectKind::Database => {
                let database = quote_identifier(object_name, "database")?;
                format!("REVOKE {privilege} ON DATABASE {database} FROM {role}")
            }
            PrivilegeObjectKind::Sequence => {
                let schema = quote_identifier(schema, "schema")?;
                let sequence = quote_identifier(object_name, "sequence")?;
                format!("REVOKE {privilege} ON SEQUENCE {schema}.{sequence} FROM {role}")
            }
        };
        self.connector.execute(handle, &sql, &[]).await?;
        Ok(())
    }
}

#[cfg(test)]
#[path = "tests/user_manager_tests.rs"]
mod tests;
