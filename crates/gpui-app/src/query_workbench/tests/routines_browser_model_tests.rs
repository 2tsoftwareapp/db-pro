use super::super::sidebar_fixture::function;
use super::*;

fn routines() -> Vec<db_pro_protocol::UiFunctionSummary> {
    let mut procedure = function("app", "refresh_totals", "void");
    procedure.routine_type = "PROCEDURE".to_owned();
    vec![
        function("public", "total_orders", "integer"),
        function("public", "total_users", "integer"),
        procedure,
    ]
}

#[test]
fn filtered_routines_matches_name_or_schema_case_insensitively() {
    let routines = routines();
    let by_name = filtered_routines(&routines, "ORDERS", None, RoutineKindFilter::All);
    assert_eq!(by_name.len(), 1);
    assert_eq!(by_name[0].name, "total_orders");

    let by_schema = filtered_routines(&routines, "app", None, RoutineKindFilter::All);
    assert_eq!(by_schema.len(), 1);
    assert_eq!(by_schema[0].schema, "app");
}

#[test]
fn filtered_routines_applies_the_schema_and_kind_filters() {
    let routines = routines();
    assert_eq!(
        filtered_routines(&routines, "", Some("public"), RoutineKindFilter::All).len(),
        2
    );
    assert_eq!(
        filtered_routines(&routines, "", None, RoutineKindFilter::Procedures).len(),
        1
    );
    assert_eq!(
        filtered_routines(&routines, "", None, RoutineKindFilter::Functions).len(),
        2
    );
}

#[test]
fn filtered_routines_sorts_by_schema_then_name() {
    let routines = routines();
    let all = filtered_routines(&routines, "", None, RoutineKindFilter::All);
    let names: Vec<_> = all
        .iter()
        .map(|routine| (routine.schema.as_str(), routine.name.as_str()))
        .collect();
    assert_eq!(
        names,
        vec![
            ("app", "refresh_totals"),
            ("public", "total_orders"),
            ("public", "total_users")
        ]
    );
}

#[test]
fn routine_schemas_is_sorted_and_deduplicated() {
    assert_eq!(
        routine_schemas(&routines()),
        vec!["app".to_owned(), "public".to_owned()]
    );
}
