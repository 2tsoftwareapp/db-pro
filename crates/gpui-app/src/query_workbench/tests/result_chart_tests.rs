use super::*;
use db_pro_protocol::UiColumn;

fn sample_result(columns: &[(&str, &str)], rows: Vec<Vec<UiCell>>) -> UiQueryResult {
    UiQueryResult {
        columns: columns
            .iter()
            .map(|(name, data_type)| UiColumn {
                name: (*name).to_owned(),
                data_type: (*data_type).to_owned(),
                nullable: true,
            })
            .collect(),
        rows,
        row_count: 0,
        duration_ms: 0,
    }
}

#[test]
fn chart_uses_numeric_columns_and_keeps_repeated_labels_apart() {
    let result = sample_result(
        &[("name", ""), ("total", "")],
        vec![
            vec![UiCell::Text("a".into()), UiCell::Number("2".into())],
            vec![UiCell::Text("a".into()), UiCell::Number("3".into())],
            vec![UiCell::Text("b".into()), UiCell::Null],
        ],
    );
    assert_eq!(numeric_columns(&result), [1]);
    let config = ChartConfig {
        x_column: Some(0),
        y_column: Some(1),
        ..ChartConfig::default()
    };
    let projection = project_result(&result, &config);
    assert_eq!(projection.skipped_null_y, 1);
    let disambiguated = disambiguate_labels(projection.points);
    assert_eq!(
        disambiguated.iter().map(|p| (p.label.clone(), p.y)).collect::<Vec<_>>(),
        vec![("a".to_owned(), 2.0), ("a (2)".to_owned(), 3.0)]
    );
}

#[test]
fn project_result_supports_aggregation_and_series() {
    let result = sample_result(
        &[("month", "text"), ("region", "text"), ("sales", "numeric")],
        vec![
            vec![
                UiCell::Text("Jan".into()),
                UiCell::Text("US".into()),
                UiCell::Number("10".into()),
            ],
            vec![
                UiCell::Text("Jan".into()),
                UiCell::Text("US".into()),
                UiCell::Number("20".into()),
            ],
            vec![
                UiCell::Text("Jan".into()),
                UiCell::Text("EU".into()),
                UiCell::Number("5".into()),
            ],
            vec![
                UiCell::Text("Feb".into()),
                UiCell::Text("US".into()),
                UiCell::Text("bad".into()),
            ],
        ],
    );
    let config = ChartConfig {
        chart_kind: ChartKind::Bar,
        x_column: Some(0),
        y_column: Some(2),
        series_column: Some(1),
        aggregation: ChartAggregation::Sum,
        max_points: ChartConfig::DEFAULT_MAX_POINTS,
    };
    let projection = project_result(&result, &config);
    assert_eq!(projection.skipped_non_numeric_y, 1);
    assert_eq!(projection.points.len(), 2);
    assert_eq!(projection.points[0].series, "EU");
    assert_eq!(projection.points[0].y, 5.0);
    assert_eq!(projection.points[1].series, "US");
    assert_eq!(projection.points[1].y, 30.0);
}

#[test]
fn project_result_supports_pie_and_caps_at_thousand_points() {
    let rows = (0..1200)
        .map(|i| vec![UiCell::Number(i.to_string()), UiCell::Number((i * 2).to_string())])
        .collect();
    let result = sample_result(&[("x", "int"), ("y", "int")], rows);
    let scatter_cfg = ChartConfig {
        chart_kind: ChartKind::Scatter,
        x_column: Some(0),
        y_column: Some(1),
        ..ChartConfig::default()
    };
    let scatter = project_result(&result, &scatter_cfg);
    assert_eq!(scatter.points.len(), 1000);

    let pie_rows = (0..15)
        .map(|i| vec![UiCell::Text(format!("cat-{i}")), UiCell::Number((i + 1).to_string())])
        .collect();
    let pie_result = sample_result(&[("cat", "text"), ("val", "int")], pie_rows);
    let pie_cfg = ChartConfig {
        chart_kind: ChartKind::Pie,
        x_column: Some(0),
        y_column: Some(1),
        ..ChartConfig::default()
    };
    let pie = project_result(&pie_result, &pie_cfg);
    assert_eq!(pie.points.len(), 13);
    assert_eq!(pie.points.last().map(|p| p.label.as_str()), Some("Other"));
}

#[test]
fn ui_cell_to_chart_cell_maps_all_variants() {
    assert_eq!(ui_cell_to_chart_cell(&UiCell::Null), ChartCell::Null);
    assert_eq!(ui_cell_to_chart_cell(&UiCell::Boolean(true)), ChartCell::Bool(true));
    assert_eq!(
        ui_cell_to_chart_cell(&UiCell::Number("42.5".into())),
        ChartCell::DecimalStr("42.5")
    );
    assert_eq!(ui_cell_to_chart_cell(&UiCell::Text("hi".into())), ChartCell::Text("hi"));
    assert_eq!(ui_cell_to_chart_cell(&UiCell::Json("12".into())), ChartCell::Json("12"));
    assert_eq!(
        ui_cell_to_chart_cell(&UiCell::Bytes("\\x01".into())),
        ChartCell::Bytes("\\x01")
    );
}

#[test]
fn build_series_table_pivots_series_onto_shared_x_labels() {
    let result = sample_result(
        &[("month", "text"), ("region", "text"), ("sales", "numeric")],
        vec![
            vec![
                UiCell::Text("Jan".into()),
                UiCell::Text("US".into()),
                UiCell::Number("10".into()),
            ],
            vec![
                UiCell::Text("Jan".into()),
                UiCell::Text("EU".into()),
                UiCell::Number("5".into()),
            ],
            vec![
                UiCell::Text("Feb".into()),
                UiCell::Text("US".into()),
                UiCell::Number("25".into()),
            ],
        ],
    );
    let cfg = ChartConfig {
        chart_kind: ChartKind::Line,
        x_column: Some(0),
        y_column: Some(2),
        series_column: Some(1),
        aggregation: ChartAggregation::Sum,
        max_points: ChartConfig::DEFAULT_MAX_POINTS,
    };
    let projection = project_result(&result, &cfg);
    let table = build_series_table(&projection.points);
    assert_eq!(table.series_names, vec!["EU".to_owned(), "US".to_owned()]);
    assert_eq!(table.rows.len(), 2);
    assert_eq!(table.rows[0].label, "Jan");
    assert_eq!(table.rows[0].values, vec![Some(5.0), Some(10.0)]);
    assert_eq!(table.rows[1].label, "Feb");
    assert_eq!(table.rows[1].values, vec![None, Some(25.0)]);
}
