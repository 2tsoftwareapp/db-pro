use crate::application::ddl_builder::{self, ColumnAlterDef, ColumnDef};
use crate::domain::connection::DriverType;
use crate::domain::object_mutation::*;
use crate::domain::safety::single_expression_fragment;
use crate::ports::SqlDialect;

pub(super) fn build_statements(
    request: &ObjectMutationRequest,
    dialect: &dyn SqlDialect,
) -> Result<Vec<String>, MutationError> {
    match &request.definition {
        ObjectDefinition::Table(_) | ObjectDefinition::Column(_) => build_table_column_statements(request, dialect),
        ObjectDefinition::View(_) | ObjectDefinition::MaterializedView(_) => build_view_statements(request, dialect),
        ObjectDefinition::Index(_) => build_index_statements(request, dialect),
        ObjectDefinition::PrimaryKey(_)
        | ObjectDefinition::UniqueConstraint(_)
        | ObjectDefinition::CheckConstraint(_)
        | ObjectDefinition::ForeignKey(_) => build_constraint_statements(request, dialect),
        ObjectDefinition::Trigger(_) => build_trigger_statements(request, dialect),
        ObjectDefinition::Sequence(_) => build_sequence_statements(request, dialect),
        ObjectDefinition::EnumType(_) => build_enum_statements(request, dialect),
        ObjectDefinition::Schema(_) | ObjectDefinition::Database(_) => build_namespace_statements(request, dialect),
        ObjectDefinition::Extension(_) => build_extension_statements(request, dialect),
        ObjectDefinition::Comment(_) => build_comment_statements(request, dialect),
        ObjectDefinition::Partition(_) => build_partition_statements(request, dialect),
        ObjectDefinition::Routine(_) => build_routine_statements(request, dialect),
        ObjectDefinition::RlsPolicy(_) | ObjectDefinition::TableRls(_) => build_rls_statements(request, dialect),
        ObjectDefinition::DomainType(_) | ObjectDefinition::Empty => Err(unsupported(request)),
    }
}

fn unsupported(request: &ObjectMutationRequest) -> MutationError {
    MutationError::Unsupported {
        capability: format!("{:?}", request.action),
        reason: format!("no DDL builder for {:?} + {:?}", request.definition, request.action),
    }
}

fn build_table_column_statements(
    request: &ObjectMutationRequest,
    dialect: &dyn SqlDialect,
) -> Result<Vec<String>, MutationError> {
    match (&request.definition, request.action) {
        (ObjectDefinition::Table(def), ObjectAction::Create | ObjectAction::Alter) if !def.baseline.is_empty() => {
            Ok(alter_existing_table(dialect, &request.driver, def))
        }
        (ObjectDefinition::Table(def), ObjectAction::Create) => {
            let cols: Vec<ColumnDef> = def
                .columns
                .iter()
                .map(|c| ColumnDef {
                    name: c.name.clone(),
                    data_type: c.data_type.clone(),
                    nullable: c.nullable,
                    default: c.default.clone(),
                    is_pk: c.is_pk,
                })
                .collect();
            Ok(vec![ddl_builder::build_create_table(
                dialect,
                &def.schema,
                &def.name,
                &cols,
            )
            .map_err(MutationError::Build)?])
        }
        (ObjectDefinition::Table(def), ObjectAction::Drop) => {
            Ok(vec![ddl_builder::build_drop_table(dialect, &def.schema, &def.name)])
        }
        (ObjectDefinition::Column(def), ObjectAction::Create) => Ok(vec![ddl_builder::build_alter_table_add_column(
            dialect,
            &def.schema,
            &def.table,
            &ColumnDef {
                name: def.name.clone(),
                data_type: def.data_type.clone(),
                nullable: def.nullable,
                default: def.default.clone(),
                is_pk: false,
            },
        )
        .map_err(MutationError::Build)?]),
        (ObjectDefinition::Column(def), ObjectAction::Drop) => Ok(vec![ddl_builder::build_alter_table_drop_column(
            dialect,
            &def.schema,
            &def.table,
            &def.name,
        )]),
        (ObjectDefinition::Column(def), ObjectAction::Rename) => {
            let new_name = def.new_name.as_deref().unwrap_or(&def.name);
            Ok(vec![ddl_builder::build_alter_table_rename_column(
                dialect,
                &def.schema,
                &def.table,
                &def.name,
                new_name,
            )])
        }
        (ObjectDefinition::Column(def), ObjectAction::Alter) => build_column_alter_statements(request, def, dialect),
        _ => Err(unsupported(request)),
    }
}

fn alter_existing_table(dialect: &dyn SqlDialect, driver: &str, def: &TableDefinition) -> Vec<String> {
    let qualified = if def.schema.is_empty() {
        dialect.quote_identifier(&def.name).to_string()
    } else {
        format!(
            "{}.{}",
            dialect.quote_identifier(&def.schema),
            dialect.quote_identifier(&def.name)
        )
    };
    let mysql = {
        let driver = driver.to_ascii_lowercase();
        driver.contains("mysql") || driver.contains("maria")
    };
    let mut statements = Vec::new();
    let mut kept_origins = Vec::new();
    for column in &def.columns {
        let Some(origin) = column.origin_name.as_deref().filter(|name| !name.is_empty()) else {
            if let Ok(add) = ddl_builder::build_alter_table_add_column(
                dialect,
                &def.schema,
                &def.name,
                &ddl_builder::ColumnDef {
                    name: column.name.clone(),
                    data_type: column.data_type.clone(),
                    nullable: column.nullable,
                    default: column.default.clone(),
                    is_pk: false,
                },
            ) {
                statements.push(add);
            }
            continue;
        };
        kept_origins.push(origin.to_owned());
        let current = dialect.quote_identifier(&column.name).to_string();
        if origin != column.name {
            statements.push(ddl_builder::build_alter_table_rename_column(
                dialect,
                &def.schema,
                &def.name,
                origin,
                &column.name,
            ));
        }
        let Some(baseline) = def.baseline.iter().find(|baseline| baseline.name == origin) else {
            continue;
        };
        if mysql {
            if baseline.data_type != column.data_type
                || baseline.nullable != column.nullable
                || baseline.default != column.default
            {
                let mut statement = format!("ALTER TABLE {qualified} MODIFY COLUMN {current} {}", column.data_type);
                if !column.nullable {
                    statement.push_str(" NOT NULL");
                }
                if let Some(default) = column.default.as_deref().filter(|default| !default.is_empty()) {
                    statement.push_str(" DEFAULT ");
                    statement.push_str(default);
                }
                statements.push(statement);
            }
            continue;
        }
        let column_sql = dialect.quote_identifier(&column.name);
        if baseline.data_type != column.data_type {
            statements.push(format!(
                "ALTER TABLE {qualified} ALTER COLUMN {column_sql} TYPE {}",
                column.data_type
            ));
        }
        if baseline.nullable != column.nullable {
            let nullability = if column.nullable {
                "DROP NOT NULL"
            } else {
                "SET NOT NULL"
            };
            statements.push(format!(
                "ALTER TABLE {qualified} ALTER COLUMN {column_sql} {nullability}"
            ));
        }
        if baseline.default != column.default {
            match column.default.as_deref().filter(|default| !default.is_empty()) {
                Some(default) => statements.push(format!(
                    "ALTER TABLE {qualified} ALTER COLUMN {column_sql} SET DEFAULT {default}"
                )),
                None => statements.push(format!(
                    "ALTER TABLE {qualified} ALTER COLUMN {column_sql} DROP DEFAULT"
                )),
            }
        }
    }
    for baseline in &def.baseline {
        if !kept_origins.iter().any(|origin| origin == &baseline.name) {
            statements.push(ddl_builder::build_alter_table_drop_column(
                dialect,
                &def.schema,
                &def.name,
                &baseline.name,
            ));
        }
    }
    statements
}

/// Column ALTER is provider-specific: PostgreSQL combines `TYPE` /
/// `SET|DROP NOT NULL` / `SET|DROP DEFAULT` sub-actions in one `ALTER TABLE`,
/// MySQL restates the full definition via `MODIFY COLUMN`, and SQL Server can
/// only alter type + nullability (defaults are named constraints). SQLite is
/// gated upstream in `unsupported_reason` before builders run.
fn build_column_alter_statements(
    request: &ObjectMutationRequest,
    def: &ColumnDefinition,
    dialect: &dyn SqlDialect,
) -> Result<Vec<String>, MutationError> {
    if def.data_type.trim().is_empty() {
        return Err(MutationError::Validation {
            field: "data_type".to_owned(),
            message: "column type is required to alter a column".to_owned(),
        });
    }
    if def.name.trim().is_empty() || def.table.trim().is_empty() {
        return Err(MutationError::Validation {
            field: "name".to_owned(),
            message: "column and parent table names are required to alter a column".to_owned(),
        });
    }
    let column = ColumnAlterDef {
        name: def.name.clone(),
        data_type: def.data_type.clone(),
        nullable: def.nullable,
        default: def.default.clone(),
    };
    let driver = request.driver.to_ascii_lowercase();
    let statement = if driver.contains("mysql") {
        ddl_builder::build_alter_table_modify_column(dialect, &def.schema, &def.table, &column)
    } else if driver.contains("sqlserver") || driver.contains("sql server") {
        if def.default.is_some() {
            return Err(MutationError::Unsupported {
                capability: "alter_column_default".to_owned(),
                reason: "SQL Server column defaults live in named constraints; changing them is not supported by this ALTER path".to_owned(),
            });
        }
        ddl_builder::build_alter_table_alter_column_sqlserver(dialect, &def.schema, &def.table, &column)
    } else {
        ddl_builder::build_alter_table_alter_column(dialect, &def.schema, &def.table, &column)
    }
    .map_err(MutationError::Build)?;
    Ok(vec![statement])
}

fn build_view_statements(
    request: &ObjectMutationRequest,
    dialect: &dyn SqlDialect,
) -> Result<Vec<String>, MutationError> {
    match (&request.definition, request.action) {
        (ObjectDefinition::View(def), ObjectAction::Create)
        | (ObjectDefinition::MaterializedView(def), ObjectAction::Create)
            if !def.materialized =>
        {
            Ok(vec![ddl_builder::build_create_view(
                dialect,
                &def.schema,
                &def.name,
                &def.select_sql,
            )
            .map_err(MutationError::Build)?])
        }
        (ObjectDefinition::MaterializedView(def), ObjectAction::Create)
        | (ObjectDefinition::View(def), ObjectAction::Create)
            if def.materialized =>
        {
            Ok(vec![ddl_builder::build_create_materialized_view(
                dialect,
                &def.schema,
                &def.name,
                &def.select_sql,
            )
            .map_err(MutationError::Build)?])
        }
        (ObjectDefinition::View(def), ObjectAction::Drop)
        | (ObjectDefinition::MaterializedView(def), ObjectAction::Drop)
            if !def.materialized =>
        {
            Ok(vec![ddl_builder::build_drop_view(dialect, &def.schema, &def.name)])
        }
        (ObjectDefinition::MaterializedView(def), ObjectAction::Drop)
        | (ObjectDefinition::View(def), ObjectAction::Drop)
            if def.materialized =>
        {
            Ok(vec![ddl_builder::build_drop_materialized_view(
                dialect,
                &def.schema,
                &def.name,
            )])
        }
        // A plain view can be redefined in place with CREATE OR REPLACE when the
        // caller asked for it (PostgreSQL only — the request is rejected for
        // other drivers before it reaches this builder, see `unsupported_reason`
        // in object_mutation_service.rs for the SQLite case). Otherwise, and for
        // every materialized view (PostgreSQL has no CREATE OR REPLACE for
        // those), redefining means DROP + CREATE.
        (ObjectDefinition::View(def), ObjectAction::Alter)
        | (ObjectDefinition::MaterializedView(def), ObjectAction::Alter)
            if !def.materialized && def.replace =>
        {
            Ok(vec![ddl_builder::build_create_or_replace_view(
                dialect,
                &def.schema,
                &def.name,
                &def.select_sql,
            )
            .map_err(MutationError::Build)?])
        }
        (ObjectDefinition::View(def), ObjectAction::Alter)
        | (ObjectDefinition::MaterializedView(def), ObjectAction::Alter)
            if !def.materialized =>
        {
            Ok(vec![
                ddl_builder::build_drop_view(dialect, &def.schema, &def.name),
                ddl_builder::build_create_view(dialect, &def.schema, &def.name, &def.select_sql)
                    .map_err(MutationError::Build)?,
            ])
        }
        (ObjectDefinition::MaterializedView(def), ObjectAction::Alter)
        | (ObjectDefinition::View(def), ObjectAction::Alter)
            if def.materialized =>
        {
            Ok(vec![
                ddl_builder::build_drop_materialized_view(dialect, &def.schema, &def.name),
                ddl_builder::build_create_materialized_view(dialect, &def.schema, &def.name, &def.select_sql)
                    .map_err(MutationError::Build)?,
            ])
        }
        (ObjectDefinition::MaterializedView(def), ObjectAction::Refresh) => {
            Ok(vec![ddl_builder::build_refresh_materialized_view(
                dialect,
                &def.schema,
                &def.name,
                def.concurrently,
            )])
        }
        _ => Err(unsupported(request)),
    }
}

fn build_index_statements(
    request: &ObjectMutationRequest,
    dialect: &dyn SqlDialect,
) -> Result<Vec<String>, MutationError> {
    match (&request.definition, request.action) {
        (ObjectDefinition::Index(def), ObjectAction::Create) => Ok(vec![ddl_builder::build_create_index(
            dialect,
            &def.schema,
            &def.table,
            &def.name,
            &def.columns,
            def.unique,
        )]),
        (ObjectDefinition::Index(def), ObjectAction::Drop) => {
            Ok(vec![ddl_builder::build_drop_index(dialect, &def.schema, &def.name)])
        }
        _ => Err(unsupported(request)),
    }
}

fn build_constraint_statements(
    request: &ObjectMutationRequest,
    dialect: &dyn SqlDialect,
) -> Result<Vec<String>, MutationError> {
    match (&request.definition, request.action) {
        (ObjectDefinition::PrimaryKey(def), ObjectAction::Create) => Ok(vec![ddl_builder::build_add_primary_key(
            dialect,
            &def.schema,
            &def.table,
            &def.name,
            &def.columns,
        )]),
        (ObjectDefinition::UniqueConstraint(def), ObjectAction::Create) => Ok(vec![ddl_builder::build_add_unique(
            dialect,
            &def.schema,
            &def.table,
            &def.name,
            &def.columns,
        )]),
        (ObjectDefinition::CheckConstraint(def), ObjectAction::Create) => Ok(vec![ddl_builder::build_add_check(
            dialect,
            &def.schema,
            &def.table,
            &def.name,
            &def.expression,
        )
        .map_err(MutationError::Build)?]),
        (ObjectDefinition::ForeignKey(def), ObjectAction::Create) => Ok(vec![ddl_builder::build_add_foreign_key(
            dialect,
            &def.schema,
            &def.table,
            &def.name,
            &def.columns,
            &def.ref_schema,
            &def.ref_table,
            &def.ref_columns,
            def.on_delete.as_deref(),
            def.on_update.as_deref(),
        )
        .map_err(MutationError::Build)?]),
        (ObjectDefinition::ForeignKey(def), ObjectAction::Drop) => Ok(vec![ddl_builder::build_drop_constraint(
            dialect,
            &def.schema,
            &def.table,
            &def.name,
        )]),
        (ObjectDefinition::PrimaryKey(def), ObjectAction::Drop)
        | (ObjectDefinition::UniqueConstraint(def), ObjectAction::Drop) => {
            Ok(vec![ddl_builder::build_drop_constraint(
                dialect,
                &def.schema,
                &def.table,
                &def.name,
            )])
        }
        (ObjectDefinition::CheckConstraint(def), ObjectAction::Drop) => Ok(vec![ddl_builder::build_drop_constraint(
            dialect,
            &def.schema,
            &def.table,
            &def.name,
        )]),
        _ => Err(unsupported(request)),
    }
}

fn build_trigger_statements(
    request: &ObjectMutationRequest,
    dialect: &dyn SqlDialect,
) -> Result<Vec<String>, MutationError> {
    match (&request.definition, request.action) {
        (ObjectDefinition::Trigger(def), ObjectAction::Create) => Ok(vec![ddl_builder::build_create_trigger(
            dialect,
            &def.schema,
            &def.table,
            &def.name,
            &def.timing,
            &def.event,
            &def.body,
        )
        .map_err(MutationError::Build)?]),
        (ObjectDefinition::Trigger(def), ObjectAction::Drop) => Ok(vec![ddl_builder::build_drop_trigger(
            dialect,
            &def.schema,
            &def.table,
            &def.name,
        )]),
        (ObjectDefinition::Trigger(def), ObjectAction::Enable | ObjectAction::Disable) => {
            Ok(vec![ddl_builder::build_set_trigger_enabled(
                dialect,
                &def.schema,
                &def.table,
                &def.name,
                request.action == ObjectAction::Enable,
            )])
        }
        _ => Err(unsupported(request)),
    }
}

fn build_sequence_statements(
    request: &ObjectMutationRequest,
    dialect: &dyn SqlDialect,
) -> Result<Vec<String>, MutationError> {
    match (&request.definition, request.action) {
        (ObjectDefinition::Sequence(def), ObjectAction::Create) => Ok(vec![ddl_builder::build_create_sequence(
            dialect,
            &def.schema,
            &def.name,
            def.start,
            def.increment,
            def.cycle,
        )]),
        (ObjectDefinition::Sequence(def), ObjectAction::Drop) => {
            Ok(vec![ddl_builder::build_drop_sequence(dialect, &def.schema, &def.name)])
        }
        _ => Err(unsupported(request)),
    }
}

fn build_enum_statements(
    request: &ObjectMutationRequest,
    dialect: &dyn SqlDialect,
) -> Result<Vec<String>, MutationError> {
    match (&request.definition, request.action) {
        (ObjectDefinition::EnumType(def), ObjectAction::Create) => Ok(vec![ddl_builder::build_create_enum(
            dialect,
            &def.schema,
            &def.name,
            &def.values,
        )
        .map_err(MutationError::Build)?]),
        (ObjectDefinition::EnumType(def), ObjectAction::Drop) => {
            Ok(vec![ddl_builder::build_drop_type(dialect, &def.schema, &def.name)])
        }
        _ => Err(unsupported(request)),
    }
}

fn build_namespace_statements(
    request: &ObjectMutationRequest,
    dialect: &dyn SqlDialect,
) -> Result<Vec<String>, MutationError> {
    match (&request.definition, request.action) {
        (ObjectDefinition::Schema(def), ObjectAction::Create) => {
            Ok(vec![ddl_builder::build_create_schema(dialect, &def.name)])
        }
        (ObjectDefinition::Schema(def), ObjectAction::Drop) => Ok(vec![ddl_builder::build_drop_schema(
            dialect,
            &def.name,
            request.options.cascade,
        )]),
        (ObjectDefinition::Database(def), ObjectAction::Create) => {
            Ok(vec![ddl_builder::build_create_database(dialect, &def.name)])
        }
        (ObjectDefinition::Database(def), ObjectAction::Drop) => {
            Ok(vec![ddl_builder::build_drop_database(dialect, &def.name)])
        }
        _ => Err(unsupported(request)),
    }
}

fn build_extension_statements(
    request: &ObjectMutationRequest,
    dialect: &dyn SqlDialect,
) -> Result<Vec<String>, MutationError> {
    match (&request.definition, request.action) {
        (ObjectDefinition::Extension(def), ObjectAction::Create) => Ok(vec![ddl_builder::build_create_extension(
            dialect,
            &def.name,
            def.schema.as_deref(),
        )]),
        (ObjectDefinition::Extension(def), ObjectAction::Drop) => {
            Ok(vec![ddl_builder::build_drop_extension(dialect, &def.name, def.cascade)])
        }
        _ => Err(unsupported(request)),
    }
}

fn build_comment_statements(
    request: &ObjectMutationRequest,
    dialect: &dyn SqlDialect,
) -> Result<Vec<String>, MutationError> {
    match (&request.definition, request.action) {
        (ObjectDefinition::Comment(def), ObjectAction::Comment | ObjectAction::Create) => {
            let kind = object_kind_sql(def.object.kind);
            Ok(vec![ddl_builder::build_comment_on(
                dialect,
                kind,
                def.object.schema.as_deref(),
                &def.object.name,
                def.object.parent.as_deref(),
                def.comment.as_deref(),
            )
            .map_err(MutationError::Build)?])
        }
        _ => Err(unsupported(request)),
    }
}

fn build_partition_statements(
    request: &ObjectMutationRequest,
    dialect: &dyn SqlDialect,
) -> Result<Vec<String>, MutationError> {
    match (&request.definition, request.action) {
        (ObjectDefinition::Partition(def), ObjectAction::Create) => Ok(vec![ddl_builder::build_create_partition(
            dialect,
            &def.schema,
            &def.parent_table,
            &def.name,
            &def.bound_expression,
        )
        .map_err(MutationError::Build)?]),
        _ => Err(unsupported(request)),
    }
}

fn build_routine_statements(
    request: &ObjectMutationRequest,
    dialect: &dyn SqlDialect,
) -> Result<Vec<String>, MutationError> {
    match (&request.definition, request.action) {
        (ObjectDefinition::Routine(def), ObjectAction::Create | ObjectAction::Alter) => {
            Ok(vec![ddl_builder::build_create_routine(
                &def.definition_sql,
                def.replace || request.action == ObjectAction::Alter,
            )
            .map_err(MutationError::Build)?])
        }
        (ObjectDefinition::Routine(def), ObjectAction::Drop) => Ok(vec![ddl_builder::build_drop_routine(
            dialect,
            &def.schema,
            &def.name,
            &def.routine_type,
            &def.identity_arguments,
            request.options.cascade,
            request.options.if_exists,
        )]),
        (ObjectDefinition::Routine(def), ObjectAction::GenerateDdl) => Ok(vec![ddl_builder::build_create_routine(
            &def.definition_sql,
            def.replace,
        )
        .map_err(MutationError::Build)?]),
        _ => Err(unsupported(request)),
    }
}

fn validate_rls_command(command: &str) -> Result<&'static str, MutationError> {
    match command.trim().to_ascii_uppercase().as_str() {
        "ALL" => Ok("ALL"),
        "SELECT" => Ok("SELECT"),
        "INSERT" => Ok("INSERT"),
        "UPDATE" => Ok("UPDATE"),
        "DELETE" => Ok("DELETE"),
        other => Err(MutationError::Validation {
            field: "command".into(),
            message: format!("unsupported RLS policy command: {other}"),
        }),
    }
}

/// RLS `USING`/`WITH CHECK` bodies are pasted verbatim into the generated
/// statement — vet them as a single expression fragment so a stray `;`,
/// comment, or unbalanced paren cannot smuggle a second statement into the
/// batch executor (#507). RLS policies are PostgreSQL-only, so the fragment is
/// scanned with PG string rules.
fn validate_rls_expression(expr: &str, field: &'static str) -> Result<(), MutationError> {
    if single_expression_fragment(expr, DriverType::Postgres) {
        Ok(())
    } else {
        Err(MutationError::Validation {
            field: field.into(),
            message: "expression must be a single SQL expression: no statement separators, comments, or unbalanced parentheses".into(),
        })
    }
}

fn build_rls_statements(
    request: &ObjectMutationRequest,
    dialect: &dyn SqlDialect,
) -> Result<Vec<String>, MutationError> {
    match (&request.definition, request.action) {
        (ObjectDefinition::TableRls(def), ObjectAction::Enable) => {
            let schema = dialect.quote_identifier(&def.schema);
            let table = dialect.quote_identifier(&def.table);
            let sql = if def.force {
                format!("ALTER TABLE {schema}.{table} FORCE ROW LEVEL SECURITY")
            } else {
                format!("ALTER TABLE {schema}.{table} ENABLE ROW LEVEL SECURITY")
            };
            Ok(vec![sql])
        }
        (ObjectDefinition::TableRls(def), ObjectAction::Disable) => {
            let schema = dialect.quote_identifier(&def.schema);
            let table = dialect.quote_identifier(&def.table);
            let sql = if def.force {
                format!("ALTER TABLE {schema}.{table} NO FORCE ROW LEVEL SECURITY")
            } else {
                format!("ALTER TABLE {schema}.{table} DISABLE ROW LEVEL SECURITY")
            };
            Ok(vec![sql])
        }
        (ObjectDefinition::RlsPolicy(def), ObjectAction::Create | ObjectAction::GenerateDdl) => {
            let command = validate_rls_command(&def.command)?;
            let schema = dialect.quote_identifier(&def.schema);
            let table = dialect.quote_identifier(&def.table);
            let name = dialect.quote_identifier(&def.name);
            let permissive = if def.permissive { "PERMISSIVE" } else { "RESTRICTIVE" };
            let roles = if def.roles.is_empty() {
                "PUBLIC".to_owned()
            } else {
                def.roles
                    .iter()
                    .map(|role| dialect.quote_identifier(role))
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            let mut sql = format!("CREATE POLICY {name} ON {schema}.{table} AS {permissive} FOR {command} TO {roles}");
            if let Some(using_expr) = def.using_expr.as_ref().map(|s| s.trim()).filter(|s| !s.is_empty()) {
                // Preserve expression text exactly — do not rewrite — but it must
                // stay a single expression (#507).
                validate_rls_expression(using_expr, "using_expr")?;
                sql.push_str(" USING (");
                sql.push_str(using_expr);
                sql.push(')');
            }
            if let Some(check_expr) = def.with_check_expr.as_ref().map(|s| s.trim()).filter(|s| !s.is_empty()) {
                validate_rls_expression(check_expr, "with_check_expr")?;
                sql.push_str(" WITH CHECK (");
                sql.push_str(check_expr);
                sql.push(')');
            }
            Ok(vec![sql])
        }
        (ObjectDefinition::RlsPolicy(def), ObjectAction::Alter) => {
            let schema = dialect.quote_identifier(&def.schema);
            let table = dialect.quote_identifier(&def.table);
            let name = dialect.quote_identifier(&def.name);
            let mut statements = Vec::new();
            if let Some(new_name) = def.new_name.as_ref().map(|s| s.trim()).filter(|s| !s.is_empty()) {
                let new_name = dialect.quote_identifier(new_name);
                statements.push(format!("ALTER POLICY {name} ON {schema}.{table} RENAME TO {new_name}"));
            }
            let roles = if def.roles.is_empty() {
                "PUBLIC".to_owned()
            } else {
                def.roles
                    .iter()
                    .map(|role| dialect.quote_identifier(role))
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            let mut alter = format!("ALTER POLICY {name} ON {schema}.{table} TO {roles}");
            if let Some(using_expr) = def.using_expr.as_ref().map(|s| s.trim()).filter(|s| !s.is_empty()) {
                validate_rls_expression(using_expr, "using_expr")?;
                alter.push_str(" USING (");
                alter.push_str(using_expr);
                alter.push(')');
            }
            if let Some(check_expr) = def.with_check_expr.as_ref().map(|s| s.trim()).filter(|s| !s.is_empty()) {
                validate_rls_expression(check_expr, "with_check_expr")?;
                alter.push_str(" WITH CHECK (");
                alter.push_str(check_expr);
                alter.push(')');
            }
            // Emit body alter when rename is absent, or when expressions/roles are being updated.
            let has_expr = def.using_expr.as_ref().is_some_and(|s| !s.trim().is_empty())
                || def.with_check_expr.as_ref().is_some_and(|s| !s.trim().is_empty());
            if statements.is_empty() || has_expr || !def.roles.is_empty() {
                statements.push(alter);
            }
            Ok(statements)
        }
        (ObjectDefinition::RlsPolicy(def), ObjectAction::Drop) => {
            let schema = dialect.quote_identifier(&def.schema);
            let table = dialect.quote_identifier(&def.table);
            let name = dialect.quote_identifier(&def.name);
            let if_exists = if request.options.if_exists { "IF EXISTS " } else { "" };
            Ok(vec![format!("DROP POLICY {if_exists}{name} ON {schema}.{table}")])
        }
        _ => Err(unsupported(request)),
    }
}

fn object_kind_sql(kind: ObjectKind) -> &'static str {
    match kind {
        ObjectKind::Table => "TABLE",
        ObjectKind::Column => "COLUMN",
        ObjectKind::View | ObjectKind::MaterializedView => "VIEW",
        ObjectKind::Index => "INDEX",
        ObjectKind::Trigger => "TRIGGER",
        ObjectKind::Sequence => "SEQUENCE",
        ObjectKind::Schema => "SCHEMA",
        ObjectKind::Database => "DATABASE",
        ObjectKind::EnumType | ObjectKind::DomainType | ObjectKind::CompositeType => "TYPE",
        ObjectKind::Routine => "FUNCTION",
        ObjectKind::RlsPolicy => "POLICY",
        _ => "TABLE",
    }
}
