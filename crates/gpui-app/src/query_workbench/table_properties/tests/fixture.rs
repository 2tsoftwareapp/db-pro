//! A table with one object of every kind.

use db_pro_core::domain::table_properties::*;

pub(crate) fn orders() -> TableProperties {
    TableProperties {
        schema: "public".to_owned(),
        table: "orders".to_owned(),
        overview: TableOverview {
            owner: Some("shop".to_owned()),
            index_bytes: Some(2048),
            ..TableOverview::default()
        },
        columns: vec![column("id", "bigint"), column("customer_id", "bigint")],
        constraints: vec![ConstraintProperties {
            spec: ConstraintSpec {
                name: "orders_pkey".to_owned(),
                kind: ConstraintKind::PrimaryKey,
                columns: vec!["id".to_owned()],
                validated: true,
                ..ConstraintSpec::default()
            },
            index_method: None,
        }],
        foreign_keys: vec![ForeignKeyProperties {
            spec: ForeignKeySpec {
                name: "orders_customer_fkey".to_owned(),
                columns: vec!["customer_id".to_owned()],
                ref_schema: "public".to_owned(),
                ref_table: "customers".to_owned(),
                ref_columns: vec!["id".to_owned()],
                on_update: "NO ACTION".to_owned(),
                on_delete: "CASCADE".to_owned(),
                validated: true,
                ..ForeignKeySpec::default()
            },
            ..ForeignKeyProperties::default()
        }],
        inbound: vec![InboundReference {
            name: "items_order_fkey".to_owned(),
            schema: "public".to_owned(),
            table: "items".to_owned(),
            ..InboundReference::default()
        }],
        indexes: vec![
            index("orders_pkey", Some("orders_pkey")),
            index("orders_status_idx", None),
        ],
        triggers: vec![TriggerProperties {
            spec: TriggerSpec {
                name: "orders_touch".to_owned(),
                timing: "BEFORE".to_owned(),
                events: "UPDATE".to_owned(),
                action: "touch()".to_owned(),
                mode: TriggerMode::Disabled,
                ..TriggerSpec::default()
            },
            ..TriggerProperties::default()
        }],
        statistics: vec![ColumnStatistics {
            column: "id".to_owned(),
            ..ColumnStatistics::default()
        }],
        access: Some(TableAccess {
            security: RowSecurity::default(),
            grants: vec![
                grant("shop", GrantOrigin::Owner, None),
                grant("reader", GrantOrigin::Direct, None),
                grant("reader", GrantOrigin::Inherited, Some("staff")),
            ],
            policies: vec![PolicySpec {
                name: "own_rows".to_owned(),
                command: "ALL".to_owned(),
                using_expr: Some("true".to_owned()),
                ..PolicySpec::default()
            }],
            roles: vec!["reader".to_owned()],
        }),
    }
}

pub(crate) fn column(name: &str, data_type: &str) -> ColumnSpec {
    ColumnSpec {
        name: name.to_owned(),
        data_type: data_type.to_owned(),
        ..ColumnSpec::default()
    }
}

fn index(name: &str, constraint: Option<&str>) -> IndexProperties {
    IndexProperties {
        spec: IndexSpec {
            name: name.to_owned(),
            method: "btree".to_owned(),
            keys: "id".to_owned(),
            unique: constraint.is_some(),
            ..IndexSpec::default()
        },
        valid: true,
        constraint: constraint.map(str::to_owned),
        scans: Some(0),
        bytes: Some(1536),
        ..IndexProperties::default()
    }
}

fn grant(role: &str, origin: GrantOrigin, via: Option<&str>) -> GrantProperties {
    GrantProperties {
        spec: GrantSpec {
            role: role.to_owned(),
            privileges: vec!["SELECT".to_owned()],
            grantable: false,
        },
        origin,
        via: via.map(str::to_owned),
        bypasses_rls: false,
    }
}
