use db_pro_core::domain::schema::RelationKind;
use db_pro_protocol::{
    UiFunctionSummary, UiSchemaColumn, UiSchemaForeignKey, UiSchemaIndex, UiSchemaSummary, UiTableSummary,
    UiTriggerSummary, UiViewSummary,
};

use super::*;

fn column(name: &str, data_type: &str, nullable: bool, primary_key: bool) -> UiSchemaColumn {
    UiSchemaColumn {
        name: name.to_owned(),
        data_type: data_type.to_owned(),
        nullable,
        is_primary_key: primary_key,
    }
}

fn table(name: &str, columns: Vec<UiSchemaColumn>, foreign_keys: Vec<UiSchemaForeignKey>) -> UiTableSummary {
    UiTableSummary {
        schema: "public".to_owned(),
        name: name.to_owned(),
        row_count: Some(0),
        columns,
        foreign_keys,
    }
}

fn baseline_schema() -> UiSchemaSummary {
    UiSchemaSummary {
        table_details: vec![
            table(
                "orders",
                vec![
                    column("id", "integer", false, true),
                    column("notes", "text", true, false),
                ],
                vec![UiSchemaForeignKey {
                    name: "fk_orders_user".to_owned(),
                    from_columns: vec!["user_id".to_owned()],
                    to_schema: "public".to_owned(),
                    to_table: "users".to_owned(),
                    to_columns: vec!["id".to_owned()],
                    on_update: "NO ACTION".to_owned(),
                    on_delete: "CASCADE".to_owned(),
                }],
            ),
            table(
                "legacy_audit_map",
                vec![column("id", "integer", false, true)],
                Vec::new(),
            ),
        ],
        indexes: vec![UiSchemaIndex {
            schema: "public".to_owned(),
            table_name: "orders".to_owned(),
            name: "orders_pkey".to_owned(),
            columns: vec!["id".to_owned()],
            unique: true,
            primary: true,
            definition: "CREATE UNIQUE INDEX orders_pkey ON orders (id)".to_owned(),
            origin: Default::default(),
        }],
        views: vec![UiViewSummary {
            schema: "public".to_owned(),
            name: "orders_view".to_owned(),
            definition: "SELECT * FROM orders".to_owned(),
            kind: Default::default(),
        }],
        triggers: vec![UiTriggerSummary {
            schema: "public".to_owned(),
            name: "orders_audit".to_owned(),
            table_name: "orders".to_owned(),
            timing: "AFTER".to_owned(),
            event: "UPDATE".to_owned(),
            definition: "EXECUTE FUNCTION audit()".to_owned(),
            enabled: true,
        }],
        functions: vec![UiFunctionSummary {
            schema: "public".to_owned(),
            name: "audit".to_owned(),
            routine_type: "FUNCTION".to_owned(),
            data_type: "trigger".to_owned(),
            definition: "BEGIN END".to_owned(),
            identity_arguments: String::new(),
            language: "plpgsql".to_owned(),
            volatility: "VOLATILE".to_owned(),
            security_definer: false,
            parameters: Vec::new(),
        }],
        ..Default::default()
    }
}

fn candidate_schema() -> UiSchemaSummary {
    let mut schema = baseline_schema();
    // Drop the baseline-only table and add a candidate-only one.
    schema.table_details.retain(|t| t.name != "legacy_audit_map");
    schema.table_details.push(table(
        "discounts",
        vec![column("id", "integer", false, true)],
        Vec::new(),
    ));
    // Column drift: `orders.notes` becomes NOT NULL.
    let orders = schema.table_details.iter_mut().find(|t| t.name == "orders").unwrap();
    orders.columns[1].nullable = false;
    // FK drift: ON DELETE changes.
    orders.foreign_keys[0].on_delete = "SET NULL".to_owned();
    // Index drift: no longer unique.
    schema.indexes[0].unique = false;
    // View drift: definition changes.
    schema.views[0].definition = "SELECT id, notes FROM orders".to_owned();
    // Trigger matches; function drift: volatility changes.
    schema.functions[0].volatility = "STABLE".to_owned();
    schema
}

#[test]
fn table_only_in_baseline_is_reported_as_only_baseline() {
    let baseline = SchemaSnapshot::new(&baseline_schema());
    let comparison = baseline.compare(&candidate_schema(), CompareScope::default());
    let found = comparison
        .objects
        .iter()
        .find(|o| o.object.contains("legacy_audit_map") && o.kind == "Table")
        .expect("legacy_audit_map table diff");
    assert_eq!(found.state, DiffState::OnlyBaseline);
}

#[test]
fn table_only_in_candidate_is_reported_as_only_candidate() {
    let baseline = SchemaSnapshot::new(&baseline_schema());
    let comparison = baseline.compare(&candidate_schema(), CompareScope::default());
    let found = comparison
        .objects
        .iter()
        .find(|o| o.object.contains("discounts") && o.kind == "Table")
        .expect("discounts table diff");
    assert_eq!(found.state, DiffState::OnlyCandidate);
}

#[test]
fn changed_column_reports_nullability_attribute() {
    let baseline = SchemaSnapshot::new(&baseline_schema());
    let comparison = baseline.compare(&candidate_schema(), CompareScope::default());
    let found = comparison
        .objects
        .iter()
        .find(|o| o.kind == "Column" && o.object.contains("notes"))
        .expect("orders.notes column diff");
    assert_eq!(found.state, DiffState::Changed);
    let nullable = found
        .attributes
        .iter()
        .find(|a| a.attribute == "Nullable")
        .expect("nullable attribute row");
    assert!(nullable.changed);
}

#[test]
fn matched_column_is_reported_once_with_no_changed_attributes() {
    let baseline = SchemaSnapshot::new(&baseline_schema());
    let comparison = baseline.compare(&candidate_schema(), CompareScope::default());
    let found = comparison
        .objects
        .iter()
        .find(|o| o.kind == "Column" && o.object.ends_with(".id") && o.object.contains("orders"))
        .expect("orders.id column diff");
    assert_eq!(found.state, DiffState::Matched);
    assert!(found.attributes.iter().all(|a| !a.changed));
}

#[test]
fn excluded_category_is_reported_as_unknown_not_matched_or_absent() {
    let baseline = SchemaSnapshot::new(&baseline_schema());
    let scope = CompareScope {
        constraints_fks: false,
        views: false,
        indexes: false,
        triggers_functions: false,
    };
    let comparison = baseline.compare(&candidate_schema(), scope);
    for category in [
        ObjectCategory::ConstraintsFks,
        ObjectCategory::Views,
        ObjectCategory::Indexes,
        ObjectCategory::TriggersFunctions,
    ] {
        let objects: Vec<_> = comparison.objects.iter().filter(|o| o.category == category).collect();
        assert!(!objects.is_empty(), "{} should still be enumerated", category.label());
        assert!(
            objects.iter().all(|o| o.state == DiffState::Unknown),
            "{} should be Unknown when excluded from scope",
            category.label()
        );
    }
    // Tables & Columns are always compared, regardless of scope.
    assert!(comparison
        .objects
        .iter()
        .any(|o| o.category == ObjectCategory::TablesColumns && o.state != DiffState::Unknown));
}

#[test]
fn category_count_excludes_the_side_missing_an_object() {
    // Two baseline-only tables, one candidate-only table, two shared columns:
    // the baseline side must count 4 (2 only-baseline + 2 shared) and the
    // candidate side 3 (1 only-candidate + 2 shared) — they must not agree.
    let mut baseline_schema = baseline_schema();
    baseline_schema.table_details.push(table(
        "stale_cache",
        vec![column("id", "integer", false, true)],
        Vec::new(),
    ));
    let baseline = SchemaSnapshot::new(&baseline_schema);
    let comparison = baseline.compare(&candidate_schema(), CompareScope::default());
    let baseline_tables = comparison.category_count(ObjectCategory::TablesColumns, CategorySide::Baseline);
    let candidate_tables = comparison.category_count(ObjectCategory::TablesColumns, CategorySide::Candidate);
    assert_eq!(baseline_tables, 4);
    assert_eq!(candidate_tables, 3);
}

#[test]
fn fk_and_index_and_trigger_function_drift_are_detected() {
    let baseline = SchemaSnapshot::new(&baseline_schema());
    let comparison = baseline.compare(&candidate_schema(), CompareScope::default());
    let fk = comparison
        .objects
        .iter()
        .find(|o| o.kind == "Foreign key")
        .expect("a foreign key diff");
    assert_eq!(fk.state, DiffState::Changed);

    let index = comparison
        .objects
        .iter()
        .find(|o| o.kind == "Index")
        .expect("an index diff");
    assert_eq!(index.state, DiffState::Changed);

    let view = comparison
        .objects
        .iter()
        .find(|o| o.kind == "View")
        .expect("a view diff");
    assert_eq!(view.state, DiffState::Changed);

    let function = comparison
        .objects
        .iter()
        .find(|o| o.kind == "FUNCTION")
        .expect("a function diff, now labeled with the routine_type consistently with the excluded-scope path");
    assert_eq!(function.state, DiffState::Changed);

    let trigger = comparison
        .objects
        .iter()
        .find(|o| o.kind == "Trigger")
        .expect("a trigger diff");
    assert_eq!(trigger.state, DiffState::Matched);
}

#[test]
fn view_switching_to_a_materialized_view_with_the_same_definition_is_reported_as_changed() {
    let baseline = baseline_schema();
    let mut candidate = baseline.clone();
    candidate.views[0].kind = RelationKind::MaterializedView;

    let comparison = SchemaSnapshot::new(&baseline).compare(&candidate, CompareScope::default());
    let view = comparison
        .objects
        .iter()
        .find(|o| o.kind == "View")
        .expect("a view diff");
    assert_eq!(
        view.state,
        DiffState::Changed,
        "an unchanged definition must not hide a kind change"
    );
}
