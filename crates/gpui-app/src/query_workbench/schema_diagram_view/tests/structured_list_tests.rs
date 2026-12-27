use super::super::layout::{test_fixture_schema, DiagramLayout};
use super::{edge_cardinality, matching_edge_indices, matching_node_indices, qualified_columns, Cardinality};

#[test]
fn empty_query_matches_every_edge_and_node() {
    let summary = test_fixture_schema();
    let layout = DiagramLayout::build(&summary, "public", "orders").expect("layout");

    assert_eq!(matching_edge_indices(&summary, &layout, "").len(), layout.edges.len());
    assert_eq!(matching_node_indices(&summary, &layout, "").len(), layout.nodes.len());
}

#[test]
fn query_matches_constraint_name_case_insensitively() {
    let summary = test_fixture_schema();
    let layout = DiagramLayout::build(&summary, "public", "orders").expect("layout");

    let matches = matching_edge_indices(&summary, &layout, "FK_Orders_Reviewer");
    assert_eq!(matches.len(), 1);
    assert_eq!(layout.edges[matches[0]].name, "fk_orders_reviewer");
}

#[test]
fn query_matches_endpoint_table_and_column_names() {
    let summary = test_fixture_schema();
    let layout = DiagramLayout::build(&summary, "public", "orders").expect("layout");

    // "users" is the target table of both edges in this scope.
    assert_eq!(matching_edge_indices(&summary, &layout, "users").len(), 2);
    // "reviewer_id" only appears as the source column of one edge.
    assert_eq!(matching_edge_indices(&summary, &layout, "reviewer_id").len(), 1);
}

#[test]
fn query_with_no_match_returns_an_empty_list() {
    let summary = test_fixture_schema();
    let layout = DiagramLayout::build(&summary, "public", "orders").expect("layout");

    assert!(matching_edge_indices(&summary, &layout, "no-such-thing").is_empty());
    assert!(matching_node_indices(&summary, &layout, "no-such-thing").is_empty());
}

#[test]
fn node_query_matches_schema_and_table_name() {
    let summary = test_fixture_schema();
    let layout = DiagramLayout::build(&summary, "public", "orders").expect("layout");

    assert_eq!(matching_node_indices(&summary, &layout, "orders").len(), 1);
    assert_eq!(
        matching_node_indices(&summary, &layout, "public").len(),
        layout.nodes.len()
    );
}

#[test]
fn edge_query_also_matches_source_and_target_schema_name() {
    let summary = test_fixture_schema();
    let layout = DiagramLayout::build(&summary, "public", "orders").expect("layout");

    // Every table in this fixture is in `public`, and no edge/table/column name
    // itself contains "public" — only the schema-name check can match this.
    assert_eq!(
        matching_edge_indices(&summary, &layout, "public").len(),
        layout.edges.len(),
        "filtering Relationships by schema name must not return 0 while Entities matches by schema fine"
    );
}

#[test]
fn qualified_columns_parenthesizes_a_composite_key_but_not_a_single_column() {
    assert_eq!(
        qualified_columns("public", "orders", &["id".to_owned()]),
        "public.orders.id"
    );
    assert_eq!(
        qualified_columns("public", "order_items", &["order_id".to_owned(), "line_no".to_owned()]),
        "public.order_items (order_id, line_no)"
    );
}

#[test]
fn cardinality_is_many_to_one_for_a_plain_foreign_key() {
    let summary = test_fixture_schema();
    let layout = DiagramLayout::build(&summary, "public", "orders").expect("layout");
    let edge = layout
        .edges
        .iter()
        .find(|edge| edge.name == "fk_orders_user")
        .expect("fk_orders_user edge");

    assert_eq!(edge_cardinality(&summary, edge), Cardinality::ManyToOne);
}

#[test]
fn cardinality_is_one_to_one_when_source_columns_are_the_primary_key() {
    use super::super::layout::RelationEdge;

    let summary = test_fixture_schema();
    // `orders.id` is that table's primary key, so an edge keyed on it is 1:1,
    // not the usual many-rows-per-parent N:1.
    let edge = RelationEdge {
        source_index: 1,
        target_index: 0,
        name: "fk_orders_primary_profile".to_owned(),
        source_columns: vec!["id".to_owned()],
        target_schema: "public".to_owned(),
        target_table: "users".to_owned(),
        target_columns: vec!["id".to_owned()],
        on_update: String::new(),
        on_delete: String::new(),
    };
    assert_eq!(edge_cardinality(&summary, &edge), Cardinality::OneToOne);
}

#[test]
fn edge_query_matches_a_target_schema_that_differs_from_the_source() {
    let mut summary = test_fixture_schema();
    for table in &mut summary.table_details {
        if table.name == "users" {
            table.schema = "auth".to_owned();
        }
        for key in &mut table.foreign_keys {
            if key.to_table == "users" {
                key.to_schema = "auth".to_owned();
            }
        }
    }
    let layout = DiagramLayout::build(&summary, "public", "orders").expect("layout");

    let matches = matching_edge_indices(&summary, &layout, "AUTH");
    assert_eq!(matches.len(), 2);
    assert!(matches.iter().all(|&index| layout.edges[index].target_schema == "auth"));
}

#[test]
fn qualified_columns_without_columns_names_only_the_table() {
    assert_eq!(qualified_columns("public", "orders", &[]), "public.orders");
}
