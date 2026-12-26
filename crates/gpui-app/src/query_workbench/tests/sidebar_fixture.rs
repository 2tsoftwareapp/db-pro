//! Small PostgreSQL-like schema shared by the explorer model tests.

use db_pro_core::domain::schema::{IndexOrigin, RelationKind};
use db_pro_protocol::{
    UiFunctionSummary, UiSchemaColumn, UiSchemaForeignKey, UiSchemaIndex, UiSchemaSummary, UiSequenceSummary,
    UiTableSummary, UiTriggerSummary, UiViewSummary,
};

pub(super) fn table(schema: &str, name: &str, columns: &[&str]) -> UiTableSummary {
    UiTableSummary {
        schema: schema.into(),
        name: name.into(),
        row_count: None,
        columns: columns
            .iter()
            .map(|name| UiSchemaColumn {
                name: (*name).into(),
                data_type: "text".into(),
                nullable: false,
                is_primary_key: false,
            })
            .collect(),
        foreign_keys: Vec::new(),
    }
}

pub(super) fn index(schema: &str, table: &str, name: &str) -> UiSchemaIndex {
    UiSchemaIndex {
        schema: schema.into(),
        table_name: table.into(),
        name: name.into(),
        columns: vec!["customer_id".into()],
        definition: format!("CREATE INDEX {name} ON {schema}.{table} (customer_id)"),
        origin: IndexOrigin::User,
        ..Default::default()
    }
}

pub(super) fn function(schema: &str, name: &str, returns: &str) -> UiFunctionSummary {
    UiFunctionSummary {
        schema: schema.into(),
        name: name.into(),
        routine_type: "FUNCTION".into(),
        data_type: returns.into(),
        definition: format!("CREATE OR REPLACE FUNCTION {schema}.{name}() RETURNS {returns} AS $$ $$"),
        identity_arguments: String::new(),
        language: "sql".into(),
        volatility: String::new(),
        security_definer: false,
        parameters: Vec::new(),
    }
}

/// `public` holds two tables and one object of every other kind; `audit` is empty.
pub(super) fn summary() -> UiSchemaSummary {
    let mut orders = table("public", "orders", &["id", "customer_id"]);
    orders.foreign_keys.push(UiSchemaForeignKey {
        name: "orders_customer_fk".into(),
        from_columns: vec!["customer_id".into()],
        to_schema: "public".into(),
        to_table: "customers".into(),
        to_columns: vec!["id".into()],
        on_update: String::new(),
        on_delete: String::new(),
    });
    UiSchemaSummary {
        schemas: vec!["public".into(), "audit".into()],
        table_details: vec![orders, table("public", "customers", &["id", "email"])],
        views: vec![UiViewSummary {
            schema: "public".into(),
            name: "active_orders".into(),
            definition: "SELECT * FROM orders".into(),
            kind: RelationKind::View,
        }],
        functions: vec![function("public", "calc_tax", "numeric")],
        triggers: vec![UiTriggerSummary {
            schema: "public".into(),
            name: "orders_touch".into(),
            table_name: "orders".into(),
            timing: "AFTER".into(),
            event: "INSERT".into(),
            definition: "CREATE TRIGGER orders_touch".into(),
            enabled: true,
        }],
        sequences: vec![UiSequenceSummary {
            schema: "public".into(),
            name: "orders_id_seq".into(),
            definition: "CREATE SEQUENCE public.orders_id_seq".into(),
            owned_by: Some("public.orders.id".into()),
            ..Default::default()
        }],
        indexes: vec![index("public", "orders", "orders_customer_idx")],
        ..Default::default()
    }
}
