//! Table properties from schema introspection alone, for engines without a dedicated reader.

use super::definition_parser::{parse_constraint, parse_index, parse_trigger, unwrap_expression};
use crate::domain::error::DbError;
use crate::domain::schema::{ForeignKey, Index, IndexOrigin, IntrospectResult, Trigger};
use crate::domain::table_properties::{
    ColumnSpec, ColumnStatistics, ConstraintKind, ConstraintProperties, ConstraintSpec, ForeignKeyProperties,
    ForeignKeySpec, InboundReference, IndexProperties, IndexSpec, TableProperties, TriggerMode, TriggerProperties,
    TriggerSpec,
};

pub fn properties_from_introspection(
    introspect: &IntrospectResult,
    schema: &str,
    table: &str,
) -> Result<TableProperties, DbError> {
    if !introspect.tables.iter().any(|t| t.schema == schema && t.name == table) {
        return Err(DbError::NotFound(format!("table {schema}.{table}")));
    }
    let indexes: Vec<_> = introspect
        .indexes
        .iter()
        .filter(|index| index.schema == schema && index.table_name == table)
        .collect();
    let columns = columns(introspect, schema, table);
    Ok(TableProperties {
        schema: schema.to_owned(),
        table: table.to_owned(),
        statistics: columns
            .iter()
            .map(|column| ColumnStatistics {
                column: column.name.clone(),
                ..ColumnStatistics::default()
            })
            .collect(),
        columns,
        constraints: constraints(introspect, schema, table, &indexes),
        foreign_keys: foreign_keys(introspect, schema, table, &indexes),
        inbound: inbound(introspect, schema, table),
        indexes: indexes.into_iter().map(index_properties).collect(),
        triggers: introspect
            .triggers
            .iter()
            .filter(|trigger| trigger.schema == schema && trigger.table_name == table)
            .map(trigger_properties)
            .collect(),
        ..TableProperties::default()
    })
}

fn columns(introspect: &IntrospectResult, schema: &str, table: &str) -> Vec<ColumnSpec> {
    let mut columns: Vec<_> = introspect
        .columns
        .iter()
        .filter(|column| column.schema == schema && column.table_name == table)
        .collect();
    columns.sort_by_key(|column| column.ordinal);
    columns
        .into_iter()
        .map(|column| ColumnSpec {
            name: column.name.clone(),
            data_type: column.data_type.clone(),
            nullable: column.nullable,
            default: column.default.clone(),
            identity: column.is_identity.then(|| "BY DEFAULT".to_owned()),
            generated: column.is_generated,
            collation: None,
            comment: None,
        })
        .collect()
}

fn constraints(
    introspect: &IntrospectResult,
    schema: &str,
    table: &str,
    indexes: &[&Index],
) -> Vec<ConstraintProperties> {
    let key = |name: &str, kind, columns: &[String], index_method: Option<String>| ConstraintProperties {
        spec: ConstraintSpec {
            name: name.to_owned(),
            kind,
            columns: columns.to_vec(),
            validated: true,
            ..ConstraintSpec::default()
        },
        index_method,
    };
    let primary = introspect
        .primary_keys
        .iter()
        .filter(|candidate| candidate.schema == schema && candidate.table_name == table)
        .map(|found| key(&found.constraint_name, ConstraintKind::PrimaryKey, &found.columns, None));
    let unique = indexes
        .iter()
        .filter(|index| index.origin == IndexOrigin::UniqueConstraint)
        .map(|index| {
            let method = Some(index.method.clone()).filter(|method| !method.is_empty());
            key(&index.name, ConstraintKind::Unique, &index.columns, method)
        });
    let checks = introspect
        .check_constraints
        .iter()
        .filter(|check| check.schema == schema && check.table_name == table)
        .map(|check| ConstraintProperties {
            spec: parse_constraint(&check.name, ConstraintKind::Check, &check.definition).unwrap_or_else(|| {
                ConstraintSpec {
                    name: check.name.clone(),
                    expression: unwrap_expression(&check.definition).to_owned(),
                    validated: true,
                    ..ConstraintSpec::default()
                }
            }),
            index_method: None,
        });
    primary.chain(unique).chain(checks).collect()
}

fn foreign_keys(
    introspect: &IntrospectResult,
    schema: &str,
    table: &str,
    indexes: &[&Index],
) -> Vec<ForeignKeyProperties> {
    let primary = introspect
        .primary_keys
        .iter()
        .find(|key| key.schema == schema && key.table_name == table)
        .map(|key| key.columns.as_slice());
    let own = introspect
        .foreign_keys
        .iter()
        .filter(|key| key.schema == schema && key.from_table == table);
    own.map(|key| {
        let leads = |columns: &[String]| {
            columns
                .get(..key.from_columns.len())
                .is_some_and(|head| key.from_columns.iter().all(|column| head.contains(column)))
        };
        let indexed = primary.is_some_and(leads)
            || indexes
                .iter()
                .any(|index| !has_predicate(index) && leads(&index.columns));
        ForeignKeyProperties {
            spec: foreign_key_spec(key),
            indexed,
            locked: None,
            from_parent: false,
        }
    })
    .collect()
}

fn has_predicate(index: &Index) -> bool {
    index.predicate.is_some()
        || parse_index(&index.name, &index.definition).is_some_and(|spec| spec.predicate.is_some())
}

fn foreign_key_spec(key: &ForeignKey) -> ForeignKeySpec {
    let action = |action: &str| {
        if action.is_empty() {
            "NO ACTION".to_owned()
        } else {
            action.to_ascii_uppercase()
        }
    };
    ForeignKeySpec {
        name: key.name.clone(),
        columns: key.from_columns.clone(),
        ref_schema: key.to_schema.clone(),
        ref_table: key.to_table.clone(),
        ref_columns: key.to_columns.clone(),
        on_update: action(&key.on_update),
        on_delete: action(&key.on_delete),
        match_clause: String::new(),
        deferrable: key.deferrable,
        initially_deferred: key.initially_deferred,
        validated: true,
        comment: None,
    }
}

fn inbound(introspect: &IntrospectResult, schema: &str, table: &str) -> Vec<InboundReference> {
    introspect
        .foreign_keys
        .iter()
        .filter(|key| key.to_schema == schema && key.to_table == table)
        .map(|key| InboundReference {
            name: key.name.clone(),
            schema: key.schema.clone(),
            table: key.from_table.clone(),
            columns: key.from_columns.clone(),
            ref_columns: key.to_columns.clone(),
            on_delete: foreign_key_spec(key).on_delete,
        })
        .collect()
}

fn index_properties(index: &Index) -> IndexProperties {
    IndexProperties {
        spec: parse_index(&index.name, &index.definition).unwrap_or_else(|| IndexSpec {
            name: index.name.clone(),
            method: index.method.clone(),
            keys: index.columns.join(", "),
            unique: index.unique,
            predicate: index.predicate.clone(),
            ..IndexSpec::default()
        }),
        definition: index.definition.clone(),
        primary: index.primary,
        valid: true,
        constraint: (index.origin == IndexOrigin::UniqueConstraint).then(|| index.name.clone()),
        bytes: None,
        scans: None,
    }
}

fn trigger_properties(trigger: &Trigger) -> TriggerProperties {
    let parsed = parse_trigger(&trigger.name, &trigger.definition);
    TriggerProperties {
        locked: parsed
            .is_none()
            .then(|| "The definition of this trigger could not be read.".to_owned()),
        spec: TriggerSpec {
            mode: if trigger.enabled {
                TriggerMode::Origin
            } else {
                TriggerMode::Disabled
            },
            ..parsed.unwrap_or_else(|| TriggerSpec {
                name: trigger.name.clone(),
                timing: trigger.timing.clone(),
                events: trigger.event.clone(),
                for_each_row: true,
                action: trigger.definition.clone(),
                ..TriggerSpec::default()
            })
        },
        definition: trigger.definition.clone(),
        from_parent: false,
    }
}

#[cfg(test)]
#[path = "tests/introspected_tests.rs"]
mod tests;
