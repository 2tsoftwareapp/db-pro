use super::*;

#[test]
fn is_numeric_column_recognizes_sql_numeric_types() {
    assert!(ChartEngine::is_numeric_column("INTEGER"));
    assert!(ChartEngine::is_numeric_column("numeric(20,4)"));
    assert!(ChartEngine::is_numeric_column("double precision"));
    assert!(!ChartEngine::is_numeric_column("text"));
    assert!(!ChartEngine::is_numeric_column("jsonb"));
}

#[test]
fn project_defaults_y_to_first_numeric_column_and_supports_all_cell_variants() {
    let columns = [
        ChartColumn {
            name: "id",
            data_type: "bigint",
        },
        ChartColumn {
            name: "label",
            data_type: "text",
        },
        ChartColumn {
            name: "amount",
            data_type: "decimal",
        },
    ];
    let rows = vec![
        vec![ChartCell::Int(1), ChartCell::Text("a"), ChartCell::DecimalStr("12.5")],
        vec![ChartCell::Int(2), ChartCell::Text("b"), ChartCell::Float(7.5)],
        vec![ChartCell::Int(3), ChartCell::Text("c"), ChartCell::Bool(true)],
    ];

    let projection = ChartEngine::project(&columns, &rows, &ChartConfig::new());
    assert_eq!(projection.points.len(), 3);
    assert_eq!(projection.points[0].y, 12.5);
    assert_eq!(projection.points[1].y, 7.5);
    assert_eq!(projection.points[2].y, 1.0);
}

#[test]
fn project_caps_at_1000_points_even_when_config_requests_more() {
    let columns = [
        ChartColumn {
            name: "x",
            data_type: "integer",
        },
        ChartColumn {
            name: "y",
            data_type: "decimal",
        },
    ];
    let rows: Vec<Vec<ChartCell<'_>>> = (0..2500)
        .map(|i| vec![ChartCell::Int(i), ChartCell::Float((i % 100) as f64)])
        .collect();
    let config = ChartConfig {
        chart_kind: ChartKind::Scatter,
        x_column: Some(0),
        y_column: Some(1),
        series_column: None,
        aggregation: ChartAggregation::None,
        max_points: 5000,
    };

    let projection = ChartEngine::project(&columns, &rows, &config);
    assert_eq!(projection.points.len(), 1000);
}

#[test]
fn project_tracks_null_and_non_numeric_skips_and_aggregates_by_series() {
    let columns = [
        ChartColumn {
            name: "cat",
            data_type: "text",
        },
        ChartColumn {
            name: "val",
            data_type: "numeric",
        },
        ChartColumn {
            name: "grp",
            data_type: "text",
        },
    ];
    let rows = vec![
        vec![ChartCell::Text("a"), ChartCell::Int(2), ChartCell::Text("s1")],
        vec![ChartCell::Text("a"), ChartCell::Int(4), ChartCell::Text("s1")],
        vec![ChartCell::Null, ChartCell::Int(9), ChartCell::Text("s2")],
        vec![ChartCell::Text("b"), ChartCell::Null, ChartCell::Text("s2")],
        vec![ChartCell::Text("c"), ChartCell::Text("bad"), ChartCell::Text("s2")],
        vec![ChartCell::Text("d"), ChartCell::Float(f64::NAN), ChartCell::Text("s2")],
    ];
    let config = ChartConfig {
        chart_kind: ChartKind::Bar,
        x_column: Some(0),
        y_column: Some(1),
        series_column: Some(2),
        aggregation: ChartAggregation::Average,
        max_points: 1000,
    };

    let projection = ChartEngine::project(&columns, &rows, &config);
    assert_eq!(projection.skipped_null_y, 1);
    assert_eq!(projection.skipped_non_numeric_y, 2);
    assert_eq!(projection.total_skipped_y(), 3);
    assert_eq!(projection.x_fallback_to_index, 1);

    let s1_a = projection
        .points
        .iter()
        .find(|p| p.series == "s1" && p.label == "a")
        .expect("aggregated point");
    assert_eq!(s1_a.y, 3.0);
}

#[test]
fn project_pie_limits_to_12_slices_plus_other() {
    let columns = [
        ChartColumn {
            name: "label",
            data_type: "text",
        },
        ChartColumn {
            name: "value",
            data_type: "integer",
        },
    ];
    let labels: Vec<String> = (0..15).map(|i| format!("cat_{i:02}")).collect();
    let rows: Vec<Vec<ChartCell<'_>>> = labels
        .iter()
        .enumerate()
        .map(|(i, label)| vec![ChartCell::Text(label.as_str()), ChartCell::Int((i + 1) as i64)])
        .collect();
    let config = ChartConfig {
        chart_kind: ChartKind::Pie,
        x_column: Some(0),
        y_column: Some(1),
        ..ChartConfig::new()
    };

    let projection = ChartEngine::project(&columns, &rows, &config);
    assert_eq!(projection.points.len(), 13);
    let other = projection.points.last().expect("Other slice");
    assert_eq!(other.label, "Other");
    // Bottom 3 values are 1 + 2 + 3 = 6
    assert_eq!(other.y, 6.0);
}
