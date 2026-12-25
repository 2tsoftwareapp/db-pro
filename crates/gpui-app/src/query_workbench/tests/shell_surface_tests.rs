use db_pro_protocol::{UiTableSummary, UiViewSummary};

use super::*;

fn table(schema: &str, name: &str) -> UiTableSummary {
    UiTableSummary {
        schema: schema.to_owned(),
        name: name.to_owned(),
        row_count: None,
        columns: Vec::new(),
        foreign_keys: Vec::new(),
    }
}

fn summary() -> UiSchemaSummary {
    UiSchemaSummary {
        schemas: vec!["audit".to_owned(), "public".to_owned()],
        tables: Vec::new(),
        columns: Vec::new(),
        table_details: vec![
            table("audit", "log"),
            table("public", "orders"),
            table("public", "users"),
        ],
        indexes: Vec::new(),
        views: vec![UiViewSummary {
            schema: "public".to_owned(),
            name: "active_users".to_owned(),
            ..Default::default()
        }],
        triggers: Vec::new(),
        functions: Vec::new(),
        sequences: Vec::new(),
    }
}

#[test]
fn counts_only_the_selected_schema_and_skip_missing_kinds() {
    assert_eq!(object_counts(&summary(), Some("public")), "2 tables · 1 view");
    assert_eq!(object_counts(&summary(), Some("audit")), "1 table");
    assert_eq!(object_counts(&summary(), None), "3 tables · 1 view");
    assert_eq!(object_counts(&summary(), Some("empty")), "0 tables");
}

#[test]
fn diagram_falls_back_to_the_first_table_of_the_selected_schema() {
    let pair = |schema: &str, name: &str| Some((schema.to_owned(), name.to_owned()));
    assert_eq!(first_table(&summary(), Some("public")), pair("public", "orders"));
    assert_eq!(first_table(&summary(), None), pair("audit", "log"));
    assert_eq!(first_table(&summary(), Some("empty")), None);
}
