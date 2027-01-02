use db_pro_protocol::{UiSchemaColumn, UiSchemaForeignKey, UiSchemaSummary, UiTableSummary};

use super::edges::compute_edge_routes;
use super::layout::{DiagramLayout, CANVAS_HEIGHT, CANVAS_WIDTH, NODE_WIDTH};
use super::minimap::{MinimapProjection, MINIMAP_HEIGHT, MINIMAP_WIDTH};
use super::zoom::{MAX_ZOOM, MIN_ZOOM};
use super::{compute_fit_view, set_diagram_pan};

fn sample_table(schema: &str, name: &str, fks: Vec<UiSchemaForeignKey>) -> UiTableSummary {
    UiTableSummary {
        schema: schema.to_owned(),
        name: name.to_owned(),
        row_count: Some(10),
        columns: vec![
            UiSchemaColumn {
                name: "id".to_owned(),
                data_type: "integer".to_owned(),
                nullable: false,
                is_primary_key: true,
            },
            UiSchemaColumn {
                name: "user_id".to_owned(),
                data_type: "integer".to_owned(),
                nullable: false,
                is_primary_key: false,
            },
        ],
        foreign_keys: fks,
    }
}

fn sample_schema_summary() -> UiSchemaSummary {
    let users = sample_table("public", "users", vec![]);
    let orders = sample_table(
        "public",
        "orders",
        vec![
            UiSchemaForeignKey {
                name: "fk_orders_user".to_owned(),
                from_columns: vec!["user_id".to_owned()],
                to_schema: "public".to_owned(),
                to_table: "users".to_owned(),
                to_columns: vec!["id".to_owned()],
                on_update: String::new(),
                on_delete: String::new(),
            },
            UiSchemaForeignKey {
                name: "fk_orders_reviewer".to_owned(),
                from_columns: vec!["reviewer_id".to_owned()],
                to_schema: "public".to_owned(),
                to_table: "users".to_owned(),
                to_columns: vec!["id".to_owned()],
                on_update: String::new(),
                on_delete: String::new(),
            },
        ],
    );
    let self_ref = sample_table(
        "public",
        "categories",
        vec![UiSchemaForeignKey {
            name: "fk_categories_parent".to_owned(),
            from_columns: vec!["parent_id".to_owned()],
            to_schema: "public".to_owned(),
            to_table: "categories".to_owned(),
            to_columns: vec!["id".to_owned()],
            on_update: String::new(),
            on_delete: String::new(),
        }],
    );

    UiSchemaSummary {
        schemas: vec!["public".to_owned()],
        tables: vec!["users".to_owned(), "orders".to_owned(), "categories".to_owned()],
        columns: vec![],
        table_details: vec![users, orders, self_ref],
        indexes: vec![],
        views: vec![],
        triggers: vec![],
        functions: vec![],
        sequences: vec![],
    }
}

#[test]
fn compute_fit_view_centers_nodes_and_clamps_zoom() {
    let summary = sample_schema_summary();
    let layout = DiagramLayout::build(&summary, "public", "orders").expect("layout");

    let (zoom_wide, pan_wide) = compute_fit_view(&layout, (1600., 900.));
    assert!((MIN_ZOOM..=MAX_ZOOM).contains(&zoom_wide));
    assert_eq!(zoom_wide, MAX_ZOOM);
    let min_x = layout.nodes.iter().map(|n| n.x).fold(f32::INFINITY, f32::min);
    let max_x = layout
        .nodes
        .iter()
        .map(|n| n.x + NODE_WIDTH)
        .fold(f32::NEG_INFINITY, f32::max);
    let center_screen_x = ((min_x + max_x) * 0.5) * zoom_wide + pan_wide.0;
    assert!((center_screen_x - 800.).abs() < 0.01);

    let (zoom_tight, _) = compute_fit_view(&layout, (360., 280.));
    assert_eq!(zoom_tight, MIN_ZOOM);
}

#[test]
fn compute_edge_routes_separates_parallel_fks_and_preserves_direction() {
    let summary = sample_schema_summary();
    let layout = DiagramLayout::build(&summary, "public", "orders").expect("layout");
    let routes = compute_edge_routes(&layout);
    assert_eq!(routes.len(), 2);

    // Both edges go from child `orders` -> parent `users`
    let orders_node = layout.node(1).expect("orders node");
    let users_node = layout.node(0).expect("users node");
    for route in &routes {
        assert!(route.start.0 >= orders_node.x && route.start.0 <= orders_node.x + NODE_WIDTH);
        assert!(route.end.0 >= users_node.x && route.end.0 <= users_node.x + NODE_WIDTH);
        assert!(route.label.starts_with("N:1 "));
        assert!(route.label.contains("→ id"));
    }

    // Parallel edges should be separated, not overlapping
    let delta_start_x = (routes[0].start.0 - routes[1].start.0).abs();
    let delta_start_y = (routes[0].start.1 - routes[1].start.1).abs();
    assert!(delta_start_x > 1. || delta_start_y > 1.);
}

#[test]
fn compute_edge_routes_handles_self_referential_fk() {
    let summary = sample_schema_summary();
    let layout = DiagramLayout::build(&summary, "public", "categories").expect("layout");
    let routes = compute_edge_routes(&layout);
    assert_eq!(routes.len(), 1);
    let cat = layout.node(2).expect("categories node");
    assert_eq!(routes[0].start.0, cat.x + NODE_WIDTH);
    assert_eq!(routes[0].end.0, cat.x + NODE_WIDTH);
    assert!(routes[0].control_a.0 > cat.x + NODE_WIDTH);
    assert!(routes[0].midpoint.0 > cat.x + NODE_WIDTH);
}

#[test]
fn minimap_projection_roundtrips_and_clamps_viewport() {
    let summary = sample_schema_summary();
    let layout = DiagramLayout::build(&summary, "public", "orders").expect("layout");
    let proj = MinimapProjection::from_layout(&layout);

    let (mx, my) = proj.world_to_mini(CANVAS_WIDTH * 0.5, CANVAS_HEIGHT * 0.5);
    let (wx, wy) = proj.mini_to_world(mx, my);
    assert!((wx - CANVAS_WIDTH * 0.5).abs() < 0.01);
    assert!((wy - CANVAS_HEIGHT * 0.5).abs() < 0.01);

    let (vx, vy, vw, vh) = proj.viewport_rect((900., 540.), 1.0, (0., 0.));
    assert!(vx >= 2. && vy >= 2.);
    assert!(vx + vw <= MINIMAP_WIDTH - 2. + 0.01);
    assert!(vy + vh <= MINIMAP_HEIGHT - 2. + 0.01);
}

#[test]
fn set_diagram_pan_updates_and_clamps_offset() {
    let mut pan = super::pan::DiagramPan::default();
    set_diagram_pan(&mut pan, (120., -85.));
    assert_eq!(pan.offset(), (120., -85.));

    set_diagram_pan(&mut pan, (9999., -9999.));
    assert_eq!(pan.offset(), (360., -360.));

    assert!(super::pan::pan_limit_for_zoom(1.5) > 1000.);
}

/// Timing probe, not a pass/fail check. Run with `cargo test --release -- --ignored perf_ --nocapture`.
#[test]
#[ignore]
fn perf_diagram_layout_build() {
    for count in [1_000usize, 10_000] {
        let mut summary = crate::query_workbench::sidebar_fixture::summary();
        summary.table_details = (0..count)
            .map(|i| crate::query_workbench::sidebar_fixture::table("public", &format!("table_{i}"), &["id", "name"]))
            .collect();
        let start = std::time::Instant::now();
        for _ in 0..100 {
            std::hint::black_box(DiagramLayout::build(&summary, "public", "table_0"));
        }
        println!("diagram layout, {count} tables: {:?} per build", start.elapsed() / 100);
    }
}
