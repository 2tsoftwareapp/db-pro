use super::*;
use crate::domain::schema::Table;
use crate::domain::subset_clone::SubsetCloneRecipe;

fn request() -> SubsetRequest {
    SubsetRequest {
        recipe: SubsetCloneRecipe::new("orders", 5),
        project_salt: "fixture".into(),
    }
}

#[test]
fn postgres_selection_quotes_catalog_names_and_binds_filter_and_limit() {
    let mut catalog = IntrospectResult::empty();
    let schema = "client\"data";
    catalog.tables.push(Table {
        name: "orders".into(),
        schema: schema.into(),
        row_count: None,
    });
    catalog.columns.push(Column {
        name: "status".into(),
        table_name: "orders".into(),
        schema: schema.into(),
        ..Default::default()
    });
    let mut selection = request();
    selection.recipe.schema = Some(schema.into());
    selection.recipe.filters.push(TableFilter {
        column: "status".into(),
        op: FilterOp::Eq,
        value: CellValue::Text("x' OR TRUE --".into()),
    });
    let service = SubsetCloneService::new(catalog, DriverType::Postgres, selection).unwrap();
    let (sql, params) = service.next_query().unwrap().unwrap();
    assert!(sql.contains(r#""client""data"."orders" WHERE "status" = $1"#));
    assert!(!sql.contains("TRUE"));
    assert_eq!(
        params,
        vec![
            QueryParam::Text("x' OR TRUE --".into()),
            QueryParam::Int64(5),
            QueryParam::Int64(0)
        ]
    );
    assert!(service.finish().is_err());
}

#[test]
fn unsupported_sources_and_empty_project_salts_are_rejected_before_selection() {
    assert!(
        matches!(SubsetCloneService::new(IntrospectResult::empty(), DriverType::Mysql, request()),
        Err(DbError::Validation(message)) if message.contains("unsupported"))
    );
    let mut selection = request();
    selection.project_salt.clear();
    assert!(
        matches!(SubsetCloneService::new(IntrospectResult::empty(),DriverType::SQLite, selection),
        Err(DbError::Validation(message)) if message.contains("salt"))
    );
}
