use super::*;
use db_pro_protocol::UiColumn;

#[test]
fn profile_computes_counts_rates_distinct_extrema_and_numeric_stats() {
    let result = UiQueryResult {
        columns: vec![
            UiColumn {
                name: "id".to_owned(),
                data_type: "integer".to_owned(),
                nullable: false,
            },
            UiColumn {
                name: "score".to_owned(),
                data_type: "numeric".to_owned(),
                nullable: true,
            },
            UiColumn {
                name: "tag".to_owned(),
                data_type: "text".to_owned(),
                nullable: true,
            },
            UiColumn {
                name: "empty".to_owned(),
                data_type: "text".to_owned(),
                nullable: true,
            },
        ],
        rows: vec![
            vec![
                UiCell::Number("1".into()),
                UiCell::Number("10.5".into()),
                UiCell::Text("alpha".into()),
                UiCell::Null,
            ],
            vec![
                UiCell::Number("2".into()),
                UiCell::Null,
                UiCell::Text("alpha".into()),
                UiCell::Null,
            ],
            vec![
                UiCell::Number("10".into()),
                UiCell::Number("20.5".into()),
                UiCell::Text("beta".into()),
                UiCell::Null,
            ],
            vec![
                UiCell::Number("4".into()),
                UiCell::Number("30.0".into()),
                UiCell::Text("gamma".into()),
                UiCell::Null,
            ],
        ],
        row_count: 4,
        duration_ms: 2,
    };

    let profiles = profile_result_columns(&result);
    assert_eq!(profiles.len(), 4);

    let id = &profiles[0];
    assert_eq!(id.non_null_count, 4);
    assert_eq!(id.null_count, 0);
    assert_eq!(id.distinct_count, 4);
    assert_eq!(id.pattern, ColumnPattern::Unique);
    // Numeric comparison via BigDecimal places "10" after "4", not lexicographically before "2".
    assert_eq!(id.min.as_deref(), Some("1"));
    assert_eq!(id.max.as_deref(), Some("10"));
    assert_eq!(id.sum, Some(17.0));
    assert_eq!(id.avg, Some(4.25));

    let score = &profiles[1];
    assert_eq!(score.non_null_count, 3);
    assert_eq!(score.null_count, 1);
    assert!((score.non_null_rate - 0.75).abs() < 1e-6);
    assert!((score.null_rate - 0.25).abs() < 1e-6);
    assert_eq!(score.sum, Some(61.0));
    assert!((score.avg.expect("avg") - (61.0 / 3.0)).abs() < 1e-6);

    let tag = &profiles[2];
    assert_eq!(tag.distinct_count, 3);
    assert_eq!(tag.pattern, ColumnPattern::Repeated);
    assert_eq!(tag.min.as_deref(), Some("alpha"));
    assert_eq!(tag.max.as_deref(), Some("gamma"));
    assert_eq!(tag.sum, None);

    let empty = &profiles[3];
    assert_eq!(empty.non_null_count, 0);
    assert_eq!(empty.null_count, 4);
    assert_eq!(empty.pattern, ColumnPattern::AllNull);
}
